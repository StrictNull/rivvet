//! Finds the packages: in lock files, in `node_modules`, among global tools and in caches.

use crate::{installed, progress};
use rayon::prelude::*;
use rivvet_engine::check::{Issue, Place};
use rivvet_engine::lock::{self, Kind};
use rivvet_engine::{Ecosystem, Package};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// A package version, and one place where it is.
#[derive(Debug)]
pub struct Found {
    pub package: Package,
    pub place: Place,
    /// The project folder, or the folder of the tools or the cache.
    pub at: PathBuf,
    /// From what the project asked for to this package. Only from lock files.
    pub way: Vec<String>,
    /// What the makers say about this version, when they do not want anybody to use it.
    pub note: Option<Issue>,
}

#[derive(Default)]
pub struct Scan {
    pub found: Vec<Found>,
    pub projects: usize,
    /// The folders with a lock file that could be read.
    pub folders: BTreeSet<PathBuf>,
    /// What could not be read, and why.
    pub unread: Vec<(PathBuf, String)>,
    /// Packages from git, folders or private registries.
    pub unknown: HashSet<String>,
}

/// No real lock file is this large, and a false one should not fill the memory.
const LARGEST: u64 = 100 * 1024 * 1024;

pub fn read(path: &Path) -> Result<String, String> {
    String::from_utf8(read_bytes(path)?).map_err(|_| "it is not text".into())
}

fn read_bytes(path: &Path) -> Result<Vec<u8>, String> {
    let size = fs::metadata(path).map_err(|error| error.to_string())?.len();
    if size > LARGEST {
        return Err("it is too large".into());
    }
    fs::read(path).map_err(|error| error.to_string())
}

/// Folders in the home folder of a Mac that hold media. macOS asks the user before a program may look there, and
/// there is nothing for us.
pub fn media(home: &Path) -> Vec<PathBuf> {
    let names = ["Movies", "Music", "Pictures"]
        .iter()
        .filter(|_| cfg!(target_os = "macos"));
    names.map(|name| home.join(name)).filter(|path| path.is_dir()).collect()
}

/// Whether projects can be below a folder with this name. Library holds the files of other programs. The caches in it
/// are read on their own.
pub fn enters(name: &str) -> bool {
    !matches!(name, "node_modules" | "Library" | "Applications" | "target") && !name.starts_with('.')
}

pub fn folder(path: &Path) -> Scan {
    without(path, &[])
}

/// Only what the lock files say, without what is installed.
pub fn locks(path: &Path) -> Scan {
    let mut tree = Tree::of(path, &[]);
    tree.modules.clear();
    read_all(&tree)
}

/// Each `node_modules` that a lock file can bring back, with the folder of that lock file.
pub fn installed(folder: &Path, home: &Path) -> Vec<(PathBuf, PathBuf)> {
    let skip = if folder == home { media(home) } else { Vec::new() };
    let tree = Tree::of(folder, &skip);
    let locks = tree.locks.iter().filter(|(_, kind)| kind.manifest() == "package.json");
    let owners: HashSet<&Path> = locks.map(|(path, _)| folder_of(path)).collect();
    let with_owner = |modules: &PathBuf| {
        let owner = modules.ancestors().skip(1).find(|folder| owners.contains(folder))?;
        Some((modules.clone(), owner.to_path_buf()))
    };
    tree.modules.iter().filter_map(with_owner).collect()
}

/// The manifests with this name in the project that has its lock file in `at`.
pub fn manifests(folder: &Path, at: &Path, name: &'static str) -> Vec<PathBuf> {
    let tree = Tree::of(folder, &[]);
    let own = tree.owned().remove(&(at.to_path_buf(), name));
    own.into_iter().flatten().cloned().collect()
}

fn without(path: &Path, skip: &[PathBuf]) -> Scan {
    read_all(&Tree::of(path, skip))
}

