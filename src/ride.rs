//! A ride on a track: the starting gate, laps, what happens to the ground, falls, and getting back on.
use glam::{DVec2, DVec3};

use crate::bike::{Bike, Controls, Print, Solid, STEP};
use crate::config::Config;
use crate::demo::{Demo, Record, State};
use crate::dirt::{Ground, Push};
use crate::fall::Fall;
use crate::gates::{Gates, Lap, Laps};
use crate::ghost::Ghost;
use crate::pose::{Limbs, Pose};
use crate::props::Props;
use crate::setup::Setup;
use crate::spray::{Dice, Spray};
use crate::track::Track;

const STANDS: f64 = 0.87; // radians the starting gate stands up
const FALLS: f64 = 0.12; // seconds it takes to fall
const BEHIND: f64 = 6.1; // feet from its hinge to the middle of a bike that waits there
const RESTS: f64 = 2.5; // seconds a fallen rider lies there
// What ends a ride. Recorded riders sit out nearly everything else: hard landings, a body that drags along the ground, a bike
// on its side. Ridden on for a fifth of a second from the 17,152 roughest moments of 205 recorded laps, these end 32 of the 81
// rides that ended there in the recording too, and 5 that went on.
const HEAD: f64 = 500.0; // pounds on the head with the bike past its side
const YANK: f64 = 15.0; // the rider's speed changing by so many feet a second in one step, with the bike more than 66 degrees over
const KNOCK: f64 = 45.0; // or by so many in a sixteenth of a second, level with the bike: a guess, as 26 were ridden out and none recorded is over 28
const LIES: f64 = 2.0; // seconds a bike lies there with its rider on; the longest before one came up in mid-lap was 1.3

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum News {
    Gate,       // it fell
    Lap(Lap),
    Split(f64), // seconds behind the ghost at a checkpoint
    Missed,     // rode past a checkpoint
    Down,       // the rider fell
    Back,       // and is on the track again
}

/// A part of the height map: from the first column and row to the last.
pub type Area = (usize, usize, usize, usize);

pub struct Ride {
    pub ground: Ground,
    pub bike: Bike,
    pub gates: Gates,
    pub laps: Laps,
    pub time: f64, // since the gate fell
    pub gate: f64, // how far it stands up, radians
    pub wait: f64, // seconds until it falls
    pub limbs: Limbs,
    pub fall: Option<Fall>,
    pub ghost: Option<Ghost>,
    pub spray: Spray,
    pub dug: Vec<Area>, // where the ground has changed, until someone takes them
    pub news: Vec<News>,
    pub made: Option<Demo>, // the last whole lap
    density: f64,
    name: String, // of the bike
    pub line: Vec<DVec2>, // the lap, a point every foot
    free: Solid, // what stands on the track, and the same with the gate up
    held: Solid,
    lowest: f64,
    world: f64,
    was: State,
    tape: Vec<Record>, // of this lap
    ticks: u32,
    places: [DVec3; 13], // of the rider after the last steps, in turn
    lying: f64, // seconds the bike has been on its side
    down: f64,  // and the rider off it
    missed: bool,
    dice: Dice,
}

fn flat(p: DVec3) -> DVec2 {
    DVec2::new(p.x, p.z)
}

impl Ride {
    pub fn new(t: &Track, c: &Config) -> Ride {
        let free = t.props.solid();
        let held = free.iter().cloned().chain(t.props.standing(STANDS)).collect();
        let bike = Bike::new(c.text("bike"), Setup::of(c));
        let mut r = Ride {
            ground: Ground::new(t.h.clone(), t.n, t.scale, t.cells.clone(), t.kinds.clone()), was: bike.state(), bike, laps: Laps::new(&t.gates), gates: t.gates.clone(),
            time: 0.0, gate: 0.0, wait: 0.0, limbs: Limbs::default(), fall: None, ghost: None, spray: Spray::default(), dug: vec![], news: vec![], made: None,
            density: 1.0, name: String::new(), line: t.lap.clone().unwrap_or_default(), free: Solid::new(free), held: Solid::new(held), lowest: t.lowest, world: t.world,
            tape: vec![], ticks: 0, places: [DVec3::ZERO; 13], lying: 0.0, down: 0.0, missed: false, dice: Dice::default(),
        };
        r.tune(c);
        r.start();
        r
    }

    /// Takes over settings, also in the middle of a ride.
    pub fn tune(&mut self, c: &Config) {
        let setup = Setup::of(c);
        if self.name != c.text("bike") {
            let was = std::mem::replace(&mut self.bike, Bike::new(c.text("bike"), setup.clone()));
            self.bike.carry(&was);
        }
        self.bike.setup = setup;
        self.name = c.text("bike").into();
        self.density = c.num("roost_density").max(0.0) / 100.0;
    }

