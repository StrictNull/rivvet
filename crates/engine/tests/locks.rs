//! Every kind of lock file, about the same small project: it ships `web`, which needs `shared`,
//! and uses `tool` for development, which needs an older `shared` of its own.

use lockline_engine::graph::LONGEST_WAY;
use lockline_engine::lock::{Kind, read};

const MANIFEST: &str =
    r#"{ "name": "app", "dependencies": { "web": "^1.0.0" }, "devDependencies": { "@a/tool": "^2.0.0" } }"#;

fn check(kind: Kind, text: &str, manifests: &[&str]) {
    let manifests: Vec<String> = manifests.iter().map(|text| text.to_string()).collect();
    let graph = read(kind, text, &manifests).unwrap();
    let dev = graph.dev_only();
    let ways = graph.ways();
    let way =
        |package: usize| -> Vec<String> { ways[package].iter().map(|&i| graph.packages[i].name.clone()).collect() };
    let mut found: Vec<_> = graph
        .packages
        .iter()
        .enumerate()
        .map(|(i, one)| (one.name.as_str(), one.version.as_str(), dev[i], way(i).join(" > ")))
        .collect();
    found.sort();
    let expected = [
        ("@a/tool", "2.1.0", true, "@a/tool".to_string()),
        ("shared", "1.0.0", true, "@a/tool > shared".to_string()),
        ("shared", "3.0.0", false, "web > shared".to_string()),
        ("web", "1.2.0", false, "web".to_string()),
    ];
    assert_eq!(found, expected, "{kind:?}");
    assert_eq!(graph.unknown, ["own"], "{kind:?}");
}

#[test]
fn npm_new() {
    check(
        Kind::Npm,
        r#"{ "lockfileVersion": 3, "packages": {
        "": { "name": "app", "dependencies": { "web": "^1.0.0", "own": "github:a/own" }, "devDependencies": { "@a/tool": "^2.0.0" } },
        "node_modules/web": { "version": "1.2.0", "dependencies": { "shared": "^3.0.0" } },
        "node_modules/own": { "version": "git+ssh://git@github.com/a/own.git#abc" },
        "node_modules/shared": { "version": "3.0.0" },
        "node_modules/@a/tool": { "version": "2.1.0", "dev": true, "dependencies": { "shared": "^1.0.0" } },
        "node_modules/@a/tool/node_modules/shared": { "version": "1.0.0", "dev": true }
    } }"#,
        &[],
    );
}

#[test]
fn npm_first() {
    check(
        Kind::Npm,
        r#"{ "lockfileVersion": 1, "requires": true, "dependencies": {
        "web": { "version": "1.2.0", "requires": { "shared": "^3.0.0" } },
        "own": { "version": "github:a/own#abc" },
        "shared": { "version": "3.0.0" },
        "@a/tool": { "version": "2.1.0", "dev": true, "requires": { "shared": "^1.0.0" }, "dependencies": {
            "shared": { "version": "1.0.0", "dev": true } } }
    } }"#,
        &[],
    );
}

#[test]
fn bun() {
    check(
        Kind::Bun,
        r#"{
      "lockfileVersion": 1,
      "workspaces": { "": { "name": "app", "dependencies": { "web": "^1.0.0", "own": "github:a/own", }, "devDependencies": { "@a/tool": "^2.0.0", }, }, },
      "packages": {
        "@a/tool": ["@a/tool@2.1.0", "", { "dependencies": { "shared": "^1.0.0" } }, "sha512-,]=="],
        "own": ["own@github:a/own#abc", {}, "a-own-abc"],
        "shared": ["shared@3.0.0", "", {}, "sha512-x"],
        "web": ["web@1.2.0", "", { "dependencies": { "shared": "^3.0.0" } }, "sha512-x"],
        "@a/tool/shared": ["shared@1.0.0", "", {}, "sha512-x"],
      }
    }"#,
        &[],
    );
}

