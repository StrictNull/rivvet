//! Old packages that nobody needs: the caches of the package managers, and `node_modules` in projects that nobody has
//! touched for a while. Everything here can be downloaded again. Nothing goes away before somebody has picked it.

use crate::report::{count, plain, short};
use crate::scan;
use rayon::prelude::*;
use std::fs;
use std::io::{IsTerminal, Write, stdin, stdout};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const DAY: u64 = 86_400;
/// After this long, a project counts as forgotten.
const FORGOTTEN: u64 = 90;
/// Smaller things are not worth a question.
const SMALLEST: u64 = 10 * 1024 * 1024;

struct Item {
    path: PathBuf,
    about: String,
    size: u64,
}

pub fn clean(folder: Option<&Path>, home: &Path) -> Result<(), String> {
    println!("Looking for what can go. This can take a minute");
    let mut items: Vec<Item> = match folder {
        Some(_) => Vec::new(),
        None => caches(home),
    };
    items.extend(forgotten(folder.unwrap_or(home), home, SystemTime::now()));
    let items = measured(items, SMALLEST);
    if items.is_empty() {
        println!("There is nothing to clean");
        return Ok(());
    }
    for (number, item) in items.iter().enumerate() {
        println!();
        println!(
            "{:>3}  {:>8}  {}",
            number + 1,
            amount(item.size),
            plain(&short(home, &item.path))
        );
        println!("               {}", item.about);
    }
    println!();
    println!("All of it can be downloaded again. Changes that somebody made by hand in it are lost.");
    if !stdin().is_terminal() {
        println!("Nobody is here to ask, so nothing is removed");
        return Ok(());
    }
    print!("Which ones shall I remove? Numbers, such as 1 3, or all. Enter for none: ");
    let _ = stdout().flush();
    let mut answer = String::new();
    stdin().read_line(&mut answer).map_err(|error| error.to_string())?;
    let picked = pick(&answer, items.len())?;
    let mut removed = 0;
    for at in &picked {
        let item = &items[*at];
        match remove(&item.path) {
            Ok(()) => removed += item.size,
            Err(error) => println!("I could not remove all of {}: {error}", plain(&short(home, &item.path))),
        }
    }
    println!(
        "{}",
        match (picked.len(), removed) {
            (0, _) => "Nothing is removed".to_string(),
            (_, 0) => "I could not remove it".to_string(),
            _ => format!(
                "Removed {}. Less can come free, because projects can share files with a cache",
                amount(removed)
            ),
        }
    );
    Ok(())
}

/// The places in the list, from 0. One wrong word, and nothing counts.
fn pick(answer: &str, most: usize) -> Result<Vec<usize>, String> {
    let answer = answer.trim().to_lowercase();
    if answer == "all" {
        return Ok((0..most).collect());
    }
    let words = answer.split([' ', ',']).filter(|word| !word.is_empty());
    let mut picked = words
        .map(|word| match word.parse::<usize>() {
            Ok(number) if (1..=most).contains(&number) => Ok(number - 1),
            _ => Err(format!("I do not know what {} is, so nothing is removed", plain(word))),
        })
        .collect::<Result<Vec<_>, _>>()?;
    picked.sort_unstable();
    picked.dedup();
    Ok(picked)
}

/// Only a real folder. A link could lead to something that nobody has seen in the list.
fn remove(path: &Path) -> Result<(), String> {
    let kind = fs::symlink_metadata(path).map_err(|error| error.to_string())?;
    if !kind.is_dir() {
        return Err("it is not a folder any more".into());
    }
    fs::remove_dir_all(path).map_err(|error| error.to_string())
}

