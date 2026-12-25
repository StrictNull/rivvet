//! An advisory with only the fields that Lockline uses, and how to make one from a record in OSV.

use crate::{Ecosystem, severity::Severity, version};
use semver::Version;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::cmp::Ordering;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Made to do harm.
    Harmful,
    /// A mistake that somebody can use.
    Hole,
    /// Worth knowing, such as a package that nobody maintains.
    Notice,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Advisory {
    pub id: String,
    /// Other names for the same thing, such as a CVE number.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    pub kind: Kind,
    pub summary: String,
    /// Empty when the advisory does not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub severity: Option<Severity>,
    /// Attackers are known to use it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exploited: bool,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ranges: Vec<Range>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub versions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Range {
    pub from: String,
    pub until: Until,
    /// The first version without the hole, when somebody has said which one that is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Until {
    /// This version does not have it any more.
    Before(String),
    /// The last version with it.
    Last(String),
    /// Every later version has it too.
    Open,
}

impl Range {
    fn contains(&self, version: &Version) -> bool {
        let after = |limit: &str| version::parse(limit).map(|limit| version::compare(version, &limit));
        // A start that cannot be read counts as the beginning. It is worse to miss a hole than to show one too many.
        // In OSV, `0` is before every version, also before `0.0.0-alpha`.
        if self.from != "0" && after(&self.from) == Some(Ordering::Less) {
            return false;
        }
        match &self.until {
            Until::Before(limit) => after(limit).is_none_or(|order| order == Ordering::Less),
            Until::Last(limit) => after(limit).is_none_or(|order| order != Ordering::Greater),
            Until::Open => true,
        }
    }
}

impl Advisory {
    pub fn affects(&self, version: &str) -> bool {
        let parsed = version::parse(version);
        // Some lists write `0.20` for `0.20.0`.
        let same = |one: &String| match (&parsed, version::parse(one)) {
            (Some(version), Some(one)) => version::compare(version, &one) == Ordering::Equal,
            _ => one == version,
        };
        if self.versions.iter().any(same) {
            return true;
        }
        match parsed {
            Some(version) => self.ranges.iter().any(|range| range.contains(&version)),
            // A version that nobody can compare is only safe from ranges when there are none.
            None => self
                .ranges
                .iter()
                .any(|range| range.until == Until::Open && range.from == "0"),
        }
    }

    /// The versions that fix it.
    pub fn fixes(&self) -> impl Iterator<Item = &str> {
        self.ranges.iter().filter_map(|range| range.fix.as_deref())
    }

    /// Whether two advisories are about the same thing.
    pub fn same(&self, other: &Advisory) -> bool {
        self.names().any(|name| other.names().any(|other| name == other))
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.id.as_str()).chain(self.aliases.iter().map(String::as_str))
    }

    /// Reads a record from OSV. It gives one advisory for each package in it, and none when it was withdrawn.
    pub fn from_osv(record: &Value) -> Vec<(Ecosystem, String, Advisory)> {
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let texts = |value: &Value| value.as_array().into_iter().flatten().map(text).collect::<Vec<_>>();
        let id = text(&record["id"]);
        if id.is_empty() || record["withdrawn"].is_string() {
            return Vec::new();
        }
        let mut found: Vec<(Ecosystem, String, Advisory)> = Vec::new();
        for affected in record["affected"].as_array().into_iter().flatten() {
            let ecosystem = affected["package"]["ecosystem"].as_str();
            let Some(ecosystem) = Ecosystem::ALL.into_iter().find(|one| Some(one.name()) == ecosystem) else {
                continue;
            };
            let name = text(&affected["package"]["name"]);
            let ranges = ranges(affected);
            let versions = texts(&affected["versions"]);
            // The same package can be there several times, once for each line of versions.
            if let Some((.., same)) = found
                .iter_mut()
                .find(|(one, other, _)| *one == ecosystem && *other == name)
            {
                same.ranges.extend(ranges);
                same.versions.extend(versions);
                continue;
            }
            let kind = if id.starts_with("MAL-") {
                Kind::Harmful
            } else if affected["database_specific"]["informational"].is_string() {
                Kind::Notice
            } else {
                Kind::Hole
            };
            let summary = match text(&record["summary"]) {
                summary if summary.is_empty() => first_line(record["details"].as_str().unwrap_or_default()),
                summary => summary,
            };
            let advisory = Advisory {
                id: id.clone(),
                aliases: texts(&record["aliases"]),
                kind,
                summary,
                severity: severity(record, affected),
                exploited: false,
                ranges,
                versions,
            };
            found.push((ecosystem, name, advisory));
        }
        found
    }
}

fn severity(record: &Value, affected: &Value) -> Option<Severity> {
    let word = record["database_specific"]["severity"]
        .as_str()
        .and_then(Severity::from_word);
    let vectors = [&affected["severity"], &record["severity"]]
        .into_iter()
        .filter_map(Value::as_array)
        .flatten();
    let vectors = vectors.filter_map(|one| Severity::from_vector(one["score"].as_str()?));
    word.or_else(|| vectors.max())
        .or_else(|| Severity::from_vector(affected["database_specific"]["cvss"].as_str()?))
}

/// A range in OSV is a list of events in order: it comes in, it is fixed, it comes back.
fn ranges(affected: &Value) -> Vec<Range> {
    // GitHub says here where the hole ends, as `<= 1.2.3` or `< 2.0.0`. That can be before the version with the fix,
    // when a whole line of versions in between never had it.
    let last = affected["database_specific"]["last_known_affected_version_range"]
        .as_str()
        .unwrap_or_default();
    let mut ranges = Vec::new();
    for range in affected["ranges"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|range| range["type"] != "GIT")
    {
        let mut from: Option<&str> = None;
        for event in range["events"].as_array().into_iter().flatten() {
            if let Some(version) = event["introduced"].as_str() {
                from = from.or(Some(version));
            } else if let Some(fix) = event["fixed"].as_str() {
                let Some(from) = from.take() else { continue };
                let end = last
                    .strip_prefix('<')
                    .filter(|end| !end.starts_with('='))
                    .map(str::trim);
                let end = end.filter(|end| earlier(end, fix) && earlier(from, end)).unwrap_or(fix);
                ranges.push(Range {
                    from: from.into(),
                    until: Until::Before(end.into()),
                    fix: Some(fix.into()),
                });
            } else if let Some(version) = event["last_affected"].as_str() {
                let Some(from) = from.take() else { continue };
                ranges.push(Range {
                    from: from.into(),
                    until: Until::Last(version.into()),
                    fix: None,
                });
            }
        }
        if let Some(from) = from {
            let until = match (last.strip_prefix("<="), last.strip_prefix('<')) {
                (Some(end), _) => Until::Last(end.trim().into()),
                (None, Some(end)) => Until::Before(end.trim().into()),
                _ => Until::Open,
            };
            ranges.push(Range {
                from: from.into(),
                until,
                fix: None,
            });
        }
    }
    ranges
}

fn earlier(one: &str, other: &str) -> bool {
    match (version::parse(one), version::parse(other)) {
        (Some(one), Some(other)) => version::compare(&one, &other) == Ordering::Less,
        _ => false,
    }
}

fn first_line(details: &str) -> String {
    let line = details
        .lines()
        .map(|line| line.trim_matches(['#', ' ', '-', '_', '=']))
        .find(|line| !line.is_empty());
    line.unwrap_or("The advisory has no text").chars().take(160).collect()
}
