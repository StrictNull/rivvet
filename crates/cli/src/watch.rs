//! `lockline watch`. The program that stays on is small and only looks at dates. Each scan runs as a program of its
//! own, so the system gets all the memory back afterwards.

use crate::eyes::Eyes;
use crate::report::{self, Alert, Report, Told, count};
use crate::{Options, data, progress, scan};
use lockline_engine::Ecosystem;
use lockline_engine::shown::{self, Shown, Step};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// The command for one scan. Only `watch` uses it, so it is not in the help.
pub const ROUND: &str = "watch-round";

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;

/// How often we look at the files we know, in seconds. Every fourth time we also look for new folders.
const LOOK: u64 = 15;
/// How often we look whether the app has asked for something.
const STEP: u64 = 5;
/// How long we wait to see whether a change is finished.
const SOON: u64 = 5;
/// How often we ask for new advisories.
const NEWS: u64 = 15 * MINUTE;
/// How often we read everything, also the caches and the tools for the whole computer.
const FULL: u64 = DAY;
const SUMMARY: u64 = 7 * DAY;

/// What the rounds remember.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    /// When we last read everything.
    full: u64,
    /// When we last did anything.
    looked: u64,
    /// The last update of the advisories that we have compared with.
    news: u64,
    summary: u64,
    to_plan: usize,
    names: HashSet<(Ecosystem, String)>,
    told: BTreeSet<Told>,
    /// What the last look at everything could not read, and why.
    unread: Vec<(PathBuf, String)>,
}

/// What the desktop app shows.
const REPORT: &str = "report.json";
/// The app puts this file here to ask for a look at everything.
const ASKED: &str = "look-now";

/// The last report, unless another version of Lockline wrote it.
fn read_shown() -> Result<Option<Shown>, String> {
    let text = fs::read(data::folder()?.join(REPORT)).unwrap_or_default();
    let shown = serde_json::from_slice(&text).ok();
    Ok(shown.filter(|shown: &Shown| shown.format == shown::FORMAT))
}

fn save(name: &str, what: &impl Serialize) -> Result<(), String> {
    let text = serde_json::to_vec(what).map_err(|error| error.to_string())?;
    data::replace(&data::folder()?.join(name), |file| file.write_all(&text))
        .map_err(|error| format!("I cannot save {name}: {error}"))
}

/// What has been told.
const MEMORY: &str = "watch.json";

fn memory() -> Result<Memory, String> {
    let text = fs::read(data::folder()?.join(MEMORY)).unwrap_or_default();
    // When it is damaged we start again. The worst that can happen is that something is told twice.
    Ok(serde_json::from_slice(&text).unwrap_or_default())
}

/// Held by the one who watches, for as long as it lives.
fn place() -> Result<File, String> {
    let folder = data::folder()?;
    // Without emptying it: `watch status` opens it too, and it belongs to the one who watches.
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    let open = data::make_private(&folder).and_then(|()| options.open(folder.join("watch.lock")));
    open.map_err(|error| format!("I cannot write in {}: {error}", folder.display()))
}

pub fn watch(home: &Path, options: &Options) -> Result<(), String> {
    let place = place()?;
    if place.try_lock().is_err() {
        return Err("Lockline watches already. See lockline watch status".into());
    }
    // The app reads this to see whether the two understand each other.
    let _ = place.set_len(0).and_then(|()| write!(&place, "{}", shown::FORMAT));
    let mut eyes = Eyes::open(home);
    let (folders, files) = eyes.count();
    println!("Watching {folders} folders and {files} files. Stop with Ctrl+C");

    // Things can have changed while nobody looked, so the first round reads everything.
    let (mut full, mut news) = (0, 0);
    let mut changed = BTreeSet::new();
    let mut problem = String::new();
    let asked = data::folder()?.join(ASKED);
    for turn in 0u64.. {
        let new = eyes.look(turn % 4 == 0);
        // An install changes many files. We wait until it is quiet, so that we do not read half of it.
        let quiet = new.is_empty();
        changed.extend(new);

        // The clock on the wall, because it goes on while the computer sleeps.
        let now = data::now();
        let due = |last: u64, every: u64| now.abs_diff(last) >= every;
        let mut words: Vec<PathBuf> = Vec::new();
        if due(full, FULL) {
            words.push("--full".into());
        }
        if due(news, NEWS) && !options.offline {
            words.push("--news".into());
        }
        if quiet {
            words.extend(std::mem::take(&mut changed));
        }
        if !words.is_empty() {
            let all = words.iter().any(|word| word.ends_with("--full"));
            let asked = words.iter().any(|word| word.ends_with("--news"));
            (full, news) = (if all { now } else { full }, if asked { now } else { news });
            let new = run(&words, options).err().unwrap_or_default();
            if !new.is_empty() && memory()?.looked < now {
                // Nothing was compared, so we do not know what we missed. Read everything, but not at once.
                full = now.saturating_sub(FULL - NEWS);
            }
            // Without a network the same problem comes every time, and once is enough.
            if new != problem && !new.is_empty() {
                eprintln!("{new}");
            }
            problem = new;
        }
        let wait = if changed.is_empty() { LOOK } else { SOON };
        for _ in 0..wait / STEP {
            std::thread::sleep(Duration::from_secs(STEP));
            // Somebody is waiting for this one.
            if fs::remove_file(&asked).is_ok() {
                (full, news) = (0, 0);
                break;
            }
        }
    }
    Ok(())
}

