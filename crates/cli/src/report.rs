//! What to do, sorted by update.

use crate::data::Data;
use crate::scan::{Found, Scan};
use rivvet_engine::advisory::Kind;
use rivvet_engine::check::{self, Issue, Level, Place, Update};
use rivvet_engine::severity::Severity;
use rivvet_engine::shown::{self, Item, Shown};
use rivvet_engine::{Ecosystem, Package};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{IsTerminal, Write, stdout};
use std::path::{Path, PathBuf};

/// A package version with something against it, in one place.
pub struct Finding<'a> {
    found: &'a Found,
    level: Level,
    /// Those that give it the level come first.
    issues: Vec<(Level, &'static str, &'a Issue)>,
    updates: &'a [Update],
}

/// Something that is wrong with one package version in one place. We tell about it once.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Told {
    pub at: PathBuf,
    about: String,
}

impl Told {
    /// The ecosystem and name, without the number of the advisory and without the version.
    pub fn package(&self) -> &str {
        let package = self.about.split_once(' ').map_or("", |(_, package)| package);
        package.rsplit_once('@').map_or(package, |(name, _)| name)
    }
}

/// A package version in a lock file that somebody has to do something about.
pub struct Hole<'a> {
    pub package: &'a Package,
    pub at: &'a Path,
    pub level: Level,
    pub way: &'a [String],
    /// Those that give it the level.
    pub ids: Vec<&'a str>,
    pub harmful: bool,
    pub updates: &'a [Update],
    pub advice: String,
}

pub struct Alert {
    pub name: String,
    /// What to say about each place.
    pub places: Vec<(Told, String)>,
}

pub struct Report<'a> {
    scan: &'a Scan,
    days_old: u64,
    findings: Vec<Finding<'a>>,
}

/// What is known about each package version. Many projects have the same one, so each is looked up once.
pub type Answers<'a> = HashMap<&'a Package, (Vec<Issue>, Vec<Update>)>;

pub fn answers<'a>(scan: &'a Scan, data: &Data) -> Answers<'a> {
    let packages: BTreeSet<&Package> = scan.found.iter().map(|found| &found.package).collect();
    let answer = |package: &'a Package| {
        let about = data.about(package.ecosystem, &package.name);
        (
            package,
            (
                check::issues(&package.version, about),
                check::updates(&package.version, about),
            ),
        )
    };
    packages.into_iter().map(answer).collect()
}

