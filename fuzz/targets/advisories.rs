//! Any record from OSV, and any version. The first line is the version and the rest is the record.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lockline_engine::advisory::{Advisory, Kind};
use lockline_engine::check::{Place, issues, level, updates};

fuzz_target!(|text: &str| {
    let Some((version, record)) = text.split_once('\n') else {
        return;
    };
    let Ok(record) = serde_json::from_str(record) else {
        return;
    };
    let advisories: Vec<Advisory> = Advisory::from_osv(&record)
        .into_iter()
        .map(|(.., advisory)| advisory)
        .collect();
    let found = issues(version, &advisories);
    for issue in &found {
        for place in [Place::Shipped, Place::Dev, Place::Leftover, Place::Global, Place::Cache] {
            level(issue, place);
        }
    }
    let holes = found.iter().filter(|issue| issue.kind != Kind::Notice).count();
    let updates = updates(version, &advisories);
    assert!(updates.len() <= 2);
    // An update must always leave less that is wrong than there was.
    for update in updates {
        assert!(update.solves > 0 && update.solves <= holes);
        let after = issues(&update.to, &advisories)
            .into_iter()
            .filter(|issue| issue.kind != Kind::Notice)
            .count();
        assert!(after < holes);
    }
    // What we save must come back the same.
    let saved = serde_json::to_string(&advisories).unwrap();
    assert_eq!(serde_json::from_str::<Vec<Advisory>>(&saved).unwrap(), advisories);
});
