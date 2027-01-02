//! The last seconds before a fall, as they were ridden: what the controls did and how the bike went, step by step, so that
//! the same can be ridden again without a window.
use std::collections::{BTreeSet, HashMap, VecDeque};
use std::io::{Read, Write};

use glam::{DQuat, DVec2, DVec3};

use crate::bike::{Bike, Controls, STEP};
use crate::config::Config;
use crate::dirt::{Ground, Height};
use crate::track::Res;

const KEEPS: usize = (8.0 / STEP) as usize;
const EACH: usize = 4; // of a whole ride only every so manieth step is held
const LONG: f64 = 300.0; // and so many seconds of it
const FEW: f64 = 10.0; // seconds, below which a ride is not worth keeping
const SAVES: f64 = 30.0; // which are given out this often
const BEFORE: f64 = 1.5; // seconds in which something went wrong
const HEAD: &str = "mx raw crash 1";
const OLD: &str = "rutline crash 1"; // as the game was called first
const WIDE: usize = 58;

/// One step: the controls in it, and the bike before it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Step([f64; WIDE]);

impl Step {
    pub fn of(b: &Bike, c: &Controls) -> Step {
        let mut s = [0.0; WIDE];
        let on = |b: bool| b as u8 as f64;
        s[..10].copy_from_slice(&[c.throttle, c.front, c.rear, c.clutch, c.steer, c.lean, on(c.foot), on(c.up), on(c.down), on(c.back)]);
        s[10..13].copy_from_slice(&b.at.to_array());
        s[13..17].copy_from_slice(&b.turn.to_array());
        s[17..20].copy_from_slice(&b.go.to_array());
        s[20..23].copy_from_slice(&b.spin.to_array());
        s[23..31].copy_from_slice(&b.rates);
        s[31..40].copy_from_slice(&[b.bars, b.fork, b.arm, b.rider.x, b.rider.y, b.wheels[0], b.wheels[1], b.gear as f64, b.foot.unwrap_or(0.0)]);
        s[40..46].copy_from_slice(&[b.hand, b.gas, b.hit[0], b.hit[1], b.load[0], b.load[1]]);
        s[46..].copy_from_slice(&b.recent());
        Step(s)
    }

    pub fn controls(&self) -> Controls {
        let s = &self.0;
        let on = |k: usize| s[k] > 0.5;
        Controls { throttle: s[0], front: s[1], rear: s[2], clutch: s[3], steer: s[4], lean: s[5], foot: on(6), up: on(7), down: on(8), back: on(9) }
    }

    /// Puts a bike where it was.
    pub fn put(&self, b: &mut Bike) {
        let s = &self.0;
        let v = |k: usize| DVec3::new(s[k], s[k + 1], s[k + 2]);
        (b.at, b.turn, b.go, b.spin) = (v(10), DQuat::from_xyzw(s[13], s[14], s[15], s[16]).normalize(), v(17), v(20));
        b.rates.copy_from_slice(&s[23..31]);
        (b.bars, b.fork, b.arm, b.rider, b.wheels) = (s[31], s[32], s[33], DVec2::new(s[34], s[35]), [s[36], s[37]]);
        b.gear = self.gear().min(b.engine.gears.len() - 1);
        b.foot = (s[39] != 0.0).then_some(s[39]);
        (b.hand, b.gas, b.hit, b.load) = (s[40], s[41], [s[42], s[43]], [s[44], s[45]]);
        b.recall(std::array::from_fn(|k| s[46 + k]));
    }

    /// Puts the bike partway between two saved moments, for smooth playback.
    pub fn put_between(&self, to: &Step, part: f64, b: &mut Bike) {
        let part = part.clamp(0.0, 1.0);
        let mut s = self.0;
        for (out, (from, to)) in s.iter_mut().zip(self.0.iter().zip(to.0.iter())) {
            *out = from + (to - from) * part;
        }
        let quat = |s: &[f64; WIDE]| DQuat::from_xyzw(s[13], s[14], s[15], s[16]).normalize();
        s[13..17].copy_from_slice(&quat(&self.0).slerp(quat(&to.0), part).normalize().to_array());
        Step(s).put(b);
    }

    /// The gear it was in, from 0, which neutral of older rides counts as too.
    pub fn gear(&self) -> usize {
        self.0[38].max(0.0) as usize
    }

    pub fn at(&self) -> DVec3 {
        DVec3::new(self.0[10], self.0[11], self.0[12])
    }

    pub fn go(&self) -> DVec3 {
        DVec3::new(self.0[17], self.0[18], self.0[19])
    }
}