impl<'a> Report<'a> {
    pub fn new(scan: &'a Scan, answers: &'a Answers, days_old: u64) -> Report<'a> {
        let finding = |found: &'a Found| {
            let (issues, updates) = answers.get(&found.package)?;
            let with_level = |issue: &'a Issue| {
                let (level, reason) = check::level(issue, found.place);
                (level, reason, issue)
            };
            let mut issues: Vec<_> = issues.iter().chain(&found.note).map(with_level).collect();
            issues.sort_by_key(|(level, ..)| *level);
            Some(Finding {
                found,
                level: issues.first()?.0,
                issues,
                updates,
            })
        };
        Report {
            scan,
            days_old,
            findings: scan.found.iter().filter_map(finding).collect(),
        }
    }

    pub fn acts_now(&self) -> bool {
        self.findings.iter().any(|finding| finding.level == Level::ActNow)
    }

    pub fn holes(&self) -> Vec<Hole<'a>> {
        let ours = |finding: &&Finding| {
            finding.level != Level::KnowAboutIt && matches!(finding.found.place, Place::Shipped | Place::Dev)
        };
        let hole = |finding: &Finding<'a>| {
            let (.., worst) = finding.issues[0];
            let same = finding.issues.iter().filter(|(level, ..)| *level != Level::KnowAboutIt);
            Hole {
                package: &finding.found.package,
                at: &finding.found.at,
                level: finding.level,
                way: &finding.found.way,
                ids: same.flat_map(|(.., issue)| &issue.ids).map(String::as_str).collect(),
                harmful: worst.kind == Kind::Harmful,
                updates: finding.updates,
                advice: advice(finding),
            }
        };
        self.findings.iter().filter(ours).map(hole).collect()
    }

    /// One alert for each package that needs somebody now.
    pub fn alerts(&self, home: &Path) -> Vec<Alert> {
        let mut packages: BTreeMap<(Ecosystem, &str), Vec<&Finding>> = BTreeMap::new();
        for finding in self.findings.iter().filter(|finding| finding.level == Level::ActNow) {
            let package = &finding.found.package;
            packages
                .entry((package.ecosystem, &package.name))
                .or_default()
                .push(finding);
        }
        let alert = |((_, name), findings): ((Ecosystem, &str), Vec<&Finding>)| {
            let places = findings.iter().flat_map(|finding| {
                let package = &finding.found.package;
                let now = finding.issues.iter().filter(|(level, ..)| *level == Level::ActNow);
                now.map(move |(.., issue)| {
                    let id = issue.ids.first().map(String::as_str).unwrap_or_default();
                    let version = format!("{} {}@{}", package.ecosystem.name(), package.name, package.version);
                    let place = Told {
                        at: finding.found.at.clone(),
                        about: format!("{id} {version}"),
                    };
                    (place, *finding, *issue)
                })
            });
            Alert {
                name: plain(name),
                places: places
                    .map(|(told, finding, issue)| {
                        let at = short(home, &finding.found.at);
                        let text = format!("{}. In {at}: {}", issue.summary, advice(finding));
                        (told, plain(&text))
                    })
                    .collect(),
            }
        };
        packages.into_iter().map(alert).collect()
    }

    /// The same for the desktop app, which only gets what somebody can do something about.
    pub fn shown(&self) -> Shown {
        let item = |finding: &Finding| {
            let (_, reason, issue) = finding.issues[0];
            let ids = finding.issues.iter().filter(|(level, ..)| *level == finding.level);
            Item {
                package: finding.found.package.clone(),
                level: finding.level,
                place: finding.found.place,
                at: finding.found.at.clone(),
                way: finding.found.way.iter().map(|name| plain(name)).collect(),
                ids: ids.filter_map(|(.., issue)| issue.ids.first().cloned()).collect(),
                harmful: issue.kind == Kind::Harmful,
                severity: issue.severity,
                summary: plain(&issue.summary),
                reason: reason.into(),
                advice: advice(finding),
            }
        };
        let (later, now): (Vec<_>, Vec<_>) = self
            .findings
            .iter()
            .partition(|finding| finding.level == Level::KnowAboutIt);
        let versions: BTreeSet<&Package> = self.scan.found.iter().map(|found| &found.package).collect();
        Shown {
            format: shown::FORMAT,
            packages: versions.len(),
            projects: self.scan.folders.clone(),
            items: now.into_iter().map(item).collect(),
            later: later.len(),
            ..Shown::default()
        }
    }

    /// How many packages are worth planning an update for.
    pub fn to_plan(&self) -> usize {
        let plan = self.findings.iter().filter(|finding| finding.level == Level::PlanIt);
        plan.map(|finding| (finding.found.package.ecosystem, &finding.found.package.name))
            .collect::<BTreeSet<_>>()
            .len()
    }

    pub fn print(&self, home: &Path, all: bool) {
        let mut out = Out::new(home);
        let versions: BTreeSet<&Package> = self.scan.found.iter().map(|found| &found.package).collect();
        out.line(&format!(
            "{} in {}",
            count(versions.len(), "package version"),
            count(self.scan.projects, "project")
        ));

        for (level, title) in [(Level::ActNow, "Act now"), (Level::PlanIt, "Plan it")] {
            self.section(&mut out, level, title, all);
        }
        if all {
            self.section(&mut out, Level::KnowAboutIt, "Know about it", all);
        } else {
            let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
            for finding in self
                .findings
                .iter()
                .filter(|finding| finding.level == Level::KnowAboutIt)
            {
                *reasons.entry(finding.issues[0].1).or_default() += 1;
            }
            if !reasons.is_empty() {
                out.title(&format!("Know about it: {}", reasons.values().sum::<usize>()));
                let mut reasons: Vec<_> = reasons.into_iter().collect();
                reasons.sort_by_key(|(_, number)| std::cmp::Reverse(*number));
                for (reason, number) in reasons {
                    out.line(&format!("  {number:>5}  {reason}"));
                }
                out.line("  Show them with --all");
            }
        }
        if self.findings.is_empty() {
            out.title("No known issue");
        }

        out.title("What I do not know");
        out.line(&match self.days_old {
            0 => "  The advisories are from today".to_string(),
            days => format!(
                "  The advisories are {} old. Get new ones with rivvet update",
                count(days as usize, "day")
            ),
        });
        if !self.scan.unknown.is_empty() {
            let number = count(self.scan.unknown.len(), "package");
            out.line(&format!(
                "  {number} from git, a folder or a private registry, which no list knows"
            ));
        }
        for (path, reason) in &self.scan.unread {
            out.line(&format!("  I did not read {}: {reason}", out.short(path)));
        }
        out.line("  \"No known issue\" does not mean safe. It means that nobody has reported one");
    }

    fn section(&self, out: &mut Out, level: Level, title: &str, all: bool) {
        let mut updates: BTreeMap<(Ecosystem, &str), Vec<&Finding>> = BTreeMap::new();
        for finding in self.findings.iter().filter(|finding| finding.level == level) {
            updates
                .entry((finding.found.package.ecosystem, &finding.found.package.name))
                .or_default()
                .push(finding);
        }
        if updates.is_empty() {
            return;
        }
        let mut updates: Vec<_> = updates.into_values().collect();
        // The worst first, then the one that helps in most places.
        let worst = |list: &Vec<&Finding>| {
            list.iter()
                .flat_map(|one| &one.issues)
                .filter(|one| one.0 == level)
                .map(|one| one.2.severity)
                .max()
        };
        updates.sort_by_key(|list| std::cmp::Reverse((worst(list), list.len())));
        out.title(&format!("{title}: {}", count(updates.len(), "package")));
        // Nobody reads a list of eighty. The worst ones come first, and the rest waits.
        let most = if all || level == Level::ActNow { usize::MAX } else { 10 };
        for list in updates.iter().take(most) {
            self.package(out, level, list, all);
        }
        if updates.len() > most {
            out.line(&format!(
                "  and {}. Show them with --all",
                count(updates.len() - most, "more package")
            ));
        }
    }

    fn package(&self, out: &mut Out, level: Level, list: &[&Finding], all: bool) {
        let mut versions: BTreeMap<&str, Vec<&Finding>> = BTreeMap::new();
        for finding in list {
            versions
                .entry(&finding.found.package.version)
                .or_default()
                .push(finding);
        }
        let worst = |finding: &&&Finding| (finding.issues[0].2.severity, finding.issues.len());
        let Some(first) = list.iter().max_by_key(worst) else {
            return;
        };
        let (_, reason, issue) = first.issues[0];
        let severity = issue
            .severity
            .map(|one: Severity| format!(" ({})", one.word()))
            .unwrap_or_default();
        out.strong(
            &format!("  {}", first.found.package.name),
            &format!(": {}{severity}", issue.summary),
        );
        let source = issue
            .ids
            .first()
            .map(|id| format!(". https://osv.dev/{id}"))
            .unwrap_or_default();
        out.line(&format!("    {reason}{source}"));

        // What to do now is never shortened.
        let most = if all || level == Level::ActNow { usize::MAX } else { 3 };
        for (version, findings) in versions {
            out.line(&format!("    {version}: {}", advice(findings[0])));
            for finding in findings.iter().take(most) {
                let way = &finding.found.way;
                let through = if way.len() > 1 {
                    format!(", through {}", way[..way.len() - 1].join(" > "))
                } else {
                    String::new()
                };
                out.line(&format!("      in {}{through}", out.short(&finding.found.at)));
            }
            if findings.len() > most {
                out.line(&format!("      and in {}", count(findings.len() - most, "more place")));
            }
        }
    }

    pub fn json(&self) {
        #[derive(Serialize)]
        struct Line<'a> {
            package: &'a Package,
            level: Level,
            place: check::Place,
            at: &'a Path,
            way: &'a [String],
            issues: Vec<One<'a>>,
            updates: &'a [Update],
        }
        #[derive(Serialize)]
        struct One<'a> {
            level: Level,
            reason: &'a str,
            #[serde(flatten)]
            issue: &'a Issue,
        }
        #[derive(Serialize)]
        struct Whole<'a> {
            projects: usize,
            packages: usize,
            days_old: u64,
            unread: Vec<(&'a Path, &'a str)>,
            unknown: BTreeSet<&'a String>,
            findings: Vec<Line<'a>>,
        }
        let line = |finding: &Finding<'a>| Line {
            package: &finding.found.package,
            level: finding.level,
            place: finding.found.place,
            at: &finding.found.at,
            way: &finding.found.way,
            issues: finding
                .issues
                .iter()
                .map(|&(level, reason, issue)| One { level, reason, issue })
                .collect(),
            updates: finding.updates,
        };
        let whole = Whole {
            projects: self.scan.projects,
            packages: self
                .scan
                .found
                .iter()
                .map(|found| &found.package)
                .collect::<BTreeSet<_>>()
                .len(),
            days_old: self.days_old,
            unread: self
                .scan
                .unread
                .iter()
                .map(|(path, reason)| (path.as_path(), reason.as_str()))
                .collect(),
            unknown: self.scan.unknown.iter().collect(),
            findings: self.findings.iter().map(line).collect(),
        };
        let _ = serde_json::to_writer_pretty(stdout().lock(), &whole);
        println!();
    }
}

