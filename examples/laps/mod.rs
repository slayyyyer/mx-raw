//! Recorded laps for the tools beside this one, of which each uses its own part.
#![allow(dead_code)]

use std::f64::consts::{PI, TAU};
use std::time::{Duration, SystemTime};

use glam::*;
use rayon::prelude::*;
use mx_raw::{bike::*, config::Config, demo::{Demo, State}, dirt::{kinds, Ground, Kind}, engine::Engine, files::Files, gates::Gates, ghost::Ghost, setup::Setup};

pub const RATE: f64 = 32.0;
const LOCAL_GROUND_TOLERANCE: f64 = 0.15;

pub struct Lap {
    pub name: String,
    pub bike: String,
    pub last: f64, // times the ratio of the sprockets, as it was ridden on others
    pub s: Vec<State>,
    pub ground: Ground,
    pub cells: Vec<u8>, // which kind of dirt lies where, and the kinds
    pub kinds: Vec<Kind>,
    pub old: Duration,
}

pub fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

/// How it moves and turns at one record.
pub fn motion(s: &[State], k: usize) -> (DVec3, DVec3) {
    let t = s[k + 1].time - s[k - 1].time;
    let q = s[k - 1].turn.inverse() * s[k + 1].turn;
    ((s[k + 1].at - s[k - 1].at) / t, if q.w < 0.0 { -q } else { q }.to_scaled_axis() / t)
}

/// How fast a wheel turns there, front or rear.
pub fn wheel(s: &[State], k: usize, w: usize) -> f64 {
    let turned = |a: &State, b: &State| { let d = if w == 0 { b.front - a.front } else { b.rear - a.rear }.rem_euclid(1.0); if d > 0.92 { d - 1.0 } else { d } };
    (turned(&s[k - 1], &s[k]) + turned(&s[k], &s[k + 1])) * RATE / 2.0 * TAU
}

impl Lap {
    fn new(f: &Files, name: &str, d: Demo, old: Duration) -> Option<Lap> {
        let hf: Vec<f64> = f.text(&format!("{name}/terrain.hf")).split_whitespace().skip(1).take(3).filter_map(|v| v.parse().ok()).collect();
        let [scale, lo, hi] = hf[..] else { return None };
        let im = image::load_from_memory(&f.read(&format!("{name}/terrain.png"))?).ok()?;
        let n = im.width() as usize;
        let h: Vec<f32> = im.into_luma16().iter().map(|&v| (lo + (hi - lo) * v as f64 / 65535.0) as f32).collect();
        let low = h.iter().copied().fold(f32::MAX, f32::min) as f64;
        let (cells, kinds) = (f.read(&format!("{name}/tilemap")).unwrap_or(vec![0]), kinds(&f.text(&format!("{name}/tileinfo"))));
        let ground = Ground::new(h, n, scale, cells.clone(), kinds.clone());
        let bike = d.bike().to_string();
        let s = Ghost::new(d, &ground, &Gates::read(&f.text(&format!("{name}/timing_gates"))), low, (n - 1) as f64 * scale)?.all();
        // the sprockets, from how fast the engine and the wheel turn together
        let e = Engine::of(&bike);
        let ratios: Vec<f64> = (1..s.len() - 1).filter(|&k| s[k].rpm > 6500.0 && s[k].throttle > 0.5 && s[k - 1].gear == s[k + 1].gear && (s[k + 1].rpm - s[k - 1].rpm).abs() < 500.0).filter_map(|k| {
            let (g, w) = (e.gears.get(s[k].gear?)?, wheel(&s, k, 1));
            (w > 10.0).then(|| s[k].rpm * PI / 30.0 / w / g)
        }).collect();
        (ratios.len() > 30).then(|| Lap { name: name.into(), last: middle(ratios), s, ground, cells, kinds, bike, old })
    }

    /// The bike as the recording has it, standing and moving.
    pub fn put(&self, k: usize, set: &Setup) -> Bike {
        let (s, (go, spin)) = (&self.s, motion(&self.s, k));
        let rate = |f: &dyn Fn(&State) -> f64| (f(&s[k + 1]) - f(&s[k - 1])) * RATE / 2.0;
        let body = |s: &State| s.turn.inverse() * s.rider;
        let rates = [rate(&|s| s.bars), rate(&|s| s.fork) * set.fork.long, rate(&|s| s.shock) * (HIGH - LOW), wheel(s, k, 0), wheel(s, k, 1), rate(&|s| body(s).y), rate(&|s| body(s).z), s[k].rpm * PI / 30.0];
        let mut b = Bike::new(&self.bike, set.clone());
        b.body.last = self.last;
        b.take(&s[k], go, spin, rates);
        b
    }

