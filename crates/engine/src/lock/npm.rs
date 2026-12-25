//! `package-lock.json`, versions 1, 2 and 3.

use super::{Lists, from_registry};
use crate::{Ecosystem::Npm, graph::Graph};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};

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
        Some(packages) => read_packages(&packages),
        None => read_old(&lock.dependencies),
    })
}

fn read_packages(packages: &BTreeMap<String, Entry>) -> Graph {
    let mut graph = Graph::default();
    let mut places = HashMap::new();
    for (path, entry) in packages {
        let Some((_, folder)) = path.rsplit_once("node_modules/") else {
            continue;
        };
        let name = entry.name.as_deref().unwrap_or(folder);
        match entry.version.as_deref() {
            _ if entry.link => {}
            Some(version) if from_registry(version) => {
                places.insert(path.as_str(), graph.add(Npm, name, version));
            }
            _ => graph.unknown.push(name.to_string()),
        }
    }
    for (path, entry) in packages {
        for (name, _, dev) in entry.lists.asked() {
            let Some(need) = find(&places, path, name) else {
                continue;
            };
            match places.get(path.as_str()) {
                Some(&package) if !dev => graph.needs[package].push(need),
                Some(_) => {}
                // The project itself, or one of its workspaces.
                None if !path.contains("node_modules/") => graph.ask(need, dev),
                None => {}
            }
        }
    }
    graph
}

/// Looks where Node looks: in the folder of the package itself, then in every folder above.
fn find(places: &HashMap<&str, usize>, from: &str, name: &str) -> Option<usize> {
    let mut folder = from;
    loop {
        let path = if folder.is_empty() {
            format!("node_modules/{name}")
        } else {
            format!("{folder}/node_modules/{name}")
        };
        if let Some(&package) = places.get(path.as_str()) {
            return Some(package);
        }
        if folder.is_empty() {
            return None;
        }
        folder = folder.rsplit_once('/').map_or("", |(above, _)| above);
    }
}

/// Version 1 does not say what the project asked for, so that is every package that no other package needs.
fn read_old(dependencies: &BTreeMap<String, Old>) -> Graph {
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
    let mut places = HashMap::new();
    for (path, name, old) in &all {
        // An alias has the real name in its version: `npm:real@1.0.0`.
        let real = old
            .version
            .strip_prefix("npm:")
            .and_then(super::split_spec)
            .unwrap_or((name, &old.version));
        if from_registry(real.1) {
            places.insert(path.as_str(), graph.add(Npm, real.0, real.1));
        } else {
            graph.unknown.push(name.to_string());
        }
    }
    let mut needed = HashSet::new();
    for (path, _, old) in &all {
        let (Some(&package), Requires::List(list)) = (places.get(path.as_str()), &old.requires) else {
            continue;
        };
        for name in list.keys() {
            if let Some(need) = find(&places, path, name) {
                graph.needs[package].push(need);
                needed.insert(need);
            }
        }
    }
    let packages = || {
        all.iter()
            .filter_map(|(path, _, old)| Some((*places.get(path.as_str())?, old.dev)))
    };
    for (package, dev) in packages().filter(|(package, _)| !needed.contains(package)) {
        graph.ask(package, dev);
    }
    // The project can also ask for something that a tool needs. Then only the mark on the package shows that it ships.
    let dev_only = graph.dev_only();
    for (package, _) in packages().filter(|(package, dev)| !dev && dev_only[*package]) {
        graph.ask(package, false);
    }
    graph
}
