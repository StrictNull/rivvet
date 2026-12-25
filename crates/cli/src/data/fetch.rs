//! Gets the advisories from OSV, and the holes that attackers use from CISA. We take full lists and every change,
//! whatever package it is about, so nobody can see from outside which packages you have.

use super::{Change, DAY, State, changes, changes_file, folder, list, now, replace, signed, state};
use crate::progress::{self, Counted};
use lockline_engine::Ecosystem;
use lockline_engine::advisory::Advisory;
use rayon::prelude::*;
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::Path;
use std::time::Duration;

const OSV: &str = "https://osv-vulnerabilities.storage.googleapis.com";
const CISA: &str = "https://www.cisa.gov/sites/default/files/feeds/known_exploited_vulnerabilities.json";

/// Limits on what we take in, well above the real sizes.
const LARGEST_LIST: u64 = 2 * 1024 * 1024 * 1024;
const LARGEST_RECORD: u64 = 32 * 1024 * 1024;

/// How much we read of OSV's list of changes, which has the newest first. It is room for about 2,500 changes. When
/// there are more than that, the full list is the quicker way.
const TOP: u64 = 128 * 1024;
/// How often we get the full list anyway, in case a change was lost.
const WHOLE_AFTER: u64 = 30 * DAY;

struct Web(ureq::Agent);

type Answer = ureq::http::Response<ureq::Body>;

impl Web {
    fn new() -> Web {
        let config = ureq::Agent::config_builder()
            .https_only(true)
            .user_agent("lockline")
            .timeout_connect(Some(Duration::from_secs(20)));
        Web(config.build().into())
    }

    /// Nothing when it is the same as the one with this mark.
    fn get(&self, url: &str, mark: Option<&String>, top: Option<u64>, minutes: u64) -> Result<Option<Answer>, String> {
        let mut ask = self.0.get(url);
        if let Some(mark) = mark {
            ask = ask.header("if-none-match", mark);
        }
        if let Some(top) = top {
            ask = ask.header("range", format!("bytes=0-{}", top - 1));
        }
        let ask = ask
            .config()
            .timeout_global(Some(Duration::from_secs(60 * minutes)))
            .build();
        let answer = ask.call().map_err(|error| format!("I cannot fetch {url}: {error}"))?;
        Ok((answer.status() != 304).then_some(answer))
    }
}

fn header(answer: &Answer, name: &str) -> String {
    let value = answer.headers().get(name).and_then(|value| value.to_str().ok());
    value.unwrap_or_default().to_string()
}

fn read(mut answer: Answer, most: u64) -> io::Result<Vec<u8>> {
    let mut text = Vec::new();
    answer.body_mut().as_reader().take(most).read_to_end(&mut text)?;
    Ok(text)
}

pub fn update() -> Result<(), String> {
    let folder = folder()?;
    let wrong = |error: io::Error| format!("I cannot save the advisories in {}: {error}", folder.display());
    make_private(&folder).map_err(wrong)?;
    // Two at the same time would write over each other. The second one waits, and then finds that nothing is new.
    let turn = File::create(folder.join("update.lock")).map_err(wrong)?;
    turn.lock().map_err(wrong)?;

    let mut state = state(&folder);
    let web = Web::new();
    state.news.number += 1;
    if !signed::KEYS.is_empty() {
        signed::update(&folder, &mut state, signed::KEYS, |name, most| {
            let url = format!("{}/{name}", signed::ADDRESS);
            let answer = web.get(&url, None, None, 60)?.ok_or("The server gave no answer")?;
            read(answer, most).map_err(|error| format!("I cannot read {url}: {error}"))
        })?;
        return save(&folder, state).map_err(wrong);
    }
    signed::leave(&folder, &mut state);
    if let Err(error) = used(&web, &folder, &mut state) {
        // The rest is still worth having, but the first time we need this list too.
        if !folder.join("used.json").exists() {
            return Err(error);
        }
        eprintln!("{error}");
    }
    for ecosystem in Ecosystem::ALL {
        let name = ecosystem.name();
        let age = now().saturating_sub(state.whole.get(name).copied().unwrap_or_default());
        let have = list(&folder, ecosystem).exists() && state.newest.contains_key(name);
        if !(have && age < WHOLE_AFTER && small(&web, &folder, ecosystem, &mut state)?) {
            whole(&web, &folder, ecosystem, &mut state)?;
        }
    }
    save(&folder, state).map_err(wrong)
}

fn save(folder: &Path, mut state: State) -> io::Result<()> {
    state.asked = now();
    replace(&folder.join("state.json"), |file| {
        serde_json::to_writer(file, &state).map_err(io::Error::from)
    })
}

/// The lists are public, but what we remember about your projects is in the same folder.
pub fn make_private(folder: &Path) -> io::Result<()> {
    let mut maker = fs::DirBuilder::new();
    maker.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut maker, 0o700);
    maker.create(folder)
}

