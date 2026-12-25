//! Any bytes as a `bun.lockb`.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lockline_engine::lock::{Kind, read};

fuzz_target!(|file: &[u8]| {
    let Ok(graph) = read(Kind::Lockb, file, &[]) else {
        return;
    };
    assert!(graph.needs.iter().flatten().all(|need| *need < graph.packages.len()));
    assert_eq!(graph.ways().len(), graph.dev_only().len());
});
