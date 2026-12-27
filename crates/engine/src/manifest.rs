//! Changes which version a `package.json` asks for, and leaves every other letter in the file as it is.

use crate::version;
use semver::Version;
use serde::Deserialize;
use serde_json::value::RawValue;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// The text of a manifest that asks for a newer version.
#[derive(Debug, PartialEq, Eq)]
pub struct Raised {
    /// Asks for that version only. A package manager that reads this takes no other one.
    pub exact: String,
    /// The same with the `^` or `~` that was there before.
    pub text: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Sections<'a> {
    #[serde(borrow)]
    dependencies: Option<&'a RawValue>,
    #[serde(borrow)]
    dev_dependencies: Option<&'a RawValue>,
    #[serde(borrow)]
    optional_dependencies: Option<&'a RawValue>,
}

/// Nothing when the manifest does not ask for `from`, or asks in a way that we do not write ourselves, such as `1.x`,
/// `>=1` or `workspace:*`.
pub fn raise(text: &str, name: &str, from: &Version, to: &Version) -> Option<Raised> {
    let sections: Sections = serde_json::from_str(text).ok()?;
    let sections = [
        sections.dependencies,
        sections.dev_dependencies,
        sections.optional_dependencies,
    ];
    let mut places = Vec::new();
    for section in sections.into_iter().flatten() {
        let Ok(asked) = serde_json::from_str::<BTreeMap<String, &RawValue>>(section.get()) else {
            continue;
        };
        let Some(range) = asked.get(name) else { continue };
        let Some(quoted) = range.get().strip_prefix('"').and_then(|rest| rest.strip_suffix('"')) else {
            continue;
        };
        if let Some(sign) = sign(quoted, from) {
            // The section is a part of the text, so the distance between them is the place.
            let start = quoted.as_ptr() as usize - text.as_ptr() as usize;
            places.push((start, start + quoted.len(), sign));
        }
    }
    places.sort_unstable();
    let write = |with_sign: bool| {
        let mut new = String::with_capacity(text.len());
        let mut last = 0;
        for &(start, end, sign) in &places {
            new.push_str(&text[last..start]);
            new.push_str(if with_sign { sign } else { "" });
            new.push_str(&to.to_string());
            last = end;
        }
        new.push_str(&text[last..]);
        new
    };
    (!places.is_empty()).then(|| Raised {
        exact: write(false),
        text: write(true),
    })
}

/// What stands before the version in a range that accepts `version`.
fn sign(range: &str, version: &Version) -> Option<&'static str> {
    let (sign, base) = match range.as_bytes().first()? {
        b'^' => ("^", &range[1..]),
        b'~' => ("~", &range[1..]),
        _ => ("", range),
    };
    let base = Version::parse(base).ok()?;
    let fixed = match sign {
        "" => return (base == *version).then_some(sign),
        "~" => 2,
        // Up to the first number that is not zero.
        _ if base.major > 0 => 1,
        _ if base.minor > 0 => 2,
        _ => 3,
    };
    let numbers = |one: &Version| [one.major, one.minor, one.patch];
    let same = numbers(&base)[..fixed] == numbers(version)[..fixed];
    (same && version::compare(&base, version) != Ordering::Greater).then_some(sign)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raised(text: &str, from: &str, to: &str) -> Option<String> {
        let version = |text: &str| Version::parse(text).unwrap();
        raise(text, "a", &version(from), &version(to)).map(|raised| raised.text)
    }

    #[test]
    fn changes_only_the_version() {
        let text = "{\n\t\"name\": \"a\",\n\t\"scripts\": { \"a\": \"^1.0.0\" },\n\t\"dependencies\": { \"b\":\"^1.0.0\", \"a\" : \"^1.0.0\" },\n\t\"devDependencies\": {\"a\":\"~1.2.0\"}\n}\n";
        let new = raised(text, "1.2.3", "1.2.9").unwrap();
        let expected = text
            .replace("\"a\" : \"^1.0.0\"", "\"a\" : \"^1.2.9\"")
            .replace("~1.2.0", "~1.2.9");
        assert_eq!(new, expected);
        let exact = raise(text, "a", &Version::new(1, 2, 3), &Version::new(1, 2, 9)).unwrap();
        assert_eq!(
            exact.exact,
            expected.replace("^1.2.9", "1.2.9").replace("~1.2.9", "1.2.9")
        );
    }

    #[test]
    fn only_touches_ranges_that_gave_this_version() {
        let ask = |range: &str| format!("{{\"dependencies\":{{\"a\":\"{range}\"}}}}");
        for (range, from) in [
            ("^2.0.0", "1.0.0"),
            ("^0.1.0", "0.2.0"),
            ("^0.0.1", "0.0.2"),
            ("~1.1.0", "1.2.0"),
            ("^1.5.0", "1.4.0"),
            ("1.0.0", "1.0.1"),
            ("1.x", "1.0.0"),
            (">=1.0.0", "1.0.0"),
            ("*", "1.0.0"),
            ("", "1.0.0"),
            ("workspace:*", "1.0.0"),
            ("npm:b@^1.0.0", "1.0.0"),
        ] {
            assert_eq!(raised(&ask(range), from, "9.0.0"), None, "{range}");
        }
        for (range, new) in [("^1.0.0", "^9.0.0"), ("~1.0.0", "~9.0.0"), ("1.0.0", "9.0.0")] {
            assert_eq!(raised(&ask(range), "1.0.0", "9.0.0"), Some(ask(new)));
        }
    }

    #[test]
    fn leaves_what_it_cannot_read() {
        for text in ["", "{", "[]", "{\"dependencies\":[]}", "{\"dependencies\":{\"a\":1}}"] {
            assert_eq!(raised(text, "1.0.0", "2.0.0"), None, "{text}");
        }
    }
}
