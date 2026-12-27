//! Runs `rivvet fix` with a stand-in for npm, which also does things that it should not.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};

const MANIFEST: &str = "{\n  \"dependencies\": { \"web\":  \"^1.0.0\", \"middle\": \"1.0.0\" }\n}\n";

struct Place(PathBuf);

impl Place {
    /// `npm` is a shell script. It runs in the project, and can take a lock file from `$HOME`.
    fn new(name: &str, npm: &str) -> Place {
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("fix_{name}"));
        let _ = fs::remove_dir_all(&path);
        let place = Place(path);
        place.write("data/state.json", r#"{ "format": 2, "asked": 1, "marks": {} }"#);
        place.write("data/used.json", "[]");
        place.write("data/crates.io.txt", "");
        let advisory = |id: &str, kind: &str, fix: &str| {
            format!(
                r#"{{"id":"{id}","kind":"{kind}","summary":"About {id}","severity":"high","ranges":[{{"from":"0","until":{{"before":"{fix}"}},"fix":"{fix}"}}]}}"#
            )
        };
        let lines = [
            format!(
                "web\t[{},{}]\n",
                advisory("1", "hole", "1.5.0"),
                advisory("2", "hole", "2.0.0")
            ),
            format!("deep\t[{}]\n", advisory("3", "hole", "1.1.0")),
            format!("bad\t[{}]\n", advisory("4", "harmful", "9.0.0")),
        ];
        place.write("data/npm.txt", &lines.concat());
        place.write("app/package.json", MANIFEST);
        place.write("app/package-lock.json", &lock("1.0.0", "1.0.0", ""));
        place.write(
            "bin/npm",
            &format!("#!/bin/sh\necho \"$@\" >> \"$HOME/asked\"\n{npm}\n"),
        );
        fs::set_permissions(place.0.join("bin/npm"), fs::Permissions::from_mode(0o755)).unwrap();
        place
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn read(&self, path: &str) -> String {
        fs::read_to_string(self.0.join(path)).unwrap_or_default()
    }

    fn fix(&self, words: &[&str]) -> (Option<i32>, String) {
        let path = format!("{}:/usr/bin:/bin", self.0.join("bin").display());
        let output = Command::new(env!("CARGO_BIN_EXE_rivvet"))
            .args(["fix", "--offline"])
            .args(words)
            .arg(self.0.join("app"))
            .env("RIVVET_DATA", self.0.join("data"))
            .env("HOME", &self.0)
            .env("PATH", path)
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = String::from_utf8(output.stdout).unwrap() + &String::from_utf8(output.stderr).unwrap();
        (output.status.code(), text)
    }

    fn is_as_it_was(&self) -> bool {
        self.read("app/package.json") == MANIFEST && self.read("app/package-lock.json") == lock("1.0.0", "1.0.0", "")
    }
}

fn lock(web: &str, deep: &str, more: &str) -> String {
    format!(
        r#"{{ "lockfileVersion": 3, "packages": {{
    "": {{ "dependencies": {{ "web": "1", "middle": "1" }} }},
    "node_modules/web": {{ "version": "{web}" }},
    "node_modules/middle": {{ "version": "1.0.0", "dependencies": {{ "deep": "1" }} }},{more}
    "node_modules/deep": {{ "version": "{deep}" }}
}} }}"#
    )
}

#[test]
fn asks_first() {
    let place = Place::new("asks_first", "exit 1");
    let (code, text) = place.fix(&[]);
    assert_eq!(code, Some(2), "{text}");
    assert!(
        text.contains("web 1.0.0 to 1.5.0") && text.contains("deep 1.0.0 to 1.1.0, through middle"),
        "{text}"
    );
    assert!(text.contains("nothing is changed"), "{text}");
    assert!(place.is_as_it_was() && place.read("asked").is_empty());
}

#[test]
fn closes_what_it_can_and_says_what_is_left() {
    let place = Place::new(
        "closes",
        "if [ \"$1\" = install ]; then cp \"$HOME/one\" package-lock.json; else cp \"$HOME/two\" package-lock.json; fi",
    );
    place.write("one", &lock("1.5.0", "1.1.0", ""));
    place.write("two", &lock("1.0.0", "1.1.0", ""));
    let (code, text) = place.fix(&["--yes"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("web 1.0.0: now 1.5.0") && text.contains("deep 1.0.0: now 1.1.0"),
        "{text}"
    );
    assert!(text.contains("Not all of it. 1.5.0: a large step to 2.0.0"), "{text}");
    assert!(text.contains("Solved 1 of 2 packages"), "{text}");
    assert_eq!(place.read("app/package.json"), MANIFEST.replace("^1.0.0", "^1.5.0"));
    let asked = place.read("asked");
    assert!(asked.lines().all(|line| line.contains("--ignore-scripts")), "{asked}");
}

#[test]
fn takes_a_large_step_only_when_asked() {
    let place = Place::new("large", "cp \"$HOME/one\" package-lock.json");
    place.write("one", &lock("2.0.0", "1.0.0", ""));
    let (code, text) = place.fix(&["--yes", "--large", "--only", "web"]);
    assert_eq!(code, Some(0), "{text}");
    assert_eq!(place.read("app/package.json"), MANIFEST.replace("^1.0.0", "^2.0.0"));
}

/// An update that closes one hole and brings something worse is no help.
#[test]
fn takes_back_what_makes_it_worse() {
    let place = Place::new("worse", "cp \"$HOME/one\" package-lock.json");
    let bad = r#" "node_modules/bad": { "version": "1.0.0" },"#;
    place.write("one", &lock("1.5.0", "1.1.0", bad));
    let (code, text) = place.fix(&["--yes"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("The update brings something else that is wrong: 4"),
        "{text}"
    );
    assert!(
        text.contains("The project is as it was") && place.is_as_it_was(),
        "{text}"
    );
}

#[test]
fn takes_back_what_fails() {
    for (name, npm, why) in [
        (
            "fails",
            "echo x > package-lock.json; echo 'npm error code \u{1b}[31mE401' >&2; exit 1",
            "npm said: npm error code ?[31mE401",
        ),
        ("nothing", "exit 0", "npm did not change the lock file"),
        ("broken", "echo '{' > package-lock.json", "I cannot read"),
        ("gone", "rm -f package-lock.json", "took the lock file away"),
    ] {
        let place = Place::new(name, npm);
        let (code, text) = place.fix(&["--yes", "--only", "web"]);
        assert_eq!(code, Some(1), "{name}: {text}");
        assert!(text.contains(why), "{name}: {text}");
        assert!(place.is_as_it_was(), "{name}: {text}");
    }
}

/// For a package that comes with another one, what the project asks for stays the same.
#[test]
fn does_not_let_npm_change_more() {
    let place = Place::new("more", "cp \"$HOME/one\" package-lock.json; echo '{}' > package.json");
    place.write("one", &lock("1.0.0", "1.1.0", ""));
    let (code, text) = place.fix(&["--yes", "--only", "deep"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(text.contains("npm wanted to change package.json as well"), "{text}");
    assert!(place.is_as_it_was());
}