    /// Whether it was ridden on the ground as it is now: only there the wheels lie on it.
    fn fits(&self, set: &Setup) -> bool {
        let on: Vec<bool> = (1..self.s.len() - 1).step_by(3).filter(|&k| self.s[k].fork > 0.1 && self.s[k].shock > 0.1).map(|k| self.put(k, set).deep(&self.ground).iter().all(|d| d.abs() < 0.5)).collect();
        on.len() > 15 && on.iter().filter(|o| **o).count() * 10 > on.len() * 9
    }

    /// Whether the part of this saved lap still meets the installed ground.
    pub fn fits_window(&self, k: usize, long: usize, set: &Setup) -> bool {
        let on: Vec<usize> = (k.saturating_sub(2)..=(k + long + 2).min(self.s.len() - 2))
            .filter(|&i| self.s[i].fork > 0.1 && self.s[i].shock > 0.1).collect();
        !on.is_empty() && on.iter().all(|&i| self.put(i, set).deep(&self.ground).iter().all(|d| d.abs() < LOCAL_GROUND_TOLERANCE))
    }
}

/// The laps asked for with `bike=`, `days=`, `lap=TRACK,...` and `riders=all`; without the last, only those of the rider at this computer.
pub fn laps(f: &Files, own: &std::path::Path, get: &dyn Fn(&str) -> Option<String>, set: &Setup) -> Vec<Lap> {
    if let Some(path) = get("demo") {
        let Ok(data) = std::fs::read(&path) else { eprintln!("Could not read demo: {path}"); return Vec::new() };
        let Some(demos) = Demo::read_riders(&data).or_else(|| Demo::read(&data).map(|demo| vec![demo])) else { eprintln!("Not a readable MX Simulator demo: {path}"); return Vec::new() };
        let fit = !matches!(get("fit").as_deref(), Some("off" | "local"));
        let count = demos.len();
        let laps: Vec<Lap> = demos.into_iter().filter(|demo| get("bike").is_none_or(|bike| bike == demo.bike())).filter_map(|demo| {
            let track = demo.track().to_string();
            Lap::new(f, &track, demo, Duration::ZERO)
        }).filter(|lap| !fit || lap.fits(set)).collect();
        eprintln!("Loaded {} of {count} rider streams from {path}.", laps.len());
        return laps;
    }
    // the names they have ridden under
    let names: Vec<String> = std::fs::read_dir(own.join("setups")).into_iter().flatten().flatten().map(|e| e.path()).chain([own.join("config")]).filter_map(|p| Some(Config::parse(&std::fs::read(p).ok()?).text("name").trim().to_string())).collect();
    let (bike, all) = (get("bike").unwrap_or("crf450(2018)".into()), get("riders").as_deref() == Some("all"));
    let days = get("days").and_then(|d| d.parse().ok()).unwrap_or(60);
    let fit = !matches!(get("fit").as_deref(), Some("off" | "local"));
    let of = get("lap");
    let tracks: Vec<String> = f.tracks().into_iter().filter(|t| of.as_ref().is_none_or(|l| l.split(',').any(|l| l == t))).collect();
    tracks.par_iter().flat_map_iter(|t| ["fastlap", "lastlap"].map(|n| (t, own.join(t).join(format!("{n}.mxdemo"))))).filter_map(|(t, p)| {
        let old = SystemTime::now().duration_since(p.metadata().ok()?.modified().ok()?).unwrap_or(Duration::ZERO);
        if old > Duration::from_secs(days * 86400) { return None }
        let data = std::fs::read(&p).ok()?;
        let rider = String::from_utf8_lossy(data.split(|&b| b == b'\n').nth(4)?).trim().to_string();
        let d = Demo::read(&data).filter(|d| d.bike() == bike && d.records.len() > 100)?;
        if all || names.contains(&rider) { Lap::new(f, t, d, old) } else { None }
    }).filter(|l| !fit || l.fits(set)).collect()
}