    /// Rides against a recorded lap, if it is one.
    pub fn chase(&mut self, lap: Option<Demo>) {
        self.ghost = lap.and_then(|l| Ghost::new(l, &self.ground, &self.gates, self.lowest, self.world));
    }

    /// Back to the starting gate, which stands up again.
    pub fn start(&mut self) {
        self.laps = Laps { best: self.laps.best, last: self.laps.last, ..Laps::new(&self.gates) };
        (self.time, self.ticks) = (0.0, 0);
        self.tape.clear();
        match self.gates.start.get(self.gates.start.len() / 2) {
            Some(&(at, way)) => {
                self.stand(at + DVec2::new(way.sin(), way.cos()) * BEHIND, way);
                (self.gate, self.wait) = (STANDS, 3.0 + 2.0 * self.dice.roll());
            }
            None => {
                let (at, way) = if self.line.is_empty() { (DVec2::splat(self.world / 2.0), 0.0) } else { self.along(self.line.len() - 30.min(self.line.len())) };
                self.stand(at, way);
                (self.gate, self.wait) = (0.0, 0.0);
            }
        }
    }

    /// A point of the lap, and which way it goes there.
    fn along(&self, k: usize) -> (DVec2, f64) {
        let n = self.line.len();
        let way = self.line[(k + 3) % n] - self.line[k % n];
        (self.line[k % n], f64::atan2(-way.x, -way.y))
    }

    fn stand(&mut self, at: DVec2, way: f64) {
        self.bike.place(&self.ground, at, way);
        self.back_on();
    }

    /// Rides on from wherever the bike has been put.
    pub fn back_on(&mut self) {
        (self.fall, self.lying, self.down, self.was) = (None, 0.0, 0.0, self.bike.state());
        let go = self.bike.riders();
        self.places = std::array::from_fn(|k| self.was.at + self.was.rider - go * STEP * (12 - k) as f64);
        self.bike.empty = false;
    }

