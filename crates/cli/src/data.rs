//! The advisories. They come from OSV, and the holes that attackers use from CISA. We always fetch the full lists,
//! so nobody can see from outside which packages you have.

use crate::scan::Scan;
use lockline_engine::Ecosystem;
use lockline_engine::advisory::Advisory;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const OSV: &str = "https://osv-vulnerabilities.storage.googleapis.com";
const CISA: &str = "https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json";

/// Limits on what we take in, well above the real sizes.
const LARGEST_LIST: u64 = 2 * 1024 * 1024 * 1024;
const LARGEST_RECORD: u64 = 32 * 1024 * 1024;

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
}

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

fn folder() -> Result<PathBuf, String> {
    if let Some(folder) = std::env::var_os("LOCKLINE_DATA") {
        return Ok(folder.into());
    }
    let home = std::env::home_dir().ok_or("I cannot find your home folder")?;
    Ok(match std::env::var_os("XDG_CACHE_HOME") {
        Some(cache) => PathBuf::from(cache).join("lockline"),
        None if cfg!(target_os = "macos") => home.join("Library/Caches/lockline"),
        None => home.join(".cache/lockline"),
    })
}

fn list(folder: &Path, ecosystem: Ecosystem) -> PathBuf {
    folder.join(format!("{}.txt", ecosystem.name()))
}

