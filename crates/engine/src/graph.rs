//! What a lock file says: the packages, who needs whom, and which ones the project asked for itself.

use crate::{Ecosystem, Package};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Default)]
pub struct Graph {
    pub packages: Vec<Package>,
    /// For each package, the places in `packages` of those it needs.
    pub needs: Vec<Vec<usize>>,
    pub direct: Vec<Direct>,
    /// Packages from git, a folder or a private registry. No advisory list knows them.
    pub unknown: Vec<String>,
    /// What the makers say about a version that they do not want anybody to use any more.
    pub notes: HashMap<usize, String>,
}

/// A package that the project asks for itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Direct {
    pub package: usize,
    /// Only for development: tests, builds and tools.
    pub dev: bool,
}

impl Graph {
    pub fn add(&mut self, ecosystem: Ecosystem, name: &str, version: &str) -> usize {
        self.packages.push(Package::new(ecosystem, name, version));
        self.needs.push(Vec::new());
        self.packages.len() - 1
    }

    pub fn ask(&mut self, package: usize, dev: bool) {
        self.direct.push(Direct { package, dev });
    }

    /// For each package, whether only development needs it. When the lock file does not say, the answer is no:
    /// it is worse to hide something that ships than to show something that does not.
    pub fn dev_only(&self) -> Vec<bool> {
        let shipped = self.steps(|direct| !direct.dev);
        let dev = self.steps(|direct| direct.dev);
        shipped
            .iter()
            .zip(&dev)
            .map(|(shipped, dev)| shipped.is_none() && dev.is_some())
            .collect()
    }

    /// For each package, the shortest way to it from something the project asked for, both included. A way through
    /// what ships comes before one through development. Of a way longer than `LONGEST_WAY` only the start and the end
    /// are there, because a file can hold one so long that the ways would fill the memory.
    pub fn ways(&self) -> Vec<Vec<usize>> {
        let shipped = self.steps(|direct| !direct.dev);
        let dev = self.steps(|direct| direct.dev);
        let way = |package: usize| {
            let steps = if shipped[package].is_some() { &shipped } else { &dev };
            let mut way = vec![package];
            let mut last = package;
            while let Some(step) = steps[last].filter(|step| step.start != last) {
                last = if way.len() < LONGEST_WAY - 1 {
                    step.before
                } else {
                    step.start
                };
                way.push(last);
            }
            way.reverse();
            way
        };
        (0..self.packages.len()).map(way).collect()
    }

    /// Walks out from some of the direct packages.
    fn steps(&self, from: impl Fn(&Direct) -> bool) -> Vec<Option<Step>> {
        let mut steps: Vec<Option<Step>> = vec![None; self.packages.len()];
        let mut queue = VecDeque::new();
        for direct in self.direct.iter().filter(|direct| from(direct)) {
            if steps[direct.package].is_none() {
                steps[direct.package] = Some(Step {
                    before: direct.package,
                    start: direct.package,
                });
                queue.push_back(direct.package);
            }
        }
        while let Some(package) = queue.pop_front() {
            let Some(Step { start, .. }) = steps[package] else {
                continue;
            };
            for &next in &self.needs[package] {
                if steps[next].is_none() {
                    steps[next] = Some(Step { before: package, start });
                    queue.push_back(next);
                }
            }
        }
        steps
    }
}

/// How a package was reached: from which one, and where the walk started.
#[derive(Clone, Copy)]
struct Step {
    before: usize,
    start: usize,
}

/// Longer than any way in a real project.
pub const LONGEST_WAY: usize = 50;
