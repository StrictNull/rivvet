//! `yarn.lock`, from the first Yarn and from the newer ones.

use super::{Lists, from_registry, outline, split_spec};
use crate::{Ecosystem::Npm, graph::Graph};
use std::collections::HashMap;

pub fn read(text: &str, manifests: &[String]) -> Result<Graph, String> {
    let file = outline::read(text);
    let mut graph = Graph::default();
    let mut places = HashMap::new();
    let mut entries = Vec::new();
    for entry in file.iter().filter(|entry| !entry.text.starts_with("__metadata")) {
        let Some(version) = entry.value("version") else {
            continue;
        };
        let asked: Vec<String> = specs(entry.text).collect();
        let Some(first) = asked.first() else { continue };
        // The newer ones write the real name here. The first Yarn has it only in an alias.
        let real = entry.value("resolution").unwrap_or(first);
        if real.contains("@workspace:") {
            continue;
        }
        let Some((name, range)) = split_name(real) else {
            continue;
        };
        let name = range
            .strip_prefix("npm:")
            .and_then(split_spec)
            .map_or(name, |(real, _)| real);
        // Patches and copies from npm have a version. Git addresses and folders do too, but no list knows those.
        let elsewhere = ["git", "file:", "link:", "portal:", "http"]
            .iter()
            .any(|start| range.starts_with(start));
        if elsewhere || !from_registry(version) {
            graph.unknown.push(name.to_string());
            continue;
        }
        let package = graph.add(Npm, name, version);
        for spec in asked {
            places.insert(spec, package);
        }
        entries.push((package, entry));
    }
    for (package, entry) in entries {
        for list in ["dependencies", "optionalDependencies"]
            .iter()
            .filter_map(|key| entry.child(key))
        {
            graph.needs[package].extend(
                list.children
                    .iter()
                    .filter_map(|need| find(&places, need.pair().0, need.pair().1)),
            );
        }
    }
    for lists in manifests
        .iter()
        .filter_map(|text| serde_json::from_str::<Lists>(text).ok())
    {
        for (name, range, dev) in lists.asked() {
            if let Some(package) = find(&places, name, range) {
                graph.ask(package, dev);
            }
        }
    }
    Ok(graph)
}

fn find(places: &HashMap<String, usize>, name: &str, range: &str) -> Option<usize> {
    places
        .get(&format!("{name}@{range}"))
        .or_else(|| places.get(&format!("{name}@npm:{range}")))
        .copied()
}

/// One entry can answer several wishes: `"a@^1.0.0", a@^1.2.0:`, or `"a@npm:^1.0.0, a@npm:^1.2.0":`.
fn specs(text: &str) -> impl Iterator<Item = String> {
    text.trim_end_matches(':')
        .split(',')
        .map(|spec| spec.trim().trim_matches('"').to_string())
}

/// Splits at the first `@` after the name, because an alias has two.
fn split_name(spec: &str) -> Option<(&str, &str)> {
    let at = spec.get(1..)?.find('@')? + 1;
    Some((&spec[..at], &spec[at + 1..]))
}