pub fn why(scan: &Scan, name: &str, home: &Path) {
    let mut out = Out::new(home);
    let mut found: Vec<&Found> = scan.found.iter().filter(|found| found.package.name == name).collect();
    found.sort_by_key(|found| (found.place, &found.at));
    if found.is_empty() {
        out.line(&format!("I did not find {name}"));
        if !scan.unread.is_empty() {
            out.line(&format!(
                "I could not read {}. rivvet says which",
                count(scan.unread.len(), "place")
            ));
        }
    }
    for one in found {
        out.strong(
            &format!("{name} {}", one.package.version),
            &format!(" in {}", out.short(&one.at)),
        );
        out.line(&match one.place {
            check::Place::Global => "  a tool for the whole computer".to_string(),
            check::Place::Cache => "  only downloaded, in a cache".to_string(),
            check::Place::Leftover => {
                "  installed, but the lock file does not ask for it. Installing again removes it".to_string()
            }
            _ if one.way.is_empty() => "  installed, and there is no lock file that says why".to_string(),
            place => {
                let use_ = if place == check::Place::Dev {
                    "for development"
                } else {
                    "ships with the project"
                };
                match one.way.as_slice() {
                    [_] => format!("  the project asks for it, {use_}"),
                    way => format!("  {}, {use_}", way.join(" > ")),
                }
            }
        });
    }
}

