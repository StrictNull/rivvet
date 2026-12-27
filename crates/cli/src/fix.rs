//! Closes holes in a project. The package manager of the project does the work, with install scripts off, and only on
//! the lock file. After each step we read the lock file again. A step that does not help is taken back.

use crate::data;
use crate::report::{self, Hole, count, plain};
use crate::scan;
use rivvet_engine::check::Update;
use rivvet_engine::{Ecosystem, version};
use std::collections::BTreeMap;
use std::io::{IsTerminal, Write, stdin, stdout};
use std::path::Path;

mod project;
mod tool;
use project::Project;
use tool::Tool;

pub struct Choices<'a> {
    /// Only this package.
    pub only: Option<&'a str>,
    /// Also steps that can change how something works.
    pub large: bool,
    /// Somebody has said yes already.
    pub yes: bool,
    pub offline: bool,
}

/// Whether everything we tried was solved.
pub fn fix(folder: &Path, home: &Path, choices: &Choices) -> Result<bool, String> {
    let scan = scan::locks(folder);
    if scan.projects == 0 {
        return Err("There is no lock file here that I can read, so there is nothing to change".into());
    }
    let data = data::load(&scan, choices.offline)?;
    let answers = report::answers(&scan, &data);
    let report = report::Report::new(&scan, &answers, data.days_old);
    let mut holes: BTreeMap<(&Path, Ecosystem), Vec<Hole>> = BTreeMap::new();
    let wanted = |hole: &Hole| choices.only.is_none_or(|name| name == hole.package.name);
    for hole in report.holes().into_iter().filter(wanted) {
        holes.entry((hole.at, hole.package.ecosystem)).or_default().push(hole);
    }
    if holes.is_empty() {
        println!("There is nothing here that has to be fixed now or planned");
        return Ok(true);
    }
    let mut all = true;
    for ((at, ecosystem), holes) in holes {
        all &= project(folder, at, ecosystem, &holes, home, choices)?;
    }
    Ok(all)
}

fn project(
    folder: &Path,
    at: &Path,
    ecosystem: Ecosystem,
    holes: &[Hole],
    home: &Path,
    choices: &Choices,
) -> Result<bool, String> {
    let (steps, left): (Vec<_>, Vec<_>) = holes
        .iter()
        .map(|hole| (hole, plan(hole, choices.large)))
        .partition(|(_, plan)| plan.is_ok());
    let tool = Tool::of(at, ecosystem);
    say("");
    say(&match &tool {
        Ok(tool) => format!("{}, with {}", report::short(home, at), tool.name()),
        Err(_) => report::short(home, at),
    });
    for (hole, plan) in &steps {
        let to = match plan {
            Ok(Some(to)) => format!("to {to}"),
            _ => "to a version without the hole".into(),
        };
        let through = match hole.way {
            [] | [_] => String::new(),
            way => format!(", through {}", way[..way.len() - 1].join(" > ")),
        };
        say(&format!(
            "  {} {} {to}{through}",
            hole.package.name, hole.package.version
        ));
    }
    if !left.is_empty() {
        say("  Not by itself:");
        for (hole, plan) in &left {
            let why = plan.as_ref().err().map(String::as_str).unwrap_or_default();
            say(&format!("    {} {}: {why}", hole.package.name, hole.package.version));
        }
    }
    if steps.is_empty() {
        return Ok(false);
    }
    let tool = match tool {
        Ok(tool) => tool,
        Err(why) => {
            say(&format!("  {why}"));
            return Ok(false);
        }
    };
    let project = Project::new(folder, at, tool);
    say(&format!(
        "This changes {}. {} does the work{}, and asks its registry for the packages.",
        project.names(home),
        tool.name(),
        if tool == Tool::Cargo {
            ""
        } else {
            " with install scripts off"
        }
    ));
    if !choices.yes && !agreed()? {
        say("Nothing is changed");
        return Ok(false);
    }
    let (mut solved, mut changed) = (0, false);
    let mut now = project.look()?;
    for (hole, plan) in &steps {
        let (name, old) = (&hole.package.name, &hole.package.version);
        // An earlier step can have solved this one too.
        let result = if now.has(name, old) {
            project.solve(hole, plan.as_ref().ok().and_then(Option::as_ref), &now)
        } else {
            Ok(None)
        };
        match result {
            Ok(look) => {
                now = look.unwrap_or(now);
                changed = true;
                let versions = now.versions(name);
                say(&match versions.as_slice() {
                    [] => format!("  {name} {old}: gone, nothing needs it any more"),
                    versions => format!("  {name} {old}: now {}", versions.join(" and ")),
                });
                // An update can solve some of what is wrong, and that is not the same as solved.
                let left: Vec<_> = now.left.iter().filter(|(left, _)| left == name).collect();
                solved += usize::from(left.is_empty());
                for (_, advice) in left {
                    say(&format!("    Not all of it. {advice}"));
                }
            }
            Err(why) => say(&format!("  {name} {old}: not changed. {why}")),
        }
    }
    say(&format!(
        "Solved {solved} of {}. {}",
        count(steps.len(), "package"),
        match (changed, tool) {
            (false, _) => "The project is as it was".into(),
            (_, Tool::Cargo) => "Build and test the project before it goes out".into(),
            _ => format!("Run {} install, and test the project before it goes out", tool.name()),
        }
    ));
    Ok(solved == steps.len() && left.is_empty())
}

/// The version to go to, or nothing when the package that brings it decides. An error says why we do not try.
fn plan(hole: &Hole, large: bool) -> Result<Option<semver::Version>, String> {
    if hole.harmful {
        return Err("remove it by hand, and replace the keys it could read".into());
    }
    if !safe(&hole.package.name) || !hole.way.first().is_none_or(|name| safe(name)) {
        return Err("I do not hand a name like that to another program".into());
    }
    // The first one solves the most.
    let update = hole.updates.iter().find(|update| large || !update.large);
    let read = |update: &Update| version::parse(&update.to);
    match (update.and_then(read), hole.way.len()) {
        (Some(to), _) => Ok(Some(to)),
        (None, 2..) => Ok(None),
        (None, _) => Err(match hole.updates.first() {
            Some(update) => format!("only a large step to {} helps. Take it with --large", update.to),
            None => "no update helps yet".into(),
        }),
    }
}

/// Names come from a file that we do not trust, and one that starts with a dash would be an option.
pub fn safe(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_alphanumeric() || first == '@' || first == '_')
        && name
            .chars()
            .all(|letter| letter.is_ascii_alphanumeric() || "@/._-".contains(letter))
        && !name.contains("..")
}

fn agreed() -> Result<bool, String> {
    if !stdin().is_terminal() {
        return Err("Nobody is here to ask, so nothing is changed. Add --yes to go on without a question".into());
    }
    print!("Go on? [y/N] ");
    let _ = stdout().flush();
    let mut answer = String::new();
    stdin().read_line(&mut answer).map_err(|error| error.to_string())?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
}

fn say(text: &str) {
    let _ = writeln!(stdout(), "{}", plain(text));
}

#[cfg(test)]
mod tests {
    use super::safe;

    #[test]
    fn hands_over_only_names() {
        for name in ["react", "@scope/name", "lodash.merge", "_a", "serde_json"] {
            assert!(safe(name), "{name}");
        }
        for name in [
            "",
            "-g",
            "--registry=http://x",
            "../x",
            "a b",
            "a;b",
            "a\nb",
            "file:x",
            "@/../x",
        ] {
            assert!(!safe(name), "{name}");
        }
    }
}
