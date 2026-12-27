//! A server for the Model Context Protocol, so that an agent can ask before it adds a package. It speaks on standard
//! input and output, one message on each line, and only answers questions: it changes nothing.
//!
//! Since the version of July 2026 every request stands alone. Older clients start with `initialize`. We serve both.
//!
//! No text from an advisory or a project goes out. Anybody can write one, and an agent could take it for an instruction.

use crate::data;
use crate::fix::safe;
use crate::{report, scan};
use rivvet_engine::advisory::{Advisory, Kind};
use rivvet_engine::check::{self, Issue, Level};
use rivvet_engine::{Ecosystem, version};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufRead, Write, stdin, stdout};
use std::path::Path;

const VERSION: &str = "2026-07-28";
/// Those that start with `initialize`, the newest first.
const OLDER: [&str; 4] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const ABOUT: &str = "Ask check_package before you add or update a package from npm or crates.io. Ask check_project to \
    find what needs an update in a project. The answers come from public lists of known holes and harmful packages, \
    so \"none known\" does not mean safe.";

const INVALID: i64 = -32602;

struct Wrong {
    code: i64,
    message: String,
    data: Option<Value>,
}

fn wrong(code: i64, message: impl Into<String>) -> Wrong {
    Wrong {
        code,
        message: message.into(),
        data: None,
    }
}

pub fn serve(home: &Path, offline: bool) -> Result<(), String> {
    for line in stdin().lock().lines() {
        let line = line.map_err(|error| error.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let Some(answer) = message(&line, home, offline) else {
            continue;
        };
        let mut out = stdout().lock();
        // When nobody listens any more, there is nothing left to do.
        if writeln!(out, "{answer}").and_then(|()| out.flush()).is_err() {
            break;
        }
    }
    Ok(())
}

fn message(line: &str, home: &Path, offline: bool) -> Option<Value> {
    let (id, result) = match serde_json::from_str::<Value>(line) {
        Err(_) => (Value::Null, Err(wrong(-32700, "This is not JSON"))),
        Ok(message) => match (message.get("id"), message["method"].as_str()) {
            // A notification wants no answer, and neither does an answer.
            (None, Some(_)) => return None,
            (_, None) if message.get("result").is_some() || message.get("error").is_some() => return None,
            (Some(id), Some(method)) => (id.clone(), request(method, &message["params"], home, offline)),
            _ => (Value::Null, Err(wrong(-32600, "This is not a request"))),
        },
    };
    Some(match result {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err(Wrong { code, message, data }) => {
            let mut error = json!({ "code": code, "message": message });
            if let Some(data) = data {
                error["data"] = data;
            }
            json!({ "jsonrpc": "2.0", "id": id, "error": error })
        }
    })
}

fn request(method: &str, params: &Value, home: &Path, offline: bool) -> Result<Value, Wrong> {
    let me = json!({ "name": "rivvet", "version": env!("CARGO_PKG_VERSION") });
    let asked = &params["_meta"]["io.modelcontextprotocol/protocolVersion"];
    let modern = !asked.is_null();
    if modern && *asked != VERSION {
        return Err(Wrong {
            data: Some(json!({ "supported": [VERSION], "requested": asked })),
            ..wrong(-32022, "I do not know this version of the protocol")
        });
    }
    let mut result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or_default();
            let version = OLDER.into_iter().find(|one| *one == asked).unwrap_or(OLDER[0]);
            let can = json!({ "tools": {} });
            return Ok(
                json!({ "protocolVersion": version, "capabilities": can, "serverInfo": me, "instructions": ABOUT }),
            );
        }
        "ping" => json!({}),
        "server/discover" if modern => json!({
            "supportedVersions": [VERSION],
            "capabilities": { "tools": {} },
            "instructions": ABOUT,
        }),
        "tools/list" => json!({ "tools": tools() }),
        "tools/call" => call(params, home, offline)?,
        _ => return Err(wrong(-32601, "I do not know this method")),
    };
    if modern {
        result["resultType"] = "complete".into();
        result["_meta"] = json!({ "io.modelcontextprotocol/serverInfo": me });
        if method != "tools/call" {
            result["ttlMs"] = 3_600_000.into();
            result["cacheScope"] = "public".into();
        }
    }
    Ok(result)
}

fn tools() -> Value {
    let notes = json!({ "readOnlyHint": true, "openWorldHint": false });
    json!([
        {
            "name": "check_package",
            "title": "Check a package",
            "description": "Says whether a package version is known to be harmful or to have holes, and which version to use. Ask before you add or update a package.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "ecosystem": { "type": "string", "enum": ["npm", "crates.io"] },
                    "name": { "type": "string", "description": "The full name, such as lodash or @scope/name" },
                    "version": { "type": "string", "description": "An exact version, such as 1.2.3. Without it, the answer is about all versions" },
                },
                "required": ["ecosystem", "name"],
                "additionalProperties": false,
            },
            "annotations": notes,
        },
        {
            "name": "check_project",
            "title": "Check a project",
            "description": "Reads the lock files in a folder, and lists the packages that need an update now or soon. It changes nothing.",
            "inputSchema": {
                "type": "object",
                "properties": { "folder": { "type": "string", "description": "The whole path of the folder" } },
                "required": ["folder"],
                "additionalProperties": false,
            },
            "annotations": notes,
        },
    ])
}

fn call(params: &Value, home: &Path, offline: bool) -> Result<Value, Wrong> {
    let words = &params["arguments"];
    let answer = match params["name"].as_str() {
        Some("check_package") => package(words, offline),
        Some("check_project") => project(words, home, offline),
        _ => return Err(wrong(INVALID, "I do not have this tool")),
    };
    // The agent can only learn from a mistake that it gets to see, so this is an answer and not an error.
    let (text, failed) = match answer {
        Ok(answer) => (format!("{answer:#}"), false),
        Err(error) => (report::plain(&error), true),
    };
    Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": failed }))
}

