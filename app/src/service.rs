//! Turning on the program that looks, and opening the app at sign-in.

use crate::store::home;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// The terminal tool lies beside this program in the app.
pub fn turn_on() -> Result<(), String> {
    let program = std::env::current_exe()
        .map_err(|error| error.to_string())?
        .with_file_name("lockline");
    let output = Command::new(program)
        .args(["watch", "on"])
        .stdin(Stdio::null())
        .output();
    let output = output.map_err(|error| error.to_string())?;
    match output.status.success() {
        true => Ok(()),
        false => Err(String::from_utf8_lossy(&output.stderr).trim().to_string()),
    }
}

/// Tells the app that nobody has opened it.
pub const AT_SIGN_IN: &str = "--at-sign-in";

fn file() -> PathBuf {
    home().join("Library/LaunchAgents/dev.strictnull.lockline.app.plist")
}

pub fn opens_at_sign_in() -> bool {
    file().exists()
}

/// launchd reads the file at the next sign-in, so nothing starts or stops now.
pub fn open_at_sign_in(on: bool) -> io::Result<()> {
    if !on {
        return fs::remove_file(file());
    }
    let program = std::env::current_exe()?;
    fs::create_dir_all(home().join("Library/LaunchAgents"))?;
    fs::write(file(), agent(&program.display().to_string()))
}

fn agent(program: &str) -> String {
    let program = program.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key><string>dev.strictnull.lockline.app</string>
	<key>ProgramArguments</key><array><string>{program}</string><string>{AT_SIGN_IN}</string></array>
	<key>RunAtLoad</key><true/>
	<key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#
    )
}
