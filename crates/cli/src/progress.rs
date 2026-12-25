//! How far a look at everything has come. The desktop app shows it while somebody waits.

use crate::data;
use lockline_engine::shown::Progress;
use std::fs;
use std::io::{self, Read, Write};
use std::sync::Mutex;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const FILE: &str = "progress.json";
const EVERY: Duration = Duration::from_millis(400);

static NOW: Mutex<Progress> = Mutex::new(Progress::new());

pub fn change(change: impl FnOnce(&mut Progress)) {
    change(&mut NOW.lock().unwrap_or_else(|broken| broken.into_inner()));
}

/// Writes the progress down for as long as it lives.
pub struct Showing {
    stop: Option<Sender<()>>,
    writer: Option<JoinHandle<()>>,
}

pub fn show() -> Result<Showing, String> {
    let file = data::folder()?.join(FILE);
    let (stop, stopped) = channel::<()>();
    let writer = std::thread::spawn(move || {
        let mut before = Progress::new();
        let mut moved = Instant::now();
        loop {
            let mut now = NOW.lock().unwrap_or_else(|broken| broken.into_inner()).clone();
            if now != before {
                moved = Instant::now();
                before = now.clone();
            }
            now.still = moved.elapsed().as_secs();
            // Nobody misses it when this fails, and the scan matters more.
            if let Ok(text) = serde_json::to_vec(&now) {
                let _ = data::replace(&file, |file| file.write_all(&text));
            }
            if stopped.recv_timeout(EVERY) != Err(RecvTimeoutError::Timeout) {
                break;
            }
        }
        let _ = fs::remove_file(&file);
    });
    Ok(Showing {
        stop: Some(stop),
        writer: Some(writer),
    })
}

impl Drop for Showing {
    fn drop(&mut self) {
        self.stop.take();
        if let Some(writer) = self.writer.take() {
            let _ = writer.join();
        }
    }
}

/// Counts what comes through it.
pub struct Counted<R>(pub R);

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let got = self.0.read(buffer)?;
        change(|progress| progress.bytes += got as u64);
        Ok(got)
    }
}
