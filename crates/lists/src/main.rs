//! Makes the signed lists that Lockline reads. It is for whoever serves them, and not a part of Lockline.

use flate2::{Compression, write::GzEncoder};
use lockline_lists::{INDEX, Index, List, hex};
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;
use std::time::{SystemTime, UNIX_EPOCH};

const HELP: &str = "\
lockline-lists key <file>                   makes a new key, and shows the public part
lockline-lists make <data> <out> <key>      signs the lists that lockline update put in <data>

Keep the key secret. Who has it can hide holes from everybody who uses Lockline.";

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = words.iter().map(String::as_str).collect();
    let done = match words.as_slice() {
        ["key", file] => key(Path::new(file)),
        ["make", data, out, key] => make(Path::new(data), Path::new(out), Path::new(key)),
        _ => Err(HELP.into()),
    };
    match done {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn key(file: &Path) -> Result<String, String> {
    let made = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).map_err(|_| "I cannot make a key")?;
    let pair = Ed25519KeyPair::from_pkcs8(made.as_ref()).map_err(|error| error.to_string())?;
    // Never over an old key, and only for the one who made it.
    let mut open = OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
    let written = open.open(file).and_then(|mut file| file.write_all(made.as_ref()));
    written.map_err(|error| format!("I cannot write {}: {error}", file.display()))?;
    Ok(format!(
        "The public part, for KEYS in signed.rs: {}",
        hex(pair.public_key().as_ref())
    ))
}

fn make(data: &Path, out: &Path, key: &Path) -> Result<String, String> {
    let wrong = |path: &Path, error: io::Error| format!("{}: {error}", path.display());
    let key = fs::read(key).map_err(|error| wrong(key, error))?;
    let key = Ed25519KeyPair::from_pkcs8(&key).map_err(|error| format!("The key is damaged: {error}"))?;
    fs::create_dir_all(out).map_err(|error| wrong(out, error))?;
    let made = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut index = Index {
        made,
        ..Index::default()
    };
    let names = [
        "used.json",
        "npm.txt",
        "npm.changes.json",
        "crates.io.txt",
        "crates.io.changes.json",
    ];
    for name in names {
        let path = data.join(name);
        let content = match fs::read(&path) {
            // There are no changes when the list is new.
            Err(error) if error.kind() == io::ErrorKind::NotFound && name.ends_with(".changes.json") => b"{}".to_vec(),
            content => content.map_err(|error| wrong(&path, error))?,
        };
        let list = List::of(&content);
        let packed = out.join(list.file());
        if !packed.exists() {
            let mut packer = GzEncoder::new(Vec::new(), Compression::best());
            let bytes = packer.write_all(&content).and_then(|()| packer.finish());
            bytes
                .and_then(|bytes| fs::write(&packed, bytes))
                .map_err(|error| wrong(&packed, error))?;
        }
        index.lists.insert(name.into(), list);
    }
    // The signed file comes last, so it never points to something that is not there.
    let file = out.join(INDEX);
    fs::write(&file, index.sign(&key)?).map_err(|error| wrong(&file, error))?;
    Ok(format!("Signed {} lists in {}", index.lists.len(), out.display()))
}
