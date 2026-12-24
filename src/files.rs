//! Finds files the way the simulator does: loose in the rider's own folder, then in the archives there, then in those
//! of the installed program, the first in the alphabet before the rest. It only ever reads.
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use flate2::read::MultiGzDecoder;
use rayon::prelude::*;

const MOST: u64 = 1 << 31; // bytes one file can have

struct Kept {
    name: String, // as it is written, without .gz
    archive: u32,
    at: u64,
    size: u64,
}

pub struct Files {
    pub own: PathBuf,
    archives: Vec<PathBuf>,
    index: BTreeMap<String, Kept>, // by name in small letters
    folded: OnceLock<BTreeMap<String, String>>, // gear in folders: by its own name in small letters, the whole one
}

/// The rider's own folder and the program's, if the simulator is installed.
pub fn installed() -> Option<(PathBuf, PathBuf)> {
    let own = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("MX Simulator");
    let game = ["ProgramFiles(x86)", "ProgramFiles"].iter().filter_map(|v| std::env::var_os(v)).map(|p| PathBuf::from(p).join("MX Simulator"))
        .find(|p| !archives(p, "saf").is_empty())?;
    own.is_dir().then_some((own, game))
}

/// The archives in a folder, in alphabetical order.
fn archives(dir: &Path, kind: &str) -> Vec<PathBuf> {
    let mut all: Vec<_> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case(kind))).collect();
    all.sort_by_key(|p| p.file_name().unwrap_or_default().to_string_lossy().to_lowercase());
    all
}

/// What an archive holds: a line with the size and name of each file, a line with a dash, then the files one after another.
fn rows(path: &Path) -> Option<Vec<(String, u64, u64)>> {
    let file = std::fs::File::open(path).ok()?;
    let whole = file.metadata().ok()?.len();
    let mut f = BufReader::new(file);
    let (mut rows, mut line) = (Vec::new(), Vec::new());
    loop {
        line.clear();
        if (&mut f).take(4096).read_until(b'\n', &mut line).ok()? == 0 || rows.len() > 1_000_000 {
            return None;
        }
        let text: String = line.iter().map(|&b| b as char).collect();
        let text = text.trim_end_matches(['\r', '\n']);
        if text.trim() == "-" {
            break;
        }
        let (size, name) = text.split_once(' ')?;
        rows.push((name.replace('\\', "/"), size.parse::<u64>().ok()?));
    }
    let mut at = f.stream_position().ok()?;
    Some(rows.into_iter().map_while(|(name, size)| {
        let from = at;
        at = at.checked_add(size)?;
        (from <= whole).then(|| (name, from, size.min(whole - from)))
    }).collect())
}

/// A name with one kind of slash and without what could lead out of the folders. The simulator's own key is not for us.
fn plain(name: &str) -> Option<String> {
    let n = name.trim().trim_start_matches('@').replace('\\', "/");
    let bad = n.is_empty() || n.contains(':') || n.starts_with('/') || n.split('/').any(|p| p == ".." || p.ends_with([' ', '.']));
    (!bad && !n.eq_ignore_ascii_case("regkey")).then_some(n)
}

fn unpacked(data: Vec<u8>) -> Option<Vec<u8>> {
    if data.starts_with(&[0x1f, 0x8b]) {
        let mut out = Vec::new();
        MultiGzDecoder::new(&data[..]).take(MOST).read_to_end(&mut out).ok()?;
        return Some(out);
    }
    Some(data)
}

impl Files {
    pub fn open(own: &Path, game: &Path) -> Files {
        let mut all = archives(own, "saf");
        // engine sounds of the remastered pack, for those who have it
        let packs = archives(&game.join("MXS_REMASTERED_sounds"), "pack");
        all.extend(packs.into_iter().filter(|p| !p.to_string_lossy().ends_with("_clear.pack")));
        all.extend(archives(game, "saf"));
        let lists: Vec<_> = all.par_iter().map(|p| rows(p).unwrap_or_default()).collect();
        let mut index = BTreeMap::new();
        for (k, list) in lists.into_iter().enumerate() {
            // a track packed without its folder goes by the archive's name
            let flat = list.iter().any(|r| r.0.eq_ignore_ascii_case("terrain.hf"));
            let stem = all[k].file_stem().unwrap_or_default().to_string_lossy().into_owned();
            for (name, at, size) in list {
                let name = name.strip_suffix(".gz").map(String::from).unwrap_or(name);
                let name = if flat { format!("{stem}/{name}") } else { name };
                index.entry(name.to_lowercase()).or_insert(Kept { name, archive: k as u32, at, size });
            }
        }
        Files { own: own.into(), archives: all, index, folded: OnceLock::new() }
    }

    fn loose(&self, name: &str) -> Option<PathBuf> {
        [name.to_string(), format!("{name}.gz")].into_iter().map(|n| self.own.join(n)).find(|p| p.is_file())
    }

    pub fn has(&self, name: &str) -> bool {
        plain(name).is_some_and(|n| self.index.contains_key(&n.to_lowercase()) || self.loose(&n).is_some())
    }

