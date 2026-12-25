//! JSON in, JSON out. The caller asks for room with `room`, writes its question there and calls `answer`.
//! Look up `memory.buffer` again after each call, because the memory can move when it grows.
//!
//! The question holds one list of packages, and only the advisories about those: never the whole database.

use lockline_engine::Package;
use lockline_engine::advisory::Advisory;
use lockline_engine::check::{self, Issue, Level, Place, Update};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::HashMap;

#[derive(Deserialize)]
struct Question {
    packages: Vec<Asked>,
    /// By ecosystem and then by name, as in `{ "npm": { "react": [] } }`.
    advisories: HashMap<String, HashMap<String, Vec<Advisory>>>,
}

#[derive(Deserialize)]
struct Asked {
    #[serde(flatten)]
    package: Package,
    place: Place,
}

#[derive(Serialize)]
struct Finding {
    package: Package,
    level: Level,
    reason: &'static str,
    issue: Issue,
    updates: Vec<Update>,
}

fn findings(question: &[u8]) -> Result<Vec<Finding>, String> {
    let question: Question = serde_json::from_slice(question).map_err(|error| error.to_string())?;
    let mut findings = Vec::new();
    for Asked { package, place } in question.packages {
        let about = question
            .advisories
            .get(package.ecosystem.name())
            .and_then(|list| list.get(&package.name));
        let Some(about) = about else { continue };
        let updates = check::updates(&package.version, about);
        for issue in check::issues(&package.version, about) {
            let (level, reason) = check::level(&issue, place);
            findings.push(Finding {
                package: package.clone(),
                level,
                reason,
                issue,
                updates: updates.clone(),
            });
        }
    }
    findings.sort_by_key(|finding| finding.level);
    Ok(findings)
}

thread_local! {
    static TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// Makes room for a question of this many bytes, and says where it starts.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn room(bytes: usize) -> *mut u8 {
    TEXT.with_borrow_mut(|text| {
        text.clear();
        text.resize(bytes, 0);
        text.as_mut_ptr()
    })
}

/// Answers the question in the room, puts the answer in its place, and gives its length. Ask `start` where it is.
#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn answer() -> usize {
    TEXT.with_borrow_mut(|text| {
        let answer = match findings(text) {
            Ok(findings) => serde_json::to_vec(&serde_json::json!({ "findings": findings })),
            Err(error) => serde_json::to_vec(&serde_json::json!({ "error": error })),
        };
        *text = answer.unwrap_or_default();
        text.len()
    })
}

#[allow(unsafe_code)]
#[unsafe(no_mangle)]
pub extern "C" fn start() -> *const u8 {
    TEXT.with_borrow(|text| text.as_ptr())
}
