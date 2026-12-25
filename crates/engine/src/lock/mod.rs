//! The readers of lock files. They get text from projects we do not know, so they never panic and never run anything.

mod bun;
mod cargo;
mod npm;
mod outline;
mod pnpm;
mod yarn;

use crate::graph::Graph;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Npm,
    Bun,
    Pnpm,
    Yarn,
    Cargo,
}

impl Kind {
    pub fn of(file_name: &str) -> Option<Kind> {
        Some(match file_name {
            "package-lock.json" | "npm-shrinkwrap.json" => Kind::Npm,
            "bun.lock" => Kind::Bun,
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
pub fn read(kind: Kind, text: &str, manifests: &[String]) -> Result<Graph, String> {
    match kind {
        Kind::Npm => npm::read(text),
        Kind::Bun => bun::read(text),
        Kind::Pnpm => pnpm::read(text),
        Kind::Yarn => yarn::read(text, manifests),
        Kind::Cargo => cargo::read(text, manifests),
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
}

impl Lists {
    /// Everything it asks for, and whether that is only for development.
    fn asked(&self) -> impl Iterator<Item = (&str, &str, bool)> {
        let ships = [&self.dependencies, &self.optional_dependencies, &self.peer_dependencies];
        let ships = ships
            .into_iter()
            .flatten()
            .map(|(name, range)| (name.as_str(), range.as_str(), false));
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
