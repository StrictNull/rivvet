//! Any text as a `package.json` that asks for the package `a`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rivvet_engine::manifest::raise;
use rivvet_engine::version::parse;
use serde_json::Value;

fuzz_target!(|text: &str| {
    let version = |text: &str| parse(text).unwrap();
    let (old, new) = (version("1.2.3"), version("1.3.0"));
    let Some(raised) = raise(text, "a", &old, &new) else {
        return;
    };
    let before: Value = serde_json::from_str(text).unwrap();
    for (text, signs) in [(&raised.exact, &[""][..]), (&raised.text, &["", "^", "~"][..])] {
        let mut after: Value = serde_json::from_str(text).unwrap();
        let mut changed = 0;
        for section in ["dependencies", "devDependencies", "optionalDependencies"] {
            if after[section]["a"] != before[section]["a"] {
                let asked = after[section]["a"].as_str().unwrap();
                assert!(signs.iter().any(|sign| *asked == format!("{sign}1.3.0")));
                after[section]["a"] = before[section]["a"].clone();
                changed += 1;
            }
        }
        // Nothing else is different.
        assert!(changed > 0 && after == before);
    }
});