#[test]
fn pnpm_nine() {
    check(
        Kind::Pnpm,
        "lockfileVersion: '9.0'

importers:

  .:
    dependencies:
      web:
        specifier: ^1.0.0
        version: 1.2.0(shared@3.0.0)
    devDependencies:
      '@a/tool':
        specifier: ^2.0.0
        version: 2.1.0

packages:

  '@a/tool@2.1.0':
    resolution: {integrity: sha512-x}

snapshots:

  '@a/tool@2.1.0':
    dependencies:
      shared: 1.0.0

  own@https://codeload.github.com/a/own/tar.gz/abc: {}

  shared@1.0.0: {}

  shared@3.0.0: {}

  web@1.2.0(shared@3.0.0):
    dependencies:
      shared: 3.0.0
"
        .replace("own@https://codeload.github.com/a/own/tar.gz/abc", "own")
        .as_str(),
        &[],
    );
}

#[test]
fn pnpm_five_and_six() {
    let six = "lockfileVersion: '6.0'

dependencies:
  web:
    specifier: ^1.0.0
    version: 1.2.0(shared@3.0.0)

devDependencies:
  '@a/tool':
    specifier: ^2.0.0
    version: 2.1.0

packages:

  /@a/tool@2.1.0:
    resolution: {integrity: sha512-x}
    dependencies:
      shared: 1.0.0
    dev: true

  /shared@1.0.0:
    dev: true

  /shared@3.0.0:
    dev: false

  /web@1.2.0(shared@3.0.0):
    dependencies:
      shared: 3.0.0
    dev: false

  own:
    dev: false
";
    check(Kind::Pnpm, six, &[]);
    let five = six
        .replace("'6.0'", "5.4")
        .replace("/@a/tool@", "/@a/tool/")
        .replace("/shared@", "/shared/");
    let five = five
        .replace("/web@1.2.0(shared@3.0.0)", "/web/1.2.0_shared@3.0.0")
        .replace("1.2.0(shared@3.0.0)", "1.2.0_shared@3.0.0");
    let five = five
        .replace("    specifier: ^1.0.0\n", "")
        .replace("    specifier: ^2.0.0\n", "");
    check(Kind::Pnpm, &five, &[]);
}

#[test]
fn yarn_first() {
    check(
        Kind::Yarn,
        r#"# yarn lockfile v1


"@a/tool@^2.0.0":
  version "2.1.0"
  resolved "https://registry.yarnpkg.com/@a/tool/-/tool-2.1.0.tgz#abc"
  dependencies:
    shared "^1.0.0"

"own@git+https://github.com/a/own.git":
  version "1.0.0"
  resolved "git+https://github.com/a/own.git#abc"

shared@^1.0.0:
  version "1.0.0"

"shared@>=2 <4", shared@^3.0.0:
  version "3.0.0"

web@^1.0.0:
  version "1.2.0"
  dependencies:
    shared "^3.0.0"
"#,
        &[MANIFEST],
    );
}

#[test]
fn yarn_newer() {
    check(
        Kind::Yarn,
        r#"__metadata:
  version: 8
  cacheKey: 10c0

"@a/tool@npm:^2.0.0":
  version: 2.1.0
  resolution: "@a/tool@npm:2.1.0"
  dependencies:
    shared: "npm:^1.0.0"
  languageName: node

"app@workspace:.":
  version: 0.0.0-use.local
  resolution: "app@workspace:."
  dependencies:
    "@a/tool": "npm:^2.0.0"
    web: "npm:^1.0.0"

"own@git+https://github.com/a/own.git":
  version: 1.0.0
  resolution: "own@git+https://github.com/a/own.git#commit=abc"

"shared@npm:^1.0.0":
  version: 1.0.0
  resolution: "shared@npm:1.0.0"

"shared@npm:^3.0.0, shared@npm:^3.0.1":
  version: 3.0.0
  resolution: "shared@npm:3.0.0"

"web@npm:^1.0.0":
  version: 1.2.0
  resolution: "web@npm:1.2.0"
  dependencies:
    shared: "npm:^3.0.0"
"#,
        &[MANIFEST],
    );
}