fn read_all(tree: &Tree) -> Scan {
    let mut scan = Scan {
        unread: tree.unread.clone(),
        ..Scan::default()
    };
    let manifests = tree.owned();

    let locks: Vec<_> = tree
        .locks
        .par_iter()
        .map(|(path, kind)| {
            let own = manifests.get(&(folder_of(path).to_path_buf(), kind.manifest()));
            let texts: Vec<String> = own.into_iter().flatten().filter_map(|path| read(path).ok()).collect();
            (path, read_bytes(path).and_then(|file| lock::read(*kind, file, &texts)))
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
        progress::change(|progress| progress.packages += graph.packages.len());
        scan.folders.insert(folder_of(path).to_path_buf());
        scan.unknown.extend(graph.unknown.iter().cloned());
        let (dev, ways) = (graph.dev_only(), graph.ways());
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
                    way: ways[index]
                        .iter()
                        .map(|&step| graph.packages[step].name.clone())
                        .collect(),
                    note: graph
                        .notes
                        .get(&index)
                        .map(|note| Issue::note(format!("The makers say: {note}"))),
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
            note: None,
        }));
    }
    scan.tidy()
}

pub fn computer(home: &Path) -> Scan {
    let media = media(home);
    let mut scan = without(home, &media);
    let reason = "macOS keeps media there. Name the folder to scan it";
    scan.unread
        .extend(media.into_iter().map(|path| (path, reason.to_string())));
    for (path, place, packages) in installed::elsewhere(home) {
        scan.found.extend(packages.into_iter().map(|package| Found {
            package,
            place,
            at: path.clone(),
            way: Vec::new(),
            note: None,
        }));
    }
    scan.tidy()
}

impl Scan {
    /// Marks the crates that their makers have withdrawn. Cargo keeps its own copy of what crates.io says, so nothing
    /// has to be asked. That copy is from the last time Cargo looked at the crate.
    pub fn mark_withdrawn(&mut self, home: &Path) {
        let crates = self.found.iter_mut().filter(|found| {
            found.package.ecosystem == Ecosystem::Crates && matches!(found.place, Place::Shipped | Place::Dev)
        });
        let mut known: HashMap<String, HashSet<String>> = HashMap::new();
        for found in crates {
            let name = &found.package.name;
            let withdrawn = known
                .entry(name.clone())
                .or_insert_with(|| installed::withdrawn(home, name));
            if withdrawn.contains(&found.package.version) {
                found.note = Some(Issue::note(
                    "Its makers have withdrawn this version from crates.io".into(),
                ));
            }
        }
    }

    /// Everything in both.
    pub fn join(mut self, other: Scan) -> Scan {
        self.found.extend(other.found);
        self.projects += other.projects;
        self.folders.extend(other.folders);
        self.unread.extend(other.unread);
        self.unknown.extend(other.unknown);
        self.tidy()
    }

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
    fn of(folder: &Path, skip: &[PathBuf]) -> Tree {
        progress::change(|progress| progress.folders += 1);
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
                if name == "node_modules" {
                    tree.modules.push(entry.path());
                } else if enters(name) && !skip.contains(&entry.path()) {
                    below.push(entry.path());
                }
            } else if kind.is_file() {
                if let Some(kind) = Kind::of(name) {
                    progress::change(|progress| {
                        progress.projects.insert(folder.to_path_buf());
                    });
                    tree.locks.push((entry.path(), kind));
                } else if name == "package.json" || name == "Cargo.toml" {
                    tree.manifests.push(entry.path());
                }
            }
        }
        below
            .par_iter()
            .map(|folder| Tree::of(folder, skip))
            .reduce(Tree::default, Tree::join)
            .join(tree)
    }

    /// The manifests of each project, by the folder of its lock file. Each one belongs to the nearest lock file above it.
    fn owned(&self) -> HashMap<(PathBuf, &'static str), Vec<&PathBuf>> {
        let owners: HashSet<(&Path, &str)> = self
            .locks
            .iter()
            .map(|(path, kind)| (folder_of(path), kind.manifest()))
            .collect();
        let mut owned: HashMap<(PathBuf, &str), Vec<&PathBuf>> = HashMap::new();
        for path in &self.manifests {
            for name in ["package.json", "Cargo.toml"] {
                let mut above = folder_of(path).ancestors();
                if path.ends_with(name)
                    && let Some(folder) = above.find(|folder| owners.contains(&(*folder, name)))
                {
                    owned.entry((folder.to_path_buf(), name)).or_default().push(path);
                }
            }
        }
        owned
    }

    fn join(mut self, other: Tree) -> Tree {
        self.locks.extend(other.locks);
        self.manifests.extend(other.manifests);
        self.modules.extend(other.modules);
        self.unread.extend(other.unread);
        self
    }
}
