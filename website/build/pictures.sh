#!/bin/sh
# Draws the app with the made-up company of demo.ts, and saves the pictures in public/app. It needs a Mac and the
# advisories (`rivvet update`). The pictures show only the company, and nothing about the computer that draws them.
set -eu
cd "$(dirname "$0")/.."
site=$PWD
tool=${RIVVET:-$site/../target/release/rivvet}
lists=${RIVVET_LISTS:-$HOME/Library/Caches/rivvet}
work=$(cd "$(mktemp -d)" && pwd -P)
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/home/work" "$work/data" "$work/pictures"
bun build/demo.ts "$work/home/work"
for list in npm.txt crates.io.txt npm.changes.json crates.io.changes.json state.json used.json; do
    cp "$lists/$list" "$work/data/"
done
cargo=$(command -v cargo)
rustup=${RUSTUP_HOME:-$HOME/.rustup} crates=${CARGO_HOME:-$HOME/.cargo}
export HOME="$work/home" RIVVET_DATA="$work/data"
"$tool" watch-round --offline --full
"$tool" "$HOME/work" --offline > "$work/answer.txt"
# A full look also reads the global tools of this computer. They do not belong in the pictures.
bun -e '
const [report, home, answer] = process.argv.slice(1);
const shown = await Bun.file(report).json();
const text = await Bun.file(answer).text();
shown.items = shown.items.filter(({ at }) => at.startsWith(home));
shown.packages = Number(text.match(/^(\d+) package/)[1]);
shown.later = Number(text.match(/Know about it: (\d+)/)?.[1] ?? 0);
await Bun.write(report, JSON.stringify(shown));
' "$work/data/report.json" "$HOME/work" "$work/answer.txt"
RUSTUP_HOME=$rustup CARGO_HOME=$crates RIVVET_PICTURES="$work/pictures" \
    "$cargo" test --quiet --manifest-path ../app/Cargo.toml draws
for look in light dark; do
    for page in "" next; do
        cp "$work/pictures/$look-$page.png" "public/app/${page:-list}-$look.png"
    done
done
cp "$work/pictures/light-settings.png" public/app/settings-light.png
cat "$work/answer.txt"
