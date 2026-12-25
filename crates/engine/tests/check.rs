use lockline_engine::advisory::{Advisory, Kind, Until};
use lockline_engine::check::{Level, Place, issues, level, updates};
use lockline_engine::severity::Severity;
use serde_json::{Value, json};

fn osv(id: &str, aliases: Value, severity: &str, events: Value) -> Advisory {
    let record = json!({
        "id": id, "aliases": aliases, "summary": format!("About {id}"), "database_specific": { "severity": severity },
        "affected": [{ "package": { "ecosystem": "npm", "name": "web" }, "ranges": [{ "type": "SEMVER", "events": events }] }],
    });
    Advisory::from_osv(&record).remove(0).2
}

#[test]
fn ranges_begin_and_end_where_they_say() {
    let one = osv(
        "A",
        json!([]),
        "HIGH",
        json!([
            { "introduced": "1.0.0" }, { "fixed": "1.5.0" }, { "introduced": "2.0.0" }, { "last_affected": "2.3.0" }
        ]),
    );
    for (version, expected) in [
        ("0.9.9", false),
        ("1.0.0", true),
        ("1.4.9", true),
        ("1.5.0-rc.1", true),
        ("1.5.0", false),
        ("2.0.0", true),
        ("2.3.0", true),
        ("2.3.1", false),
        ("1.0.0-rc.1", false),
    ] {
        assert_eq!(one.affects(version), expected, "{version}");
    }
    let open = osv("B", json!([]), "", json!([{ "introduced": "0" }]));
    assert!(open.affects("99.0.0") && open.affects("0.0.0-alpha") && open.affects("not a version"));
    assert_eq!(open.severity, None);
}

#[test]
fn reads_what_github_says_about_the_last_version() {
    let record = json!({ "id": "A", "affected": [{
        "package": { "ecosystem": "npm", "name": "web" },
        "ranges": [{ "type": "SEMVER", "events": [{ "introduced": "0" }] }],
        "database_specific": { "last_known_affected_version_range": "<= 1.2.3" },
    }] });
    let one = Advisory::from_osv(&record).remove(0).2;
    assert_eq!(one.ranges[0].until, Until::Last("1.2.3".into()));
    assert!(one.affects("1.2.3") && !one.affects("1.2.4"));
}

/// GHSA-93m4-6634-74q7: the hole was in 4.5.3 and later, not in 5.0.0, and only 5.4.21 fixes it.
#[test]
fn a_hole_can_end_before_the_version_with_the_fix() {
    let record = json!({ "id": "A", "affected": [{
        "package": { "ecosystem": "npm", "name": "web" },
        "ranges": [{ "type": "SEMVER", "events": [{ "introduced": "4.5.3" }, { "fixed": "5.4.21" }] }],
        "database_specific": { "last_known_affected_version_range": "< 5.0.0" },
    }] });
    let one = Advisory::from_osv(&record).remove(0).2;
    assert!(one.affects("4.6.0") && !one.affects("5.0.0"));
    assert_eq!(updates("4.6.0", &[one])[0].to, "5.4.21");
}

/// GHSA-6g7w-8wpp-frhj names a version as `0.20`.
#[test]
fn short_versions_in_lists_count() {
    let record = json!({ "id": "A", "affected": [{ "package": { "ecosystem": "crates.io", "name": "a" }, "versions": ["0.20"] }] });
    let one = Advisory::from_osv(&record).remove(0).2;
    assert!(one.affects("0.20.0") && !one.affects("0.20.1"));
}

#[test]
fn withdrawn_and_other_languages_are_left_out() {
    assert!(Advisory::from_osv(&json!({ "id": "A", "withdrawn": "2026-01-01T00:00:00Z", "affected": [{ "package": { "ecosystem": "npm", "name": "a" } }] })).is_empty());
    assert!(
        Advisory::from_osv(&json!({ "id": "A", "affected": [{ "package": { "ecosystem": "PyPI", "name": "a" } }] }))
            .is_empty()
    );
    assert!(Advisory::from_osv(&json!([1, "x", null])).is_empty());
}

#[test]
fn the_same_hole_counts_once() {
    let fixed = json!([{ "introduced": "0" }, { "fixed": "2.0.0" }]);
    let list = [
        osv("GHSA-1", json!(["CVE-1"]), "MODERATE", fixed.clone()),
        osv("GHSA-3", json!(["CVE-3"]), "LOW", fixed.clone()),
        osv("RUSTSEC-2", json!(["CVE-2"]), "", fixed.clone()),
        // This one ties the first and the third together.
        osv("OTHER-1", json!(["CVE-1", "CVE-2"]), "CRITICAL", fixed),
    ];
    let found = issues("1.0.0", &list);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].ids, ["GHSA-1", "OTHER-1", "RUSTSEC-2"]);
    assert_eq!(found[0].severity, Some(Severity::Critical));
}

#[test]
fn takes_the_smallest_update_that_solves_everything() {
    let list = [
        osv(
            "A",
            json!([]),
            "HIGH",
            json!([{ "introduced": "0" }, { "fixed": "1.2.0" }]),
        ),
        osv(
            "B",
            json!([]),
            "HIGH",
            json!([{ "introduced": "1.0.0" }, { "fixed": "1.4.0" }, { "introduced": "2.0.0" }, { "fixed": "2.1.0" }]),
        ),
        osv(
            "C",
            json!([]),
            "LOW",
            json!([{ "introduced": "1.0.0" }, { "fixed": "2.0.0-beta.1" }]),
        ),
    ];
    let steps = |version, list: &[Advisory]| -> Vec<_> {
        updates(version, list)
            .into_iter()
            .map(|one| (one.to, one.solves, one.large))
            .collect()
    };
    assert_eq!(
        steps("1.1.0", &list),
        [("2.1.0".to_string(), 3, true), ("1.4.0".to_string(), 2, false)]
    );
    // Without the last one, there is no need to go that far.
    assert_eq!(steps("1.1.0", &list[..2]), [("1.4.0".to_string(), 2, false)]);
    assert_eq!(steps("3.0.0", &list), []);
}

#[test]
fn the_place_decides_how_much_it_matters() {
    let mut one = osv(
        "A",
        json!([]),
        "HIGH",
        json!([{ "introduced": "0" }, { "fixed": "2.0.0" }]),
    );
    let of = |one: &Advisory, place| level(&issues("1.0.0", std::slice::from_ref(one))[0], place).0;
    assert_eq!(of(&one, Place::Shipped), Level::PlanIt);
    assert_eq!(of(&one, Place::Dev), Level::KnowAboutIt);
    one.exploited = true;
    assert_eq!(of(&one, Place::Shipped), Level::ActNow);
    assert_eq!(of(&one, Place::Dev), Level::PlanIt);
    assert_eq!(of(&one, Place::Cache), Level::KnowAboutIt);
    one.kind = Kind::Harmful;
    assert_eq!(of(&one, Place::Cache), Level::ActNow);
}
