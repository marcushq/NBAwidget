//! The one background thread. It does everything slow, so the screen never waits: network
//! requests and slow questions to the system.

use crate::app::Event;
use crate::platform::http::Client;
use crate::platform::shell::Poster;
use crate::platform::util::unix_now;
use nbacore::details::{self, Details};
use nbacore::espn::{self, Scoreboard};
use nbacore::game::Game;
use nbacore::schedule;
use nbacore::standings::{self, Standings};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

pub enum Job {
    Refresh,
    Day(u32),
    Standings,
    /// The next game of the team with this abbreviation.
    Next(String),
    /// The box score and plays of a game.
    Details { id: String, away: String, home: String },
    #[cfg(windows)]
    Run(Box<dyn FnOnce() + Send>),
    Logo { url: String, file: PathBuf },
}

pub type Scores = Result<Scoreboard, String>;
pub type Day = (u32, Scores);
/// With the id of the game.
pub type DetailsResult = (String, Result<Details, String>);
/// With the team it was asked for.
pub type Next = (String, Option<Game>);
pub type StandingsResult = Result<Standings, String>;

/// The day on screen. Requests for days that were only clicked past are skipped.
pub static WANTED_DAY: AtomicU32 = AtomicU32::new(0);

pub fn start(poster: Poster) -> Sender<Job> {
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::Builder::new()
        .stack_size(256 * 1024)
        .spawn(move || run(poster, receiver))
        .expect("cannot start the network thread");
    sender
}

fn run(poster: Poster, jobs: Receiver<Job>) {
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
        let changed = || "ESPN đã đổi định dạng".to_string();
        let scoreboard = |url: &str| -> Scores {
            // Lets tests decide the scores; not part of the released program.
            #[cfg(debug_assertions)]
            if let Some(file) = std::env::var_os("NBAWIDGET_SCORES") {
                return espn::parse(&std::fs::read(file).map_err(|e| e.to_string())?).ok_or_else(changed);
            }
            espn::parse(&get(url)?).ok_or_else(changed)
        };
        match job {
            Job::Refresh => {
                let scores = scoreboard(espn::URL);
                let wait = match &scores {
                    Ok(board) => {
                        failures = 0;
                        schedule::after_success(&board.games, unix_now())
                    }
                    Err(_) => {
                        failures += 1;
                        schedule::after_failure(failures)
                    }
                };
                due = Instant::now() + Duration::from_secs(wait);
                poster.post(Event::Scores(scores));
            }
            Job::Day(day) => {
                if WANTED_DAY.load(Relaxed) == day {
                    poster.post(Event::Day((day, scoreboard(&espn::day_url(day)))));
                }
            }
            #[cfg(windows)]
            Job::Run(task) => task(),
            Job::Standings => {
                let result = get(standings::URL).and_then(|body| standings::parse(&body).ok_or_else(changed));
                poster.post(Event::Standings(result));
            }
            Job::Next(team) => {
                if let Ok(body) = get(&espn::team_url(&team)) {
                    poster.post(Event::Next((team, espn::parse_next(&body))));
                }
            }
            Job::Details { id, away, home } => {
                let result = get(&details::url(&id)).and_then(|body| details::parse(&body, &away, &home).ok_or_else(changed));
                poster.post(Event::Details((id, result)));
            }
            Job::Logo { url, file } => {
                // Logos are decoration: on failure the names are enough, and the window asks again later.
                if let Ok(bytes) = get(&url) {
                    if let Some(folder) = file.parent() {
                        let _ = std::fs::create_dir_all(folder);
                    }
                    if std::fs::write(&file, bytes).is_ok() {
                        poster.post(Event::Logo(url));
                    }
                }
            }
        }
    }
}