/// Holds on to the last steps while riding, and to what the ground was like before each.
#[derive(Default)]
pub struct Recorder {
    settings: Vec<(String, f64)>,
    steps: VecDeque<Step>,
    undo: VecDeque<(usize, Height)>,
    gone: usize, // steps
    ride: VecDeque<Step>,
    all: usize, // steps of the ride
}

impl Recorder {
    pub fn step(&mut self, b: &Bike, c: &Controls) {
        if self.steps.len() == KEEPS {
            self.steps.pop_front();
            self.gone += 1;
            while self.undo.front().is_some_and(|u| u.0 <= self.gone) {
                self.undo.pop_front();
            }
        }
        let now = Step::of(b, c);
        self.steps.push_back(now);
        if self.all.is_multiple_of(EACH) {
            if self.ride.len() == (LONG / STEP) as usize / EACH { self.ride.pop_front(); }
            self.ride.push_back(now);
        }
        self.all += 1;
    }

    /// Whether it is time to keep the ride so far.
    pub fn due(&self) -> bool {
        self.all > 0 && self.all.is_multiple_of((SAVES / STEP) as usize)
    }

    /// Whether there is enough of it to take the place of the ride before.
    pub fn enough(&self) -> bool {
        self.all as f64 * STEP >= FEW
    }

    /// The ride so far, falls and all, without the ruts.
    pub fn whole(&self, bike: &str) -> Crash {
        Crash { track: String::new(), bike: bike.into(), settings: self.settings.clone(), why: Why { what: "a whole ride".into(), ..Default::default() }, steps: self.ride.iter().copied().collect(), ground: vec![] }
    }

    /// Heights as they were before the last step changed them.
    pub fn dug(&mut self, was: impl Iterator<Item = Height>) {
        let now = self.gone + self.steps.len();
        let on = !self.steps.is_empty();
        self.undo.extend(was.filter(|_| on).map(|h| (now, h)));
    }

    pub fn clear(&mut self) {
        *self = Recorder { settings: std::mem::take(&mut self.settings), ride: std::mem::take(&mut self.ride), all: self.all, ..Default::default() };
    }

    pub fn tune(&mut self, c: &Config) {
        let setup = c.setup();
        self.settings = setup.keys().filter(|k| *k != "number").chain(["rider_help"]).filter_map(|k| Some((k.to_string(), c.text(k).trim().parse().ok()?))).collect();
    }

    /// Where it still went well, not long before now, and which way.
    pub fn before(&self) -> Option<(DVec3, DVec3)> {
        let last = self.steps.iter().rposition(|s| s.go().length() > 10.0)?;
        let s = &self.steps[last.saturating_sub((BEFORE / STEP) as usize)];
        Some((s.at(), s.go())).filter(|s| s.1.length() > 5.0)
    }

    pub fn crash(&mut self, bike: &str, why: Why, g: &Ground) -> Crash {
        let all = std::mem::take(self);
        (self.settings, self.ride, self.all) = (all.settings.clone(), all.ride, all.all);
        let steps: Vec<Step> = all.steps.into();
        let first: HashMap<u32, (f32, f32)> = all.undo.into_iter().rev().map(|(_, (k, h, worn))| (k, (h, worn))).collect();
        Crash { track: String::new(), bike: bike.into(), settings: all.settings, why, ground: ruts(g, &first, &steps), steps }
    }
}

/// What ended a ride, and how near it was to each of the ways it can end.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Why {
    pub what: String,
    pub knock: f64, // feet a second of the rider in a sixteenth of a second
    pub yank: f64,  // and in one step
    pub over: f64,  // how much of its own way up is the ground's
    pub lying: f64, // seconds on its side
}

#[derive(Clone, Debug, PartialEq)]
pub struct Crash {
    pub track: String,
    pub bike: String,
    pub settings: Vec<(String, f64)>, // it was ridden with, and nothing that says by whom
    pub why: Why,
    pub steps: Vec<Step>,
    pub ground: Vec<Height>, // that were not as the track has them, near where it went and before it did
}

