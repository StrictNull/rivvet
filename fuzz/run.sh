#!/bin/sh
# Fuzzes one target for some seconds: fuzz/run.sh locks 60
# It needs only the normal Rust compiler and a C++ compiler. What it learns is kept in fuzz/corpus.
set -eu
cd "$(dirname "$0")"
target=$1
seconds=${2:-60}
machine=$(rustc -vV | sed -n 's/^host: //p')
export RUSTFLAGS="--cfg fuzzing -Cpasses=sancov-module -Cllvm-args=-sanitizer-coverage-level=4 -Cllvm-args=-sanitizer-coverage-inline-8bit-counters -Cllvm-args=-sanitizer-coverage-pc-table -Cllvm-args=-sanitizer-coverage-trace-compares -Cdebug-assertions -Coverflow-checks -Ccodegen-units=1"
cargo build --release --target "$machine" --bin "$target"
mkdir -p "corpus/$target" "artifacts/$target"
exec "target/$machine/release/$target" "corpus/$target" "seeds/$target" -artifact_prefix="artifacts/$target/" \
    -max_total_time="$seconds" -timeout=5 -rss_limit_mb=1024 -max_len=20000 -dict=words.txt -print_final_stats=1
