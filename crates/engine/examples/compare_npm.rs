//! Compares what we say is only for development with the marks that npm writes itself:
//! cargo run --example compare_npm -- path/to/package-lock.json
use lockline_engine::lock::{Kind, read};

fn main() {
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path).unwrap();
        let lock: serde_json::Value = serde_json::from_str(&text).unwrap();
        let graph = read(Kind::Npm, &text, &[]).unwrap();
        // The entries come in the same order as ours: sorted by path, without links and unknown ones.
        let packages: std::collections::BTreeMap<_, _> = lock["packages"].as_object().unwrap().iter().collect();
        let known = |one: &serde_json::Value| {
            one["version"]
                .as_str()
                .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        };
        let theirs = packages
            .iter()
            .filter(|(path, one)| path.contains("node_modules/") && one["link"] != true && known(one));
        let theirs: Vec<_> = theirs.map(|(path, one)| (path, one["dev"] == true)).collect();
        assert_eq!(theirs.len(), graph.packages.len());
        let wrong: Vec<_> = theirs
            .iter()
            .zip(graph.dev_only())
            .filter(|((_, npm), ours)| npm != ours)
            .collect();
        println!("{} packages, {} different", theirs.len(), wrong.len());
        for ((path, npm), ours) in wrong.iter().take(8) {
            println!(
                "   {path}: npm says dev {npm}, we say {ours}, {}",
                packages[*path]["devOptional"]
            );
        }
    }
}
