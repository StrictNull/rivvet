//! Gets the signed lists from StrictNull. They are twenty times smaller than the ones from OSV, and nobody on the way
//! can change them. Lockline reads from OSV itself as long as there is no key here.

use super::{Changes, State, changes_file, list, replace};
use lockline_engine::Ecosystem;
use lockline_lists::{Index, LARGEST};
use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::Path;

pub const ADDRESS: &str = "https://lists.strictnull.dev/v1";

/// The public keys of those who can sign the lists. Empty until there is somebody who serves them.
pub const KEYS: &[[u8; 32]] = &[];

/// Gets what is new. `get` fetches a file by its name, and reads no more than it is told.
pub fn update(
    folder: &Path,
    state: &mut State,
    keys: &[[u8; 32]],
    get: impl Fn(&str, u64) -> Result<Vec<u8>, String>,
) -> Result<(), String> {
    let index = Index::open(&get(lockline_lists::INDEX, 1024 * 1024)?, keys)?;
    if index.made < state.made {
        return Err("The server gave me older lists than the ones I have, so I kept mine".into());
    }
    let mut new = Vec::new();
    for name in [
        "used.json",
        "npm.txt",
        "npm.changes.json",
        "crates.io.txt",
        "crates.io.changes.json",
    ] {
        let list = index
            .lists
            .get(name)
            .ok_or_else(|| format!("The signed lists have no {name}"))?;
        let mark = format!("signed {name}");
        if state.marks.get(&mark) != Some(&list.hash) || !folder.join(name).exists() {
            let content = list
                .open(get(&list.file(), LARGEST)?.as_slice())
                .map_err(|error| format!("{name}: {error}"))?;
            new.push((name, mark, list.hash.clone(), content));
        }
    }

    // Everything is here and checked before the first one is saved.
    for ecosystem in Ecosystem::ALL {
        let find = |path: &Path| new.iter().find(|(name, ..)| path.ends_with(name));
        let whole = find(&list(folder, ecosystem)).is_some();
        let changed = find(&changes_file(folder, ecosystem));
        if whole {
            state.news.all = state.news.number;
        } else if let Some((.., text)) = changed {
            let now: Changes =
                serde_json::from_slice(text).map_err(|error| format!("The changes are damaged: {error}"))?;
            let before = super::changes(folder, ecosystem).unwrap_or_default();
            let differs =
                |id: &&String| before.get(*id).map(|one| &one.modified) != now.get(*id).map(|one| &one.modified);
            let ids: BTreeSet<&String> = now.keys().chain(before.keys()).filter(differs).collect();
            let about = ids
                .iter()
                .filter_map(|id| now.get(*id))
                .flat_map(|change| &change.about);
            state
                .news
                .add(about.map(|(name, _)| (ecosystem, name.clone())).collect());
            eprintln!("Advisories for {}: {} new or changed", ecosystem.name(), ids.len());
        }
    }
    if new.iter().any(|(name, ..)| *name == "used.json") {
        state.news.all = state.news.number;
    }
    for (name, mark, hash, content) in new {
        replace(&folder.join(name), |file| io::Write::write_all(file, &content))
            .map_err(|error| format!("I cannot save {name}: {error}"))?;
        state.marks.insert(mark, hash);
    }
    // Lists from OSV and signed ones do not mix. These marks belong to the others.
    state.newest.clear();
    state.whole.clear();
    state.marks.retain(|name, _| name.starts_with("signed "));
    state.made = index.made;
    Ok(())
}

/// Forgets what belongs to the signed lists.
pub fn leave(folder: &Path, state: &mut State) {
    if state.made != 0 {
        state.made = 0;
        state.marks.clear();
        for ecosystem in Ecosystem::ALL {
            let _ = fs::remove_file(changes_file(folder, ecosystem));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lockline_lists::List;
    use ring::signature::{Ed25519KeyPair, KeyPair};
    use std::cell::RefCell;
    use std::collections::{BTreeMap, HashSet};
    use std::io::Write;

    /// A server that somebody else can change.
    struct Server(RefCell<BTreeMap<String, Vec<u8>>>, Ed25519KeyPair);

    impl Server {
        fn serve(&self, made: u64, npm: &str, changes: &str) {
            let mut files = self.0.borrow_mut();
            let mut index = Index {
                made,
                ..Index::default()
            };
            let lists = [("npm.txt", npm), ("npm.changes.json", changes), ("used.json", "[]")];
            for (name, text) in lists
                .into_iter()
                .chain([("crates.io.txt", ""), ("crates.io.changes.json", "{}")])
            {
                let list = List::of(text.as_bytes());
                let mut packer = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
                packer.write_all(text.as_bytes()).unwrap();
                files.insert(list.file(), packer.finish().unwrap());
                index.lists.insert(name.into(), list);
            }
            files.insert(lockline_lists::INDEX.into(), index.sign(&self.1).unwrap());
        }
    }

    #[test]
    fn takes_new_lists_and_never_older_ones() {
        let folder = std::env::temp_dir().join(format!("lockline-signed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let key = Ed25519KeyPair::from_seed_unchecked(&[7; 32]).unwrap();
        let keys = [key.public_key().as_ref().try_into().unwrap()];
        let server = Server(RefCell::default(), key);
        let asked = RefCell::new(0);
        let mut state = State::default();
        let update = |state: &mut State| {
            state.news.number += 1;
            *asked.borrow_mut() = 0;
            super::update(&folder, state, &keys, |name, _| {
                *asked.borrow_mut() += 1;
                server.0.borrow().get(name).cloned().ok_or_else(|| format!("no {name}"))
            })
        };
        let npm = || fs::read_to_string(folder.join("npm.txt")).unwrap();
        let web = HashSet::from([(Ecosystem::Npm, "web".to_string())]);
        let other = HashSet::from([(Ecosystem::Npm, "other".to_string())]);

        server.serve(10, "one", "{}");
        update(&mut state).unwrap();
        assert_eq!(npm(), "one");
        assert!(state.news.since(0, &other));
        update(&mut state).unwrap();
        assert_eq!(*asked.borrow(), 1);

        // A change only says something about the package in it.
        let change = r#"{"MAL-1":{"modified":"x","about":[["web",{"id":"MAL-1","kind":"harmful","summary":"Bad"}]]}}"#;
        server.serve(11, "one", change);
        update(&mut state).unwrap();
        assert_eq!(*asked.borrow(), 2);
        assert!(state.news.since(2, &web) && !state.news.since(2, &other));

        server.serve(9, "older", "{}");
        assert!(update(&mut state).unwrap_err().contains("older lists"));
        // One list was exchanged on the server.
        server.serve(12, "two", "{}");
        let (two, other) = (List::of(b"two").file(), List::of(b"one").file());
        let wrong = server.0.borrow()[&other].clone();
        server.0.borrow_mut().insert(two, wrong);
        assert!(update(&mut state).unwrap_err().contains("not the one that was signed"));
        assert_eq!((npm(), state.made), ("one".into(), 11));
        fs::remove_dir_all(&folder).unwrap();
    }
}
