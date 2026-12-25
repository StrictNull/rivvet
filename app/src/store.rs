//! What the app knows. It comes from the files that `lockline watch` writes. The app never opens a project.

use crate::look::Choices;
use lockline_engine::Ecosystem;
use lockline_engine::check::Level;
use lockline_engine::shown::{self, Item, Progress, Shown};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const DAY: u64 = 86_400;

/// Something the user has looked at and does not want to be reminded of, in one project. It comes back when there is
/// a new hole, because then the numbers are different.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Aside {
    name: String,
    at: PathBuf,
    ids: Vec<String>,
}

impl Aside {
    fn of(item: &Item) -> Aside {
        Aside {
            name: item.package.name.clone(),
            at: item.at.clone(),
            ids: item.ids.clone(),
        }
    }
}

/// How it goes with the program that looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Watch {
    On,
    Off,
    /// It has started, but has nothing to show yet.
    Starting,
    /// It is from another version of Lockline, and writes nothing that this app can read.
    Old,
}

pub struct Store {
    /// What the program that looks writes. It can all be made again.
    folder: PathBuf,
    /// What the user has decided. Nobody else knows it.
    kept: PathBuf,
    pub choices: Choices,
    read: Option<SystemTime>,
    pub shown: Option<Shown>,
    pub watch: Watch,
    /// How far a look at everything has come, while there is one.
    pub progress: Option<Progress>,
    /// When somebody asked for the program to start.
    turned_on: Option<u64>,
    pub problem: Option<String>,
    aside: BTreeSet<Aside>,
    /// When somebody asked for a new look.
    asked: Option<u64>,
}

/// One package with everything that is wrong with it on this computer.
pub struct Group<'a> {
    pub level: Level,
    pub ecosystem: Ecosystem,
    pub name: &'a str,
    pub items: Vec<&'a Item>,
}

impl Group<'_> {
    pub fn worst(&self) -> &Item {
        let worst = self
            .items
            .iter()
            .max_by_key(|item| (item.harmful, item.severity, item.ids.len()));
        worst.unwrap_or(&self.items[0])
    }

    pub fn versions(&self) -> BTreeMap<&str, Vec<&Item>> {
        let mut versions: BTreeMap<&str, Vec<&Item>> = BTreeMap::new();
        for item in &self.items {
            versions.entry(&item.package.version).or_default().push(item);
        }
        versions
    }

    pub fn projects(&self) -> usize {
        self.items.iter().map(|item| &item.at).collect::<BTreeSet<_>>().len()
    }

    /// A task for a colleague or an agent. It has no text from the advisory in it: anybody can write one, and an agent
    /// could take it for an instruction.
    pub fn task(&self, home: &Path) -> String {
        let harmful = self.worst().harmful;
        let mut lines = vec![match harmful {
            true => format!(
                "Remove the package {} from these projects. It is made to do harm.",
                self.name
            ),
            false => format!("Update the package {} in these projects.", self.name),
        }];
        for item in &self.items {
            lines.push(format!(
                "- {}: has {}, {}",
                short(home, &item.at),
                item.package.version,
                item.advice
            ));
            if item.way.len() > 1 {
                lines.push(format!(
                    "  It comes through {}",
                    item.way[..item.way.len() - 1].join(" > ")
                ));
            }
        }
        let ids: BTreeSet<&str> = self
            .items
            .iter()
            .flat_map(|item| &item.ids)
            .filter_map(|id| address(id).map(|_| id.as_str()))
            .collect();
        lines.push(format!(
            "Advisories on osv.dev: {}",
            ids.into_iter().collect::<Vec<_>>().join(", ")
        ));
        lines.push(match harmful {
            true => "Then replace every key and password that the project or this computer could read.".into(),
            false => "Use the package manager of each project, and run its tests afterwards.".to_string(),
        });
        lines.join("\n")
    }
}

/// The page about an advisory. The number comes from others, so only a plain one becomes a part of an address.
pub fn address(id: &str) -> Option<String> {
    let plain = !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-');
    plain.then(|| format!("https://osv.dev/{id}"))
}

pub fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

/// The same folder as the terminal tool.
pub fn folder() -> PathBuf {
    if let Some(folder) = std::env::var_os("LOCKLINE_DATA") {
        return folder.into();
    }
    match std::env::var_os("XDG_CACHE_HOME") {
        Some(cache) => PathBuf::from(cache).join("lockline"),
        None if cfg!(target_os = "macos") => home().join("Library/Caches/lockline"),
        None => home().join(".cache/lockline"),
    }
}

