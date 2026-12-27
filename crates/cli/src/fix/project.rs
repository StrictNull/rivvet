//! One project while we change it: what it has now, which ways there are to a better version, and how to go back.

use super::tool::Tool;
use crate::data;
use crate::report::{self, Hole};
use crate::scan::{self, Scan};
use rivvet_engine::{Ecosystem, manifest, version};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub struct Project<'a> {
    at: &'a Path,
    tool: Tool,
    /// What the project itself asks for, in every part of it.
    manifests: Vec<PathBuf>,
    locks: Vec<PathBuf>,
}

/// What a project has at one moment.
pub struct Look {
    scan: Scan,
    /// How many times each advisory counts, among those that somebody has to do something about.
    wrong: BTreeMap<String, usize>,
    /// For each package that still has something against it, what helps.
    pub left: Vec<(String, String)>,
}

/// The files as they were.
struct Kept(Vec<(PathBuf, Option<Vec<u8>>)>);

impl Kept {
    fn put_back(&self, paths: &[PathBuf]) -> Result<(), String> {
        for (path, text) in self.0.iter().filter(|(path, _)| paths.contains(path)) {
            if fs::read(path).ok() == *text {
                continue;
            }
            match text {
                Some(text) => fs::write(path, text),
                None => fs::remove_file(path),
            }
            .map_err(|error| format!("I could not put {} back as it was: {error}", path.display()))?;
        }
        Ok(())
    }

    fn same(&self, paths: &[PathBuf]) -> bool {
        let watched = self.0.iter().filter(|(path, _)| paths.contains(path));
        watched.into_iter().all(|(path, text)| fs::read(path).ok() == *text)
    }
}