/// What to do about one version.
fn advice(finding: &Finding) -> String {
    if finding.issues[0].2.kind == Kind::Harmful {
        return "remove it, and replace the keys it could read".into();
    }
    let of = finding
        .issues
        .iter()
        .filter(|(.., issue)| issue.kind != Kind::Notice)
        .count();
    if of == 0 {
        return "look for a newer version, or for another package".into();
    }
    let solves = |update: &Update| match update.solves {
        all if all == of => format!("{}, which solves {}", update.to, count(of, "issue")),
        some => format!("{}, which solves {some} of {of} issues", update.to),
    };
    match finding.updates {
        [large, small] => format!("update to {}. Or a large step to {}", solves(small), solves(large)),
        [large] if large.large => format!("a large step to {}", solves(large)),
        [small, ..] => format!("update to {}", solves(small)),
        [] => "no update helps yet".into(),
    }
}

pub fn count(number: usize, thing: &str) -> String {
    format!("{number} {thing}{}", if number == 1 { "" } else { "s" })
}

/// Names, paths and texts come from others. They must not be able to move the cursor or change the window.
pub fn plain(text: &str) -> String {
    let hidden = |letter: char| {
        letter.is_control()
            || matches!(letter, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
    };
    text.chars()
        .map(|letter| if hidden(letter) { '?' } else { letter })
        .collect()
}

pub fn short(home: &Path, path: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".into(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

struct Out<'a> {
    home: &'a Path,
    bold: bool,
}

impl Out<'_> {
    fn new(home: &Path) -> Out<'_> {
        Out {
            home,
            bold: stdout().is_terminal() && std::env::var_os("NO_COLOR").is_none(),
        }
    }

    /// Somebody can close the other end, as `head` does. That is not an error.
    fn line(&mut self, text: &str) {
        let _ = writeln!(stdout(), "{}", plain(text));
    }

    fn strong(&mut self, strong: &str, rest: &str) {
        let (on, off) = if self.bold { ("\x1b[1m", "\x1b[0m") } else { ("", "") };
        let _ = writeln!(stdout(), "{on}{}{off}{}", plain(strong), plain(rest));
    }

    fn title(&mut self, text: &str) {
        let _ = writeln!(stdout());
        self.strong(text, "");
    }

    fn short(&self, path: &Path) -> String {
        short(self.home, path)
    }
}
