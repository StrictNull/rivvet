//! Runs the real program on a small project, with advisories of our own.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = fs::remove_dir_all(&path);
        let place = Place(path);
        place.write("data/state.json", r#"{ "format": 2, "asked": 1, "marks": {} }"#);
        place.write("data/used.json", r#"["CVE-1"]"#);
        place.write("data/crates.io.txt", "");
        let advisory = |id: &str, kind: &str, fix: &str| {
            format!(
                r#"{{"id":"{id}","aliases":["CVE-{id}"],"kind":"{kind}","summary":"About {id}","severity":"high","ranges":[{{"from":"0","until":{{"before":"{fix}"}},"fix":"{fix}"}}]}}"#
            )
        };
        let lines = [
            format!("web\t[{}]\n", advisory("1", "hole", "1.5.0")),
            format!("old\t[{}]\n", advisory("2", "hole", "2.0.0")),
            format!("bad\t[{}]\n", advisory("3", "harmful", "9.0.0")),
        ];
        place.write("data/npm.txt", &lines.concat());
        place
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn run(&self, words: &[&str]) -> (Option<i32>, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lockline"));
        command
            .args(words)
            .arg(self.0.join("app"))
            .arg("--offline")
            .env("LOCKLINE_DATA", self.0.join("data"));
        let Output { status, stdout, stderr } = command.output().unwrap();
        (
            status.code(),
            String::from_utf8(stdout).unwrap() + &String::from_utf8(stderr).unwrap(),
        )
    }
}

const LOCK: &str = r#"{ "lockfileVersion": 3, "packages": {
    "": { "dependencies": { "web": "1" } },
    "node_modules/web": { "version": "VERSION" }
} }"#;

#[test]
fn says_what_to_do() {
    let place = Place::new("says_what_to_do");
    place.write("app/package-lock.json", &LOCK.replace("VERSION", "1.0.0"));
    let (code, text) = place.run(&["check"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("Act now: 1 package") && text.contains("1.0.0: update to 1.5.0, which solves 1 issue"),
        "{text}"
    );

    place.write("app/package-lock.json", &LOCK.replace("VERSION", "1.5.0"));
    let (code, text) = place.run(&["check"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains("No known issue"), "{text}");
}

/// The folder can hold something else than the lock file says, and a harmful package counts wherever it lies.
#[test]
fn looks_at_what_is_installed() {
    let place = Place::new("looks_at_what_is_installed");
    place.write("app/package-lock.json", &LOCK.replace("VERSION", "1.5.0"));
    place.write(
        "app/node_modules/old/package.json",
        r#"{ "name": "old", "version": "1.0.0" }"#,
    );
    place.write(
        "app/node_modules/web/node_modules/bad/package.json",
        r#"{ "name": "bad", "version": "1.0.0" }"#,
    );
    let (code, text) = place.run(&["check", "--all"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("1.0.0: remove it, and replace the keys it could read"),
        "{text}"
    );
    assert!(
        text.contains("It is installed, but the lock file does not ask for it"),
        "{text}"
    );
    assert!(place.run(&["why", "bad"]).1.contains("Installing again removes it"));
}

/// A project can come from anybody. It must not be able to lead us out of its folder or write to the terminal.
#[cfg(unix)]
#[test]
fn does_not_trust_the_project() {
    let place = Place::new("does_not_trust_the_project");
    place.write(
        "outside/node_modules/bad/package.json",
        r#"{ "name": "bad", "version": "1.0.0" }"#,
    );
    place.write("app/a\u{1b}[2J/package-lock.json", &LOCK.replace("VERSION", "1.0.0"));
    place.write("app/broken/package-lock.json", "{ \"packages\": \u{1b}]0;x");
    std::os::unix::fs::symlink(place.0.join("outside"), place.0.join("app/link")).unwrap();
    std::os::unix::fs::symlink(place.0.join("app"), place.0.join("app/ring")).unwrap();
    let (_, text) = place.run(&["--all"]);
    assert!(!text.contains('\u{1b}'), "{text:?}");
    assert!(!text.contains("made to do harm"), "{text}");
    assert!(text.contains("I did not read") && text.contains("web"), "{text}");
}