/// The holes that attackers use.
fn used(web: &Web, folder: &Path, state: &mut State) -> Result<(), String> {
    let file = folder.join("used.json");
    let mark = state.marks.get("used").filter(|_| file.exists());
    let Some(answer) = web.get(CISA, mark, None, 2)? else {
        return Ok(());
    };
    let mark = header(&answer, "etag");
    let text = read(answer, LARGEST_RECORD).map_err(|error| format!("I cannot read the list from CISA: {error}"))?;
    let known: Value =
        serde_json::from_slice(&text).map_err(|error| format!("The list from CISA is damaged: {error}"))?;
    let known = known["vulnerabilities"].as_array().into_iter().flatten();
    let known: Vec<&str> = known.filter_map(|one| one["cveID"].as_str()).collect();
    if known.is_empty() {
        return Err("The list from CISA is empty, so something is wrong. I kept the one from before".into());
    }
    let before: Vec<String> = fs::read(&file)
        .ok()
        .and_then(|text| serde_json::from_slice(&text).ok())
        .unwrap_or_default();
    if known != before {
        replace(&file, |file| {
            serde_json::to_writer(file, &known).map_err(io::Error::from)
        })
        .map_err(|error| format!("I cannot save the list from CISA: {error}"))?;
        // The numbers there do not say which packages they are about.
        state.news.all = state.news.number;
        eprintln!("Holes that attackers use: {}", known.len());
    }
    state.marks.insert("used".into(), mark);
    Ok(())
}

/// Gets only what has changed. Says no when there is too much of it.
fn small(web: &Web, folder: &Path, ecosystem: Ecosystem, state: &mut State) -> Result<bool, String> {
    let name = ecosystem.name();
    let key = format!("{name} changes");
    let url = format!("{OSV}/{name}/modified_id.csv");
    let Some(answer) = web.get(&url, state.marks.get(&key), Some(TOP), 2)? else {
        return Ok(true);
    };
    let mark = header(&answer, "etag");
    let text = read(answer, TOP).map_err(|error| format!("I cannot read {url}: {error}"))?;
    let newest = state.newest.get(name).map(String::as_str).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let Some(recent) = recent(&text, newest) else {
        return Ok(false);
    };
    let mut all = changes(folder, ecosystem)?;
    let new = |(modified, id): &(&str, &str)| all.get(*id).is_none_or(|have| have.modified != *modified);
    let new: Vec<(&str, &str)> = recent.iter().copied().filter(new).collect();
    if let Some((modified, _)) = recent.first() {
        state.newest.insert(name.into(), modified.to_string());
    }

    let get = |(modified, id): &(&str, &str)| -> Result<(String, Change), String> {
        let url = format!("{OSV}/{name}/{id}.json");
        let damaged = |error: String| format!("I cannot read {url}: {error}");
        let answer = web
            .get(&url, None, None, 2)?
            .ok_or_else(|| damaged("no answer".into()))?;
        let text = read(answer, LARGEST_RECORD).map_err(|error| damaged(error.to_string()))?;
        let record: Value = serde_json::from_slice(&text).map_err(|error| damaged(error.to_string()))?;
        if record["id"] != *id {
            return Err(damaged("it is about something else".into()));
        }
        let about = Advisory::from_osv(&record)
            .into_iter()
            .filter(|(one, ..)| *one == ecosystem);
        let about = about.map(|(_, name, advisory)| (name, advisory)).collect();
        let modified = modified.to_string();
        Ok((id.to_string(), Change { modified, about }))
    };
    let got: Vec<_> = new.par_iter().map(get).collect();
    let mut names = HashSet::new();
    let mut lost = Vec::new();
    for one in got {
        match one {
            Ok((id, change)) => {
                names.extend(change.about.iter().map(|(name, _)| (ecosystem, name.clone())));
                all.insert(id, change);
            }
            Err(error) => lost.push(error),
        }
    }
    if new.len() > lost.len() {
        replace(&changes_file(folder, ecosystem), |file| {
            serde_json::to_writer(file, &all).map_err(io::Error::from)
        })
        .map_err(|error| format!("I cannot save the changes: {error}"))?;
        eprintln!("Advisories for {name}: {} new or changed", new.len() - lost.len());
    }
    state.news.add(names.into_iter().collect());
    match lost.first() {
        // Without the mark, the next update asks for these again.
        Some(error) => {
            eprintln!("I did not get {} of the changes for {name}. {error}", lost.len());
            state.marks.remove(&key);
        }
        None => {
            state.marks.insert(key, mark);
        }
    }
    Ok(true)
}

/// The changes since a day before the newest one we have. The full list and the list of changes are not made at the
/// same moment, and the extra day covers that. Gives nothing when the text does not go back that far.
fn recent<'a>(text: &'a str, newest: &str) -> Option<Vec<(&'a str, &'a str)>> {
    let limit = seconds(newest)?.checked_sub(DAY)?;
    let mut found = Vec::new();
    // The last line can be cut in the middle.
    let (whole, _) = text.rsplit_once('\n')?;
    for line in whole.lines() {
        let (modified, id) = line.split_once(',')?;
        if seconds(modified)? < limit {
            return Some(found);
        }
        // It becomes a part of an address.
        if !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-') {
            found.push((modified, id));
        }
    }
    None
}