/// The heights near a way that had been changed before it was ridden.
fn ruts(g: &Ground, first: &HashMap<u32, (f32, f32)>, steps: &[Step]) -> Vec<Height> {
    if g.worn.is_empty() {
        return vec![];
    }
    let (n, far) = (g.n as isize, (8.0 / g.scale).ceil() as isize);
    let (mut near, mut last) = (BTreeSet::new(), None);
    for s in steps {
        let to = (s.at() / g.scale).round();
        let to = (to.x as isize, to.z as isize);
        if last != Some(to) {
            last = Some(to);
            let some = |at: isize| (at - far).max(0)..=(at + far).min(n - 1);
            near.extend(some(to.1).flat_map(|z| some(to.0).map(move |x| (z * n + x) as u32)));
        }
    }
    near.into_iter().map(|k| { let (h, worn) = first.get(&k).copied().unwrap_or((g.h[k as usize], g.worn[k as usize])); (k, h, worn) }).filter(|h| h.2 != 0.0).collect()
}

impl Crash {
    /// Saved crash frames are at simulation rate; whole rides are thinned to 32 frames a second.
    pub fn sample_rate(&self) -> f64 {
        if self.why.what == "a whole ride" { 32.0 } else { 1.0 / crate::bike::STEP }
    }

    pub fn duration(&self) -> f64 {
        self.steps.len() as f64 / self.sample_rate()
    }

    /// Makes the ground what it was before.
    pub fn ruts(&self, g: &mut Ground) {
        if g.worn.is_empty() {
            g.worn = vec![0.0; g.h.len()];
        }
        let all = g.h.len();
        for &(k, h, worn) in self.ground.iter().filter(|h| (h.0 as usize) < all) {
            (g.h[k as usize], g.worn[k as usize]) = (h, worn);
        }
    }

    pub fn write(&self) -> Vec<u8> {
        let w = &self.why;
        let mut out = format!("{HEAD}\n{}\n{}\n{}\n{}\n{} {} {} {}\n{} {}\n", self.track, self.bike, self.settings.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(" "), w.what, w.knock, w.yank, w.over, w.lying, self.steps.len(), self.ground.len()).into_bytes();
        let mut z = flate2::write::ZlibEncoder::new(&mut out, flate2::Compression::fast());
        let all = self.steps.iter().flat_map(|s| s.0).flat_map(f64::to_le_bytes).chain(self.ground.iter().flat_map(|(k, h, w)| [k.to_le_bytes(), h.to_le_bytes(), w.to_le_bytes()].concat()));
        z.write_all(&all.collect::<Vec<u8>>()).and_then(|_| z.finish().map(drop)).expect("there is always room in memory");
        out
    }

    pub fn read(data: &[u8]) -> Res<Crash> {
        let no = || "this is no recording of a fall".to_string();
        let (mut lines, mut rest) = (vec![], data);
        for _ in 0..7 {
            let end = rest.iter().position(|b| *b == b'\n').ok_or_else(no)?;
            lines.push(String::from_utf8_lossy(&rest[..end]).into_owned());
            rest = &rest[end + 1..];
        }
        let nums = |l: &str| l.split(' ').map(|w| w.parse::<f64>().ok()).collect::<Option<Vec<f64>>>();
        let (Some(&[knock, yank, over, lying]), Some(&[steps, ground]), HEAD | OLD) = (nums(&lines[5]).as_deref(), nums(&lines[6]).as_deref(), &lines[0][..]) else { return Err(no()) };
        let (steps, ground) = ((steps as usize).min(100_000), (ground as usize).min(10_000_000));
        let mut all = vec![];
        flate2::read::ZlibDecoder::new(rest).take((steps * WIDE * 8 + ground * 12) as u64).read_to_end(&mut all).map_err(|e| e.to_string())?;
        if all.len() != steps * WIDE * 8 + ground * 12 {
            return Err(no());
        }
        let (a, b) = all.split_at(steps * WIDE * 8);
        let steps = a.chunks_exact(WIDE * 8).map(|s| Step(std::array::from_fn(|k| f64::from_le_bytes(s[k * 8..k * 8 + 8].try_into().unwrap())))).collect();
        let four = |c: &[u8], k: usize| <[u8; 4]>::try_from(&c[k..k + 4]).unwrap();
        let ground = b.chunks_exact(12).map(|c| (u32::from_le_bytes(four(c, 0)), f32::from_le_bytes(four(c, 4)), f32::from_le_bytes(four(c, 8)))).collect();
        let settings = lines[3].split(' ').filter_map(|s| { let (k, v) = s.split_once('=')?; Some((k.to_string(), v.parse().ok()?)) }).collect();
        Ok(Crash { track: lines[1].clone(), bike: lines[2].clone(), settings, why: Why { what: lines[4].clone(), knock, yank, over, lying }, steps, ground })
    }
}

#[cfg(test)]
#[path = "tests/crash.rs"]
mod tests;
