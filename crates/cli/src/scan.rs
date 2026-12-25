//! Finds the packages: in lock files, in `node_modules`, among global tools and in caches.

use crate::installed;
use lockline_engine::check::Place;
use lockline_engine::lock::{self, Kind};
use lockline_engine::{Ecosystem, Package};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// A package version, and one place where it is.
#[derive(Debug, PartialEq, Eq, Hash)]
pub struct Found {
    pub package: Package,
    pub place: Place,
    /// The project folder, or the folder of the tools or the cache.
    pub at: PathBuf,
    /// From what the project asked for to this package. Only from lock files.
    pub way: Vec<String>,
}

#[derive(Default)]
pub struct Scan {
    pub found: Vec<Found>,
    pub projects: usize,
    /// What could not be read, and why.
    pub unread: Vec<(PathBuf, String)>,
    /// Packages from git, folders or private registries.
    pub unknown: HashSet<String>,
}

/// No real lock file is this large, and a false one should not fill the memory.
const LARGEST: u64 = 100 * 1024 * 1024;

pub fn read(path: &Path) -> Result<String, String> {
    let size = fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > LARGEST {
        return Err("it is too large".into());
    }
    fs::read_to_string(path).map_err(|error| error.to_string())
}

pub fn folder(path: &Path) -> Scan {
    let tree = Tree::of(path);
    let mut scan = Scan {
        unread: tree.unread.clone(),
        ..Scan::default()
    };

    // Each manifest belongs to the nearest lock file above it.
    let owners: HashSet<(&Path, &str)> = tree
        .locks
        .iter()
        .map(|(path, kind)| (folder_of(path), kind.manifest()))
        .collect();
    let owner = |from: &Path, manifest: &'static str| {
        from.ancestors()
            .find(|folder| owners.contains(&(*folder, manifest)))
            .map(Path::to_path_buf)
    };
    let mut manifests: HashMap<(PathBuf, &str), Vec<&PathBuf>> = HashMap::new();
    for path in &tree.manifests {
        for name in ["package.json", "Cargo.toml"] {
            if path.ends_with(name)
                && let Some(folder) = owner(folder_of(path), name)
            {
                manifests.entry((folder, name)).or_default().push(path);
            }
        }
    }

    let locks: Vec<_> = tree
        .locks
        .par_iter()
        .map(|(path, kind)| {
            let own = manifests.get(&(folder_of(path).to_path_buf(), kind.manifest()));
            let texts: Vec<String> = own.into_iter().flatten().filter_map(|path| read(path).ok()).collect();
            (path, read(path).and_then(|text| lock::read(*kind, &text, &texts)))
        })
        .collect();
    let mut locked: HashMap<&Path, HashSet<Package>> = HashMap::new();
    for (path, graph) in locks {
        let graph = match graph {
            Ok(graph) => graph,
            Err(error) => {
                scan.unread.push((path.clone(), error));
                continue;
            }
        };
        scan.projects += 1;
        scan.unknown.extend(graph.unknown.iter().cloned());
        let dev = graph.dev_only();
        locked
            .entry(folder_of(path))
            .or_default()
            .extend(graph.packages.iter().cloned());
        scan.found
            .extend(graph.packages.iter().enumerate().map(|(index, package)| {
                Found {
                    package: package.clone(),
                    place: if dev[index] { Place::Dev } else { Place::Shipped },
                    at: folder_of(path).to_path_buf(),
                    way: graph
                        .way_to(index)
                        .into_iter()
                        .map(|step| graph.packages[step].name.clone())
                        .collect(),
                }
            }));
    }

    let installed: Vec<_> = tree
        .modules
        .par_iter()
        .map(|path| (path, installed::modules(path)))
        .collect();
    for (path, packages) in installed {
        let project = path.ancestors().skip(1).find(|folder| locked.contains_key(folder));
        let at = project.unwrap_or(folder_of(path));
        let known = locked.get(at);
        // Without a lock file nobody says what ships, so everything might.
        let place = if known.is_some() {
            Place::Leftover
        } else {
            Place::Shipped
        };
        let new = packages
            .into_iter()
            .filter(|package| known.is_none_or(|known| !known.contains(package)));
        scan.found.extend(new.map(|package| Found {
            package,
            place,
            at: at.to_path_buf(),
            way: Vec::new(),
        }));
    }
    scan.tidy()
}

pub fn computer(home: &Path) -> Scan {
    let mut scan = folder(home);
    for path in ["Library/Caches/Yarn", ".cache/yarn", ".yarn/berry/cache"].map(|path| home.join(path)) {
        if path.is_dir() {
            scan.unread.push((path, "I cannot read the cache of Yarn yet".into()));
        }
    }
    for (path, place, packages) in installed::elsewhere(home) {
        scan.found.extend(packages.into_iter().map(|package| Found {
            package,
            place,
            at: path.clone(),
            way: Vec::new(),
        }));
    }
    scan.tidy()
}

impl Scan {
    /// One line for each package version in each folder, with the place that matters most.
    fn tidy(mut self) -> Scan {
        self.found
            .sort_by(|a, b| (&a.package, &a.at, a.place, &a.way).cmp(&(&b.package, &b.at, b.place, &b.way)));
        self.found
            .dedup_by(|next, first| next.package == first.package && next.at == first.at);
        self
    }

    pub fn names(&self) -> HashSet<(Ecosystem, &str)> {
        self.found
            .iter()
            .map(|found| (found.package.ecosystem, found.package.name.as_str()))
            .collect()
    }
}

fn folder_of(path: &Path) -> &Path {
    path.parent().unwrap_or(path)
}

/// The files that matter in a folder and everything below it.
#[derive(Default)]
struct Tree {
    locks: Vec<(PathBuf, Kind)>,
    manifests: Vec<PathBuf>,
    modules: Vec<PathBuf>,
    unread: Vec<(PathBuf, String)>,
}

impl Tree {
    fn of(folder: &Path) -> Tree {
        let mut tree = Tree::default();
        let entries = match fs::read_dir(folder) {
            Ok(entries) => entries,
            Err(error) => {
                tree.unread.push((folder.to_path_buf(), error.to_string()));
                return tree;
            }
        };
        let mut below = Vec::new();
        for entry in entries.flatten() {
            // The type of the entry itself: links are not followed, so nothing leads out of the folder or in a ring.
            let Ok(kind) = entry.file_type() else { continue };
            let name = entry.file_name();
            let Some(name) = name.to_str() else { continue };
            if kind.is_dir() {
                match name {
                    "node_modules" => tree.modules.push(entry.path()),
                    // Library holds the files of other programs. The caches in it are read on their own.
                    "Library" | "Applications" | "target" => {}
                    _ if name.starts_with('.') => {}
                    _ => below.push(entry.path()),
                }
            } else if kind.is_file() {
                if let Some(kind) = Kind::of(name) {
                    tree.locks.push((entry.path(), kind));
                } else if name == "bun.lockb" {
                    tree.unread.push((
                        entry.path(),
                        "it is the older Bun format. Run bun install --save-text-lockfile".into(),
                    ));
                } else if name == "package.json" || name == "Cargo.toml" {
                    tree.manifests.push(entry.path());
                }
            }
        }
        below
            .par_iter()
            .map(|folder| Tree::of(folder))
            .reduce(Tree::default, Tree::join)
            .join(tree)
    }

    fn join(mut self, other: Tree) -> Tree {
        self.locks.extend(other.locks);
        self.manifests.extend(other.manifests);
        self.modules.extend(other.modules);
        self.unread.extend(other.unread);
        self
    }
}
