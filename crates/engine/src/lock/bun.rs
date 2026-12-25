//! `bun.lock`. The older `bun.lockb` is not text, and is not read.

use super::{Lists, Places, from_registry, split_spec};
use crate::{Ecosystem::Npm, graph::Graph};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;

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
    let mut places = Places::default();
    let mut found = Vec::new();
    for (key, entry) in &lock.packages {
        let Some((name, version)) = entry.first().and_then(Value::as_str).and_then(split_spec) else {
            continue;
        };
        if from_registry(version) {
            let package = graph.add(Npm, name, version);
            let (folder, short) = split(key);
            places.add(folder, short, package);
            found.push((key, entry, package));
        } else if !version.starts_with("workspace:") {
            graph.unknown.push(name.to_string());
        }
    }
    for (key, entry, package) in found {
        let Some(details) = entry.iter().find(|value| value.is_object()) else {
            continue;
        };
        let lists = Lists::deserialize(details).unwrap_or_default();
        let folders = places.from(key)?;
        let needs = lists
            .asked()
            .filter(|(_, _, dev)| !dev)
            .filter_map(|(name, ..)| places.find(&folders, name));
        graph.needs[package].extend(needs);
    }
    for workspace in lock.workspaces.values() {
        let folders = places.from(&workspace.name)?;
        for (name, _, dev) in workspace.lists.asked() {
            if let Some(package) = places.find(&folders, name) {
                graph.ask(package, dev);
            }
        }
    }
    Ok(graph)
}

/// The key `a/b` is the `b` that only `a` uses, and `b` alone is the one that everybody shares.
fn split(key: &str) -> (&str, &str) {
    let Some((above, last)) = key.rsplit_once('/') else {
        return ("", key);
    };
    match above.rsplit_once('/') {
        Some((folder, scope)) if scope.starts_with('@') => (folder, &key[folder.len() + 1..]),
        None if above.starts_with('@') => ("", key),
        _ => (above, last),
    }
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
