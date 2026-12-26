//! Packages that are on the disk already: `node_modules`, global tools and the caches of the package managers.

use crate::scan::read;
use rayon::prelude::*;
use rivvet_engine::check::Place;
use rivvet_engine::{Ecosystem, Package, version};
use serde::Deserialize;
use std::collections::HashSet;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
struct Manifest {
    name: String,
    version: String,
}

/// The folders in a folder, without links. Empty when there is no such folder.
fn folders(path: &Path) -> Vec<(String, PathBuf)> {
    list(path, |kind| kind.is_dir())
}

fn files(path: &Path) -> Vec<(String, PathBuf)> {
    list(path, |kind| kind.is_file())
}

fn list(path: &Path, wanted: impl Fn(fs::FileType) -> bool) -> Vec<(String, PathBuf)> {
    let entries = fs::read_dir(path).into_iter().flatten().flatten();
    let entries = entries.filter(|entry| entry.file_type().is_ok_and(&wanted));
    entries
        .filter_map(|entry| Some((entry.file_name().into_string().ok()?, entry.path())))
        .collect()
}

/// Every package in a `node_modules`, also those that lie inside each other.
pub fn modules(path: &Path) -> Vec<Package> {
    let inside = |(name, path): &(String, PathBuf)| match name.as_str() {
        // pnpm and Bun keep the real folders here, one for each version.
        ".pnpm" | ".bun" => {
            let versions = folders(path);
            versions
                .par_iter()
                .flat_map(|(_, path)| modules(&path.join("node_modules")))
                .collect()
        }
        _ if name.starts_with('.') => Vec::new(),
        _ if name.starts_with('@') => folders(path).iter().flat_map(|(_, path)| package(path)).collect(),
        _ => package(path),
    };
    folders(path).par_iter().flat_map(inside).collect()
}

fn package(path: &Path) -> Vec<Package> {
    let mut found = modules(&path.join("node_modules"));
    found.extend(manifest(&path.join("package.json")));
    found
}

fn manifest(path: &Path) -> Option<Package> {
    let manifest: Manifest = serde_json::from_str(&read(path).ok()?).ok()?;
    Some(Package::new(Ecosystem::Npm, manifest.name, manifest.version))
}

/// Tools for the whole computer, and caches.
pub fn elsewhere(home: &Path) -> Vec<(PathBuf, Place, Vec<Package>)> {
    let mut found = Vec::new();
    let mut tools: Vec<PathBuf> = ["/usr/local/lib/node_modules", "/opt/homebrew/lib/node_modules"]
        .map(PathBuf::from)
        .into();
    tools.push(home.join(".bun/install/global/node_modules"));
    tools.push(home.join(".npm-global/lib/node_modules"));
    let versions = folders(&home.join(".nvm/versions/node"));
    tools.extend(versions.into_iter().map(|(_, path)| path.join("lib/node_modules")));
    let pnpm = [home.join("Library/pnpm"), home.join(".local/share/pnpm")];
    tools.extend(
        pnpm.iter()
            .flat_map(|path| folders(&path.join("global")))
            .map(|(_, path)| path.join("node_modules")),
    );
    found.extend(
        tools
            .into_iter()
            .map(|path| (path.clone(), Place::Global, modules(&path))),
    );

    let bun = home.join(".bun/install/cache");
    found.push((bun.clone(), Place::Cache, bun_cache(&bun)));
    let npm = home.join(".npm/_cacache");
    found.push((npm.clone(), Place::Cache, npm_cache(&npm.join("index-v5"))));
    let npx = home.join(".npm/_npx");
    let runs = folders(&npx)
        .iter()
        .flat_map(|(_, path)| modules(&path.join("node_modules")))
        .collect();
    found.push((npx, Place::Cache, runs));
    for path in pnpm
        .iter()
        .flat_map(|path| folders(&path.join("store")))
        .map(|(_, path)| path)
    {
        found.push((path.clone(), Place::Cache, pnpm_store(&path)));
    }
    for path in [home.join("Library/Caches/Yarn"), home.join(".cache/yarn")] {
        let packages = folders(&path).into_iter().flat_map(|(_, path)| folders(&path));
        let packages: Vec<PathBuf> = packages.map(|(_, path)| path.join("node_modules")).collect();
        found.push((
            path,
            Place::Cache,
            packages.par_iter().flat_map(|path| modules(path)).collect(),
        ));
    }
    let yarn = home.join(".yarn/berry/cache");
    found.push((yarn.clone(), Place::Cache, yarn_cache(&yarn)));
    let cargo = home.join(".cargo/registry");
    let crates = folders(&cargo.join("cache"))
        .into_iter()
        .flat_map(|(_, path)| files(&path))
        .filter_map(|(name, _)| {
            let (name, version) = split_file(name.strip_suffix(".crate")?)?;
            Some(Package::new(Ecosystem::Crates, name, version))
        });
    found.push((cargo.clone(), Place::Cache, crates.collect()));
    found.retain(|(.., packages)| !packages.is_empty());
    found
}

/// `name-with-parts-1.0.0-rc.1` in two parts: the version starts at the first three numbers with dots between.
fn split_file(text: &str) -> Option<(&str, &str)> {
    let whole = |rest: &str| {
        rest.split(['-', '+'])
            .next()
            .is_some_and(|numbers| numbers.split('.').count() == 3)
    };
    let mut parts = text.match_indices('-').map(|(at, _)| (&text[..at], &text[at + 1..]));
    parts.find(|(_, rest)| whole(rest) && version::parse(rest).is_some())
}

