//! The advisories on this computer. For each ecosystem there is a list, and a smaller file with what has changed since
//! the list was made. `fetch` gets both.

use crate::scan::Scan;
use rivvet_engine::Ecosystem;
use rivvet_engine::advisory::Advisory;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

mod fetch;
mod signed;
pub use fetch::{make_private, update};

const DAY: u64 = 86_400;

/// Goes up when we write the lists in a new way, so older ones are fetched again.
const FORMAT: u32 = 2;

#[derive(Default, Serialize, Deserialize)]
struct State {
    #[serde(default)]
    format: u32,
    /// When we last asked, in seconds since 1970.
    asked: u64,
    /// The mark of each list we have, so the same one is not fetched twice.
    marks: BTreeMap<String, String>,
    /// When each full list was fetched.
    #[serde(default)]
    whole: BTreeMap<String, u64>,
    /// The time of the newest advisory in each list, as OSV writes it.
    #[serde(default)]
    newest: BTreeMap<String, String>,
    /// When the signed lists were made. Zero when the lists come from OSV.
    #[serde(default)]
    made: u64,
    #[serde(default)]
    news: News,
}

/// Which packages have got new or changed advisories. Every update has a number, so that the one who watches can
/// remember how far they have read.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct News {
    pub number: u64,
    /// The last update that can be about any package.
    all: u64,
    names: Vec<(u64, Ecosystem, String)>,
}

impl State {
    /// The server says when the signed lists were made. Somebody who keeps new ones from us cannot change that.
    fn days_old(&self) -> u64 {
        let time = if self.made == 0 { self.asked } else { self.made };
        now().saturating_sub(time) / DAY
    }
}

impl News {
    /// Whether something after this update is about one of the names.
    pub fn since(&self, number: u64, names: &HashSet<(Ecosystem, String)>) -> bool {
        self.all > number
            || (self.names.iter()).any(|(at, one, name)| *at > number && names.contains(&(*one, name.clone())))
    }

    fn add(&mut self, names: Vec<(Ecosystem, String)>) {
        self.names
            .extend(names.into_iter().map(|(one, name)| (self.number, one, name)));
        // Nobody needs a long history. What falls out is counted as news about everything.
        if self.names.len() > 5000 {
            self.names.clear();
            self.all = self.number;
        }
    }
}

/// What an advisory says now, for each package in it. Without packages: it is withdrawn.
#[derive(Serialize, Deserialize)]
struct Change {
    modified: String,
    about: Vec<(String, Advisory)>,
}

type Changes = BTreeMap<String, Change>;

pub struct Data {
    advisories: HashMap<(Ecosystem, String), Vec<Advisory>>,
    pub days_old: u64,
}

impl Data {
    pub fn about(&self, ecosystem: Ecosystem, name: &str) -> &[Advisory] {
        self.advisories
            .get(&(ecosystem, name.to_string()))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }
}

pub fn folder() -> Result<PathBuf, String> {
    if let Some(folder) = std::env::var_os("RIVVET_DATA") {
        return Ok(folder.into());
    }
    let home = std::env::home_dir().ok_or("I cannot find your home folder")?;
    Ok(match std::env::var_os("XDG_CACHE_HOME") {
        Some(cache) => PathBuf::from(cache).join("rivvet"),
        None if cfg!(target_os = "macos") => home.join("Library/Caches/rivvet"),
        None => home.join(".cache/rivvet"),
    })
}

fn list(folder: &Path, ecosystem: Ecosystem) -> PathBuf {
    folder.join(format!("{}.txt", ecosystem.name()))
}

fn changes_file(folder: &Path, ecosystem: Ecosystem) -> PathBuf {
    folder.join(format!("{}.changes.json", ecosystem.name()))
}

fn changes(folder: &Path, ecosystem: Ecosystem) -> Result<Changes, String> {
    match fs::read(changes_file(folder, ecosystem)) {
        Ok(text) => serde_json::from_slice(&text).map_err(|error| format!("The changes are damaged: {error}")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Changes::new()),
        Err(error) => Err(format!("I cannot read the changes: {error}")),
    }
}

pub fn asked() -> Result<u64, String> {
    Ok(state(&folder()?).asked)
}

pub fn news() -> Result<News, String> {
    Ok(state(&folder()?).news)
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn state(folder: &Path) -> State {
    let state = fs::read(folder.join("state.json"))
        .ok()
        .and_then(|text| serde_json::from_slice::<State>(&text).ok());
    state.filter(|state| state.format == FORMAT).unwrap_or(State {
        format: FORMAT,
        ..State::default()
    })
}

/// The advisories about the packages in the scan.
pub fn load(scan: &Scan, offline: bool) -> Result<Data, String> {
    about(&scan.names(), offline)
}

/// The advisories about these packages. Gets the lists first when there are none, or when they are a day old.
pub fn about(names: &HashSet<(Ecosystem, &str)>, offline: bool) -> Result<Data, String> {
    let folder = folder()?;
    let asked = state(&folder).asked;
    if asked == 0 || Ecosystem::ALL.iter().any(|one| !list(&folder, *one).exists()) {
        if offline {
            return Err("There are no advisories here yet. Run rivvet update once".into());
        }
        update()?;
    } else if !offline && now().saturating_sub(asked) >= DAY {
        // Old advisories are better than none, and the report says how old they are.
        if let Err(error) = update() {
            eprintln!("{error}");
        }
    }
    let wrong = |error: io::Error| format!("I cannot read the advisories: {error}. Try rivvet update");
    let used: HashSet<String> =
        serde_json::from_slice(&fs::read(folder.join("used.json")).map_err(wrong)?).unwrap_or_default();
    let mut advisories: HashMap<(Ecosystem, String), Vec<Advisory>> = HashMap::new();
    for ecosystem in Ecosystem::ALL {
        let changes = changes(&folder, ecosystem)?;
        for line in BufReader::new(File::open(list(&folder, ecosystem)).map_err(wrong)?).lines() {
            let line = line.map_err(wrong)?;
            let Some((name, rest)) = line.split_once('\t') else {
                continue;
            };
            if !names.contains(&(ecosystem, name)) {
                continue;
            }
            let mut about: Vec<Advisory> = serde_json::from_str(rest)
                .map_err(|error| format!("The advisories are damaged: {error}. Try rivvet update"))?;
            about.retain(|advisory| !changes.contains_key(&advisory.id));
            advisories.insert((ecosystem, name.to_string()), about);
        }
        for (name, advisory) in changes.into_values().flat_map(|change| change.about) {
            if names.contains(&(ecosystem, name.as_str())) {
                advisories.entry((ecosystem, name)).or_default().push(advisory);
            }
        }
    }
    for advisory in advisories.values_mut().flatten() {
        let exploited = advisory.names().any(|name| used.contains(name));
        advisory.exploited = exploited;
    }
    Ok(Data {
        advisories,
        days_old: state(&folder).days_old(),
    })
}

/// Writes beside the old file and then takes its place, so there is always a whole one.
pub fn replace(path: &Path, write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>) -> io::Result<()> {
    let new = path.with_extension("new");
    let mut file = BufWriter::new(File::create(&new)?);
    write(&mut file)?;
    file.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
    fs::rename(new, path)
}