    /// The bytes of a file, unpacked. Some are only a line that names another, which is read in its place.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let mut name = plain(name)?;
        for _ in 0..8 {
            let data = unpacked(self.raw(&name)?)?;
            let Some(to) = data.strip_prefix(b"LINK ").filter(|t| t.len() < 1000) else { return Some(data) };
            name = plain(String::from_utf8_lossy(to).lines().next()?)?;
        }
        None
    }

    fn raw(&self, name: &str) -> Option<Vec<u8>> {
        if let Some(p) = self.loose(name) {
            return std::fs::read(p).ok();
        }
        let k = self.index.get(&name.to_lowercase())?;
        let mut f = std::fs::File::open(&self.archives[k.archive as usize]).ok()?;
        f.seek(SeekFrom::Start(k.at)).ok()?;
        let mut out = Vec::with_capacity(k.size.min(MOST) as usize);
        f.take(k.size.min(MOST)).read_to_end(&mut out).ok()?;
        Some(out)
    }

    /// A small text file, whatever letters are in it.
    pub fn text(&self, name: &str) -> String {
        self.read(name).unwrap_or_default().iter().map(|&b| b as char).collect()
    }

    /// Everything in the archives.
    pub fn all(&self) -> impl Iterator<Item = &str> {
        self.index.values().map(|k| k.name.as_str())
    }

    /// Everything beside the rider's own files and in the top of the archives whose name begins so.
    pub fn names(&self, start: &str) -> Vec<String> {
        let low = start.to_lowercase();
        let mut out: BTreeMap<String, String> = self.under(&low).filter(|n| !n[start.len()..].contains('/')).map(|n| (n.to_lowercase(), n.to_string())).collect();
        let (dir, _) = start.rsplit_once('/').unwrap_or(("", start));
        for e in std::fs::read_dir(self.own.join(dir)).into_iter().flatten().flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_file())) {
            let n = e.file_name().to_string_lossy().into_owned();
            let n = n.strip_suffix(".gz").map(String::from).unwrap_or(n);
            let n = if dir.is_empty() { n } else { format!("{dir}/{n}") };
            if n.to_lowercase().starts_with(&low) {
                out.insert(n.to_lowercase(), n);
            }
        }
        out.into_values().collect()
    }

    fn under<'a>(&'a self, low: &'a str) -> impl Iterator<Item = &'a str> {
        self.index.range(low.to_string()..).take_while(move |(k, _)| k.starts_with(low)).map(|(_, k)| k.name.as_str())
    }

    /// Models and pictures of gear, which count wherever a rider put them: what lies in a folder, loose or packed.
    fn folded(&self) -> &BTreeMap<String, String> {
        fn walk(p: PathBuf, deep: usize) -> Vec<PathBuf> {
            let all: Vec<_> = std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| (e.path(), e.file_type().is_ok_and(|t| t.is_dir()))).collect();
            all.into_par_iter().flat_map_iter(|(q, dir)| match (dir, deep) {
                (true, 0) => vec![],
                (true, _) => walk(q, deep - 1),
                _ => vec![q],
            }).collect()
        }
        self.folded.get_or_init(|| {
            let gear = |n: &str| n.contains('/') && n.rsplit('/').next().unwrap().contains('-') && [".jm", ".png", ".png.scram"].iter().any(|e| n.to_lowercase().ends_with(e));
            let mut loose: Vec<String> = walk(self.own.clone(), 3).iter().filter_map(|p| Some(p.strip_prefix(&self.own).ok()?.to_string_lossy().replace('\\', "/"))).collect();
            loose.sort();
            let mut out = BTreeMap::new();
            for n in loose.iter().map(|n| n.as_str()).chain(self.all()).filter(|n| gear(n)) {
                out.entry(n.rsplit('/').next().unwrap().to_lowercase()).or_insert_with(|| n.to_string());
            }
            out
        })
    }

    /// The whole name of a piece of gear, beside the other files or in any folder.
    pub fn gear(&self, name: &str) -> Option<String> {
        if self.has(name) { Some(name.into()) } else { self.folded().get(&name.to_lowercase()).cloned() }
    }

    /// The names of all gear that begin so, wherever it lies.
    pub fn gears(&self, start: &str) -> Vec<String> {
        let low = start.to_lowercase();
        let mut out: BTreeMap<String, String> = self.folded().range(low.clone()..).take_while(|(k, _)| k.starts_with(&low)).map(|(k, n)| (k.clone(), n.rsplit('/').next().unwrap().to_string())).collect();
        out.extend(self.names(start).into_iter().map(|n| (n.to_lowercase(), n)));
        out.into_values().collect()
    }

    /// Whether the maker of a track has locked its ground.
    pub fn locked(&self, track: &str) -> bool {
        !self.has(&format!("{track}/terrain.png")) && self.has(&format!("{track}/terrain.png.scram"))
    }

    /// What a track calls itself, or else its folder.
    pub fn title(&self, track: &str) -> String {
        let data = self.read(&format!("{track}/desc")).unwrap_or_default();
        let text = String::from_utf8(data).unwrap_or_else(|e| e.into_bytes().iter().map(|&b| b as char).collect());
        text.lines().map(|l| l.trim_matches(|c: char| c.is_whitespace() || c.is_control())).find(|l| !l.is_empty()).unwrap_or(track).to_string()
    }

    /// The tracks there are: folders, loose or packed, with ground in them.
    pub fn tracks(&self) -> Vec<String> {
        let loose: Vec<_> = std::fs::read_dir(&self.own).into_iter().flatten().flatten().map(|e| e.path()).collect();
        let loose = loose.par_iter().filter(|p| p.join("terrain.hf").is_file()).map(|p| p.file_name().unwrap_or_default().to_string_lossy().into_owned());
        let mut all: BTreeMap<String, String> = self.all().filter_map(|n| n.strip_suffix("/terrain.hf")).map(|n| (n.to_lowercase(), n.to_string())).collect();
        all.extend(loose.map(|n| (n.to_lowercase(), n)).collect::<Vec<_>>());
        all.into_values().collect()
    }
}

#[cfg(test)]
#[path = "tests/files.rs"]
mod tests;
