//! The readers of lock files. They get text from projects we do not know, so they never panic and never run anything.

mod bun;
mod cargo;
mod lockb;
mod npm;
mod outline;
mod pnpm;
mod yarn;

use crate::graph::Graph;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Npm,
    Bun,
    /// Bun's older format, which is not text.
    Lockb,
    Pnpm,
    Yarn,
    Cargo,
}

impl Kind {
    pub fn of(file_name: &str) -> Option<Kind> {
        Some(match file_name {
            "package-lock.json" | "npm-shrinkwrap.json" => Kind::Npm,
            "bun.lock" => Kind::Bun,
            "bun.lockb" => Kind::Lockb,
            "pnpm-lock.yaml" => Kind::Pnpm,
            "yarn.lock" => Kind::Yarn,
            "Cargo.lock" => Kind::Cargo,
            _ => return None,
        })
    }

    /// The file beside the lock file that says what the project itself asks for.
    pub fn manifest(self) -> &'static str {
        if self == Kind::Cargo {
            "Cargo.toml"
        } else {
            "package.json"
        }
    }
}

/// Reads a lock file. `manifests` are the texts of the manifests in the project, workspaces included.
/// Yarn and Cargo need them to know what is only for development.
pub fn read(kind: Kind, file: impl AsRef<[u8]>, manifests: &[String]) -> Result<Graph, String> {
    let file = file.as_ref();
    let text = || std::str::from_utf8(file).map_err(|_| "it is not text".to_string());
    match kind {
        Kind::Npm => npm::read(text()?),
        Kind::Bun => bun::read(text()?),
        Kind::Lockb => lockb::read(file),
        Kind::Pnpm => pnpm::read(text()?),
        Kind::Yarn => yarn::read(text()?, manifests),
        Kind::Cargo => cargo::read(text()?, manifests),
    }
}

/// The lists of packages in a `package.json`, and in the places in lock files that copy it.
#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Lists {
    dependencies: BTreeMap<String, String>,
    dev_dependencies: BTreeMap<String, String>,
    optional_dependencies: BTreeMap<String, String>,
    peer_dependencies: BTreeMap<String, String>,
    /// npm and Bun each have their own way to say that a peer is optional.
    peer_dependencies_meta: BTreeMap<String, Peer>,
    optional_peers: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Peer {
    optional: bool,
}

impl Lists {
    /// Everything it asks for, and whether that is only for development. An optional peer is not asked for:
    /// the package only works together with it when somebody else has brought it.
    fn asked(&self) -> impl Iterator<Item = (&str, &str, bool)> {
        let optional = |name: &String| {
            self.optional_peers.contains(name)
                || self.peer_dependencies_meta.get(name).is_some_and(|peer| peer.optional)
        };
        let peers = self.peer_dependencies.iter().filter(move |(name, _)| !optional(name));
        let ships = self.dependencies.iter().chain(&self.optional_dependencies).chain(peers);
        let ships = ships.map(|(name, range)| (name.as_str(), range.as_str(), false));
        ships.chain(
            self.dev_dependencies
                .iter()
                .map(|(name, range)| (name.as_str(), range.as_str(), true)),
        )
    }
}

/// `@scope/name@1.0.0` in two parts.
fn split_spec(spec: &str) -> Option<(&str, &str)> {
    let at = spec.get(1..)?.rfind('@')? + 1;
    Some((&spec[..at], &spec[at + 1..]))
}

/// Versions from a registry start with a number. Others are git addresses, folders and so on.
fn from_registry(version: &str) -> bool {
    version.starts_with(|first: char| first.is_ascii_digit())
}

/// Packages that lie in folders, and are found from the folder of the one that needs them, as Node does it:
/// first there, then in every folder above.
#[derive(Default)]
struct Places<'a> {
    folders: HashMap<&'a str, usize>,
    packages: HashMap<(usize, &'a str), usize>,
}

impl<'a> Places<'a> {
    fn add(&mut self, folder: &'a str, name: &'a str, package: usize) {
        let next = self.folders.len();
        let folder = *self.folders.entry(folder).or_insert(next);
        self.packages.insert((folder, name), package);
    }

    /// The folders to look in from here, the nearest first. Real paths are much shorter than the limits.
    fn from(&self, path: &str) -> Result<Vec<usize>, String> {
        if path.len() > 4096 || path.matches('/').count() > 100 {
            return Err("a path in it is too long".into());
        }
        let above = std::iter::successors(Some(path), |path| match path.rsplit_once('/') {
            Some((above, _)) => Some(above),
            None => (!path.is_empty()).then_some(""),
        });
        Ok(above.filter_map(|folder| self.folders.get(folder).copied()).collect())
    }

    fn find(&self, folders: &[usize], name: &str) -> Option<usize> {
        folders
            .iter()
            .find_map(|folder| self.packages.get(&(*folder, name)).copied())
    }
}
