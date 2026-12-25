//! Comparing versions. npm and Cargo both follow semantic versioning, npm a little less strictly.

use semver::Version;
use std::cmp::Ordering;

/// Reads a version, and forgives what npm forgives: a `v` in front and missing parts, as in `1.2`.
pub fn parse(text: &str) -> Option<Version> {
    let text = text.trim().trim_start_matches(['v', '=']);
    if let Ok(version) = Version::parse(text) {
        return Some(version);
    }
    let end = text.find(['-', '+']).unwrap_or(text.len());
    let (numbers, rest) = text.split_at(end);
    let missing = 3usize.checked_sub(numbers.split('.').count())?;
    Version::parse(&format!("{numbers}{}{rest}", ".0".repeat(missing))).ok()
}

/// Which one is newer. Build details after a `+` do not count.
pub fn compare(a: &Version, b: &Version) -> Ordering {
    a.cmp_precedence(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order(a: &str, b: &str) -> Ordering {
        compare(&parse(a).unwrap(), &parse(b).unwrap())
    }

    #[test]
    fn orders_like_npm() {
        assert_eq!(order("1.10.0", "1.9.0"), Ordering::Greater);
        assert_eq!(order("1.0.0-rc.2", "1.0.0-rc.10"), Ordering::Less);
        assert_eq!(order("1.0.0-rc.1", "1.0.0"), Ordering::Less);
        assert_eq!(order("1.0.0+a", "1.0.0+b"), Ordering::Equal);
        assert_eq!(order("v1.2", "1.2.0"), Ordering::Equal);
        assert_eq!(order("0", "0.0.0"), Ordering::Equal);
    }

    #[test]
    fn says_when_it_cannot_read() {
        for text in ["", "latest", "1.2.3.4", "github:a/b"] {
            assert!(parse(text).is_none(), "{text}");
        }
    }
}
