use super::gfx::Image;
use super::worker::Job;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

const RETRY_AFTER: Duration = Duration::from_secs(5 * 60);

enum Logo {
    Ready(Image),
    Requested(Instant),
}

/// Team logos, downloaded once, kept on disk, and held in memory only at the size shown.
pub struct Logos {
    folder: PathBuf,
    scale: f32,
    logos: HashMap<String, Logo>,
    /// At double size, for the large game.
    large: HashMap<String, Image>,
    jobs: Sender<Job>,
}

impl Logos {
    pub fn new(folder: PathBuf, jobs: Sender<Job>) -> Logos {
        Logos { folder, scale: 0.0, logos: HashMap::new(), large: HashMap::new(), jobs }
    }

    pub fn clear(&mut self) {
        self.clear_large();
        self.logos.retain(|_, logo| matches!(logo, Logo::Requested(_)));
    }

    /// Makes the logo available to `ready` if possible; otherwise starts fetching it.
    pub fn load(&mut self, url: Option<&str>, scale: f32) {
        let Some(url) = url else { return };
        if scale != self.scale {
            self.clear();
            self.scale = scale;
        }
        match self.logos.get(url) {
            Some(Logo::Ready(_)) => return,
            Some(Logo::Requested(at)) if at.elapsed() < RETRY_AFTER => return,
            _ => {}
        }
        let file = self.file(url);
        let logo = match Image::load_logo(&file, scale) {
            Some(image) => Logo::Ready(image),
            None => {
                let _ = self.jobs.send(Job::Logo { url: url.into(), file });
                Logo::Requested(Instant::now())
            }
        };
        self.logos.insert(url.into(), logo);
    }

    /// At double size. None until `load` has made the file available.
    pub fn large(&mut self, url: Option<&str>) -> Option<&Image> {
        let url = url?;
        self.ready(Some(url))?;
        if !self.large.contains_key(url) {
            let image = Image::load_logo(&self.file(url), self.scale * 2.0)?;
            self.large.insert(url.into(), image);
        }
        self.large.get(url)
    }

    pub fn clear_large(&mut self) {
        self.large.clear();
    }

    pub fn ready(&self, url: Option<&str>) -> Option<&Image> {
        match self.logos.get(url?) {
            Some(Logo::Ready(image)) => Some(image),
            _ => None,
        }
    }

    /// The file has just been written. If it is unusable, wait before asking again.
    pub fn downloaded(&mut self, url: &str) {
        if let Some(image) = Image::load_logo(&self.file(url), self.scale) {
            self.logos.insert(url.into(), Logo::Ready(image));
        }
    }

    /// ".../nba/500-dark/scoreboard/lal.png" becomes "nba-500-dark-scoreboard-lal.png".
    fn file(&self, url: &str) -> PathBuf {
        let mut parts: Vec<&str> = url.rsplit('/').take(4).collect();
        parts.reverse();
        let safe = |c: char| if c.is_ascii_alphanumeric() || ".-".contains(c) { c } else { '_' };
        self.folder.join(parts.join("-").chars().map(safe).collect::<String>())
    }
}
