//! The package managers, and how to ask each of them for only a new lock file.

use rivvet_engine::Ecosystem;
use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Npm,
    Pnpm,
    Bun,
    Cargo,
}

impl Tool {
    pub fn of(folder: &Path, ecosystem: Ecosystem) -> Result<Tool, &'static str> {
        if ecosystem == Ecosystem::Crates {
            return Ok(Tool::Cargo);
        }
        let has = |name: &str| folder.join(name).is_file();
        let found = [
            (has("package-lock.json") || has("npm-shrinkwrap.json"), Ok(Tool::Npm)),
            (has("pnpm-lock.yaml"), Ok(Tool::Pnpm)),
            (has("bun.lock"), Ok(Tool::Bun)),
            (
                has("bun.lockb") && !has("bun.lock"),
                Err("I cannot change bun.lockb. Bun turns it into bun.lock with: bun install --save-text-lockfile"),
            ),
            (
                has("yarn.lock"),
                Err("I cannot do this for Yarn yet, so change it by hand"),
            ),
        ];
        let mut found = found.into_iter().filter(|(has, _)| *has).map(|(_, tool)| tool);
        match (found.next(), found.next()) {
            (Some(tool), None) => tool,
            (None, _) => Err("I do not find the lock file any more"),
            _ => Err("There are lock files from several package managers here, and I do not know which one counts"),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Tool::Npm => "npm",
            Tool::Pnpm => "pnpm",
            Tool::Bun => "bun",
            Tool::Cargo => "cargo",
        }
    }

    pub fn locks(self) -> &'static [&'static str] {
        match self {
            Tool::Npm => &["package-lock.json", "npm-shrinkwrap.json"],
            Tool::Pnpm => &["pnpm-lock.yaml"],
            Tool::Bun => &["bun.lock"],
            Tool::Cargo => &["Cargo.lock"],
        }
    }

    /// Only for the lock file, and never a script from a package.
    pub fn quietly(self) -> &'static [&'static str] {
        match self {
            Tool::Npm => &["--package-lock-only", "--ignore-scripts", "--no-audit", "--no-fund"],
            Tool::Pnpm | Tool::Bun => &["--lockfile-only", "--ignore-scripts"],
            Tool::Cargo => &[],
        }
    }
}
