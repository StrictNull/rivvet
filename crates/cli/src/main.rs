mod clean;
mod data;
mod eyes;
mod fix;
mod installed;
mod mcp;
mod progress;
mod report;
mod scan;
mod service;
mod watch;

use std::path::PathBuf;
use std::process::ExitCode;

const HELP: &str = "\
rivvet tells you when a package you have becomes a risk, and what to do about it.

  rivvet [folder]              what to do now. Without a folder: everything in your home folder
  rivvet why <name> [folder]   where a package comes from, and who asked for it
  rivvet fix [folder]          closes holes, and asks first. Without a folder: this one
  rivvet clean [folder]        old caches and forgotten node_modules, with sizes. You pick what goes
  rivvet check [folder]        for CI: fails on \"act now\". Without a folder: this one
  rivvet mcp                   answers agents that ask before they add a package
  rivvet update                gets the newest advisories
  rivvet watch                 stays on, and tells you when something new needs you now
  rivvet watch on|off|status   the same in the background, also after a restart

  --all       also show what is only worth knowing
  --json      the full answer, for other programs
  --offline   use the advisories that are here, and never go online
  --only <name>  with fix: only this package
  --large     with fix: also steps that can change how something works
  --yes       with fix: do not ask
  --notify    with watch: also show alerts on the desktop
  --version

rivvet reads files. It never runs the code it looks at, and it never sends the names of your packages.
With fix, the package manager of the project does the work, and asks its registry as it always does.";

#[derive(Default)]
struct Options {
    words: Vec<String>,
    all: bool,
    json: bool,
    offline: bool,
    notify: bool,
    only: Option<String>,
    large: bool,
    yes: bool,
    /// For the rounds that `watch` starts.
    full: bool,
    news: bool,
}

fn main() -> ExitCode {
    let mut options = Options::default();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--all" => options.all = true,
            "--json" => options.json = true,
            "--offline" => options.offline = true,
            "--notify" => options.notify = true,
            "--large" => options.large = true,
            "--yes" => options.yes = true,
            "--only" => match arguments.next() {
                Some(name) => options.only = Some(name),
                None => return fail("Which package? For example: rivvet fix --only next"),
            },
            "--full" => options.full = true,
            "--news" => options.news = true,
            "--help" | "-h" | "help" => return say(HELP),
            "--version" | "-V" => return say(concat!("rivvet ", env!("CARGO_PKG_VERSION"))),
            flag if flag.starts_with('-') => return fail(&format!("There is no option {flag}. Try rivvet --help")),
            _ => options.words.push(argument),
        }
    }
    run(&options).unwrap_or_else(|error| fail(&error))
}

fn run(options: &Options) -> Result<ExitCode, String> {
    let words: Vec<&str> = options.words.iter().map(String::as_str).collect();
    let (command, rest) = match words.split_first() {
        Some((&word @ ("why" | "check" | "clean" | "fix" | "mcp" | "update" | "watch" | watch::ROUND), rest)) => {
            (word, rest)
        }
        _ => ("", words.as_slice()),
    };
    if command == "update" {
        data::update()?;
        return Ok(ExitCode::SUCCESS);
    }
    let home = std::env::home_dir().ok_or("I cannot find your home folder")?;
    match (command, rest) {
        ("mcp", _) => return mcp::serve(&home, options.offline).map(|()| ExitCode::SUCCESS),
        ("watch", []) => return watch::watch(&home, options).map(|()| ExitCode::SUCCESS),
        ("watch", ["on"]) => return service::on(&home).map(|()| ExitCode::SUCCESS),
        ("watch", ["off"]) => return service::off(&home).map(|()| ExitCode::SUCCESS),
        ("watch", ["status"]) => return watch::status(&home).map(|()| ExitCode::SUCCESS),
        ("watch", _) => return Err("I know rivvet watch, and on, off or status after it".into()),
        (watch::ROUND, folders) => return watch::round(&home, folders, options).map(|()| ExitCode::SUCCESS),
        _ => {}
    }
    let (name, folder) = match (command, rest) {
        ("why", [name]) => (Some(*name), None),
        ("why", [name, folder]) => (Some(*name), Some(*folder)),
        ("why", _) => return Err("Which package? For example: rivvet why react".into()),
        ("check" | "fix", []) => (None, Some(".")),
        (_, []) => (None, None),
        (_, [folder]) => (None, Some(*folder)),
        _ => return Err("One folder at a time. Try rivvet --help".into()),
    };
    let open = |folder: &str| {
        let path = PathBuf::from(folder).canonicalize();
        path.map_err(|error| format!("I cannot open {folder}: {error}"))
    };
    if command == "clean" {
        let folder = folder.map(open).transpose()?;
        clean::clean(folder.as_deref(), &home)?;
        return Ok(ExitCode::SUCCESS);
    }
    if let ("fix", Some(folder)) = (command, folder) {
        let choices = fix::Choices {
            only: options.only.as_deref(),
            large: options.large,
            yes: options.yes,
            offline: options.offline,
        };
        let solved = fix::fix(&open(folder)?, &home, &choices)?;
        return Ok(if solved { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    let mut scan = match folder {
        Some(folder) => scan::folder(&open(folder)?),
        None => scan::computer(&home),
    };
    if let Some(name) = name {
        report::why(&scan, name, &home);
        return Ok(ExitCode::SUCCESS);
    }
    scan.mark_withdrawn(&home);
    let data = data::load(&scan, options.offline)?;
    let answers = report::answers(&scan, &data);
    let report = report::Report::new(&scan, &answers, data.days_old);
    if options.json {
        report.json();
    } else {
        report.print(&home, options.all);
    }
    Ok(if command == "check" && report.acts_now() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

fn say(text: &str) -> ExitCode {
    println!("{text}");
    ExitCode::SUCCESS
}

fn fail(text: &str) -> ExitCode {
    eprintln!("{text}");
    ExitCode::from(2)
}
