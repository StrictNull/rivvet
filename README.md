# rivvet

rivvet tells you when a package you have becomes a risk, and what to do about it.

It reads your lock files, `node_modules`, global tools and package caches, and compares every version with the public lists of harmful packages and known holes. Then it sorts what it finds into three levels: act now, plan it, and know about it.

This is the first version. It reads npm, Bun, pnpm, Yarn and Cargo, and runs in the terminal. `rivvet watch` also shows alerts on the desktop.

## Use it

```
rivvet [folder]              what to do now. Without a folder: everything in your home folder
rivvet why <name> [folder]   where a package comes from, and who asked for it
rivvet fix [folder]          closes holes with your package manager, and asks first
rivvet clean [folder]        old caches and forgotten node_modules. You pick what goes
rivvet mcp                   answers agents that ask before they add a package
rivvet check [folder]        for CI: fails on "act now"
rivvet update                gets the newest advisories
rivvet watch                 stays on, and tells you when something new needs you now
rivvet watch on|off|status   the same in the background, also after a restart
```

The first run fetches the lists, about 230 MB, and keeps 40 MB of them. After that it only fetches what has changed, at most once a day, or every 15 minutes with `rivvet watch`.

## The desktop app

`app/scripts/bundle.sh` builds `app/target/rivvet.app` for macOS. It puts a ring in the menu bar that pulses when something needs you now, with a panel that shows what `rivvet watch` has found. It needs rivvet to watch, and has a button to turn that on.

## What it does not do

- It never runs the code it looks at.
- It never sends the names of your packages. It fetches the full lists and compares here. With `rivvet fix`, your package manager asks its registry for the new versions, as it always does.
- It never changes a project without asking. `rivvet fix` lets the package manager change the lock file with install scripts off, reads it again, and puts the files back when a step does not help.
- It does not change projects that use Yarn or `bun.lockb` yet. There it only says what to do.
- It only knows that a crate was withdrawn from crates.io when Cargo has looked at that crate on this computer. Asking crates.io would tell others what you use.
- "No known issue" does not mean safe. It means that nobody has reported one. At the end of each answer, rivvet says what it did not read.

## Build it

It is built and tested with Rust 1.100.

```
cargo build --release
cargo test --workspace
fuzz/run.sh locks 60        # also: lockb, manifest, advisories
```

| Folder | What it is |
|---|---|
| `crates/engine` | Reads lock files, compares versions and decides what comes first. No disk and no network |
| `crates/cli` | The `rivvet` program: finds the files, fetches the lists, shows the answer |
| `crates/lists` | The signed lists: how they look, how to make them and how to check them. Not in use yet |
| `crates/wasm` | The engine as WebAssembly, for the service |
| `app` | The desktop app for macOS. A workspace of its own, so its parts never come into the terminal tool |
| `website` | The website, with its own README |
| `scripts` | Collects the licences of all parts that go into a program |
| `fuzz` | Throws broken files at the readers. Not a part of the program |

## Data

The advisories come from [OSV](https://osv.dev), which gathers the GitHub Advisory Database (CC BY 4.0), the RustSec Advisory Database (CC0) and the OpenSSF list of malicious packages (Apache 2.0). The list of holes that attackers use comes from [CISA](https://www.cisa.gov/known-exploited-vulnerabilities-catalog) (CC0).

## License

MIT