/// Not beside the report: that is a cache, and people empty those.
pub fn kept() -> PathBuf {
    if let Some(folder) = std::env::var_os("LOCKLINE_DATA") {
        return folder.into();
    }
    match std::env::var_os("XDG_CONFIG_HOME") {
        Some(config) => PathBuf::from(config).join("lockline"),
        None if cfg!(target_os = "macos") => home().join("Library/Application Support/Lockline"),
        None => home().join(".config/lockline"),
    }
}

/// A file that is missing or broken is the same as no decisions.
fn read<T: Default + for<'a> Deserialize<'a>>(file: PathBuf) -> T {
    let text = fs::read(file).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

impl Store {
    pub fn open(folder: PathBuf, kept: PathBuf) -> Store {
        let mut store = Store {
            folder,
            choices: read(kept.join("look.json")),
            read: None,
            shown: None,
            watch: Watch::Off,
            progress: None,
            turned_on: None,
            problem: None,
            aside: read(kept.join("aside.json")),
            kept,
            asked: None,
        };
        store.refresh();
        store.check_watch();
        store.check_progress();
        store
    }

    /// Reads the report when there is a new one. Says whether there was.
    pub fn refresh(&mut self) -> bool {
        let file = self.folder.join("report.json");
        let date = fs::metadata(&file).and_then(|metadata| metadata.modified()).ok();
        if date == self.read {
            return false;
        }
        self.read = date;
        let shown = fs::read(&file)
            .ok()
            .and_then(|text| serde_json::from_slice::<Shown>(&text).ok());
        self.shown = shown.filter(|shown| shown.format == shown::FORMAT);
        if let (Some(shown), Some(asked)) = (&self.shown, self.asked)
            && shown.full >= asked
        {
            self.asked = None;
        }
        true
    }

    /// The program that looks holds a lock for as long as it lives.
    pub fn check_watch(&mut self) -> bool {
        let before = self.watch;
        let held = File::open(self.folder.join("watch.lock"))
            .is_ok_and(|file| matches!(file.try_lock_shared(), Err(TryLockError::WouldBlock)));
        // It writes the version of its reports there. A moment after the start it has not done so yet.
        let place = self.folder.join("watch.lock");
        let same = fs::read_to_string(&place).is_ok_and(|text| text.trim() == shown::FORMAT.to_string());
        let old = !same && age(&place).is_none_or(|age| age > 3);
        self.watch = match held {
            true if old => Watch::Old,
            true if self.shown.is_none() => Watch::Starting,
            true => Watch::On,
            false => Watch::Off,
        };
        if matches!(self.watch, Watch::Starting | Watch::On) {
            self.turned_on = None;
        }
        before != self.watch
    }

    /// Says whether something has happened. A file that nobody has touched for a while is from a look that was stopped.
    pub fn check_progress(&mut self) -> bool {
        let file = self.folder.join("progress.json");
        let new = age(&file)
            .filter(|age| *age < 5)
            .and_then(|_| fs::read(&file).ok())
            .and_then(|text| serde_json::from_slice(&text).ok());
        let changed = new != self.progress;
        self.progress = new;
        changed
    }

    pub fn turning_on(&mut self) {
        self.turned_on = Some(now());
        self.problem = None;
    }

    pub fn turned_on(&mut self, problem: Option<String>) {
        if problem.is_some() {
            self.turned_on = None;
        }
        self.problem = problem;
        self.check_watch();
    }

    /// Whether somebody has turned it on, and it has not come up yet.
    pub fn turns_on(&self) -> bool {
        self.turned_on.is_some_and(|time| now().saturating_sub(time) < 30)
    }

    /// Whether there is nothing to show yet, but there will be.
    pub fn is_first_look(&self) -> bool {
        self.shown.is_none() && (self.turns_on() || self.watch == Watch::Starting)
    }

    pub fn ask(&mut self) -> io::Result<()> {
        fs::write(self.folder.join("look-now"), "")?;
        self.asked = Some(now());
        Ok(())
    }

    /// Whether we wait for a new look. After five minutes something is wrong, and waiting does not help.
    pub fn looks(&self) -> bool {
        self.progress.is_some() || self.asked.is_some_and(|asked| now().saturating_sub(asked) < 300)
    }

    /// The report is too old to trust.
    pub fn is_old(&self) -> bool {
        let limit = |time: u64| now().saturating_sub(time) > 2 * DAY;
        self.shown
            .as_ref()
            .is_some_and(|shown| limit(shown.full) || limit(shown.advisories))
    }

    /// The packages with something against them, the worst first. `aside` shows those that were set aside.
    pub fn groups(&self, project: Option<&Path>, aside: bool) -> Vec<Group<'_>> {
        let items = self.shown.iter().flat_map(|shown| &shown.items);
        let mut groups: BTreeMap<(Level, Ecosystem, &str), Vec<&Item>> = BTreeMap::new();
        for item in items.filter(|item| project.is_none_or(|project| project == item.at)) {
            if self.aside.contains(&Aside::of(item)) == aside {
                groups.entry(item.key()).or_default().push(item);
            }
        }
        let group = |((level, ecosystem, name), items)| Group {
            level,
            ecosystem,
            name,
            items,
        };
        let mut groups: Vec<Group> = groups.into_iter().map(group).collect();
        groups.sort_by_key(|group| {
            let worst = group.worst();
            (
                group.level,
                std::cmp::Reverse((worst.harmful, worst.severity, group.items.len())),
            )
        });
        groups
    }

    pub fn needs_now(&self) -> usize {
        self.groups(None, false)
            .iter()
            .filter(|group| group.level == Level::ActNow)
            .count()
    }

    /// Every project, with the most serious thing in it.
    pub fn projects(&self) -> BTreeMap<&Path, Option<Level>> {
        let Some(shown) = &self.shown else {
            return BTreeMap::new();
        };
        let mut projects: BTreeMap<&Path, Option<Level>> =
            shown.projects.iter().map(|path| (path.as_path(), None)).collect();
        for item in shown.items.iter().filter(|item| !self.aside.contains(&Aside::of(item))) {
            // Caches and global tools can have something too, but they are not projects.
            if let Some(level) = projects.get_mut(item.at.as_path()) {
                *level = Some(level.map_or(item.level, |level| level.min(item.level)));
            }
        }
        projects
    }

    /// A harmful package cannot be set aside.
    pub fn set_aside(&mut self, items: &[Item], aside: bool) -> io::Result<()> {
        for item in items.iter().filter(|item| !item.harmful) {
            match aside {
                true => self.aside.insert(Aside::of(item)),
                false => self.aside.remove(&Aside::of(item)),
            };
        }
        self.keep("aside.json", &self.aside)
    }

    pub fn choose(&mut self, choices: Choices) -> io::Result<()> {
        self.choices = choices;
        self.keep("look.json", &self.choices)
    }

    fn keep(&self, name: &str, what: &impl Serialize) -> io::Result<()> {
        fs::create_dir_all(&self.kept)?;
        let file = self.kept.join(name);
        fs::write(file.with_extension("new"), serde_json::to_vec(what)?)?;
        fs::rename(file.with_extension("new"), file)
    }
}

