//! `bun.lock`. The older `bun.lockb` is not text, and is not read.

use super::{Lists, from_registry, split_spec};
use crate::{Ecosystem::Npm, graph::Graph};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};

#[derive(Deserialize)]
struct Lock {
    #[serde(default)]
    workspaces: BTreeMap<String, Workspace>,
    #[serde(default)]
    packages: BTreeMap<String, Vec<Value>>,
}

#[derive(Deserialize)]
struct Workspace {
    #[serde(default)]
    name: String,
    #[serde(flatten)]
    lists: Lists,
}

pub fn read(text: &str) -> Result<Graph, String> {
    let lock: Lock = serde_json::from_str(&without_last_commas(text)).map_err(|error| error.to_string())?;
    let mut graph = Graph::default();
    let mut places = HashMap::new();
    for (key, entry) in &lock.packages {
        let Some((name, version)) = entry.first().and_then(Value::as_str).and_then(split_spec) else {
            continue;
        };
        if from_registry(version) {
            places.insert(key.as_str(), graph.add(Npm, name, version));
        } else if !version.starts_with("workspace:") {
            graph.unknown.push(name.to_string());
        }
    }
    for (key, entry) in &lock.packages {
        let Some(&package) = places.get(key.as_str()) else {
            continue;
        };
        let Some(details) = entry.iter().find(|value| value.is_object()) else {
            continue;
        };
        let lists = Lists::deserialize(details).unwrap_or_default();
        let needs = lists
            .asked()
            .filter(|(_, _, dev)| !dev)
            .filter_map(|(name, ..)| find(&places, key, name));
        graph.needs[package].extend(needs);
    }
    for workspace in lock.workspaces.values() {
        for (name, _, dev) in workspace.lists.asked() {
            if let Some(package) = find(&places, &workspace.name, name) {
                graph.ask(package, dev);
            }
        }
    }
    Ok(graph)
}

/// The key `a/b` is the `b` that only `a` uses. Without one, `a` uses the shared `b`.
fn find(places: &HashMap<&str, usize>, from: &str, name: &str) -> Option<usize> {
    let mut above = from;
    while !above.is_empty() {
        if let Some(&package) = places.get(format!("{above}/{name}").as_str()) {
            return Some(package);
        }
        above = above.rsplit_once('/').map_or("", |(rest, _)| rest);
    }
    places.get(name).copied()
}

/// Bun writes a comma after the last item too, which JSON does not allow.
fn without_last_commas(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut comma = None;
    let (mut inside, mut escaped) = (false, false);
    for letter in text.chars() {
        if inside {
            inside = escaped || letter != '"';
            escaped = letter == '\\' && !escaped;
        } else if letter == ',' {
            comma = Some(out.len());
        } else if !letter.is_whitespace() {
            if let (']' | '}', Some(at)) = (letter, comma) {
                out.remove(at);
            }
            comma = None;
            inside = letter == '"';
        }
        out.push(letter);
    }
    out
}