fn run(words: &[PathBuf], options: &Options) -> Result<(), String> {
    let failed = |error: io::Error| format!("I cannot start a scan: {error}");
    let mut command = Command::new(std::env::current_exe().map_err(failed)?);
    command
        .arg(ROUND)
        .args(words)
        .stdin(Stdio::null())
        .stdout(Stdio::inherit())
        .stderr(Stdio::piped());
    for (on, flag) in [(options.offline, "--offline"), (options.notify, "--notify")] {
        if on {
            command.arg(flag);
        }
    }
    let output = command.output().map_err(failed)?;
    if output.status.success() {
        return Ok(());
    }
    let text = String::from_utf8_lossy(&output.stderr);
    Err(text
        .lines()
        .last()
        .unwrap_or("A scan stopped without a reason")
        .to_string())
}

/// One scan of what has changed, or of everything, and the alerts from it.
pub fn round(home: &Path, folders: &[&str], options: &Options) -> Result<(), String> {
    let mut memory = memory()?;
    let _showing = if options.full || memory.full == 0 {
        Some(progress::show()?)
    } else {
        None
    };
    progress::change(|progress| progress.step = Step::Lists);
    // Without a network we still compare with what we have, and say what was wrong at the end.
    let updated = if options.news && !options.offline {
        data::update()
    } else {
        Ok(())
    };
    // Read before the lists, so that an update in between is only compared once too often.
    let news = data::news()?;
    let full = options.full || memory.full == 0 || news.since(memory.news, &memory.names);
    memory.looked = data::now();
    progress::change(|progress| progress.step = Step::Projects);
    if full || !folders.is_empty() {
        let folders: Vec<&Path> = folders.iter().map(Path::new).collect();
        let mut scan = if full {
            scan::computer(home)
        } else {
            let there = folders.iter().filter(|folder| folder.is_dir());
            there
                .map(|folder| scan::folder(folder))
                .fold(scan::Scan::default(), scan::Scan::join)
        };
        scan.mark_withdrawn(home);
        let media = scan::media(home);
        progress::change(|progress| progress.step = Step::Compare);
        let data = data::load(&scan, options.offline || memory.full != 0)?;
        let answers = report::answers(&scan, &data);
        let report = Report::new(&scan, &answers, data.days_old);
        let names = scan
            .names()
            .into_iter()
            .map(|(ecosystem, name)| (ecosystem, name.to_string()));

        // Folders that the system keeps closed. Nothing in them is watched, and nobody would notice.
        let closed = scan
            .unread
            .iter()
            .filter(|(path, _)| path.is_dir() && !media.contains(path));
        let closed: Vec<(PathBuf, String)> = closed.cloned().collect();
        let mut shown = Shown {
            looked: memory.looked,
            full: memory.looked,
            advisories: data::asked()?,
            closed: closed.clone(),
            ..report.shown()
        };
        if !full && let Some(mut whole) = read_shown()? {
            whole.update(&folders, shown);
            shown = whole;
        }
        save(REPORT, &shown)?;
        let mut lines = Vec::new();
        let alerts = report.alerts(home);
        let first = memory.full == 0;
        if first {
            lines.push(welcome(alerts.len(), report.to_plan()));
        } else {
            lines.extend(new_alerts(&alerts, &memory.told));
        }
        if full && closed.iter().any(|one| !memory.unread.contains(one)) {
            let folders = count(closed.len(), "folder");
            let text = format!("I cannot read {folders}, so nothing there is watched. Run lockline watch status");
            lines.push(("Lockline does not see everything".into(), text));
        }
        if full {
            memory.names = names.collect();
            memory.told.clear();
            memory.unread = closed.clone();
            memory.to_plan = report.to_plan();
            memory.full = memory.looked;
        } else {
            memory.names.extend(names);
            // What is gone from these folders is forgotten, so we tell about it again if it comes back.
            memory
                .told
                .retain(|told| !folders.iter().any(|folder| told.at.starts_with(folder)));
        }
        memory.told.extend(
            alerts
                .iter()
                .flat_map(|alert| &alert.places)
                .map(|(told, _)| told.clone()),
        );
        if first {
            memory.summary = memory.looked;
        } else if full && memory.looked.saturating_sub(memory.summary) >= SUMMARY {
            memory.summary = memory.looked;
            if memory.to_plan > 0 {
                let text = format!(
                    "{} worth an update when you have time. Run lockline",
                    count(memory.to_plan, "package")
                );
                lines.push(("This week".into(), text));
            }
        }
        for (title, text) in lines {
            println!("{title}: {text}");
            if options.notify
                && let Err(error) = notify(&title, &text)
            {
                eprintln!("I cannot show an alert on the desktop: {error}");
            }
        }
        memory.news = news.number;
    }
    save(MEMORY, &memory)?;
    updated
}

