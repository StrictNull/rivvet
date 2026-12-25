//! Any text as any kind of lock file. The first letter picks the kind, and a line of `%%%` starts a manifest.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lockline_engine::graph::LONGEST_WAY;
use lockline_engine::lock::{Kind, read};

fuzz_target!(|text: &str| {
    let Some(first) = text.chars().next() else { return };
    let kind = match first {
        'n' => Kind::Npm,
        'b' => Kind::Bun,
        'p' => Kind::Pnpm,
        'y' => Kind::Yarn,
        'c' => Kind::Cargo,
        _ => return,
    };
    let mut parts = text[1..].split("\n%%%\n").map(str::to_string);
    let lock = parts.next().unwrap_or_default();
    let manifests: Vec<String> = parts.collect();
    let Ok(graph) = read(kind, &lock, &manifests) else {
        return;
    };

    let number = graph.packages.len();
    assert_eq!(graph.needs.len(), number);
    assert!(graph.needs.iter().flatten().all(|need| *need < number));
    assert!(graph.direct.iter().all(|direct| direct.package < number));
    let (dev, ways) = (graph.dev_only(), graph.ways());
    assert!(dev.len() == number && ways.len() == number);
    for (package, way) in ways.iter().enumerate() {
        assert_eq!(way.last(), Some(&package));
        assert!(way.len() <= LONGEST_WAY);
        assert!(way.len() == LONGEST_WAY || way.windows(2).all(|step| graph.needs[step[0]].contains(&step[1])));
    }
});
