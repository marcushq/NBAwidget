//! The one background thread. It does all network requests, so the taskbar never waits for them.

use super::app::{WM_APP_LOGO, WM_APP_SCORES};
use super::http::Client;
use nbacore::{espn, game::Game, schedule};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW;

pub enum Job {
    Refresh,
    Logo { url: String, file: PathBuf },
}

pub type Scores = Result<Vec<Game>, String>;

pub fn start(window: HWND) -> Sender<Job> {
    let (sender, receiver) = std::sync::mpsc::channel();
    let window = window as isize;
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || run(window as HWND, receiver))
        .expect("cannot start the network thread");
    sender
}

/// Hands a value to the window, which takes ownership of it.
fn post<T>(window: HWND, message: u32, value: T) {
    let raw = Box::into_raw(Box::new(value));
    unsafe {
        if PostMessageW(window, message, 0, raw as isize) == 0 {
            drop(Box::from_raw(raw));
        }
    }
}

fn run(window: HWND, jobs: Receiver<Job>) {
    let mut client = Client::new();
    let mut failures = 0;
    let mut due = Instant::now();
    loop {
        let job = match jobs.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(job) => job,
            Err(RecvTimeoutError::Timeout) => Job::Refresh,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        if client.is_err() {
            client = Client::new();
        }
        let get = |url: &str| client.as_ref().map_err(Clone::clone)?.get(url);
        match job {
            Job::Refresh => {
                let scores: Scores =
                    get(espn::URL).and_then(|body| espn::parse(&body).ok_or_else(|| "ESPN đã đổi định dạng".into()));
                let wait = match &scores {
                    Ok(games) => {
                        failures = 0;
                        let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
                        schedule::after_success(games, now)
                    }
                    Err(_) => {
                        failures += 1;
                        schedule::after_failure(failures)
                    }
                };
                due = Instant::now() + Duration::from_secs(wait);
                post(window, WM_APP_SCORES, scores);
            }
            Job::Logo { url, file } => {
                // Logos are decoration: on failure the names are enough, and the window asks again later.
                if let Ok(bytes) = get(&url) {
                    if let Some(folder) = file.parent() {
                        let _ = std::fs::create_dir_all(folder);
                    }
                    if std::fs::write(&file, bytes).is_ok() {
                        post(window, WM_APP_LOGO, url);
                    }
                }
            }
        }
    }
}