fn package(words: &Value, offline: bool) -> Result<Value, String> {
    let ecosystem = Ecosystem::ALL
        .into_iter()
        .find(|one| words["ecosystem"] == one.name())
        .ok_or("ecosystem is npm or crates.io")?;
    let name = words["name"]
        .as_str()
        .filter(|name| safe(name))
        .ok_or("name is the name of a package")?;
    let version = match &words["version"] {
        Value::Null => None,
        version => Some(
            version
                .as_str()
                .filter(|text| version::parse(text).is_some())
                .ok_or("version is an exact one, such as 1.2.3")?,
        ),
    };
    let data = data::about(&HashSet::from([(ecosystem, name)]), offline)?;
    let about = data.about(ecosystem, name);
    let mut answer = match version {
        Some(version) => one_version(version, about),
        None => all_versions(about),
    };
    answer["package"] = name.into();
    answer["advisories_days_old"] = data.days_old.into();
    Ok(answer)
}

fn one_version(version: &str, about: &[Advisory]) -> Value {
    let issues = check::issues(version, about);
    let updates = check::updates(version, about);
    let harmful = issues.iter().any(|issue| issue.kind == Kind::Harmful);
    let holes = issues.iter().filter(|issue| issue.kind == Kind::Hole).count();
    let steps: Vec<Value> = updates
        .iter()
        .map(|update| json!({ "version": update.to, "solves": update.solves, "large_step": update.large }))
        .collect();
    let advice = match (harmful, holes, updates.is_empty()) {
        (true, ..) => "Do not install it. If it was installed, remove it and replace the keys it could read",
        (_, 0, _) => "No hole is known in this version. That does not mean that it is safe",
        (.., false) => "Take one of the versions in updates instead",
        _ => "No version solves this yet. Look for another package",
    };
    json!({
        "version": version,
        "answer": if harmful { "harmful" } else if holes > 0 { "has known holes" } else { "none known" },
        "advice": advice,
        "issues": issues.iter().map(issue).collect::<Vec<_>>(),
        "updates": steps,
    })
}

/// Above the last version that fixed something there is nothing known, unless an advisory has no end.
fn all_versions(about: &[Advisory]) -> Value {
    let fixes = about.iter().flat_map(|one| one.fixes()).filter_map(version::parse);
    let last = fixes.filter(|fix| fix.pre.is_empty()).max_by(version::compare);
    let bad = |one: &&Advisory| one.kind != Kind::Notice;
    let clean = |version: &String| {
        let issues = check::issues(version, about);
        issues.iter().all(|issue| issue.kind == Kind::Notice)
    };
    let from = last.map(|version| version.to_string()).filter(clean);
    // Without an end, every version from some point on has it. A list of single versions ends by itself.
    let open = about.iter().filter(bad).any(|one| one.affects("999999999.0.0"));
    let harmful = about.iter().any(|one| one.kind == Kind::Harmful);
    let (answer, advice) = match (&from, about.iter().any(|one| bad(&one))) {
        (_, false) => (
            "none known",
            "No hole is known in any version. That does not mean that it is safe".to_string(),
        ),
        _ if open && harmful => ("harmful", "Do not install it".to_string()),
        _ if open => (
            "has known holes",
            "The newest versions have a hole that nobody has fixed. Look for another package".to_string(),
        ),
        (Some(from), _) => ("some versions have known holes", format!("Use {from} or newer")),
        (None, _) => (
            "some versions have known holes",
            "Ask again with the exact version you want".to_string(),
        ),
    };
    json!({ "answer": answer, "advice": advice, "some_versions_harmful": harmful, "use_at_least": from })
}

fn issue(issue: &Issue) -> Value {
    let id = issue.ids.first();
    json!({
        "id": id,
        "link": id.map(|id| format!("https://osv.dev/{id}")),
        "kind": issue.kind,
        "severity": issue.severity,
        "used_by_attackers": issue.exploited,
    })
}

fn project(words: &Value, home: &Path, offline: bool) -> Result<Value, String> {
    let folder = Path::new(words["folder"].as_str().ok_or("folder is a path")?);
    if !folder.is_absolute() {
        return Err("folder is the whole path, from the start".into());
    }
    let folder = folder
        .canonicalize()
        .map_err(|error| format!("I cannot open the folder: {error}"))?;
    let scan = scan::locks(&folder);
    let data = data::load(&scan, offline)?;
    let answers = report::answers(&scan, &data);
    let report = report::Report::new(&scan, &answers, data.days_old);
    let mut holes = report.holes();
    holes.sort_by_key(|hole| hole.level);
    // A lock file can hold any text where a name should be.
    let name = |name: &String| if safe(name) { name.clone() } else { "?".into() };
    let line = |hole: &report::Hole| {
        json!({
            "package": hole.package.name,
            "ecosystem": hole.package.ecosystem,
            "version": hole.package.version,
            "level": hole.level,
            "harmful": hole.harmful,
            "ids": hole.ids,
            "advice": hole.advice,
            "asked_for_through": hole.way.iter().map(name).collect::<Vec<_>>(),
            "in": report::plain(&report::short(home, hole.at)),
        })
    };
    let now = holes.iter().filter(|hole| hole.level == Level::ActNow).count();
    Ok(json!({
        "projects": scan.projects,
        "act_now": now,
        "plan_it": holes.len() - now,
        "packages": holes.iter().map(line).collect::<Vec<_>>(),
        "files_not_read": scan.unread.len(),
        "advisories_days_old": data.days_old,
        "how_to_fix": "rivvet fix in the folder updates what it can, and asks the person first",
    }))
}
