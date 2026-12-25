//! `package-lock.json`, versions 1, 2 and 3.

use super::{Lists, Places, from_registry};
use crate::{Ecosystem::Npm, graph::Graph};
use serde::Deserialize;
use std::collections::{BTreeMap, HashSet};

#[derive(Deserialize)]
struct Lock {
    packages: Option<BTreeMap<String, Entry>>,
    #[serde(default)]
    dependencies: BTreeMap<String, Old>,
}

#[derive(Deserialize)]
struct Entry {
    /// Only there when the folder has another name than the package.
    name: Option<String>,
    version: Option<String>,
    deprecated: Option<String>,
    #[serde(default)]
    link: bool,
    #[serde(flatten)]
    lists: Lists,
}

/// An entry in version 1, where packages lie inside each other.
#[derive(Deserialize)]
struct Old {
    version: String,
    #[serde(default)]
    dev: bool,
    #[serde(default)]
    requires: Requires,
    #[serde(default)]
    dependencies: BTreeMap<String, Old>,
}

/// Some old files have `true` here instead of a list.
#[derive(Deserialize)]
#[serde(untagged)]
enum Requires {
    List(BTreeMap<String, String>),
    Flag(#[allow(dead_code)] bool),
}

impl Default for Requires {
    fn default() -> Self {
        Requires::Flag(false)
    }
}

pub fn read(text: &str) -> Result<Graph, String> {
    let lock: Lock = serde_json::from_str(text).map_err(|error| error.to_string())?;
    Ok(match lock.packages {
        Some(packages) => read_packages(&packages)?,
        None => read_old(&lock.dependencies)?,
    })
}

fn read_packages(packages: &BTreeMap<String, Entry>) -> Result<Graph, String> {
    let mut graph = Graph::default();
    let mut places = Places::default();
    let mut found = Vec::new();
    for (path, entry) in packages {
        // Without a folder in `node_modules`, it is the project itself or one of its workspaces.
        let Some((folder, name)) = split(path) else {
            found.push((path, entry, None));
            continue;
        };
        match entry.version.as_deref() {
            _ if entry.link => {}
            Some(version) if from_registry(version) => {
                let package = graph.add(Npm, entry.name.as_deref().unwrap_or(name), version);
                places.add(folder, name, package);
                graph.notes.extend(entry.deprecated.clone().map(|note| (package, note)));
                found.push((path, entry, Some(package)));
            }
            _ => graph.unknown.push(entry.name.as_deref().unwrap_or(name).to_string()),
        }
    }
    for (path, entry, package) in found {
        let folders = places.from(path)?;
        for (name, _, dev) in entry.lists.asked() {
            let Some(need) = places.find(&folders, name) else {
                continue;
            };
            match package {
                Some(package) if !dev => graph.needs[package].push(need),
                Some(_) => {}
                None => graph.ask(need, dev),
            }
        }
    }
    Ok(graph)
}

/// `apps/web/node_modules/react` is `react`, for everything in `apps/web`.
fn split(path: &str) -> Option<(&str, &str)> {
    let (folder, name) = path.rsplit_once("node_modules/")?;
    Some((folder.trim_end_matches('/'), name))
}

/// Version 1 does not say what the project asked for, so that is every package that no other package needs.
fn read_old(dependencies: &BTreeMap<String, Old>) -> Result<Graph, String> {
    fn collect<'a>(at: &str, list: &'a BTreeMap<String, Old>, all: &mut Vec<(String, &'a str, &'a Old)>) {
        for (name, old) in list {
            let path = format!("{at}node_modules/{name}");
            collect(&format!("{path}/"), &old.dependencies, all);
            all.push((path, name, old));
        }
    }
    let mut all = Vec::new();
    collect("", dependencies, &mut all);

    let mut graph = Graph::default();
    let mut places = Places::default();
    let mut found = Vec::new();
    for (path, name, old) in &all {
        // An alias has the real name in its version: `npm:real@1.0.0`.
        let real = old
            .version
            .strip_prefix("npm:")
            .and_then(super::split_spec)
            .unwrap_or((name, &old.version));
        let Some((folder, name)) = split(path) else { continue };
        if from_registry(real.1) {
            let package = graph.add(Npm, real.0, real.1);
            places.add(folder, name, package);
            found.push((path, old, package));
        } else {
            graph.unknown.push(name.to_string());
        }
    }
    let mut needed = HashSet::new();
    for (path, old, package) in &found {
        let Requires::List(list) = &old.requires else { continue };
        let folders = places.from(path)?;
        for need in list.keys().filter_map(|name| places.find(&folders, name)) {
            graph.needs[*package].push(need);
            needed.insert(need);
        }
    }
    for (_, old, package) in found.iter().filter(|(.., package)| !needed.contains(package)) {
        graph.ask(*package, old.dev);
    }
    // The project can also ask for something that a tool needs. Then only the mark on the package shows that it ships.
    let dev_only = graph.dev_only();
    for (.., package) in found.iter().filter(|(_, old, package)| !old.dev && dev_only[*package]) {
        graph.ask(*package, false);
    }
    Ok(graph)
}