impl<'a> Project<'a> {
    pub fn new(folder: &Path, at: &'a Path, tool: Tool) -> Project<'a> {
        let mut manifests = match tool {
            // Cargo.toml stays as it is.
            Tool::Cargo => Vec::new(),
            _ => scan::manifests(folder, at, "package.json"),
        };
        if tool == Tool::Pnpm {
            manifests.push(at.join("pnpm-workspace.yaml"));
        }
        manifests.retain(|path| path.is_file());
        let locks = tool.locks().iter().map(|name| at.join(name));
        Project {
            at,
            tool,
            manifests,
            locks: locks.filter(|path| path.is_file()).collect(),
        }
    }

    pub fn names(&self, home: &Path) -> String {
        let name = |path: &PathBuf| {
            let inside = path.strip_prefix(self.at).unwrap_or(path);
            report::short(home, inside)
        };
        let manifests = self.manifests.iter().filter(|path| path.ends_with("package.json"));
        let mut names: Vec<String> = self.locks.iter().map(name).collect();
        match manifests.collect::<Vec<_>>().as_slice() {
            [] => {}
            [one] => names.push(name(one)),
            many => names.push(format!("up to {} package.json files", many.len())),
        }
        names.join(" and ")
    }

    fn keep(&self) -> Kept {
        let files = self.manifests.iter().chain(&self.locks);
        Kept(files.map(|path| (path.clone(), fs::read(path).ok())).collect())
    }

    pub fn look(&self) -> Result<Look, String> {
        let mut scan = scan::locks(self.at);
        let ecosystem = match self.tool {
            Tool::Cargo => Ecosystem::Crates,
            _ => Ecosystem::Npm,
        };
        // A lock file that is gone, or that nobody can read any more, would look like one without holes.
        if self.locks.is_empty() || self.locks.iter().any(|path| !path.is_file()) {
            return Err(format!("{} took the lock file away", self.tool.name()));
        }
        if let Some((path, why)) = scan.unread.iter().find(|(path, _)| self.locks.contains(path)) {
            return Err(format!("I cannot read {} any more: {why}", path.display()));
        }
        scan.found
            .retain(|found| found.at == self.at && found.package.ecosystem == ecosystem);
        let data = data::load(&scan, true)?;
        let answers = report::answers(&scan, &data);
        let report = report::Report::new(&scan, &answers, data.days_old);
        let mut wrong = BTreeMap::new();
        let mut left = Vec::new();
        for hole in report.holes() {
            for id in &hole.ids {
                *wrong.entry(id.to_string()).or_default() += 1;
            }
            let advice = format!("{}: {}", hole.package.version, hole.advice);
            left.push((hole.package.name.clone(), advice));
        }
        Ok(Look { scan, wrong, left })
    }

    /// Tries the ways there are, one after the other, and keeps the first that helps.
    pub fn solve(&self, hole: &Hole, to: Option<&semver::Version>, before: &Look) -> Result<Option<Look>, String> {
        let kept = self.keep();
        let mut why = String::new();
        for way in self.ways(hole, to) {
            let result = self.walk(&way, &kept).and_then(|()| {
                // A package that only comes with another one is no reason to change what the project asks for.
                if hole.way.len() > 1 && !kept.same(&self.manifests) {
                    return Err(format!("{} wanted to change package.json as well", self.tool.name()));
                }
                let after = self.look()?;
                before.better(&after, hole).map(|()| after)
            });
            match result {
                Ok(after) => return Ok(Some(after)),
                Err(error) => why = error,
            }
            kept.put_back(&self.manifests)?;
            kept.put_back(&self.locks)?;
        }
        Err(why)
    }

    fn ways(&self, hole: &Hole, to: Option<&semver::Version>) -> Vec<Way> {
        let name = hole.package.name.clone();
        let old = version::parse(&hole.package.version);
        let mut ways = Vec::new();
        if self.tool == Tool::Cargo {
            if let (Some(old), Some(to)) = (&old, to) {
                ways.push(Way::Precise(format!("{name}@{old}"), to.to_string()));
            }
        } else {
            let raised: Vec<_> = match (&old, to) {
                (Some(old), Some(to)) => self.manifests.iter().filter_map(|path| {
                    let raised = manifest::raise(&scan::read(path).ok()?, &name, old, to)?;
                    Some((path.clone(), raised))
                }),
                _ => return vec![Way::Newest(hole.way[0].clone())],
            }
            .collect();
            ways.push(if raised.is_empty() {
                Way::Newest(name)
            } else {
                Way::Ask(raised)
            });
        }
        // The package that brings it can have a newer version that asks for a better one.
        if let [first, _, ..] = hole.way {
            ways.push(Way::Newest(first.clone()));
        }
        ways
    }

    fn walk(&self, way: &Way, kept: &Kept) -> Result<(), String> {
        match way {
            Way::Precise(what, to) => self.run(&["update", what, "--precise", to]),
            Way::Newest(name) => match self.tool {
                Tool::Pnpm if self.at.join("pnpm-workspace.yaml").is_file() => {
                    self.run(&["update", "-r", "--depth", "Infinity", name])
                }
                Tool::Pnpm => self.run(&["update", "--depth", "Infinity", name]),
                Tool::Bun => {
                    self.run(&["update", name])?;
                    // Bun also changes what the project asks for. The lock file keeps its versions without that.
                    if kept.same(&self.manifests) {
                        return Ok(());
                    }
                    kept.put_back(&self.manifests)?;
                    self.run(&["install"])
                }
                _ => self.run(&["update", name]),
            },
            Way::Ask(raised) => {
                // First the exact version, so that the lock file gets that one and not the newest there is.
                for exact in [true, false] {
                    for (path, raised) in raised {
                        let text = if exact { &raised.exact } else { &raised.text };
                        fs::write(path, text).map_err(|error| format!("I cannot write {}: {error}", path.display()))?;
                    }
                    self.run(if self.tool == Tool::Pnpm {
                        &["install", "--no-frozen-lockfile"]
                    } else {
                        &["install"]
                    })?;
                }
                if kept.same(&self.locks) {
                    return Err(format!("{} did not change the lock file", self.tool.name()));
                }
                Ok(())
            }
        }
    }

    fn run(&self, words: &[&str]) -> Result<(), String> {
        let name = self.tool.name();
        let output = Command::new(name)
            .args(words)
            .args(self.tool.quietly())
            .current_dir(self.at)
            .stdin(Stdio::null())
            .output()
            .map_err(|error| format!("I cannot start {name}: {error}"))?;
        if output.status.success() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&output.stderr).into_owned() + &String::from_utf8_lossy(&output.stdout);
        let lines = || text.lines().map(str::trim).filter(|line| !line.is_empty());
        let told = lines()
            .find(|line| line.to_lowercase().contains("err"))
            .or(lines().next());
        Err(format!("{name} said: {}", told.unwrap_or("nothing")))
    }
}

enum Way {
    /// Cargo can go to one version, without a change in what the project asks for.
    Precise(String, String),
    /// The newest version that everybody who asks for it accepts.
    Newest(String),
    /// The project asks for a newer version itself.
    Ask(Vec<(PathBuf, manifest::Raised)>),
}

impl Look {
    pub fn has(&self, name: &str, version: &str) -> bool {
        let mut found = self.scan.found.iter();
        found.any(|found| found.package.name == name && found.package.version == version)
    }

    pub fn versions(&self, name: &str) -> Vec<&str> {
        let found = self.scan.found.iter().filter(|found| found.package.name == name);
        found.map(|found| found.package.version.as_str()).collect()
    }

    /// Whether the hole is gone or smaller, and nothing else has become worse.
    fn better(&self, after: &Look, hole: &Hole) -> Result<(), String> {
        let number = |look: &Look, id: &str| look.wrong.get(id).copied().unwrap_or(0);
        if let Some(id) = after.wrong.keys().find(|id| number(after, id) > number(self, id)) {
            return Err(format!("The update brings something else that is wrong: {id}"));
        }
        if hole.ids.iter().any(|id| number(after, id) < number(self, id)) {
            return Ok(());
        }
        Err(match hole.way {
            [.., before, _] => format!("{before} asks for a version that has the hole"),
            _ => "The project asks for a version that has the hole".into(),
        })
    }
}
