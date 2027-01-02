//! A ride on a track: the starting gate, laps, what happens to the ground, falls, and getting back on.
use glam::{DVec2, DVec3};

use crate::bike::{Bike, Controls, Print, Solid, STEP};
use crate::config::Config;
use crate::crash::{Crash, Recorder, Why};
use crate::demo::{Demo, Record, State};
use crate::dirt::{Ground, Push};
use crate::fall::Fall;
use crate::gates::{costs, Gates, Lap, Laps};
use crate::ghost::Ghost;
use crate::jm::Ball;
use crate::pose::{Limbs, Pose};
use crate::props::Props;
use crate::setup::Setup;
use crate::spray::{Dice, Spray};
use crate::track::Track;

const STANDS: f64 = 0.87; // radians the starting gate stands up
const FALLS: f64 = 0.12; // seconds it takes to fall
const BEHIND: f64 = 6.1; // feet from its hinge to the middle of a bike that waits there
const RESTS: f64 = 2.5; // seconds a fallen rider lies there
const STUCK: f64 = 2.0; // seconds of gas that get it nowhere, after which a rider who helps puts it back on the track
const ASIDE: f64 = 40.0; // feet beside the lap from which on it is somewhere else
// What ends a ride. Recorded riders sit out a body that drags along the ground.
const YANK: f64 = 15.0; // the rider's speed changing by so many feet a second in one step, with the bike more than 66 degrees over
const KNOCK: f64 = 45.0; // or by so many in a sixteenth of a second, level with the bike: a guess, as 26 were ridden out and none recorded is over 28
const SLAM: f64 = 65.0; // or up from below by so many, on landing: the 487 hardest recorded ones come to 60 at most here, and nearly all to under 50
const LIES: f64 = 0.5; // seconds from touching down on its side until a bike that is not up again ends the ride
const DOWN: f64 = 0.3; // it goes down with less of its own way up than this along the ground's, which is 73 degrees over
const UP: f64 = 0.5; // and is up again with more than this, at 60 degrees
const TURNED: f64 = -0.34; // nobody stayed on one that touched down with less than this, 110 degrees over

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum News {
    Gate,       // it fell
    Lap(Lap),
    Split(f64), // seconds behind the ghost at a checkpoint
    Missed(usize), // rode past a checkpoint, and so many in this lap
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
    pub collide_rival: bool, // race contact with the recorded rider
    pub spray: Spray,
    pub dug: Vec<Area>, // where the ground has changed, until someone takes them
    pub news: Vec<News>,
    pub made: Option<Demo>, // the last whole lap
    pub crash: Option<Crash>, // the last fall, until someone takes it
    pub whole: Option<Crash>, // and now and then the ride so far
    recorder: Recorder,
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
    lying: f64, // seconds since the bike went down on its side
    down: f64,  // and the rider off it
    on: Option<usize>, // the point of the lap it was last beside, on the bike
    way: f64, // it last went
    rode: Option<(DVec2, f64)>, // where a rider who fell or got stuck still went well, and which way
    stuck: f64, // seconds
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
            time: 0.0, gate: 0.0, wait: 0.0, limbs: Limbs::default(), fall: None, ghost: None, collide_rival: false, spray: Spray::default(), dug: vec![], news: vec![], made: None, crash: None, whole: None, recorder: Recorder::default(),
            density: 1.0, name: String::new(), line: t.lap.clone().unwrap_or_default(), free: Solid::new(free), held: Solid::new(held), lowest: t.lowest, world: t.world,
            tape: vec![], ticks: 0, places: [DVec3::ZERO; 13], lying: 0.0, down: 0.0, on: None, way: 0.0, rode: None, stuck: 0.0, dice: Dice::default(),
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
        self.recorder.tune(c);
        self.name = c.text("bike").into();
        self.density = c.num("roost_density").max(0.0) / 100.0;
    }

    /// Rides against a recorded lap, if it is one.
    pub fn chase(&mut self, lap: Option<Demo>) {
        self.ghost = lap.and_then(|l| Ghost::new(l, &self.ground, &self.gates, self.lowest, self.world));
    }

    fn rival_balls(s: State) -> Vec<Ball> {
        let point = |at: DVec3| s.at + s.turn * at;
        let ball = |at, radius| Ball { at, radius, friction: 0.6, spring: 9000.0, damping: 900.0 };
        vec![
            ball(point(DVec3::new(0.0, 0.35, 0.2)), 1.0),
            ball(s.at + s.rider + s.turn * DVec3::Y * 1.15, 0.75),
            ball(point(DVec3::new(0.0, -0.9, -2.55)), 0.85),
            ball(point(DVec3::new(0.0, -0.2, 2.25)), 0.8),
        ]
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
        self.way = way;
        self.back_on();
    }

    /// Rides on from wherever the bike has been put.
    pub fn back_on(&mut self) {
        (self.fall, self.lying, self.down, self.was) = (None, 0.0, 0.0, self.bike.state());
        let go = self.bike.riders();
        self.places = std::array::from_fn(|k| self.was.at + self.was.rider - go * STEP * (12 - k) as f64);
        self.bike.empty = false;
        (self.on, self.rode, self.stuck) = (None, None, 0.0);
        self.recorder.clear();
    }

    /// The rider gets back on, on the lap beside where the bike lies.
    pub fn back(&mut self) {
        if self.gate > 0.0 {
            self.start();
            return;
        }
        let at = flat(self.bike.at);
        let lies = at.is_finite() && at.min_element() > 5.0 && at.max_element() < self.world - 5.0;
        // where it slid to since the fall is no other part of the lap
        let near = match self.on {
            _ if self.line.is_empty() => None,
            Some(k) if lies => Some(self.nearest(at, k)),
            Some(k) => Some((k, 0.0)),
            None => self.anywhere(at),
        };
        // the straight from the start often is not part of the lap
        let began = self.laps.done + self.laps.next > 0;
        let (at, way) = match near {
            Some((k, far)) if began || far < ASIDE || !lies => self.along(k),
            // where it slid to there may be something in the way
            _ if lies => self.rode.unwrap_or((at, self.way)),
            _ => return self.start(),
        };
        self.stand(at, way);
        self.news.push(News::Back);
    }

    fn rode(&self) -> Option<(DVec2, f64)> {
        self.recorder.before().map(|(at, go)| (flat(at), f64::atan2(-go.x, -go.z)))
    }

    /// The point of the lap nearest to a place, not far along it from another, and how far off that is. The lap often comes by
    /// close to itself.
    fn nearest(&self, p: DVec2, from: usize) -> (usize, f64) {
        let n = self.line.len();
        let round = 100.min(n / 2);
        (0..=2 * round).map(|i| (from + n + i - round) % n).map(|k| (k, self.line[k].distance(p))).min_by(|a, b| a.1.total_cmp(&b.1)).unwrap()
    }

    fn anywhere(&self, p: DVec2) -> Option<(usize, f64)> {
        self.line.iter().map(|l| l.distance(p)).enumerate().min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// Keeps up with where on the lap it is and which way it goes.
    fn follows(&mut self) {
        let (at, go) = (flat(self.bike.at), flat(self.bike.go));
        if go.length() > 5.0 {
            self.way = f64::atan2(-go.x, -go.y);
        }
        if self.line.is_empty() {
            return;
        }
        let near = self.on.map(|k| self.nearest(at, k));
        self.on = match near {
            Some((k, far)) if far < ASIDE => Some(k),
            // it has left that part of the lap, and may be on another
            _ => {
                let any = self.anywhere(at);
                near.filter(|n| any.is_none_or(|a| n.1 < a.1 + 15.0)).or(any).map(|n| n.0)
            }
        };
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
        if self.fall.is_none() && self.gate == 0.0 {
            self.recorder.step(&self.bike, c);
            if self.recorder.due() { self.whole = Some(self.recorder.whole(&self.name)); }
        }
        let rival = if self.collide_rival {
            self.laps.since.and_then(|since| self.ghost.as_ref()?.at((self.time - since).max(0.0))).map(Self::rival_balls).unwrap_or_default()
        } else { vec![] };
        self.free.dynamic(rival.clone());
        self.held.dynamic(rival);
        self.bike.step(&self.ground, if self.gate > STANDS * 0.4 { &self.held } else { &self.free }, c);
        if let Some(f) = &mut self.fall {
            f.step(&self.ground, &self.free);
        }
        self.limbs.step(Some(&self.bike.state()), self.bike.foot, STEP);
        self.tracks();
        self.spray.step(&self.ground);

        let at = self.bike.at;
        if !at.is_finite() || !self.bike.turn.is_finite() || at.x < 1.0 || at.z < 1.0 || at.x > self.world - 1.0 || at.z > self.world - 1.0 || at.y < self.lowest - 50.0 {
            self.back();
            return;
        }
        self.falls();
        if self.fall.is_none() {
            self.follows();
        }
        self.round(from, flat(at));
        let stands = self.fall.is_none() && self.gate == 0.0 && self.bike.go.length() < 2.0 && c.throttle > 0.5 && c.clutch < 0.5 && c.front < 0.1 && c.rear < 0.1;
        self.stuck = if stands && self.bike.setup.help > 0.0 { self.stuck + STEP } else { 0.0 };
        if self.stuck > STUCK {
            self.rode = self.rode();
            self.back();
        } else if self.down > RESTS {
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
        self.recorder.dug(self.ground.undo.drain(..));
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

    /// The ride up to now, for when it stops, unless it has hardly begun.
    pub fn so_far(&self) -> Option<Crash> {
        self.recorder.enough().then(|| self.recorder.whole(&self.name))
    }

    /// Whether the rider stays on.
    fn falls(&mut self) {
        if self.fall.is_some() {
            self.down += STEP;
            return;
        }
        let b = &self.bike;
        let over = (b.turn * DVec3::Y).dot(self.ground.normal(b.at.x, b.at.z));
        // from touching down until it is up again, however it bounces
        let touches = b.hit.iter().any(|h| *h > 0.0);
        self.lying = if over > UP { 0.0 } else if self.lying > 0.0 || touches && over < DOWN { self.lying + STEP } else { 0.0 };
        self.places.rotate_left(1);
        self.places[12] = b.at + b.turn * DVec3::new(0.0, b.rider.x, b.rider.y);
        let speed = |from: usize, steps: usize| (self.places[from + steps] - self.places[from]) / (steps as f64 * STEP);
        let knock = b.turn.inverse() * (speed(8, 4) - speed(0, 4));
        let slam = knock.y;
        let (knock, yank) = (flat(knock).length(), (speed(11, 1) - speed(10, 1)).length());
        let thrown = knock > KNOCK || slam > SLAM || over < 0.4 && yank > YANK;
        if thrown || touches && over < TURNED || self.lying > LIES {
            let what = if slam > SLAM { "a hard landing" } else if knock > KNOCK { "a knock" } else if thrown { "thrown off, leaning far over" } else if self.lying > LIES { "on its side" } else { "upside down" };
            self.rode = self.rode();
            self.crash = Some(self.recorder.crash(&self.name, Why { what: what.into(), knock, yank, over, lying: self.lying }, &self.ground));
            let (at, go, spin) = (b.at, if thrown { speed(0, 4) } else { b.go }, b.turn * b.spin);
            self.fall = Some(Fall::new(&self.riding(1.0), |p| go + spin.cross(p - at)));
            self.bike.empty = true;
            self.news.push(News::Down);
        }
    }

    /// Checkpoints and laps.
    fn round(&mut self, from: DVec2, to: DVec2) {
        let (next, missed, began) = (self.laps.next, self.laps.missed, self.laps.since);
        if let Some(lap) = self.laps.step(&self.gates, from, to, self.time - STEP, STEP) {
            let tape = std::mem::take(&mut self.tape);
            // one with a penalty is not kept to ride against: it was shorter than its time
            self.made = lap.time.filter(|_| costs(lap.missed) == 0.0).map(|_| Demo::new(&self.name, tape));
            self.news.push(News::Lap(lap));
            self.ticks = 0;
        } else if self.laps.next != next {
            if self.laps.missed > missed {
                self.news.push(News::Missed(self.laps.missed));
            } else if let Some((t, s)) = began.zip(self.ghost.as_ref().and_then(|g| *g.splits.get(next)?)) {
                self.news.push(News::Split(self.time + costs(missed) - t - s));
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
        Pose::of(&self.seen(part), &self.limbs.between(part), self.bike.go.length(), &|x, z| self.ground.height(x, z))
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