/// For how many seconds nobody has touched a file.
fn age(file: &Path) -> Option<u64> {
    let date = fs::metadata(file).and_then(|metadata| metadata.modified()).ok()?;
    Some(date.elapsed().unwrap_or_default().as_secs())
}

pub fn count(number: usize, thing: &str) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    format!("{text} {thing}{}", if number == 1 { "" } else { "s" })
}

pub fn ago(time: u64) -> String {
    let past = now().saturating_sub(time);
    match past {
        0..60 => "just now".into(),
        60..3600 => format!("{} ago", count((past / 60) as usize, "minute")),
        3600..172_800 => format!("{} ago", count((past / 3600) as usize, "hour")),
        _ => format!("{} ago", count((past / DAY) as usize, "day")),
    }
}

/// The name of a project is the last part of its path.
pub fn name(path: &Path) -> String {
    short(Path::new(""), Path::new(path.file_name().unwrap_or(path.as_os_str())))
}

pub fn short(home: &Path, path: &Path) -> String {
    let text = match path.strip_prefix(home) {
        Ok(rest) if !home.as_os_str().is_empty() => format!("~/{}", rest.display()),
        _ => path.display().to_string(),
    };
    text.chars()
        .map(|letter| if letter.is_control() { '?' } else { letter })
        .collect()
}