fn caches(home: &Path) -> Vec<Item> {
    let item = |path: PathBuf, about: &str| Item {
        path,
        about: about.into(),
        size: 0,
    };
    let mut items = vec![
        item(home.join(".npm/_cacache"), "Everything npm has downloaded"),
        item(home.join(".npm/_npx"), "Tools that npx has run"),
        item(home.join(".bun/install/cache"), "Everything Bun has downloaded"),
        item(
            home.join("Library/Caches/Yarn"),
            "Everything the first Yarn has downloaded",
        ),
        item(home.join(".cache/yarn"), "Everything the first Yarn has downloaded"),
        item(
            home.join(".yarn/berry/cache"),
            "Everything Yarn has downloaded. Projects without node_modules need a new yarn install",
        ),
        item(home.join(".cargo/registry/cache"), "The crates Cargo has downloaded"),
        item(home.join(".cargo/registry/src"), "The same crates, unpacked"),
    ];
    let stores = [home.join("Library/pnpm/store"), home.join(".local/share/pnpm/store")];
    let stores = stores
        .iter()
        .flat_map(|path| fs::read_dir(path).into_iter().flatten().flatten());
    items.extend(stores.map(|store| item(store.path(), "Everything pnpm has downloaded")));
    items.retain(|item| {
        // In a store with links, projects point at the files instead of having their own.
        let links = item.path.join("links").exists();
        fs::symlink_metadata(&item.path).is_ok_and(|kind| kind.is_dir()) && !links
    });
    items
}

fn forgotten(folder: &Path, home: &Path, now: SystemTime) -> Vec<Item> {
    let limit = now - Duration::from_secs(FORGOTTEN * DAY);
    let item = |(modules, project): (PathBuf, PathBuf)| {
        let used = newest(&project, limit).max(used(&modules))?;
        let days = now.duration_since(used).ok()?.as_secs() / DAY;
        (days >= FORGOTTEN).then(|| Item {
            path: modules,
            about: format!("Nobody has touched the project for {}", count(days as usize, "day")),
            size: 0,
        })
    };
    scan::installed(folder, home).into_par_iter().filter_map(item).collect()
}

/// When somebody last changed something in a project. Stops at the first thing that is newer than the limit, and counts
/// what it cannot read as new.
fn newest(folder: &Path, limit: SystemTime) -> Option<SystemTime> {
    let mut last = fs::metadata(folder).and_then(|kind| kind.modified()).ok()?;
    // Git writes these when somebody commits, switches branch or adds something.
    for name in [".git/index", ".git/HEAD", ".git/logs/HEAD"] {
        if let Ok(time) = fs::metadata(folder.join(name)).and_then(|kind| kind.modified()) {
            last = last.max(time);
        }
    }
    let Ok(entries) = fs::read_dir(folder) else {
        return Some(SystemTime::now());
    };
    for entry in entries {
        if last > limit {
            break;
        }
        let Ok((entry, kind)) = entry.and_then(|entry| entry.metadata().map(|kind| (entry, kind))) else {
            return Some(SystemTime::now());
        };
        let name = entry.file_name();
        if kind.is_dir() {
            if name != "node_modules" && name != ".git" {
                last = last.max(newest(&entry.path(), limit).unwrap_or_else(SystemTime::now));
            }
        } else if let Ok(time) = kind.modified() {
            last = last.max(time);
        }
    }
    Some(last)
}

/// Tools keep their own files in `node_modules`, such as `.vite` and `.cache`, so these are new when somebody has only
/// run the project.
fn used(modules: &Path) -> Option<SystemTime> {
    let entries = fs::read_dir(modules).into_iter().flatten().flatten();
    let own = entries.filter(|entry| entry.file_name().to_string_lossy().starts_with('.'));
    own.map(|entry| entry.path())
        .flat_map(|path| {
            let inside = fs::read_dir(&path).into_iter().flatten().flatten();
            let inside: Vec<PathBuf> = inside.map(|entry| entry.path()).collect();
            [path].into_iter().chain(inside)
        })
        .chain([modules.to_path_buf()])
        .filter_map(|path| fs::symlink_metadata(path).and_then(|kind| kind.modified()).ok())
        .max()
}

/// The largest first.
fn measured(mut items: Vec<Item>, smallest: u64) -> Vec<Item> {
    items.par_iter_mut().for_each(|item| item.size = size(&item.path));
    items.retain(|item| item.size >= smallest);
    items.sort_by_key(|item| std::cmp::Reverse(item.size));
    items
}

fn size(folder: &Path) -> u64 {
    let entries: Vec<_> = fs::read_dir(folder).into_iter().flatten().flatten().collect();
    let one = |entry: &fs::DirEntry| match entry.metadata() {
        Ok(kind) if kind.is_dir() => size(&entry.path()),
        Ok(kind) => on_disk(&kind),
        Err(_) => 0,
    };
    entries.par_iter().map(one).sum()
}