fn now() -> u64 {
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

/// The advisories about the packages in the scan. Gets the lists first when there are none.
pub fn load(scan: &Scan, offline: bool) -> Result<Data, String> {
    let folder = folder()?;
    if state(&folder).asked == 0 || Ecosystem::ALL.iter().any(|one| !list(&folder, *one).exists()) {
        if offline {
            return Err("There are no advisories here yet. Run lockline update once".into());
        }
        update()?;
    }
    let wrong = |error: io::Error| format!("I cannot read the advisories: {error}. Try lockline update");
    let used: HashSet<String> =
        serde_json::from_slice(&fs::read(folder.join("used.json")).map_err(wrong)?).unwrap_or_default();
    let names = scan.names();
    let mut advisories = HashMap::new();
    for ecosystem in Ecosystem::ALL {
        for line in BufReader::new(File::open(list(&folder, ecosystem)).map_err(wrong)?).lines() {
            let line = line.map_err(wrong)?;
            let Some((name, rest)) = line.split_once('\t') else {
                continue;
            };
            if !names.contains(&(ecosystem, name)) {
                continue;
            }
            let mut about: Vec<Advisory> = serde_json::from_str(rest)
                .map_err(|error| format!("The advisories are damaged: {error}. Try lockline update"))?;
            for advisory in &mut about {
                let exploited = advisory.names().any(|name| used.contains(name));
                advisory.exploited = exploited;
            }
            advisories.insert((ecosystem, name.to_string()), about);
        }
    }
    Ok(Data {
        advisories,
        days_old: now().saturating_sub(state(&folder).asked) / 86_400,
    })
}

pub fn update() -> Result<(), String> {
    let folder = folder()?;
    let wrong = |error: io::Error| format!("I cannot save the advisories in {}: {error}", folder.display());
    fs::create_dir_all(&folder).map_err(wrong)?;
    let mut state = state(&folder);
    let agent = ureq::Agent::new_with_config(
        ureq::Agent::config_builder()
            .https_only(true)
            .user_agent("lockline")
            .timeout_connect(Some(Duration::from_secs(20)))
            .build(),
    );
    let get = |url: &str| {
        agent
            .get(url)
            .call()
            .map_err(|error| format!("I cannot fetch {url}: {error}"))
    };

    let mut known = Vec::new();
    get(CISA)?
        .body_mut()
        .as_reader()
        .take(LARGEST_RECORD)
        .read_to_end(&mut known)
        .map_err(wrong)?;
    let known: Value =
        serde_json::from_slice(&known).map_err(|error| format!("The list from CISA is damaged: {error}"))?;
    let used: Vec<&str> = known["vulnerabilities"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|one| one["cveID"].as_str())
        .collect();
    if used.is_empty() {
        return Err("The list from CISA is empty, so something is wrong. I kept the one from before".into());
    }
    replace(&folder.join("used.json"), |file| {
        serde_json::to_writer(file, &used).map_err(io::Error::from)
    })
    .map_err(wrong)?;
    eprintln!("Holes that attackers use: {}", used.len());

    for ecosystem in Ecosystem::ALL {
        let name = ecosystem.name();
        let mut answer = get(&format!("{OSV}/{name}/all.zip"))?;
        let mark = answer
            .headers()
            .get("etag")
            .and_then(|mark| mark.to_str().ok())
            .unwrap_or_default()
            .to_string();
        if !mark.is_empty() && state.marks.get(name) == Some(&mark) && list(&folder, ecosystem).exists() {
            eprintln!("Advisories for {name}: nothing new");
            continue;
        }
        let size = answer
            .headers()
            .get("content-length")
            .and_then(|size| size.to_str().ok()?.parse::<u64>().ok());
        eprintln!(
            "Advisories for {name}: fetching {} MB",
            size.unwrap_or_default().div_ceil(1_000_000)
        );
        let archive = folder.join(format!("{name}.zip.part"));
        let made = (|| {
            let copied = io::copy(
                &mut answer.body_mut().as_reader().take(LARGEST_LIST),
                &mut File::create(&archive)?,
            )?;
            if size.is_some_and(|size| size != copied) {
                return Err(io::Error::other("the download stopped halfway"));
            }
            convert(&archive, ecosystem, &list(&folder, ecosystem))
        })();
        let _ = fs::remove_file(&archive);
        eprintln!("Advisories for {name}: {}", made.map_err(wrong)?);
        state.marks.insert(name.to_string(), mark);
    }
    state.asked = now();
    replace(&folder.join("state.json"), |file| {
        serde_json::to_writer(file, &state).map_err(io::Error::from)
    })
    .map_err(wrong)
}

/// From the archive with one file for each advisory, to one line for each package. Gives the number of advisories.
fn convert(archive: &Path, ecosystem: Ecosystem, to: &Path) -> io::Result<usize> {
    let mut archive = zip::ZipArchive::new(BufReader::new(File::open(archive)?))?;
    let mut lines: BTreeMap<String, Vec<Advisory>> = BTreeMap::new();
    let mut total = 0;
    let mut next = 0;
    while next < archive.len() {
        let end = (next + 8192).min(archive.len());
        let mut records = Vec::with_capacity(end - next);
        for index in next..end {
            let mut text = Vec::new();
            archive.by_index(index)?.take(LARGEST_RECORD).read_to_end(&mut text)?;
            records.push(text);
        }
        next = end;
        let read = |text: &Vec<u8>| serde_json::from_slice(text).map(|record| Advisory::from_osv(&record));
        let read: Result<Vec<_>, _> = records.par_iter().map(read).collect();
        for (_, name, advisory) in read?.into_iter().flatten().filter(|(one, ..)| *one == ecosystem) {
            // The name starts a line and ends at a tab, so it can hold neither.
            if !name.contains(['\t', '\n', '\r']) {
                lines.entry(name).or_default().push(advisory);
                total += 1;
            }
        }
    }
    if total == 0 {
        return Err(io::Error::other("the list is empty, so I kept the one from before"));
    }
    replace(to, |file| {
        for (name, advisories) in &lines {
            write!(file, "{name}\t")?;
            serde_json::to_writer(&mut *file, advisories)?;
            writeln!(file)?;
        }
        Ok(())
    })?;
    Ok(total)
}

/// Writes beside the old file and then takes its place, so there is always a whole one.
fn replace(path: &Path, write: impl FnOnce(&mut BufWriter<File>) -> io::Result<()>) -> io::Result<()> {
    let new = path.with_extension("new");
    let mut file = BufWriter::new(File::create(&new)?);
    write(&mut file)?;
    file.into_inner().map_err(io::IntoInnerError::into_error)?.sync_all()?;
    fs::rename(new, path)
}