    /// Puts it on the track again, near where it is but never past a checkpoint it has yet to ride through.
    pub fn back(&mut self) {
        let next = self.laps.toward(&self.gates);
        if self.line.is_empty() || self.laps.done + self.laps.next == 0 && !self.gates.start.is_empty() {
            self.start();
            return;
        }
        let n = self.line.len();
        let nearest = |p: DVec2| (0..n).map(|k| (k, self.line[k].distance(p))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
        let at = flat(self.bike.at);
        let mut k = nearest(if at.is_finite() { at } else { self.line[0] }).0;
        if let Some((to, _)) = next.map(|g| nearest(self.gates.middle(g))).filter(|t| t.1 < 30.0) {
            let from = self.laps.behind(&self.gates).map(|g| nearest(self.gates.middle(g))).filter(|f| f.1 < 30.0).map_or((to + n - 200.min(n)) % n, |f| f.0);
            let on = |a: usize, b: usize| (b + n - a) % n;
            let long = on(from, to).max(1);
            // the stretch it may be put on ends well before the next checkpoint
            let end = long.saturating_sub(15).max(long / 2);
            let here = on(from, k);
            k = (from + if here <= long { here.clamp(2.min(end), end) } else if here - long < n - here { end } else { 2.min(end) }) % n;
        }
        let (at, way) = self.along(k);
        self.stand(at, way);
        self.news.push(News::Back);
    }

    pub fn step(&mut self, c: &Controls) {
        self.was = self.bike.state();
        let from = flat(self.bike.at);
        if self.wait > 0.0 {
            self.wait -= STEP;
            if self.wait <= 0.0 {
                self.news.push(News::Gate);
            }
        } else {
            self.gate = (self.gate - STANDS * STEP / FALLS).max(0.0);
            self.time += STEP;
        }
        self.bike.step(&self.ground, if self.gate > STANDS * 0.4 { &self.held } else { &self.free }, c);
        if let Some(f) = &mut self.fall {
            f.step(&self.ground, &self.free);
        }
        self.limbs.step(self.bike.foot, STEP);
        self.tracks();
        self.spray.step(&self.ground);

        let at = self.bike.at;
        if !at.is_finite() || !self.bike.turn.is_finite() || at.x < 1.0 || at.z < 1.0 || at.x > self.world - 1.0 || at.z > self.world - 1.0 || at.y < self.lowest - 50.0 {
            self.back();
            return;
        }
        self.falls();
        self.round(from, flat(at));
        if self.down > RESTS {
            self.back();
        }
    }

    /// The ground under the tyres: worn, thrown about and marked.
    fn tracks(&mut self) {
        let (go, prints) = (self.bike.go, std::mem::take(&mut self.bike.prints));
        for w in 0..2 {
            let of = || prints.iter().filter(|p| p.wheel == w);
            let Some(p) = of().max_by(|a, b| a.load.total_cmp(&b.load)).copied() else { continue };
            self.spray.print(self.ground.kind(p.at.x, p.at.z), &p, go, self.density);
            let (force, load) = of().fold((DVec3::ZERO, 0.0), |s, p: &Print| (s.0 + p.force, s.1 + p.load));
            let push = Push { at: flat(p.at), force: flat(force), load, slip: p.slide.length(), speed: go.length(), way: flat(go).normalize_or_zero(), front: w == 0, time: STEP };
            if let Some(a) = self.ground.dig(&push) {
                self.changed(a);
            }
        }
        self.bike.prints = prints;
    }

    fn changed(&mut self, a: Area) {
        let size = |a: &Area| (a.2 - a.0 + 1) * (a.3 - a.1 + 1);
        for d in &mut self.dug {
            let both = (d.0.min(a.0), d.1.min(a.1), d.2.max(a.2), d.3.max(a.3));
            if size(&both) <= size(d) + size(&a) {
                *d = both;
                return;
            }
        }
        self.dug.push(a);
    }

    /// Whether the rider stays on.
    fn falls(&mut self) {
        if self.fall.is_some() {
            self.down += STEP;
            return;
        }
        let b = &self.bike;
        let over = (b.turn * DVec3::Y).dot(self.ground.normal(b.at.x, b.at.z));
        self.lying = if b.hit.iter().any(|h| *h > 0.0) && over < 0.3 { self.lying + STEP } else { 0.0 };
        self.places.rotate_left(1);
        self.places[12] = b.at + b.turn * DVec3::new(0.0, b.rider.x, b.rider.y);
        let speed = |from: usize, steps: usize| (self.places[from + steps] - self.places[from]) / (steps as f64 * STEP);
        let knock = b.turn.inverse() * (speed(8, 4) - speed(0, 4));
        let thrown = flat(knock).length() > KNOCK || over < 0.4 && (speed(11, 1) - speed(10, 1)).length() > YANK;
        if thrown || b.hit[2] > HEAD && over < -0.1 || self.lying > LIES {
            let (at, go, spin) = (b.at, if thrown { speed(0, 4) } else { b.go }, b.turn * b.spin);
            self.fall = Some(Fall::new(&self.riding(1.0), |p| go + spin.cross(p - at)));
            self.bike.empty = true;
            self.news.push(News::Down);
        }
    }

    /// Checkpoints and laps.
    fn round(&mut self, from: DVec2, to: DVec2) {
        let (next, began) = (self.laps.next, self.laps.since);
        if self.laps.missed(&self.gates, from, to) && !self.missed {
            self.missed = true;
            self.news.push(News::Missed);
        }
        if let Some(lap) = self.laps.step(&self.gates, from, to, self.time - STEP, STEP) {
            let tape = std::mem::take(&mut self.tape);
            self.made = lap.time.map(|_| Demo::new(&self.name, tape));
            self.news.push(News::Lap(lap));
            (self.missed, self.ticks) = (false, 0);
        } else if self.laps.next != next {
            self.missed = false;
            if let Some((t, s)) = began.zip(self.ghost.as_ref().and_then(|g| g.splits.get(next))) {
                self.news.push(News::Split(self.time - t - s));
            }
        }
        if self.laps.since.is_some() {
            if self.ticks % 4 == 0 {
                let s = self.bike.state();
                self.tape.push(Record::of(&State { time: self.time, at: s.at - DVec3::Y * self.lowest, ..s }, self.world));
            }
            self.ticks += 1;
        }
    }

    /// The bike part of the way from the step before last to the last one.
    pub fn seen(&self, part: f64) -> State {
        self.was.toward(&self.bike.state(), part)
    }

    fn riding(&self, part: f64) -> Pose {
        Pose::of(&self.seen(part), &self.limbs, self.bike.go.length(), &|x, z| self.ground.height(x, z))
    }

    /// The bike and its rider, on it or fallen off.
    pub fn pose(&self, part: f64) -> Pose {
        let mut p = self.riding(part);
        if let Some(f) = &self.fall {
            p.hang(&f.between(part));
        }
        p
    }

    /// What the boards beside the track show: which of them, and which face.
    pub fn faces(&self, p: &Props) -> Vec<(usize, usize)> {
        let trouble = self.fall.is_some().then(|| [self.laps.toward(&self.gates), self.laps.behind(&self.gates)]);
        p.flaggers.iter().map(|f| {
            let k = match f.kind {
                0 if self.wait > 1.0 => 2,
                0 if self.gate > 0.0 => 3,
                0 => 4,
                1 => 0,
                _ => trouble.is_some_and(|t| t.into_iter().flatten().any(|g| f.gates.contains(&g))) as usize,
            };
            (f.board, f.faces[k.min(f.faces.len() - 1)])
        }).collect()
    }
}

#[cfg(test)]
#[path = "tests/ride.rs"]
pub(crate) mod tests;