#[test]
fn cargo() {
    let manifest = r#"
        [package]
        name = "app"
        [dependencies]
        web = "1"
        [target.'cfg(unix)'.dev-dependencies]
        short = { package = "@a/tool", version = "2" }
    "#;
    check(
        Kind::Cargo,
        r#"
        version = 4
        [[package]]
        name = "@a/tool"
        version = "2.1.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"
        dependencies = ["shared 1.0.0"]
        [[package]]
        name = "app"
        version = "0.1.0"
        dependencies = ["@a/tool", "own", "web"]
        [[package]]
        name = "own"
        version = "1.0.0"
        source = "git+https://github.com/a/own#abc"
        [[package]]
        name = "shared"
        version = "1.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"
        [[package]]
        name = "shared"
        version = "3.0.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"
        [[package]]
        name = "web"
        version = "1.2.0"
        source = "registry+https://github.com/rust-lang/crates.io-index"
        dependencies = ["shared 3.0.0 (registry+https://github.com/rust-lang/crates.io-index)"]
    "#,
        &[manifest],
    );
}

#[test]
fn keeps_what_the_makers_say() {
    let npm = r#"{ "packages": { "node_modules/a": { "version": "1.0.0", "deprecated": "Use b" } } }"#;
    let pnpm =
        "lockfileVersion: '9.0'\npackages:\n  a@1.0.0:\n    deprecated: Use b\nsnapshots:\n  a@1.0.0(c@2.0.0): {}\n";
    for (kind, text) in [(Kind::Npm, npm), (Kind::Pnpm, pnpm)] {
        assert_eq!(read(kind, text, &[]).unwrap().notes[&0], "Use b", "{kind:?}");
    }
}

/// A real file, written by Bun 1.4 for a small project with public packages.
#[test]
fn bun_binary() {
    let graph = read(Kind::Lockb, include_bytes!("bun.lockb"), &[]).unwrap();
    let mut found: Vec<_> = graph
        .packages
        .iter()
        .zip(graph.dev_only())
        .zip(graph.ways())
        .map(|((one, dev), way)| format!("{}@{} {} {dev}", one.name, one.version, way.len()))
        .collect();
    found.sort();
    let expected = [
        "@types/ms@0.7.34 1 true",
        "debug@4.3.4 1 false",
        "lru-cache@6.0.0 2 false",
        "ms@2.1.2 2 false",
        "ms@2.1.3 1 false",
        "react@18.3.0-canary-a870b2d54-20240314 1 true",
        "semver@7.5.4 1 false",
        "use-sync-external-store@1.2.0 1 true",
        "yallist@4.0.0 3 false",
    ];
    assert_eq!(found, expected);

    // Every shorter file, and one with any byte changed, gives an answer or an error.
    let file = include_bytes!("bun.lockb");
    for end in 0..file.len() {
        let _ = read(Kind::Lockb, &file[..end], &[]);
        let mut changed = file.to_vec();
        changed[end] ^= 0xff;
        let _ = read(Kind::Lockb, changed, &[]).map(|graph| graph.ways());
    }
}

/// `@a/web` needs `web`. The two names end the same way, and the first must not be taken for the second.
/// It can also work with `tool`, but does not need it.
#[test]
fn bun_names_that_end_the_same_way() {
    let text = r#"{
      "workspaces": { "": { "dependencies": { "@a/web": "1" }, "devDependencies": { "web": "1", "tool": "1" } } },
      "packages": {
        "@a/web": ["@a/web@1.0.0", "", { "peerDependencies": { "web": "1", "tool": "1" }, "optionalPeers": ["tool"] }, "sha512-x"],
        "tool": ["tool@1.0.0", "", {}, "sha512-x"],
        "web": ["web@1.0.0", "", {}, "sha512-x"],
      }
    }"#;
    let graph = read(Kind::Bun, text, &[]).unwrap();
    let names: Vec<_> = graph
        .packages
        .iter()
        .map(|one| one.name.as_str())
        .zip(graph.dev_only())
        .collect();
    assert_eq!(names, [("@a/web", false), ("tool", true), ("web", false)]);
}