/// Folders such as `name@1.0.0rivvet@1`, with those of a scope in a folder of their own.
fn bun_cache(path: &Path) -> Vec<Package> {
    let of = |scope: &str, name: &str| {
        let (name, rest) = name.split_once('@').filter(|(name, _)| !name.is_empty())?;
        let version = rest.split("rivvet").next()?;
        version::parse(version)?;
        Some(Package::new(Ecosystem::Npm, format!("{scope}{name}"), version))
    };
    let inside = |(name, path): (String, PathBuf)| -> Vec<Package> {
        if name.starts_with('@') {
            folders(&path)
                .iter()
                .filter_map(|(inner, _)| of(&format!("{name}/"), inner))
                .collect()
        } else {
            of("", &name).into_iter().collect()
        }
    };
    folders(path).into_iter().flat_map(inside).collect()
}

/// npm writes the address of everything it has downloaded.
fn npm_cache(path: &Path) -> Vec<Package> {
    let deep = |path: &Path| {
        folders(path)
            .into_iter()
            .flat_map(|(_, path)| folders(&path))
            .flat_map(|(_, path)| files(&path))
    };
    let files: Vec<PathBuf> = deep(path).map(|(_, path)| path).collect();
    let packages = files
        .par_iter()
        .filter_map(|path| read(path).ok())
        .flat_map_iter(|text| {
            let addresses = text
                .split("make-fetch-happen:request-cache:")
                .skip(1)
                .filter_map(|rest| from_address(rest.split('"').next()?));
            addresses.collect::<Vec<_>>()
        });
    packages.collect()
}

/// `https://registry.npmjs.org/@scope/name/-/name-1.0.0.tgz`
fn from_address(address: &str) -> Option<Package> {
    let (name, file) = address.strip_prefix("https://registry.npmjs.org/")?.split_once("/-/")?;
    let name = name.replace("%2f", "/").replace("%2F", "/");
    let short = name.rsplit('/').next()?;
    let version = file.strip_prefix(short)?.strip_prefix('-')?.strip_suffix(".tgz")?;
    version::parse(version)?;
    Some(Package::new(Ecosystem::Npm, name.clone(), version))
}

/// The newer Yarn keeps each package version in an archive, as `@scope-name-npm-1.0.0-1234567890-8.zip`. The name of the
/// file does not say where the scope ends, but the folder inside does.
fn yarn_cache(path: &Path) -> Vec<Package> {
    let package = |(name, path): &(String, PathBuf)| {
        let (_, rest) = name.strip_suffix(".zip")?.rsplit_once("-npm-")?;
        let version = rest.rsplitn(3, '-').nth(2)?;
        version::parse(version)?;
        let archive = zip::ZipArchive::new(BufReader::new(File::open(path).ok()?)).ok()?;
        let inside = archive
            .file_names()
            .find_map(|name| name.strip_prefix("node_modules/"))?;
        let parts = if inside.starts_with('@') { 2 } else { 1 };
        let name: Vec<&str> = inside.split('/').take(parts).collect();
        Some(Package::new(Ecosystem::Npm, name.join("/"), version))
    };
    files(path).par_iter().filter_map(package).collect()
}

/// The versions of a crate that its makers have withdrawn, from Cargo's copy of the index. In the file, a zero byte
/// comes after each version and after the JSON about it.
pub fn withdrawn(home: &Path, name: &str) -> HashSet<String> {
    #[derive(Deserialize)]
    struct Line {
        vers: String,
        yanked: bool,
    }
    let name = name.to_ascii_lowercase();
    // The name becomes a path, and it comes from a file we do not trust.
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return HashSet::new();
    }
    let place = match name.len() {
        length @ (1 | 2) => format!("{length}/{name}"),
        3 => format!("3/{}/{name}", &name[..1]),
        _ => format!("{}/{}/{name}", &name[..2], &name[2..4]),
    };
    let copies = folders(&home.join(".cargo/registry/index")).into_iter();
    let copies = copies.filter(|(name, _)| name.starts_with("index.crates.io-"));
    let files = copies.filter_map(|(_, path)| fs::read(path.join(".cache").join(&place)).ok());
    let mut withdrawn = HashSet::new();
    for file in files {
        let lines = file.split(|byte| *byte == 0).filter(|part| part.starts_with(b"{"));
        let lines = lines.filter_map(|line| serde_json::from_slice::<Line>(line).ok());
        withdrawn.extend(lines.filter(|line| line.yanked).map(|line| line.vers));
    }
    withdrawn
}

/// pnpm keeps one small file for each package version, in `index` or, before version 10, among the others.
fn pnpm_store(path: &Path) -> Vec<Package> {
    let index = [("index", ".json"), ("files", "-index.json")]
        .into_iter()
        .flat_map(|(part, end)| {
            let all = folders(&path.join(part)).into_iter().flat_map(|(_, path)| files(&path));
            all.filter(move |(name, _)| name.ends_with(end)).map(|(_, path)| path)
        });
    let index: Vec<PathBuf> = index.collect();
    index.par_iter().filter_map(|path| manifest(path)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_names_that_caches_use() {
        assert_eq!(split_file("wasm-bindgen-0.2.100"), Some(("wasm-bindgen", "0.2.100")));
        assert_eq!(
            split_file("toml-0.9.12+spec-1.1.0"),
            Some(("toml", "0.9.12+spec-1.1.0"))
        );
        assert_eq!(split_file("a-2-b-1.0.0-rc.1"), Some(("a-2-b", "1.0.0-rc.1")));
        let scoped = from_address("https://registry.npmjs.org/@a%2fb/-/b-1.0.0-rc.1.tgz").unwrap();
        assert_eq!((scoped.name.as_str(), scoped.version.as_str()), ("@a/b", "1.0.0-rc.1"));
        assert_eq!(from_address("https://registry.npmjs.org/react"), None);
        assert_eq!(from_address("https://example.com/a/-/a-1.0.0.tgz"), None);
    }
}
