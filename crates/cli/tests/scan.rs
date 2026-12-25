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

    /// In the project.
    fn run(&self, words: &[&str]) -> (Option<i32>, String) {
        let project = self.0.join("app");
        self.run_at(&[words, &[project.to_str().unwrap()]].concat())
    }

    /// In everything below the home folder, which is a made-up one.
    fn run_at(&self, words: &[&str]) -> (Option<i32>, String) {
        let mut command = Command::new(env!("CARGO_BIN_EXE_lockline"));
        command
            .args(words)
            .arg("--offline")
            .env("LOCKLINE_DATA", self.0.join("data"))
            .env("HOME", &self.0);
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

/// The newer Yarn keeps archives, and the first one keeps folders.
#[cfg(unix)]
#[test]
fn reads_the_caches_of_yarn() {
    let place = Place::new("reads_the_caches_of_yarn");
    place.write(
        ".cache/yarn/v6/npm-old-1.0.0-abc-integrity/node_modules/old/package.json",
        r#"{ "name": "old", "version": "1.0.0" }"#,
    );
    let cache = place.0.join(".yarn/berry/cache");
    fs::create_dir_all(&cache).unwrap();
    let file = fs::File::create(cache.join("@a-b-c-npm-1.0.0-rc.1-0123456789-10c0.zip")).unwrap();
    let mut archive = zip::ZipWriter::new(file);
    archive
        .start_file(
            "node_modules/@a/b-c/package.json",
            zip::write::SimpleFileOptions::default(),
        )
        .unwrap();
    archive.finish().unwrap();
    let (_, text) = place.run_at(&["why", "old"]);
    assert!(text.contains("old 1.0.0 in ~/.cache/yarn"), "{text}");
    let (_, text) = place.run_at(&["why", "@a/b-c"]);
    assert!(text.contains("@a/b-c 1.0.0-rc.1 in ~/.yarn/berry/cache"), "{text}");
}

#[cfg(unix)]
#[test]
fn says_when_a_crate_is_withdrawn() {
    let place = Place::new("says_when_a_crate_is_withdrawn");
    let index = "\u{3}\u{2}\0\0\0etag: \"x\"\01.0.0\0{\"name\":\"Some_crate\",\"vers\":\"1.0.0\",\"yanked\":true}\01.0.1\0{\"name\":\"Some_crate\",\"vers\":\"1.0.1\",\"yanked\":false}\0";
    place.write(
        ".cargo/registry/index/index.crates.io-abc/.cache/so/me/some_crate",
        index,
    );
    let lock = |version: &str| {
        format!(
            "[[package]]\nname = \"Some_crate\"\nversion = \"{version}\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n\n[[package]]\nname = \"../../../x\"\nversion = \"1.0.0\"\nsource = \"registry+https://github.com/rust-lang/crates.io-index\"\n"
        )
    };
    place.write("app/Cargo.lock", &lock("1.0.0"));
    let (_, text) = place.run(&["--all"]);
    assert!(text.contains("Its makers have withdrawn this version"), "{text}");
    place.write("app/Cargo.lock", &lock("1.0.1"));
    let (_, text) = place.run(&["--all"]);
    assert!(!text.contains("withdrawn"), "{text}");
}

/// Each thing is told once, and again when it has been away and comes back.
#[test]
fn tells_once() {
    let place = Place::new("tells_once");
    place.write("app/package-lock.json", &LOCK.replace("VERSION", "1.0.0"));
    let app = place.0.join("app");
    let app = app.to_str().unwrap();
    let round = |words: &[&str]| {
        let (code, text) = place.run_at(&[&["watch-round"], words].concat());
        assert_eq!(code, Some(0), "{text}");
        text
    };
    // The first time there is one line, however much there is.
    let text = round(&["--full"]);
    assert!(
        text.starts_with("Lockline is watching: 1 package to look at now"),
        "{text}"
    );
    assert_eq!(round(&["--full"]), "");
    assert_eq!(round(&[app]), "");

    place.write("app/package-lock.json", &LOCK.replace("VERSION", "1.5.0"));
    assert_eq!(round(&[app]), "");
    place.write("app/package-lock.json", &LOCK.replace("VERSION", "1.0.0"));
    let text = round(&[app]);
    assert!(
        text.starts_with("Act now: web: About 1. In ~/app: update to 1.5.0"),
        "{text}"
    );
    assert_eq!(round(&[app]), "");
    let (_, text) = place.run_at(&["watch", "status"]);
    assert!(
        text.contains("not watching") && text.contains("Needs you now: 1 package."),
        "{text}"
    );
}

/// A new advisory only starts a scan when it is about a package that is here.
#[test]
fn compares_new_advisories() {
    let place = Place::new("compares_new_advisories");
    place.write("app/package-lock.json", &LOCK.replace("VERSION", "1.5.0"));
    let round = || place.run_at(&["watch-round"]).1;
    assert!(round().contains("Nothing needs you now"));
    let news = |number: u32, name: &str| {
        let state = format!(
            r#"{{ "format": 2, "asked": 1, "marks": {{}}, "news": {{ "number": {number}, "all": 0, "names": [[{number}, "npm", "{name}"]] }} }}"#
        );
        place.write("data/state.json", &state);
    };
    let harmful = r#"{ "MAL-1": { "modified": "2026-12-25T00:00:00Z", "about": [["web", { "id": "MAL-1", "kind": "harmful", "summary": "Takes \u001b[2J keys", "versions": ["1.5.0"] }]] } }"#;
    place.write("data/npm.changes.json", harmful);
    news(1, "other");
    assert_eq!(round(), "");
    news(2, "web");
    let text = round();
    assert!(
        text.starts_with("Act now: web: Takes ?[2J keys. In ~/app: remove it"),
        "{text:?}"
    );
    assert_eq!(round(), "");
    // A changed advisory takes the place of the one in the list.
    place.write(
        "data/npm.changes.json",
        r#"{ "MAL-1": { "modified": "2026-12-26T00:00:00Z", "about": [] } }"#,
    );
    news(3, "web");
    assert_eq!(round(), "");
    assert!(place.run(&["check"]).1.contains("No known issue"));
}

/// A folder that we may not read is not safe, only unseen.
#[cfg(unix)]
#[test]
fn says_which_folders_are_closed() {
    use std::os::unix::fs::PermissionsExt;
    let place = Place::new("says_which_folders_are_closed");
    place.write("closed/package-lock.json", &LOCK.replace("VERSION", "1.0.0"));
    let allow = |mode| fs::set_permissions(place.0.join("closed"), fs::Permissions::from_mode(mode)).unwrap();
    allow(0o000);
    let first = place.run_at(&["watch-round", "--full"]).1;
    let second = place.run_at(&["watch-round", "--full"]).1;
    let status = place.run_at(&["watch", "status"]).1;
    allow(0o755);
    assert!(
        first.contains("I cannot read 1 folder, so nothing there is watched"),
        "{first}"
    );
    assert_eq!(second, "");
    assert!(
        status.contains("Not watched, because I cannot read it") && status.contains("closed"),
        "{status}"
    );
    let text = place.run_at(&["watch-round", "--full"]).1;
    assert!(text.starts_with("Act now: web"), "{text}");
}

/// The app only reads this file. A look at one folder must not lose the others.
#[test]
fn writes_what_the_app_shows() {
    let place = Place::new("writes_what_the_app_shows");
    place.write("app/package-lock.json", &LOCK.replace("VERSION", "1.0.0"));
    place.write("other/package-lock.json", &LOCK.replace("VERSION", "1.0.0"));
    let shown = || fs::read_to_string(place.0.join("data/report.json")).unwrap();
    place.run_at(&["watch-round", "--full"]);
    let text = shown();
    assert_eq!(text.matches(r#""level":"act-now""#).count(), 2, "{text}");
    assert!(
        text.contains(r#""advice":"update to 1.5.0, which solves 1 issue""#),
        "{text}"
    );

    let app = place.0.join("app");
    place.write("app/package-lock.json", &LOCK.replace("VERSION", "1.5.0"));
    place.run_at(&["watch-round", app.to_str().unwrap()]);
    let text = shown();
    assert_eq!(text.matches(r#""level":"act-now""#).count(), 1, "{text}");
    assert!(text.contains("app\"") && text.contains("other\""), "{text}");
}
