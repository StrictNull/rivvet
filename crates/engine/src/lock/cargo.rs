//! `Cargo.lock`.

use crate::{Ecosystem::Crates, graph::Graph};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use toml::{Table, Value};

#[derive(Deserialize)]
struct Lock {
    #[serde(default)]
    package: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    version: String,
    /// Not there for the project's own packages.
    source: Option<String>,
    #[serde(default)]
    dependencies: Vec<String>,
}

pub fn read(text: &str, manifests: &[String]) -> Result<Graph, String> {
    let lock: Lock = toml::from_str(text).map_err(|error| error.message().to_string())?;
    let mut graph = Graph::default();
    let mut places: HashMap<&str, Vec<(&str, usize)>> = HashMap::new();
    let mut own = Vec::new();
    for entry in &lock.package {
        match entry.source.as_deref() {
            Some(source) if source.contains("crates.io") => {
                let package = graph.add(Crates, &entry.name, &entry.version);
                places.entry(&entry.name).or_default().push((&entry.version, package));
            }
            Some(_) => graph.unknown.push(entry.name.clone()),
            None => own.push(entry),
        }
    }
    // `name`, or `name 1.0.0` when there are several versions.
    let find = |need: &str| {
        let mut parts = need.split(' ');
        let versions = places.get(parts.next()?)?;
        let version = parts.next();
        versions
            .iter()
            .find(|(have, _)| version.is_none_or(|version| version == *have))
            .map(|(_, package)| *package)
    };
    let mut needs = graph.needs.clone();
    for entry in lock.package.iter().filter(|entry| entry.source.is_some()) {
        if let Some(package) = find(&format!("{} {}", entry.name, entry.version)) {
            needs[package] = entry.dependencies.iter().filter_map(|need| find(need)).collect();
        }
    }
    let tools = tools(manifests);
    for entry in own {
        for need in &entry.dependencies {
            if let Some(package) = find(need) {
                let name = need.split(' ').next().unwrap_or(need);
                graph.ask(package, tools.contains(&(entry.name.clone(), name.to_string())));
            }
        }
    }
    graph.needs = needs;
    Ok(graph)
}

/// The lock file does not say which packages are only for tests and builds. The manifests do.
/// Each pair is one of the project's packages, and something it uses only for that.
fn tools(manifests: &[String]) -> HashSet<(String, String)> {
    let mut tools = HashSet::new();
    for manifest in manifests.iter().filter_map(|text| text.parse::<Table>().ok()) {
        let Some(own) = manifest
            .get("package")
            .and_then(|package| package.get("name"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let mut sections = vec![&manifest];
        if let Some(targets) = manifest.get("target").and_then(Value::as_table) {
            sections.extend(targets.values().filter_map(Value::as_table));
        }
        let names = |key: &str| -> HashSet<String> {
            let lists = sections.iter().filter_map(|section| section.get(key)?.as_table());
            // `short = { package = "real" }` is about `real`.
            let real = |(name, value): (&String, &Value)| {
                value.get("package").and_then(Value::as_str).unwrap_or(name).to_string()
            };
            lists.flatten().map(real).collect()
        };
        let ships = names("dependencies");
        for name in names("dev-dependencies").into_iter().chain(names("build-dependencies")) {
            if !ships.contains(&name) {
                tools.insert((own.to_string(), name));
            }
        }
    }
    tools
}