/// The first time there can be many, and nobody should get fifty alerts for starting a program.
fn welcome(now: usize, plan: usize) -> (String, String) {
    let now = match now {
        0 => "Nothing needs you now".to_string(),
        now => format!("{} to look at now", count(now, "package")),
    };
    (
        "Lockline is watching".into(),
        format!(
            "{now}, and {} to plan. Run lockline to see them",
            count(plan, "package")
        ),
    )
}

/// What we have not told before. One for each package, and never a whole screen of them.
fn new_alerts(alerts: &[Alert], told: &BTreeSet<Told>) -> Vec<(String, String)> {
    const MOST: usize = 4;
    let mut lines: Vec<(String, String)> = Vec::new();
    for alert in alerts {
        let mut new = alert.places.iter().filter(|(place, _)| !told.contains(place));
        let Some((first, text)) = new.next() else { continue };
        let others: BTreeSet<&Path> = new
            .map(|(place, _)| place.at.as_path())
            .filter(|at| *at != first.at)
            .collect();
        let others = match others.len() {
            0 => String::new(),
            number => format!(". Also in {}", count(number, "other place")),
        };
        lines.push((format!("Act now: {}", alert.name), format!("{text}{others}")));
    }
    if lines.len() > MOST {
        let rest = lines.split_off(MOST - 1).len();
        lines.push((
            "Act now".into(),
            format!("{} more. Run lockline to see them", count(rest, "package")),
        ));
    }
    lines
}

/// The texts come from others, so they are handed over as words of their own and never become a part of a script.
fn notify(title: &str, text: &str) -> Result<(), String> {
    let cut = |text: &str, most: usize| match text.char_indices().nth(most) {
        Some((end, _)) => format!("{}...", &text[..end]),
        None => text.to_string(),
    };
    let (title, text) = (cut(title, 60), cut(text, 220));
    let mut command = if cfg!(target_os = "macos") {
        let mut command = Command::new("/usr/bin/osascript");
        let show = "display notification (item 2 of argv) with title (item 1 of argv)";
        command.args(["-e", "on run argv", "-e", show, "-e", "end run", "--", &title, &text]);
        command
    } else {
        // Many Linux desktops read the text as a kind of HTML.
        let text = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
        let mut command = Command::new("notify-send");
        command.args(["--app-name=Lockline", "--", &title, &text]);
        command
    };
    let output = command
        .stdin(Stdio::null())
        .output()
        .map_err(|error| error.to_string())?;
    match output.status.success() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&output.stderr).trim().to_string()),
    }
}

pub fn status(home: &Path) -> Result<(), String> {
    let running = matches!(place()?.try_lock(), Err(TryLockError::WouldBlock));
    let memory = memory()?;
    println!(
        "{}",
        if running {
            "Lockline is on"
        } else {
            "Lockline is not watching. Start with lockline watch on"
        }
    );
    if crate::service::is_on(home) {
        println!("It starts when you sign in");
    }
    if running && memory.looked == 0 {
        println!("It has not finished its first look, so it watches nothing yet");
        if cfg!(target_os = "macos") {
            println!("If this stays, macOS is probably asking you whether it may read your folders");
        }
    }
    for (path, reason) in &memory.unread {
        let path = report::plain(&path.display().to_string());
        println!("Not watched, because I cannot read it: {path}: {reason}");
    }
    if memory.looked != 0 {
        println!("Last look: {}", ago(memory.looked));
        println!("Last look at everything: {}", ago(memory.full));
        println!("Last asked for new advisories: {}", ago(data::asked()?));
        let packages: BTreeSet<&str> = memory.told.iter().map(Told::package).collect();
        println!(
            "Needs you now: {}. Worth planning: {}",
            count(packages.len(), "package"),
            count(memory.to_plan, "package")
        );
    }
    Ok(())
}

fn ago(time: u64) -> String {
    match data::now().saturating_sub(time) {
        _ if time == 0 => "never".into(),
        past if past < MINUTE => "just now".into(),
        past if past < HOUR => format!("{} ago", count((past / MINUTE) as usize, "minute")),
        past if past < 2 * DAY => format!("{} ago", count((past / HOUR) as usize, "hour")),
        past => format!("{} ago", count((past / DAY) as usize, "day")),
    }
}
