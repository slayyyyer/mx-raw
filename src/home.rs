//! The game's own folder, with settings, setups and laps in the simulator's formats. Where it has none of its own it
//! reads the simulator's; it never writes there.
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use crate::config::Config;
use crate::demo::Demo;
use crate::files::Files;
use crate::look::worn;
use crate::track::Res;

#[derive(Clone)]
pub struct Home {
    pub at: PathBuf,
    pub files: Arc<Files>,
}

/// Where Windows keeps saved games.
pub fn usual() -> PathBuf {
    std::env::var_os("RUTLINE_HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Saved Games").join("Rutline"))
}

/// Whether a file or folder can be called that.
fn fits(name: &str) -> bool {
    !name.trim().is_empty() && name.len() < 100 && name.trim() == name && !name.ends_with('.') && !name.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
}

impl Home {
    pub fn open(at: PathBuf, files: Arc<Files>) -> Home {
        Home { at, files }
    }

    fn write(&self, name: &str, data: &[u8]) -> Res<()> {
        let to = self.at.join(name);
        let near = to.with_extension("part");
        let put = || {
            std::fs::create_dir_all(to.parent().unwrap())?;
            std::fs::write(&near, data)?;
            std::fs::rename(&near, &to) // so that it is never half written
        };
        put().map_err(|e: std::io::Error| format!("{}: {e}", to.display()))
    }

    /// The settings to play with.
    pub fn config(&self) -> Config {
        std::fs::read(self.at.join("config")).map_or_else(|_| self.theirs(), |d| Config::parse(&d))
    }

    /// The simulator's, without its key.
    pub fn theirs(&self) -> Config {
        let data = self.files.read("config").unwrap_or_default();
        let lines = data.split_inclusive(|&b| b == b'\n').filter(|l| !l.starts_with(b"regkey"));
        Config::parse(&lines.collect::<Vec<_>>().concat())
    }

    pub fn keep(&self, c: &Config) -> Res<()> {
        self.write("config", &c.bytes())
    }

    /// The names of all setups, its own and the simulator's.
    pub fn setups(&self) -> Vec<String> {
        let own = std::fs::read_dir(self.at.join("setups")).into_iter().flatten().flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned());
        let mut all: Vec<String> = own.chain(self.files.names("setups/").iter().filter_map(|n| n.get(7..)).map(Into::into)).filter(|n| fits(n) && !n.ends_with(".part")).collect();
        all.sort_by_key(|n| n.to_lowercase());
        all.dedup();
        all
    }

    pub fn setup(&self, name: &str) -> Option<Config> {
        let own = std::fs::read(self.at.join("setups").join(name)).ok().filter(|_| fits(name));
        own.or_else(|| self.files.read(&format!("setups/{name}"))).map(|d| Config::parse(&d))
    }

    pub fn keep_setup(&self, name: &str, c: &Config) -> Res<()> {
        if !fits(name) {
            return Err("a setup cannot be called that".into());
        }
        self.write(&format!("setups/{name}"), &c.setup().bytes())
    }

    /// The fastest lap kept of a track, whichever game it was ridden in.
    pub fn lap(&self, track: &str) -> Option<Demo> {
        let path = format!("{track}/fastlap.mxdemo");
        let own = std::fs::read(self.at.join(&path)).ok();
        [own, self.files.read(&path)].into_iter().flatten().filter_map(|d| Demo::read(&d)).filter(|d| d.length() > 1.0).min_by(|a, b| a.length().total_cmp(&b.length()))
    }

    /// Keeps a lap as the one to beat, ridden with these settings.
    pub fn keep_lap(&self, track: &str, mut lap: Demo, c: &Config) -> Res<()> {
        if !fits(track) {
            return Err("a track cannot be called that".into());
        }
        lap.sign(track, &worn(&self.files, c), c.num("number").max(0.0) as u32, c.text("name"));
        self.write(&format!("{track}/fastlap.mxdemo"), &lap.write())
    }

    /// How fast a track has been ridden, and when it last was.
    pub fn best(&self, track: &str) -> (Option<f64>, Option<SystemTime>) {
        let path = format!("{track}/fastlap.mxdemo");
        let when = [self.at.join(&path), self.files.own.join(&path)].iter().filter_map(|p| p.metadata().ok()?.modified().ok()).max();
        (when.and_then(|_| self.lap(track)).map(|l| l.length()), when)
    }

    /// Whether the window filled the screen when it was last open.
    pub fn full(&self) -> bool {
        std::fs::read(self.at.join("window")).is_ok_and(|d| d.starts_with(b"full"))
    }

    pub fn keep_full(&self, on: bool) -> Res<()> {
        self.write("window", if on { b"full\n" } else { b"window\n" })
    }

    /// A place for the next screenshot.
    pub fn shot(&self) -> Res<PathBuf> {
        let dir = self.at.join("screenshots");
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        (1..100_000).map(|k| dir.join(format!("shot{k:04}.png"))).find(|p| !p.exists()).ok_or("there is no room for more screenshots".into())
    }
}

#[cfg(test)]
#[path = "tests/home.rs"]
mod tests;
