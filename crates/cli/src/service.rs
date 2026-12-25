//! Starts `lockline watch` when somebody signs in: with launchd on a Mac, and with systemd on Linux. It belongs to the
//! user, so it needs no administrator, and it can read no more than the user can.

use crate::data;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const NAME: &str = "dev.strictnull.lockline";

fn file(home: &Path) -> PathBuf {
    if cfg!(target_os = "macos") {
        home.join(format!("Library/LaunchAgents/{NAME}.plist"))
    } else {
        home.join(".config/systemd/user/lockline.service")
    }
}

pub fn is_on(home: &Path) -> bool {
    file(home).exists()
}

pub fn on(home: &Path) -> Result<(), String> {
    let program = std::env::current_exe()
        .and_then(fs::canonicalize)
        .map_err(|error| error.to_string())?;
    let program = program.to_str().ok_or("I cannot use a program with this path")?;
    let log = data::folder()?.join("watch.log");
    let log = log.to_str().ok_or("I cannot use a folder with this path")?;
    let text = if cfg!(target_os = "macos") {
        launchd(program, log)
    } else {
        systemd(program)?
    };
    let file = file(home);
    let wrong = |error: std::io::Error| format!("I cannot write {}: {error}", file.display());
    data::make_private(&data::folder()?).map_err(wrong)?;
    fs::create_dir_all(file.parent().unwrap_or(home)).map_err(wrong)?;
    if is_on(home) {
        // It can be another version of the program, so the old one goes first.
        let _ = stop();
    }
    fs::write(&file, text).map_err(wrong)?;
    start(&file)?;
    println!("Lockline watches from now on, and starts again when you sign in");
    println!("  It runs {program}. If you move that file, turn this on again");
    println!("  The setting is in {}", file.display());
    println!("  Turn it off with lockline watch off");
    Ok(())
}

pub fn off(home: &Path) -> Result<(), String> {
    if !is_on(home) {
        println!("It was not on");
        return Ok(());
    }
    let stopped = stop();
    fs::remove_file(file(home)).map_err(|error| format!("I cannot remove the setting: {error}"))?;
    stopped?;
    println!("Lockline does not watch any more");
    Ok(())
}

fn start(file: &Path) -> Result<(), String> {
    if cfg!(target_os = "macos") {
        run(
            "/bin/launchctl",
            &["bootstrap", &domain()?, &file.display().to_string()],
        )
    } else {
        run("systemctl", &["--user", "daemon-reload"])?;
        run("systemctl", &["--user", "enable", "--now", "lockline.service"])
    }
}

fn stop() -> Result<(), String> {
    if cfg!(target_os = "macos") {
        run("/bin/launchctl", &["bootout", &format!("{}/{NAME}", domain()?)])
    } else {
        run("systemctl", &["--user", "disable", "--now", "lockline.service"])
    }
}

/// What launchd calls the user who is signed in.
fn domain() -> Result<String, String> {
    let output = Command::new("/usr/bin/id")
        .arg("-u")
        .output()
        .map_err(|error| error.to_string())?;
    Ok(format!("gui/{}", String::from_utf8_lossy(&output.stdout).trim()))
}

fn run(program: &str, words: &[&str]) -> Result<(), String> {
    let output = Command::new(program).args(words).output();
    let output = output.map_err(|error| format!("I cannot run {program}: {error}"))?;
    match output.status.success() {
        true => Ok(()),
        false => Err(format!("{program}: {}", String::from_utf8_lossy(&output.stderr).trim())),
    }
}

fn launchd(program: &str, log: &str) -> String {
    let safe = |text: &str| text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let (program, log) = (safe(program), safe(log));
    // KeepAlive starts it again after a crash, but not after somebody has stopped it.
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key><string>{NAME}</string>
	<key>ProgramArguments</key>
	<array><string>{program}</string><string>watch</string><string>--notify</string></array>
	<key>RunAtLoad</key><true/>
	<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
	<key>ThrottleInterval</key><integer>60</integer>
	<key>ProcessType</key><string>Background</string>
	<key>LowPriorityIO</key><true/>
	<key>StandardOutPath</key><string>{log}</string>
	<key>StandardErrorPath</key><string>{log}</string>
</dict>
</plist>
"#
    )
}

fn systemd(program: &str) -> Result<String, String> {
    if program.contains(['"', '\\', '\n']) {
        return Err("I cannot use a program with this path".into());
    }
    // systemd reads both of these as something else than text.
    let program = program.replace('%', "%%").replace('$', "$$");
    Ok(format!(
        r#"[Unit]
Description=Lockline tells you when a package you have becomes a risk

[Service]
ExecStart="{program}" watch --notify
Restart=on-failure
RestartSec=60
Nice=10
IOSchedulingClass=idle
NoNewPrivileges=true

[Install]
WantedBy=default.target
"#
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_cannot_add_settings() {
        let text = launchd("/a & b/<string>x", "/log");
        assert!(text.contains("<string>/a &amp; b/&lt;string&gt;x</string>"), "{text}");
        // The system's own check of the file.
        #[cfg(target_os = "macos")]
        {
            let file = std::env::temp_dir().join(format!("lockline-{}.plist", std::process::id()));
            fs::write(&file, &text).unwrap();
            let checked = run("/usr/bin/plutil", &["-lint", file.to_str().unwrap()]);
            fs::remove_file(&file).unwrap();
            assert_eq!(checked, Ok(()));
        }
        assert!(
            systemd("/a b/100%")
                .unwrap()
                .contains(r#"ExecStart="/a b/100%%" watch"#)
        );
        assert!(systemd("/a\nExecStart=/bad").is_err());
    }
}
