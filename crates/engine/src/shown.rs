//! What the desktop app shows. The program that looks writes it, and the app only reads it, so the app never needs to
//! open your projects.

use crate::check::{Level, Place};
use crate::severity::Severity;
use crate::{Ecosystem, Package};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Goes up when an older app would read it wrongly.
pub const FORMAT: u32 = 1;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shown {
    pub format: u32,
    /// When somebody last looked, in seconds since 1970.
    pub looked: u64,
    /// When everything was last read.
    pub full: u64,
    /// When the advisories were fetched.
    pub advisories: u64,
    pub packages: usize,
    /// Every folder with a lock file.
    pub projects: BTreeSet<PathBuf>,
    /// What needs somebody now, or is worth planning.
    pub items: Vec<Item>,
    /// How much is only worth knowing.
    pub later: usize,
    /// Folders that could not be read, and why.
    pub closed: Vec<(PathBuf, String)>,
}

/// How far a look at everything has come.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Step {
    #[default]
    Start,
    /// Fetching and reading the advisories.
    Lists,
    /// Looking for projects and packages.
    Projects,
    Compare,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    pub step: Step,
    /// How much of the lists has been fetched.
    pub bytes: u64,
    /// How large the lists are, as far as we know.
    pub size: u64,
    pub advisories: usize,
    /// How many folders somebody has looked in.
    pub folders: usize,
    pub projects: BTreeSet<PathBuf>,
    pub packages: usize,
    /// For how many seconds nothing has happened.
    pub still: u64,
}

impl Progress {
    pub const fn new() -> Progress {
        Progress {
            step: Step::Start,
            bytes: 0,
            size: 0,
            advisories: 0,
            folders: 0,
            projects: BTreeSet::new(),
            packages: 0,
            still: 0,
        }
    }
}

/// A package version in one place, with something against it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    #[serde(flatten)]
    pub package: Package,
    pub level: Level,
    pub place: Place,
    pub at: PathBuf,
    /// From what the project asks for to this package.
    pub way: Vec<String>,
    /// Those that give it the level, the worst one first.
    pub ids: Vec<String>,
    pub harmful: bool,
    pub severity: Option<Severity>,
    pub summary: String,
    pub reason: String,
    pub advice: String,
}

impl Item {
    pub fn key(&self) -> (Level, Ecosystem, &str) {
        (self.level, self.package.ecosystem, &self.package.name)
    }
}

impl Shown {
    /// Takes in a look at only some folders.
    pub fn update(&mut self, folders: &[&Path], new: Shown) {
        let outside = |path: &Path| !folders.iter().any(|folder| path.starts_with(folder));
        self.items.retain(|item| outside(&item.at));
        self.projects.retain(|project| outside(project));
        self.items.extend(new.items);
        self.projects.extend(new.projects);
        self.looked = new.looked;
        self.advisories = new.advisories;
    }
}
