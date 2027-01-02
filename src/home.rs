//! The game's own folder, with settings, setups and laps in the simulator's formats. Where it has none of its own it
//! reads the simulator's; it never writes there.
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use crate::config::Config;
use crate::crash::Crash;
use crate::demo::Demo;
use crate::files::Files;
use crate::look::worn;
use crate::track::Res;

const FALLS: usize = 60; // recordings of falls it holds on to

#[derive(Clone)]
pub struct Home {
    pub at: PathBuf,
    pub files: Arc<Files>,
}

#[derive(Clone, Debug)]
pub struct SavedRecording {
    pub path: PathBuf,
    pub name: String,
    pub track: String,
    pub bike: String,
    pub reason: String,
    pub duration: f64,
    pub when: SystemTime,
}

/// The game's own folder, where Windows keeps saved games.
pub fn usual() -> PathBuf {
    let games = || PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Saved Games");
    std::env::var_os("MX_RAW_HOME").map(PathBuf::from).unwrap_or_else(|| settled(&games()))
}

/// The folder among the saved games. One from when the game was called Rutline moves there, with all that is in it.
fn settled(games: &Path) -> PathBuf {
    let (new, old) = (games.join("MX Raw"), games.join("Rutline"));
    if !new.exists() && old.is_dir() && std::fs::rename(&old, &new).is_err() { return old; }
    new
}

/// Whether a file or folder can be called that.
fn fits(name: &str) -> bool {
    !name.trim().is_empty() && name.len() < 100 && name.trim() == name && !name.ends_with('.') && !name.chars().any(|c| c.is_control() || "\\/:*?\"<>|".contains(c))
}

/// Settings that say nothing of the rider's help or the blur come from the simulator, or from before there was any.
fn helped(mut c: Config) -> Config {
    for (key, usual) in [("rider_help", "20"), ("motion_blur", "40")] {
        if !c.keys().any(|k| k == key) { c.set(key, usual); }
    }
    if c.text("rider_model") == "MX Raw" { c.set("rider_model", "Man"); } // what he was called when he was the only one
    c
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
        std::fs::read(self.at.join("config")).map_or_else(|_| self.theirs(), |d| helped(Config::parse(&d)))
    }

    /// The simulator's, without its key.
    pub fn theirs(&self) -> Config {
        let data = self.files.read("config").unwrap_or_default();
        let lines = data.split_inclusive(|&b| b == b'\n').filter(|l| !l.starts_with(b"regkey"));
        helped(Config::parse(&lines.collect::<Vec<_>>().concat()))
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

    /// The falls it has kept, the oldest first.
    pub fn crashes(&self) -> Vec<PathBuf> {
        let all = std::fs::read_dir(self.at.join("crashes")).into_iter().flatten().flatten().map(|e| e.path());
        let mut all: Vec<(u32, PathBuf)> = all.filter_map(|p| Some((p.file_name()?.to_str()?.strip_prefix("crash")?.strip_suffix(".crash")?.parse().ok()?, p))).collect();
        all.sort();
        all.into_iter().map(|c| c.1).collect()
    }

    /// Keeps the last seconds before a fall, in place of the oldest when there are many.
    pub fn keep_crash(&self, track: &str, crash: Crash) -> Res<()> {
        let all = self.crashes();
        let last = all.last().and_then(|p| p.file_stem()?.to_str()?.strip_prefix("crash")?.parse::<u32>().ok()).unwrap_or(0);
        self.write(&format!("crashes/crash{:05}.crash", last + 1), &Crash { track: track.into(), ..crash }.write())?;
        all.iter().take((all.len() + 1).saturating_sub(FALLS)).try_for_each(std::fs::remove_file).map_err(|e| e.to_string())
    }

    /// Keeps the ride so far, in place of the one before.
    pub fn keep_ride(&self, track: &str, ride: Crash) -> Res<()> {
        self.write("crashes/last.ride", &Crash { track: track.into(), ..ride }.write())
    }

    pub fn last_ride(&self) -> Option<Crash> {
        Crash::read(&std::fs::read(self.at.join("crashes/last.ride")).ok()?).ok()
    }

    /// The last whole ride and recent falls, newest first, for the Replay Lab.
    pub fn recordings(&self) -> Vec<SavedRecording> {
        let mut paths = vec![self.at.join("crashes/last.ride")];
        paths.extend(self.crashes().into_iter().rev());
        paths.into_iter().filter_map(|path| {
            let data = std::fs::read(&path).ok()?;
            let recording = Crash::read(&data).ok()?;
            let when = path.metadata().ok()?.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            let duration = recording.duration();
            Some(SavedRecording {
                name: path.file_name()?.to_string_lossy().into_owned(),
                path,
                track: recording.track,
                bike: recording.bike,
                reason: recording.why.what,
                duration,
                when,
            })
        }).collect()
    }

    /// The quickest completed practice goal for one kind of challenge and track.
    pub fn challenge_best(&self, kind: &str, track: &str) -> Option<f64> {
        let track = track.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
        let path = self.at.join("challenges").join(format!("{kind}-{track}.best"));
        let time = std::fs::read_to_string(path).ok()?.trim().parse::<f64>().ok()?;
        (time.is_finite() && time > 0.0).then_some(time)
    }

    /// Keeps a better completed challenge result for this track.
    pub fn keep_challenge(&self, kind: &str, track: &str, time: f64) -> Res<bool> {
        if !time.is_finite() || time <= 0.0 { return Err("the challenge time is not valid".into()); }
        if self.challenge_best(kind, track).is_some_and(|best| best <= time) { return Ok(false); }
        let track = track.as_bytes().iter().map(|b| format!("{b:02x}")).collect::<String>();
        self.write(&format!("challenges/{kind}-{track}.best"), format!("{time:.6}\n").as_bytes())?;
        Ok(true)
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
