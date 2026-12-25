//! What a lock file says: the packages, who needs whom, and which ones the project asked for itself.

use crate::{Ecosystem, Package};
use std::collections::VecDeque;

#[derive(Debug, Default)]
pub struct Graph {
    pub packages: Vec<Package>,
    /// For each package, the places in `packages` of those it needs.
    pub needs: Vec<Vec<usize>>,
    pub direct: Vec<Direct>,
    /// Packages from git, a folder or a private registry. No advisory list knows them.
    pub unknown: Vec<String>,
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
        let direct = Direct { package, dev };
        if !self.direct.contains(&direct) {
            self.direct.push(direct);
        }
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

    /// The shortest way from something the project asked for to this package, both included.
    pub fn way_to(&self, package: usize) -> Vec<usize> {
        for dev in [false, true] {
            let steps = self.steps(|direct| direct.dev == dev);
            if steps[package].is_some() {
                let mut way = vec![package];
                while let Some(before) = steps[way[way.len() - 1]].filter(|before| *before != way[way.len() - 1]) {
                    way.push(before);
                }
                way.reverse();
                return way;
            }
        }
        vec![package]
    }

    /// Walks out from some of the direct packages. Each package reached gets the one before it; the first ones get themselves.
    fn steps(&self, from: impl Fn(&Direct) -> bool) -> Vec<Option<usize>> {
        let mut before = vec![None; self.packages.len()];
        let mut queue = VecDeque::new();
        for direct in self.direct.iter().filter(|direct| from(direct)) {
            if before[direct.package].is_none() {
                before[direct.package] = Some(direct.package);
                queue.push_back(direct.package);
            }
        }
        while let Some(package) = queue.pop_front() {
            for &next in &self.needs[package] {
                if before[next].is_none() {
                    before[next] = Some(package);
                    queue.push_back(next);
                }
            }
        }
        before
    }
}