/// `2026-12-25T21:15:04.869912722Z` as seconds since 1970.
fn seconds(time: &str) -> Option<u64> {
    let part = |from: usize, to: usize| time.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (part(0, 4)?, part(5, 7)?, part(8, 10)?);
    if year < 1970 || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Years that start in March have the odd day at the end.
    let (year, month) = if month > 2 {
        (year, month - 3)
    } else {
        (year - 1, month + 9)
    };
    let days = 365 * year + year / 4 - year / 100 + year / 400 + (153 * month + 2) / 5 + day - 1 - 719_468;
    Some(days * DAY + part(11, 13)? * 3600 + part(14, 16)? * 60 + part(17, 19)?)
}

fn whole(web: &Web, folder: &Path, ecosystem: Ecosystem, state: &mut State) -> Result<(), String> {
    let name = ecosystem.name();
    let wrong = |error: io::Error| format!("I cannot save the advisories for {name}: {error}");
    let url = format!("{OSV}/{name}/all.zip");
    let mut answer = web.get(&url, None, None, 60)?.ok_or("OSV gave no answer")?;
    let size = header(&answer, "content-length").parse::<u64>().ok();
    eprintln!(
        "Advisories for {name}: fetching {} MB",
        size.unwrap_or_default().div_ceil(1_000_000)
    );
    progress::change(|progress| progress.size += size.unwrap_or_default());
    let archive = folder.join(format!("{name}.zip.part"));
    let made = (|| {
        let mut file = File::create(&archive)?;
        let copied = io::copy(
            &mut Counted(answer.body_mut().as_reader().take(LARGEST_LIST)),
            &mut file,
        )?;
        if size.is_some_and(|size| size != copied) {
            return Err(io::Error::other("the download stopped halfway"));
        }
        convert(&archive, ecosystem, &list(folder, ecosystem))
    })();
    let _ = fs::remove_file(&archive);
    let (total, newest) = made.map_err(wrong)?;
    match fs::remove_file(changes_file(folder, ecosystem)) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(wrong(error)),
        _ => {}
    }
    eprintln!("Advisories for {name}: {total}");
    state.newest.insert(name.into(), newest);
    state.whole.insert(name.into(), now());
    state.marks.remove(&format!("{name} changes"));
    state.news.all = state.news.number;
    Ok(())
}

/// From the archive with one file for each advisory, to one line for each package. Gives the number of advisories
/// and the time of the newest one.
fn convert(archive: &Path, ecosystem: Ecosystem, to: &Path) -> io::Result<(usize, String)> {
    let mut archive = zip::ZipArchive::new(BufReader::new(File::open(archive)?))?;
    let mut lines: BTreeMap<String, Vec<Advisory>> = BTreeMap::new();
    let mut total = 0;
    let mut newest = String::new();
    let mut next = 0;
    while next < archive.len() {
        let end = (next + 8192).min(archive.len());
        let mut records = Vec::with_capacity(end - next);
        for index in next..end {
            let mut text = Vec::new();
            archive.by_index(index)?.take(LARGEST_RECORD).read_to_end(&mut text)?;
            records.push(text);
        }
        progress::change(|progress| progress.advisories += end - next);
        next = end;
        let read = |text: &Vec<u8>| {
            let record: Value = serde_json::from_slice(text)?;
            let modified = record["modified"].as_str().unwrap_or_default().to_string();
            Ok((modified, Advisory::from_osv(&record)))
        };
        let read: Result<Vec<_>, serde_json::Error> = records.par_iter().map(read).collect();
        for (modified, about) in read? {
            // Compared without the Z at the end, because not all of them have the same number of decimals.
            if modified.trim_end_matches('Z') > newest.trim_end_matches('Z') {
                newest = modified;
            }
            for (_, name, advisory) in about.into_iter().filter(|(one, ..)| *one == ecosystem) {
                // The name starts a line and ends at a tab, so it can hold neither.
                if !name.contains(['\t', '\n', '\r']) {
                    lines.entry(name).or_default().push(advisory);
                    total += 1;
                }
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
    Ok((total, newest))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_seconds() {
        assert_eq!(seconds("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(seconds("2000-02-29T12:00:01.5Z"), Some(951_825_601));
        assert_eq!(seconds("2026-12-25T21:15:04.869912722Z"), Some(1_798_233_304));
        assert_eq!(seconds("2026-13-25T21:15:04Z"), None);
        assert_eq!(seconds("yesterday"), None);
    }

    #[test]
    fn reads_only_what_is_recent() {
        let text = "2026-12-25T10:00:00Z,MAL-1\n2026-12-24T12:00:00Z,GHSA-a\n2026-12-24T11:00:00Z,../x\n2026-12-20T10:00:00Z,OLD-1\n2026-";
        let found = recent(text, "2026-12-25T09:00:00Z").unwrap();
        assert_eq!(
            found,
            [("2026-12-25T10:00:00Z", "MAL-1"), ("2026-12-24T12:00:00Z", "GHSA-a")]
        );
        // Not far enough back, so changes can be missing.
        assert_eq!(recent(text, "2026-12-20T12:00:00Z"), None);
        assert_eq!(recent("<html>", "2026-12-20T12:00:00Z"), None);
    }
}