#[cfg(unix)]
fn on_disk(kind: &fs::Metadata) -> u64 {
    std::os::unix::fs::MetadataExt::blocks(kind) * 512
}

#[cfg(not(unix))]
fn on_disk(kind: &fs::Metadata) -> u64 {
    kind.len()
}

fn amount(bytes: u64) -> String {
    let mega = bytes as f64 / 1e6;
    if mega >= 1000.0 {
        format!("{:.1} GB", mega / 1000.0)
    } else {
        format!("{mega:.0} MB")
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    fn place(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("rivvet-clean-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        for folder in ["app/node_modules/web", "app/src", "bare/node_modules/web"] {
            fs::create_dir_all(path.join(folder)).unwrap();
        }
        for file in [
            "app/node_modules/web/index.js",
            "app/src/a.js",
            "app/package-lock.json",
            "bare/package.json",
        ] {
            fs::write(path.join(file), "x".repeat(5000)).unwrap();
        }
        path
    }

    fn after(days: u64) -> SystemTime {
        SystemTime::now() + Duration::from_secs(days * DAY)
    }

    #[test]
    fn picks_only_what_somebody_says() {
        assert_eq!(pick("", 3), Ok(vec![]));
        assert_eq!(pick("\n", 3), Ok(vec![]));
        assert_eq!(pick(" 3, 1 3\n", 3), Ok(vec![0, 2]));
        assert_eq!(pick("ALL", 3), Ok(vec![0, 1, 2]));
        for wrong in ["0", "4", "1 x", "-1", "1-3", "y", "yes", "all 1"] {
            assert!(pick(wrong, 3).is_err(), "{wrong}");
        }
    }

    /// Without a lock file, nobody can put the same versions back.
    #[test]
    fn finds_only_forgotten_projects_with_a_lock_file() {
        let path = place("finds");
        assert!(forgotten(&path, &path, after(80)).is_empty());
        let found = forgotten(&path, &path, after(100));
        let paths: Vec<&PathBuf> = found.iter().map(|item| &item.path).collect();
        assert_eq!(paths, [&path.join("app/node_modules")]);
        assert!(measured(found, 1)[0].size >= 5000);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn a_change_deep_inside_counts() {
        let path = place("deep");
        let old = after(0) - Duration::from_secs(200 * DAY);
        let all = [
            "app/src/a.js",
            "app/src",
            "app/package-lock.json",
            "app/node_modules",
            "app",
        ];
        let set = |name: &str, time| fs::File::open(path.join(name)).unwrap().set_modified(time).unwrap();
        all.iter().for_each(|name| set(name, old));
        assert_eq!(forgotten(&path, &path, SystemTime::now()).len(), 1);
        set("app/src/a.js", SystemTime::now());
        assert_eq!(forgotten(&path, &path, SystemTime::now()).len(), 0);
        set("app/src/a.js", old);
        fs::create_dir_all(path.join("app/node_modules/.vite")).unwrap();
        set("app/node_modules", old);
        assert_eq!(forgotten(&path, &path, SystemTime::now()).len(), 0);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn never_follows_a_link() {
        let path = place("links");
        let keep = path.join("app/src");
        symlink(&keep, path.join("link")).unwrap();
        assert!(remove(&path.join("link")).is_err());
        symlink(&keep, path.join("app/node_modules/inside")).unwrap();
        remove(&path.join("app/node_modules")).unwrap();
        assert!(!path.join("app/node_modules").exists() && keep.join("a.js").exists());

        fs::create_dir_all(path.join(".npm")).unwrap();
        symlink(&keep, path.join(".npm/_cacache")).unwrap();
        fs::create_dir_all(path.join("Library/pnpm/store/v11/links")).unwrap();
        fs::create_dir_all(path.join("Library/pnpm/store/v3")).unwrap();
        let found: Vec<PathBuf> = caches(&path).into_iter().map(|item| item.path).collect();
        assert_eq!(found, [path.join("Library/pnpm/store/v3")]);
        fs::remove_dir_all(path).unwrap();
    }
}