/// A lock file can come from anybody. Broken ones give an error or an empty answer, and never a crash.
#[test]
fn broken_files() {
    let good = [
        r#"{ "packages": { "": { "dependencies": { "a": "1" } }, "node_modules/a": { "version": "1.0.0" } } }"#,
        "lockfileVersion: '9.0'\nimporters:\n  .:\n    dependencies:\n      a:\n        version: 1.0.0\nsnapshots:\n  a@1.0.0: {}\n",
        "\"a@npm:^1\", b@^2:\n  version: 1.0.0\n  resolution: \"a@npm:1.0.0\"\n",
        "[[package]]\nname = \"a\"\nversion = \"1.0.0\"\nsource = \"registry+crates.io\"\n",
        "@",
        "@/",
        "'",
        "\"",
        ":",
        "ø@",
        "{\"packages\":{\"node_modules/\":{\"version\":\"1\"}}}",
        "\u{feff}{}",
        "a:\n\t\tb:\n c",
    ];
    for kind in [Kind::Npm, Kind::Bun, Kind::Pnpm, Kind::Yarn, Kind::Cargo] {
        for text in good {
            for end in (0..=text.len()).filter(|end| text.is_char_boundary(*end)) {
                let _ = read(kind, &text[..end], &[text[end..].to_string()]).map(|graph| graph.dev_only());
                let _ = read(kind, &format!("{}{}", &text[end..], &text[..end]), &[]);
            }
        }
    }
    let deep = (0..5000)
        .map(|depth| format!("{}a:\n", " ".repeat(depth)))
        .collect::<String>();
    let _ = read(Kind::Yarn, &deep, &[]);
    let _ = read(Kind::Npm, &"{\"dependencies\":{\"a\":".repeat(5000), &[]);
}

/// Files that are made to take all the time or memory there is. Each one was a real problem once.
#[test]
fn hostile_files_are_quick() {
    let started = std::time::Instant::now();
    let many = |one: &dyn Fn(usize) -> String, comma: &str| (0..20_000).map(one).collect::<Vec<_>>().join(comma);

    // One long chain. All the ways together would be 200 million steps.
    let chain = many(
        &|i| {
            format!(
                r#""node_modules/p{i}":{{"version":"1.0.0","dependencies":{{"p{}":"1"}}}}"#,
                i + 1
            )
        },
        ",",
    );
    let graph = read(
        Kind::Npm,
        &format!(r#"{{"packages":{{"":{{"dependencies":{{"p0":"1"}}}},{chain}}}}}"#),
        &[],
    )
    .unwrap();
    let ways = graph.ways();
    let last = graph.packages.iter().position(|one| one.name == "p19999").unwrap();
    assert_eq!(
        (ways[last].len(), graph.packages[ways[last][0]].name.as_str()),
        (LONGEST_WAY, "p0")
    );

    // A path of 100,000 folders, and many names to look for from there.
    let needs = many(&|i| format!(r#""q{i}":"1""#), ",");
    let deep = "a/".repeat(100_000);
    let npm = format!(r#"{{"packages":{{"{deep}":{{"dependencies":{{{needs}}}}}}}}}"#);
    assert!(read(Kind::Npm, &npm, &[]).unwrap_err().contains("too long"));
    let bun = format!(r#"{{"packages":{{"{deep}b":["b@1.0.0","",{{"dependencies":{{{needs}}}}}]}}}}"#);
    assert!(read(Kind::Bun, &bun, &[]).unwrap_err().contains("too long"));

    let same = many(
        &|i| {
            format!(
                "[[package]]\nname='p'\nversion='1.0.{i}'\nsource='crates.io'\ndependencies=['p 1.0.{}']",
                i + 1
            )
        },
        "\n",
    );
    assert_eq!(read(Kind::Cargo, &same, &[]).unwrap().packages.len(), 20_000);
    assert!(started.elapsed().as_secs() < 20, "it took {:?}", started.elapsed());
}
