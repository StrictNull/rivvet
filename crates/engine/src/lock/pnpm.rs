//! `pnpm-lock.yaml`, versions 5, 6 and 9.

use super::{from_registry, outline, outline::Line};
use crate::{Ecosystem::Npm, graph::Graph};
use std::collections::HashMap;

pub fn read(text: &str) -> Result<Graph, String> {
    let file = Line {
        text: "",
        children: outline::read(text),
    };
    let version = file
        .value("lockfileVersion")
        .ok_or("it does not say which version it is")?;
    let old = version.starts_with('5');

    let mut graph = Graph::default();
    let mut places = HashMap::new();
    // From version 9 the needs are in `snapshots`, once for each set of peers.
    let list = file.child("snapshots").or_else(|| file.child("packages"));
    let entries = list.map(|list| list.children.as_slice()).unwrap_or_default();
    let packages = file
        .child("packages")
        .map(|list| list.children.as_slice())
        .unwrap_or_default();
    let notes: HashMap<&str, &str> = packages
        .iter()
        .filter_map(|entry| Some((entry.pair().0, entry.value("deprecated")?)))
        .collect();
    for entry in entries {
        let key = entry.pair().0.trim_start_matches('/');
        match split(key, old) {
            Some((name, version)) if from_registry(version) => {
                let package = graph.add(Npm, name, version);
                places.insert(key, package);
                // From version 9 this stands in the other list, under the key without peers.
                let plain = format!("{name}@{version}");
                let details = notes.get(plain.as_str()).copied().or_else(|| entry.value("deprecated"));
                graph.notes.extend(details.map(|note| (package, note.to_string())));
            }
            _ => graph.unknown.push(key.to_string()),
        }
    }
    for entry in entries {
        let Some(&package) = places.get(entry.pair().0.trim_start_matches('/')) else {
            continue;
        };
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
    // A project without workspaces has its lists directly in the file in older versions.
    let importers = file
        .child("importers")
        .map(|list| list.children.iter().collect())
        .unwrap_or(vec![&file]);
    for importer in importers {
        for (key, dev) in [
            ("dependencies", false),
            ("optionalDependencies", false),
            ("devDependencies", true),
        ] {
            for asked in importer
                .child(key)
                .map(|list| list.children.as_slice())
                .unwrap_or_default()
            {
                let (name, version) = asked.pair();
                if let Some(package) = find(&places, name, asked.value("version").unwrap_or(version)) {
                    graph.ask(package, dev);
                }
            }
        }
    }
    Ok(graph)
}

/// A need is a version, or the whole key when the package has another name.
fn find(places: &HashMap<&str, usize>, name: &str, version: &str) -> Option<usize> {
    let whole = version.trim_start_matches('/');
    [format!("{name}@{version}"), format!("{name}/{version}")]
        .iter()
        .find_map(|key| places.get(key.as_str()))
        .or_else(|| places.get(whole))
        .copied()
}

/// `name@1.0.0(peer@2.0.0)`, or `name/1.0.0_peer@2.0.0` in version 5.
fn split(key: &str, old: bool) -> Option<(&str, &str)> {
    if old {
        let start = if key.starts_with('@') { key.find('/')? + 1 } else { 0 };
        let slash = start + key[start..].find('/')?;
        let version = &key[slash + 1..];
        return Some((&key[..slash], version.split(['_', '/']).next().unwrap_or(version)));
    }
    super::split_spec(key.split('(').next().unwrap_or(key))
}
