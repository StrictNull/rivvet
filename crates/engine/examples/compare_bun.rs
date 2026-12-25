//! Compares a `bun.lockb` with what Bun itself reads from it, written with `bun bun.lockb > yarn.lock`:
//! cargo run --example compare_bun -- folder/with/both
use lockline_engine::lock::{Kind, read};
use std::collections::BTreeSet;

fn main() {
    for folder in std::env::args().skip(1) {
        let file = |name: &str| std::fs::read(format!("{folder}/{name}")).unwrap();
        let list = |kind, name| {
            let graph = read(kind, file(name), &[]).unwrap();
            let needs: usize = graph.needs.iter().map(Vec::len).sum();
            let dev = graph.dev_only().iter().filter(|dev| **dev).count();
            println!(
                "{name}: {} packages, {needs} needs, {} asked for, {dev} dev, unknown {:?}",
                graph.packages.len(),
                graph.direct.len(),
                graph.unknown
            );
            graph
                .packages
                .into_iter()
                .map(|one| (one.name, one.version))
                .collect::<BTreeSet<_>>()
        };
        let (ours, buns) = (list(Kind::Lockb, "bun.lockb"), list(Kind::Yarn, "yarn.lock"));
        println!(
            "   only in ours {:?}, only in Bun's {:?}",
            ours.difference(&buns).take(5).collect::<Vec<_>>(),
            buns.difference(&ours).take(5).collect::<Vec<_>>()
        );
    }
}
