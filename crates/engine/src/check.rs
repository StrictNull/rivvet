//! What a package has against it, how much it matters, and which update helps.

use crate::advisory::{Advisory, Kind};
use crate::severity::Severity;
use crate::version;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;

/// Where a package version was found. It decides how much a hole matters.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Place {
    /// Part of what a project ships.
    Shipped,
    /// Only for the development of a project.
    Dev,
    /// Lies in the folder of a project, but the lock file asks for another version or does not have it.
    Leftover,
    /// A tool for the whole computer.
    Global,
    /// Downloaded once, and not in use by itself.
    Cache,
}

/// The first one matters most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Level {
    ActNow,
    PlanIt,
    KnowAboutIt,
}

/// One thing that is wrong. Several databases can describe the same one, and it still counts once.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub ids: Vec<String>,
    pub kind: Kind,
    pub summary: String,
    pub severity: Option<Severity>,
    pub exploited: bool,
    /// A version without it exists.
    pub fixable: bool,
}

impl Issue {
    /// Something worth knowing that no advisory is about.
    pub fn note(summary: String) -> Issue {
        Issue {
            ids: Vec::new(),
            kind: Kind::Notice,
            summary,
            severity: None,
            exploited: false,
            fixable: false,
        }
    }
}

/// What is wrong with this version. `advisories` are the ones about this package.
pub fn issues(version: &str, advisories: &[Advisory]) -> Vec<Issue> {
    let mut groups: Vec<Vec<&Advisory>> = Vec::new();
    for advisory in advisories.iter().filter(|advisory| advisory.affects(version)) {
        // One advisory can tie together two that did not know of each other.
        let (mut same, others): (Vec<_>, Vec<_>) = groups
            .into_iter()
            .partition(|group: &Vec<&Advisory>| group.iter().any(|one| one.same(advisory)));
        same.push(vec![advisory]);
        groups = others;
        groups.push(same.concat());
    }
    let mut issues: Vec<Issue> = groups.iter().map(|group| join(version, group)).collect();
    issues.sort_by(|a, b| {
        let weight = |issue: &Issue| {
            (
                issue.kind == Kind::Harmful,
                issue.exploited,
                issue.kind == Kind::Hole,
                issue.severity,
            )
        };
        weight(b).cmp(&weight(a)).then_with(|| a.ids.cmp(&b.ids))
    });
    issues
}

fn join(version: &str, group: &[&Advisory]) -> Issue {
    let mut ids: Vec<String> = group.iter().map(|advisory| advisory.id.clone()).collect();
    ids.sort();
    let kinds = [Kind::Harmful, Kind::Hole, Kind::Notice];
    let kind = kinds
        .into_iter()
        .find(|kind| group.iter().any(|one| one.kind == *kind))
        .unwrap_or(Kind::Hole);
    let best = group.iter().find(|one| one.kind == kind).unwrap_or(&group[0]);
    Issue {
        ids,
        kind,
        summary: best.summary.clone(),
        severity: group.iter().filter_map(|one| one.severity).max(),
        exploited: group.iter().any(|one| one.exploited),
        fixable: group.iter().any(|one| one.fixes().any(|fix| newer(fix, version))),
    }
}

/// How much an issue matters in this place, and why in plain words.
pub fn level(issue: &Issue, place: Place) -> (Level, &'static str) {
    use Level::*;
    if issue.kind == Kind::Harmful {
        return (ActNow, "It is made to do harm");
    }
    if issue.kind == Kind::Notice {
        return (KnowAboutIt, "It is a notice, not a hole");
    }
    match place {
        Place::Shipped if issue.exploited => (
            ActNow,
            "Attackers use this hole, and the lock file counts the package as shipped",
        ),
        Place::Dev if issue.exploited => (
            PlanIt,
            "Attackers use this hole, but the package is only for development",
        ),
        Place::Shipped if !issue.fixable => (KnowAboutIt, "No version fixes it yet"),
        Place::Shipped => match issue.severity {
            Some(Severity::Critical | Severity::High) => {
                (PlanIt, "It is serious, and the lock file counts the package as shipped")
            }
            None => (
                PlanIt,
                "The advisory does not say how serious it is, and the lock file counts the package as shipped",
            ),
            _ => (KnowAboutIt, "It is not among the serious ones"),
        },
        Place::Dev => (KnowAboutIt, "The package is only for development"),
        Place::Leftover => (KnowAboutIt, "It is installed, but the lock file does not ask for it"),
        Place::Global => (KnowAboutIt, "It is a tool on this computer, not part of a project"),
        Place::Cache => (KnowAboutIt, "It only lies in a cache"),
    }
}

/// An update that helps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Update {
    pub to: String,
    /// How many of the issues it solves.
    pub solves: usize,
    /// The first number changes, or the second one before 1.0. Then something may work in another way.
    pub large: bool,
}

/// The updates to choose between. First the smallest step that solves the most. When that is a large step, the best
/// small one comes after it, for those who cannot take the large one today.
pub fn updates(version: &str, advisories: &[Advisory]) -> Vec<Update> {
    let Some(now) = version::parse(version) else {
        return Vec::new();
    };
    let against: Vec<Advisory> = advisories
        .iter()
        .filter(|one| one.kind != Kind::Notice && one.affects(version))
        .cloned()
        .collect();
    let mut steps: Vec<_> = against
        .iter()
        .flat_map(|one| one.fixes())
        .filter_map(|text| Some((version::parse(text)?, text)))
        .filter(|(step, _)| version::compare(step, &now) == Ordering::Greater)
        // Nobody should be sent to a test version, unless they are on one already.
        .filter(|(step, _)| step.pre.is_empty() || !now.pre.is_empty())
        .collect();
    steps.sort_by(|a, b| version::compare(&a.0, &b.0));
    steps.dedup();

    let before = issues(version, &against).len();
    let mut choices: Vec<(usize, Update)> = steps
        .into_iter()
        .map(|(step, text)| {
            let solves = before.saturating_sub(issues(text, &against).len());
            // A step can also bring something new that is wrong.
            let after = issues(text, advisories)
                .into_iter()
                .filter(|issue| issue.kind != Kind::Notice)
                .count();
            let large = step.major != now.major || (now.major == 0 && step.minor != now.minor);
            (
                after,
                Update {
                    to: text.to_string(),
                    solves,
                    large,
                },
            )
        })
        .filter(|(after, update)| update.solves > 0 && *after < before)
        .collect();
    // The sort keeps the smallest step first among equals.
    choices.sort_by_key(|(after, _)| *after);
    let mut updates: Vec<Update> = choices.into_iter().map(|(_, update)| update).collect();
    let small = updates
        .iter()
        .position(|update| !update.large)
        .filter(|at| *at > 0)
        .map(|at| updates.swap_remove(at));
    updates.truncate(1);
    updates.extend(small);
    updates
}

fn newer(version: &str, than: &str) -> bool {
    match (version::parse(version), version::parse(than)) {
        (Some(version), Some(than)) => version::compare(&version, &than) == Ordering::Greater,
        _ => false,
    }
}
