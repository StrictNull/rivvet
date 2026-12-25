//! Notices when a project changes. It only asks for the dates of folders and files, which takes a twentieth of a second
//! for 25,000 folders. The other way is to be told by the system about every change in the home folder, and there are
//! thousands of those that have nothing to do with us.

use crate::scan;
use lockline_engine::lock::Kind;
use std::collections::{BTreeSet, HashMap};
use std::fs::{self, Metadata};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

type Mark = (Option<SystemTime>, u64);

pub struct Eyes {
    skip: Vec<PathBuf>,
    /// Every folder that can have projects below it.
    folders: HashMap<PathBuf, Option<SystemTime>>,
    /// Lock files, manifests, and what tells that something was installed.
    files: HashMap<PathBuf, Mark>,
}

/// The thing itself, and not what a link points to.
fn look_at(path: &Path) -> Option<Metadata> {
    fs::symlink_metadata(path).ok()
}

fn mark(metadata: &Metadata) -> Mark {
    (metadata.modified().ok(), metadata.len())
}

impl Eyes {
    pub fn open(home: &Path) -> Eyes {
        let mut eyes = Eyes {
            skip: scan::media(home),
            folders: HashMap::new(),
            files: HashMap::new(),
        };
        eyes.enter(home.to_path_buf(), &mut BTreeSet::new());
        eyes
    }

    /// The project folders where something has changed since the last time. New folders are only found with `far`.
    pub fn look(&mut self, far: bool) -> BTreeSet<PathBuf> {
        let mut changed = BTreeSet::new();
        self.files.retain(|path, old| {
            let now = look_at(path).map(|metadata| mark(&metadata));
            if now != Some(*old) {
                changed.extend(project(path));
            }
            // One that is gone comes back through its folder.
            now.inspect(|now| *old = *now).is_some()
        });
        if far {
            let mut again = Vec::new();
            self.folders
                .retain(|path, old| match look_at(path).filter(Metadata::is_dir) {
                    Some(metadata) => {
                        if metadata.modified().ok() != *old {
                            again.push(path.clone());
                        }
                        true
                    }
                    None => false,
                });
            for folder in again {
                self.enter(folder, &mut changed);
            }
        }
        changed
    }

    /// Reads a folder, and the ones below it that we have not seen.
    fn enter(&mut self, folder: PathBuf, changed: &mut BTreeSet<PathBuf>) {
        let mut rest = vec![folder];
        while let Some(folder) = rest.pop() {
            // The date comes first, so a change while we read is seen the next time.
            let date = look_at(&folder).and_then(|metadata| metadata.modified().ok());
            self.folders.insert(folder.clone(), date);
            for entry in fs::read_dir(&folder).into_iter().flatten().flatten() {
                let (Ok(kind), name) = (entry.file_type(), entry.file_name()) else {
                    continue;
                };
                let Some(name) = name.to_str() else { continue };
                let path = entry.path();
                if kind.is_dir() && name == "node_modules" {
                    self.file(path.join(".package-lock.json"), changed);
                    self.file(path, changed);
                } else if kind.is_dir() && scan::enters(name) {
                    if !self.folders.contains_key(&path) && !self.skip.contains(&path) {
                        rest.push(path);
                    }
                } else if kind.is_file() && (Kind::of(name).is_some() || name == "package.json" || name == "Cargo.toml")
                {
                    self.file(path, changed);
                }
            }
        }
    }

    fn file(&mut self, path: PathBuf, changed: &mut BTreeSet<PathBuf>) {
        if let Some(metadata) = look_at(&path)
            && !self.files.contains_key(&path)
        {
            changed.extend(project(&path));
            self.files.insert(path, mark(&metadata));
        }
    }

    pub fn count(&self) -> (usize, usize) {
        (self.folders.len(), self.files.len())
    }
}

/// The folder to scan again: the nearest one with a lock file, or the one that something was installed in.
fn project(path: &Path) -> Option<PathBuf> {
    let inside = path.ancestors().find(|path| path.ends_with("node_modules"));
    let folder = inside.unwrap_or(path).parent()?;
    let manifest = path.file_name()?.to_str().and_then(|name| match name {
        "Cargo.toml" | "Cargo.lock" => Some("Cargo.toml"),
        _ => Some("package.json"),
    })?;
    let has_lock = |folder: &&Path| {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        let mut kinds = entries.filter_map(|entry| Kind::of(entry.file_name().to_str()?));
        kinds.any(|kind| kind.manifest() == manifest)
    };
    let nearest = folder.ancestors().find(has_lock);
    // A lock file that is gone counts too, so that we forget what it said.
    let alone = inside.is_some() || path.file_name()?.to_str().and_then(Kind::of).is_some();
    nearest.or(alone.then_some(folder)).map(Path::to_path_buf)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_what_changes() {
        let home = std::env::temp_dir().join(format!("lockline-eyes-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let write = |path: &str, text: &str| {
            let path = home.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        };
        write("a/bun.lock", "1");
        write("a/packages/one/package.json", "1");
        write("notes/x.txt", "1");
        let mut eyes = Eyes::open(&home);
        assert!(eyes.look(true).is_empty());

        let only = |path: &str| BTreeSet::from([home.join(path)]);
        // Written in place, which does not change the date of the folder.
        write("a/bun.lock", "22");
        assert_eq!(eyes.look(false), only("a"));
        assert!(eyes.look(true).is_empty());
        // A part of a workspace belongs to the lock file above.
        write("a/packages/one/package.json", "22");
        assert_eq!(eyes.look(false), only("a"));
        write("notes/x.txt", "22");
        write("notes/y.txt", "1");
        assert!(eyes.look(true).is_empty());
        // A new project, deep down.
        write("notes/deep/down/Cargo.lock", "1");
        assert!(eyes.look(false).is_empty());
        assert_eq!(eyes.look(true), only("notes/deep/down"));
        write("a/node_modules/web/package.json", "1");
        assert_eq!(eyes.look(true), only("a"));
        fs::remove_dir_all(home.join("notes")).unwrap();
        assert_eq!(eyes.look(true), only("notes/deep/down"));
        assert!(eyes.look(true).is_empty());
        fs::remove_dir_all(&home).unwrap();
    }
}
