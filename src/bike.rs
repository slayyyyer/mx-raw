//! A motocross bike with its rider: a frame, bars, a fork, a swingarm, two wheels, a rider who moves up, down, forward
//! and back over it, and an engine. Weights, sizes and strengths are as measured in recorded laps; see README.
//!
//! Seen from the frame, x is to the right, y up and z back. Feet, pounds, seconds and radians. Every step is solved in
//! smaller parts, with whatever is stiff (tyres, stops, brakes, the clutch) taken at the speed it will have after it.
use std::collections::HashMap;
use std::f64::consts::FRAC_PI_4;

use glam::{DMat3, DQuat, DVec2, DVec3};

use crate::demo::State;
use crate::dirt::Ground;
use crate::engine::Engine;
use crate::jm::Ball;
pub use crate::setup::{Leg, Setup, MPH};
use crate::solve::{dot, solve, split, Row, Square, N};

pub const GRAVITY: f64 = 32.0;
pub const STEP: f64 = 1.0 / 128.0;
const PARTS: usize = 8;

// the ways it can move, after the six of the frame
pub const BAR: usize = 6;
pub const FORK: usize = 7;
pub const ARM: usize = 8;
pub const FRONT: usize = 9;
pub const REAR: usize = 10;
pub const UP: usize = 11;
pub const BACK: usize = 12;
pub const CRANK: usize = 13;

pub const RAKE: f64 = 28.1 * std::f64::consts::PI / 180.0;
pub const AXLE: DVec3 = DVec3::new(0.0, -0.909, -2.55); // the front one, with the fork all the way out
pub const PIVOT: DVec3 = DVec3::new(0.0, -0.245, 0.545);
pub const LONG: f64 = 1.95; // the swingarm
pub const OFFSET: f64 = 0.154; // the front axle lies so far before the line the bars turn about
pub const LOW: f64 = -21.5 * std::f64::consts::PI / 180.0; // the swingarm, with the shock all the way out and all the way in
pub const HIGH: f64 = 12.536 * std::f64::consts::PI / 180.0;
pub const RING: [f64; 2] = [5.0 / 6.0, 0.75]; // the middle of each tyre goes round so far from its axle, and is so thick
pub const TYRE: f64 = 0.3333; // and this thick
pub use crate::demo::LOCK;
const SEAT: f64 = 2.02; // how high the rider's body is when seated, and standing with straight arms
const TALL: f64 = 2.667;
const NEAR: f64 = 0.05; // how far back when seated with a foot out, and otherwise
const BACK_ON: f64 = 0.52;

const ALL: f64 = 381.0; // bike and rider these were measured with, pounds
const RIDER: f64 = 148.0;
const WHEELS: [f64; 2] = [24.2, 20.8]; // and what moves with them
const ROUND: [f64; 2] = [0.0247, 0.0222]; // how hard a wheel is to spin, for each unit of all weight
const BARS: f64 = 0.0302;

const SLIDES: f64 = 0.5; // a tyre that goes slower over the ground than this, feet a second, still rolls
const THROWS: f64 = 0.17; // the share of what is missing to its balance that a slide goes outward by
const DIGS: f64 = 0.4; // how much more of its load than the dirt's grip a sliding tyre gets, for 1 / cos of its lean
const FROM: f64 = 1.3; // past this one, which is 40 degrees
// how often what a spinning front wheel does to the bars of a real bike that rolls over is taken off here. In 2,600 recorded
// moments in the air and 3,400 on the ground, the stick comes out at nothing where it is let go and at no more than all the way
// over where it is held for about 2 in the air and 1.25 to 1.5 on the ground
const EASES: f64 = 1.5;
const DEEP: f64 = 0.25; // feet into the dirt from which on it gets no stiffer
const LIGHT: f64 = 20.0; // with fewer pounds on a wheel than this, the ground holds it back less and less
const THINGS: (f64, f64) = (25000.0, 2500.0); // the hardest anything but dirt pushes back: pounds a foot, and for each foot a second

/// What could not be read straight from a file or a flight, and was fitted to recorded laps instead.
#[derive(Clone, Debug)]
pub struct Body {
    pub offset: f64, // the front axle lies so far before the line the bars turn about, feet
    pub chain: f64,  // how much of the drive the chain puts into the swingarm; below nothing, as it runs over the pivot, it squats
    pub caliper: f64, // and the rear brake
    pub firm: f64,   // pounds with which dirt pushes back on a tyre a foot deep in it; that grows with the fourth power of the depth
    pub thud: (f64, f64), // and for each foot a second it goes in: so many pounds, and such a share of that push
    pub creep: f64,  // feet a second below which a tyre holds
    pub keeps: f64,  // and the same across the way it slides
    pub haul: f64,   // how much of the ground's drag pulls at the axle, and not only at the tread
    pub last: f64,   // times the ratio of the sprockets, for a recorded lap that was ridden on others
    pub lift: [f64; 2], // and the ground under each wheel lies so much higher than on the track as it is now
    pub rise: f64,   // how fast the nose may turn up on one wheel before the engine is cut, radians a second
    pub boot: Boot,
}

/// The leg that lifts it: it straightens at a set speed, as hard as that takes and as it can.
#[derive(Clone, Copy, Debug)]
pub struct Boot {
    pub out: f64,   // the foot stands so far to the side, from under the middle of the frame, feet
    pub ahead: f64, // and so far ahead of it
    pub slant: f64, // pounds it pushes to the outside for each pound it pushes up
    pub rate: f64,  // the share of its lean the bike loses in a second
    pub fast: f64,  // and never more than so many radians a second
    pub give: f64,  // so much slower than that, radians a second, it pushes as hard as it can
    pub most: f64,  // which is so many pounds at a walk
    pub walk: [f64; 2], // up to the first speed, and less and less up to the second
    pub steers: f64, // and so many times that while the rider steers into the lean, for a bike on its side
    pub bars: [f64; 2], // beginning with the bars at the first angle, radians, and all of it at the second
    pub fades: [f64; 2], // from the first speed on less, and none from the second on
    pub left: f64,  // the share it has left just before that
}

impl Default for Body {
    fn default() -> Body {
        Body { offset: OFFSET, chain: -0.2, caliper: 0.5, firm: 1.6e6, thud: (100.0, 0.2), creep: 0.1, keeps: 0.0002, haul: 0.5, last: 1.0, lift: [0.0; 2], rise: -0.15, boot: Boot { out: 1.3, ahead: 0.25, slant: 0.15, rate: 2.05, fast: 0.51, give: 0.1, most: 330.0, walk: [3.0, 8.0], steers: 4.3, bars: [0.265, 0.565], fades: [7.0, 15.0], left: 0.45 } }
    }
}

impl Body {
    /// What dirt does to a tyre so many feet deep in it: pounds, how fast those grow, and pounds for each foot a second.
    pub fn dirt(&self, deep: f64) -> (f64, f64, f64) {
        // no recorded landing goes deeper than a quarter of a foot; a wheel in a cliff meets a spring from there on
        let (soft, more) = (deep.clamp(0.0, DEEP), (deep - DEEP).max(0.0));
        let (push, stiff) = (self.firm * soft.powi(4), 4.0 * self.firm * soft.powi(3));
        (push + stiff * more, stiff, self.thud.0 + self.thud.1 * push)
    }

    /// How deep a tyre stands in it with so many pounds on it.
    pub fn sinks(&self, load: f64) -> f64 {
        (load / self.firm).sqrt().sqrt()
    }
}

/// Bars and body held to a recorded ride, to see whether the rest follows.
#[derive(Clone, Copy, Debug)]
pub struct Lead {
    pub bars: Option<(f64, f64)>, // where, and how fast
    pub wheels: Option<[f64; 2]>, // how fast they turn
    pub rider: (DVec2, DVec2),
}

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Controls {
    pub throttle: f64, // 0 to 1
    pub front: f64,
    pub rear: f64,
    pub clutch: f64, // 1 is pulled in
    pub steer: f64,  // -1 left, 1 right
    pub lean: f64,   // -1 forward, 1 back
    pub foot: bool,
    pub up: bool, // just pressed
    pub down: bool,
    pub back: bool,
}

/// A tyre on the ground, for the dirt it throws and the mark it leaves.
#[derive(Clone, Copy, Debug)]
pub struct Print {
    pub wheel: usize,
    pub at: DVec3,
    pub up: DVec3,
    pub along: DVec3, // the way it rolls
    pub load: f64,
    pub force: DVec3, // of the tyre on the ground, along the ground
    pub slide: DVec3, // of the tyre against the ground, feet a second
}

/// Everything on a track that can be ridden into, found by place.
#[derive(Default)]
pub struct Solid {
    balls: Vec<Ball>,
    cells: HashMap<(i32, i32), Vec<u32>>,
}

const CELL: f64 = 8.0;

impl Solid {
    pub fn new(balls: Vec<Ball>) -> Solid {
        let mut cells: HashMap<(i32, i32), Vec<u32>> = HashMap::new();
        for (k, b) in balls.iter().enumerate().filter(|(_, b)| b.at.is_finite() && b.radius > 0.0) {
            let reach = b.radius.min(200.0) + 1.5;
            let of = |v: f64| (v / CELL).floor() as i32;
            for i in of(b.at.z - reach)..=of(b.at.z + reach) {
                (of(b.at.x - reach)..=of(b.at.x + reach)).for_each(|j| cells.entry((i, j)).or_default().push(k as u32));
            }
        }
        Solid { balls, cells }
    }

    /// Those that may touch something up to a foot and a half from a place.
    pub fn near(&self, at: DVec3) -> impl Iterator<Item = &Ball> {
        let key = ((at.z / CELL).floor() as i32, (at.x / CELL).floor() as i32);
        self.cells.get(&key).into_iter().flatten().map(|&k| &self.balls[k as usize]).filter(move |b| b.at.distance_squared(at) < (b.radius + 1.5).powi(2))
    }
}

/// A whip that was thrown on the lip.
#[derive(Clone, Copy, Default)]
struct Whip {
    thrown: f64, // how much of one, to the right
    from: (f64, f64), // how far it leaned and pointed to the right there, which counts for less and less on the way back
    round: f64,  // how far it has come, 0 to 1
    most: f64,   // and was
    goes: f64,   // how fast it does
    size: f64,   // how much there is time for
    firm: f64,   // how firmly the rider turns it, 0 to 1
    asked: f64,  // seconds for which the stick has pointed that way, to the right
    out: f64,    // seconds it takes to go all the way, and to come back
    back: f64,
}

impl Whip {
    /// How much of it there is to be in so many seconds. It leaves the lip fast, slows down at the top and comes back gently.
    fn over(&self, soon: f64) -> f64 {
        let round = (self.round + self.goes * soon).clamp(0.0, 1.0);
        let most = self.most.max(round).max(1e-6);
        (most * std::f64::consts::FRAC_PI_2).sin() * if round < most { smooth(round / most) } else { 1.0 }
    }
}

#[derive(Clone)]
pub struct Bike {
    pub engine: Engine,
    pub setup: Setup,
    pub at: DVec3, // the middle of the frame
    pub turn: DQuat,
    pub go: DVec3, // feet a second
    pub spin: DVec3, // about the frame's own axes
    pub bars: f64, // to the left
    pub fork: f64, // feet it is pressed in
    pub arm: f64,
    pub rider: DVec2, // up and back
    pub wheels: [f64; 2], // how far they have turned
    pub rates: [f64; N - 6],
    pub gear: usize, // from 0; there is no neutral, which one press too many into a corner would find
    pub load: [f64; 2], // pounds on each wheel
    pub prints: Vec<Print>,
    pub foot: Option<f64>, // the side it is out on: -1 left, 1 right
    pub hand: f64, // how far the throttle is open
    pub gas: f64, // and what the engine is given of it
    pub hit: [f64; 2], // the hardest knock on the frame and on the rider in the last step, pounds
    pub empty: bool, // nobody on it
    pub body: Body,
    pub lead: Option<Lead>,
    hold: [f64; 2], // pounds each tyre could hold at best
    rolls: [f64; 2], // seconds since each wheel was on the ground
    slid: [Option<DVec2>; 2], // which way each tyre slid over the ground a moment ago, ahead and to the right
    land: f64, // how far landing damping has come up
    calm: f64, // seconds on the ground
    whip: Whip,
    bank: f64, // how far the ground under it falls away to the right, radians, over the last moments
    held: f64, // seconds for which the foot stays out yet
    shifted: f64, // seconds since
}

const FURTHEST: f64 = 0.95; // radians of lean
const DEEPER: f64 = 0.10; // and so much further on the gas, once it is no slow corner any more
const FIRMER: f64 = 0.45; // and how much harder a helping rider steers there than the lean alone asks for, or it hangs over and hardly turns
const HOLDS: f64 = 0.4; // how much more a tyre holds in a deep lean on the gas for a rider who helps
const WHIPS: (f64, f64) = (0.55, 0.6); // radians a full stick lays it over in the air, and turns its nose
const PULLS: (f64, f64) = (1.0, 1.1); // and how much further than that with the front pulled up as well
const FLAT: (f64, f64) = (1.4, 0.2); // radians a whip thrown off the lip lays it over, and with the body back as well
const SWEEPS: (f64, f64) = (1.35, 0.3); // and brings its nose round
const TIPS: (f64, f64, f64) = (0.35, 1.0, 0.4); // radians its front goes up on the way out, dives on the way back, and is lower where it lies flat
const DEEPEST: f64 = 0.9; // radians, and never further down than this
const LEVELS: (f64, f64, f64) = (0.6, 0.5, 0.2); // seconds before it lands it begins to come level, how much sooner for each second a long one takes to come back, and when it is
const AIMS: (f64, f64) = (0.25, 0.35); // how much of the way it is off the bars point back to where it flies, and radians at most
const STANDS: f64 = 0.6; // how much sooner than it comes round it stands up again
const ASKED: (f64, f64) = (0.85, 0.02); // how much of a whip the stick alone throws, without the bike leaning yet: on the lip, and in the air
const CARVES: (f64, f64) = (1.8, 600.0); // how fast it goes round before the wheels leave the lip, radians a second, and how firmly
const OUT: f64 = 0.5; // seconds at least until it is all the way there; longer on a long jump
const COMES: f64 = 0.9; // and to come back
const TURNS: (f64, f64) = (8.0, 350.0); // how fast a rider turns the bike to where they want it then, and how firmly
const LETS: f64 = 0.55; // how much less the rear holds on a lip with the stick over, so that it steps out into a whip
const CALMS: f64 = 80.0; // how firmly a helping rider stills it up there, for each radian a second
const CROOKED: f64 = 0.1; // radians a landing may be off before a helping rider puts it right
const STEERS: f64 = 120.0; // foot-pounds on the bars for each radian a second it turns too little
const ANSWERS: f64 = 250.0; // pounds, below which a front wheel hardly steers
const HIPS: f64 = 300.0; // how hard a helping rider turns the bike while it does not, for each radian a second that is missing
const LOOSE: f64 = 0.2; // radians the rear may step out in a corner before a helping rider gathers it up
const SLANTS: f64 = 0.15; // radians the ground may rise inside a corner before a helping rider leans less for it
const SETTLES: f64 = 100.0; // how firmly it is held as it comes up, for each radian a second
const SQUEEZED: f64 = 0.8; // how much of the front brake a helping rider takes back in a corner
const DRAGS: f64 = 0.15; // how much of what the rear tyre holds the engine may take of it in a corner with the gas shut
const EASED: f64 = 0.3; // how much of the gas a helping rider takes back in a fast corner
const TIGHT: f64 = 7.0; // feet, the radius of the tightest corner a helping rider leans for

/// Pushes of the rider: how hard, and how much less for each radian a second.
#[derive(Clone, Copy, Default)]
struct Help {
    roll: (f64, f64), // to the right
    nose: (f64, f64), // up
    yaw: (f64, f64), // to the left
    bars: (f64, f64), // to the left
    less: f64, // how much is gone of what the stick and the handling settings do to them
}

/// A weight at a point of the bike, and how it goes along as something moves.
struct Lump {
    mass: f64,
    at: DVec3,
    ways: [(usize, DVec3); 2],
    bent: DVec3, // it moves on a circle: for each unit of its first way's speed squared
}

/// Something that turns about an axis.
struct Rotor {
    axis: DVec3,
    round: f64,
    flat: f64, // about any line across it
    ways: [(usize, DVec3); 2],
}

/// Where everything is at one moment.
struct Shape {
    to: DMat3, // from the frame to the world
    column: DVec3, // the line the bars turn about, up
    axles: [DVec3; 2],
    axes: [DVec3; 2], // of the wheels, to the right
    lumps: [Lump; 4],
    rotors: [Rotor; 3],
    frame: DMat3,
    offset: f64,
}

impl Shape {
    /// How fast a wheel turns over the ground, and not against the bike.
    fn rolls(&self, w: usize) -> Row {
        let mut way = unit(FRONT + w);
        (0..3).for_each(|i| way[3 + i] = -self.axes[w][i]);
        if w == 0 { way[BAR] = -self.axes[0].dot(self.column); }
        way
    }
}

/// What pulls along some mix of the ways to move: `force`, less `drag` for each unit of speed that way.
struct Pull {
    way: Row,
    force: f64,
    drag: f64,
}

/// What only ever holds back, with `most` at most.
struct Rub {
    way: Row,
    most: f64,
    slow: f64, // below this speed it gives a little
}

#[derive(Clone, Copy, PartialEq)]
enum Of {
    Wheel(usize),
    Frame,
    Rider,
    Foot,
}

/// A place where it touches the ground or something else.
struct Touch {
    of: Of,
    at: DVec3, // in the world
    up: DVec3,
    along: DVec3,
    ways: [Row; 3], // out of it, along it and across
    force: f64,
    stiff: f64,
    drag: f64,
    grip: Option<f64>, // none on the ground, where it depends on the dirt
    load: f64,
    on: bool,
}

/// Pounds the ground holds a rolling wheel back with.
fn held(k: &crate::dirt::Kind, v: f64, load: f64) -> f64 {
    k.roll(v, load) * (load / LIGHT).min(1.0)
}

/// How a tyre holds on dirt, as recorded laps show it. Once it slides it keeps sliding the same way over the ground: along
/// that way the ground only holds it back, and across it the tyre stays where it is as if it did not slide.
struct Tread {
    rows: [Row; 2],   // along the way it slides, and across
    way: DVec2,       // which way that is: ahead and to the right, as the wheel rolls
    axle: Row,        // ahead, but pushed at the axle instead of the tread
    side: Row,        // to the right
    yaw: Row,         // how fast all of them turn over the ground
    up: DVec2,        // the wheel's own up: out of the ground, and to the right
    press: f64,       // what presses on it along its own up, for each pound out of the ground
    haul: f64,        // pounds that pull the axle back
    slides: bool,     // it did so already
    drags: [f64; 2],  // how hard each row is held, pounds for each foot a second
    gives: [f64; 2],  // and how many feet a second faster each goes within a part for one pound more
    drifts: [f64; 2], // and from which speed on: what the wheel's own turning adds within a tick
}

impl Tread {
    fn new(s: &Shape, w: usize, t: &Touch, was: &Row, haul: f64, slid: Option<DVec2>, h: f64) -> Tread {
        let rolls = s.rolls(w);
        let axle: Row = std::array::from_fn(|i| t.ways[1][i] - t.ways[1][FRONT + w] * rolls[i]);
        let side = t.ways[2];
        let turned = |d: DVec2| -> Row { std::array::from_fn(|i| d.x * t.ways[1][i] + d.y * side[i]) };
        let axis = s.to * s.axes[w];
        let up = axis.cross(t.along).normalize_or(t.up);
        // the way it rolls is level across the axle, so that turns it over the ground, and so does pitching while it leans
        let long = t.up.cross(axis).length().max(0.05);
        let turns = |e: DVec3| t.up.dot(t.along.cross(t.up.cross((s.to * e).cross(axis)))) / long;
        let mut yaw = [0.0; N];
        [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate().for_each(|(i, e)| yaw[3 + i] = turns(e));
        if w == 0 { yaw[BAR] = turns(s.column); }
        let slips = DVec2::new(dot(&t.ways[1], was), dot(&side, was));
        let way = match slid {
            Some(d) => {
                // Over the ground it stays as it was, but for two things. As the wheel turns, its round tyre touches the ground
                // elsewhere, where the surface goes another way; and it goes outward where the bike turns harder than it leans.
                let (by, goes, sine) = (dot(&yaw, was) * h, dot(&axle, was), -t.up.dot(axis));
                let cosine = (1.0 - sine * sine).max(0.0).sqrt();
                let round = RING[w] * sine * sine / (RING[w] + TYRE * cosine) * (goes - slips.x) * by;
                let thrown = THROWS * cosine * (cosine * goes * by + GRAVITY * sine * h);
                DVec2::new(d.x - d.y * by, d.y + d.x * by + round + thrown).normalize_or(DVec2::X)
            }
            None if slips.length() > SLIDES => slips.normalize(),
            None => DVec2::X,
        };
        Tread {
            rows: [turned(way), turned(way.perp())], way, axle, side, yaw, up: DVec2::new(up.dot(t.up), up.dot(t.along.cross(t.up))),
            press: up.dot(t.up).max(0.2), slides: slid.is_some(), haul: haul * dot(&axle, was).clamp(-1.0, 1.0), drags: [0.0; 2], gives: [0.0; 2], drifts: [0.0; 2],
        }
    }

    /// Held with so many pounds at most along and across, and with less below so many feet a second.
    fn hold(&mut self, most: [f64; 2], least: [f64; 2], now: &Row, h: f64) {
        // only the way the whole bike goes, and not what turns or moves on it
        let goes = |r: &Row| (0..3).map(|i| r[i] * now[i]).sum::<f64>();
        let shift = DVec2::new(goes(&self.side), -goes(&self.axle)) * dot(&self.yaw, now) * h;
        self.drifts = if self.slides { [0.0; 2] } else { [self.way.dot(shift), self.way.perp().dot(shift)] };
        self.drags = std::array::from_fn(|i| {
            // what it takes, from how fast it went with the last ones: as much as there is, unless that stops it
            let (v, had, gives) = ((dot(&self.rows[i], now) - self.drifts[i]).abs(), self.drags[i], self.gives[i]);
            let full = most[i] / least[i];
            if v <= least[i] * (1.0 + (full - had) * gives) { full } else { most[i] * (1.0 - had * gives) / (v - most[i] * gives) }
        });
    }

    /// Pounds from the ground, ahead and to the right.
    fn force(&self, now: &Row) -> DVec2 {
        let f = |i: usize| -self.drags[i] * (dot(&self.rows[i], now) - self.drifts[i]);
        self.way * f(0) + self.way.perp() * f(1)
    }

    /// Which way it slid, if it did, as it goes on from there.
    fn slid(t: &Touch, now: &Row) -> Option<DVec2> {
        Some(DVec2::new(dot(&t.ways[1], now), dot(&t.ways[2], now))).filter(|d| d.length() > SLIDES)
    }

    /// What came of it, pressed on with this load, and how far each row gives in equations that were split.
    fn pressed(&mut self, load: f64, now: &Row, a: &Square, h: f64) {
        let side = if load > 0.0 { self.force(now).y / load } else { 0.0 };
        self.press = (self.up.x + side * self.up.y).clamp(0.2, 2.5);
        self.gives = self.rows.map(|r| {
            let mut x = r;
            solve(a, &mut x);
            dot(&r, &x) * h
        });
    }
}

fn unit(k: usize) -> Row {
    let mut r = [0.0; N];
    r[k] = 1.0;
    r
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

impl Bike {
    pub fn new(name: &str, setup: Setup) -> Bike {
        Bike {
            engine: Engine::of(name), setup, at: DVec3::ZERO, turn: DQuat::IDENTITY, go: DVec3::ZERO, spin: DVec3::ZERO, bars: 0.0, fork: 0.0, arm: LOW, rider: DVec2::new(SEAT, 0.5),
            wheels: [0.0; 2], rates: [0.0; N - 6], gear: 1, load: [0.0; 2], prints: vec![], foot: None, hand: 0.0, gas: 0.0, hit: [0.0; 2], empty: false, body: Body::default(), lead: None,
            hold: [0.0; 2], rolls: [9.0; 2], slid: [None; 2], land: 0.0, calm: 0.0, whip: Whip::default(), bank: 0.0, held: 0.0, shifted: 9.0,
        }
    }

    /// Stands it on the ground. At `way` 0 it looks north, along -z, and turns left from there.
    pub fn place(&mut self, g: &Ground, at: DVec2, way: f64) {
        let ahead = DVec2::new(-way.sin(), -way.cos());
        let under = |d: f64| g.height(at.x + ahead.x * d, at.y + ahead.y * d);
        (self.fork, self.arm) = (0.145 * self.setup.fork.long, LOW + 0.2 * (HIGH - LOW));
        (self.bars, self.go, self.spin, self.rates, self.wheels) = (0.0, DVec3::ZERO, DVec3::ZERO, [0.0; N - 6], [0.0; 2]);
        self.rates[CRANK - 6] = self.engine.idle * std::f64::consts::PI / 30.0;
        self.rider = DVec2::new(SEAT, NEAR);
        (self.foot, self.load, self.hold, self.rolls, self.slid, self.land, self.calm, self.gear) = (Some(-1.0), [ALL / 2.0; 2], [0.0; 2], [0.0; 2], [None; 2], 0.0, 1.0, 1);
        let s = self.shape();
        let (f, r) = (s.axles[0], s.axles[1]);
        let pitch = ((under(-f.z) - under(-r.z)) / (r.z - f.z)).atan() - ((f.y - r.y) / (r.z - f.z)).atan();
        self.turn = DQuat::from_rotation_y(way) * DQuat::from_rotation_x(pitch);
        let low = self.turn * r;
        self.at = DVec3::new(at.x, 0.0, at.y);
        self.at.y = g.height(self.at.x + low.x, self.at.z + low.z) + (RING[1] + TYRE - self.body.sinks(ALL / 2.0)) * (1.0 + pitch * pitch / 2.0) - low.y;
    }

    /// Sets it going straight ahead with its wheels rolling.
    pub fn push(&mut self, speed: f64) {
        self.go = self.turn * -DVec3::Z * speed;
        (self.rates[FRONT - 6], self.rates[REAR - 6]) = (speed / (RING[0] + TYRE), speed / (RING[1] + TYRE));
        let top = self.engine.limit * std::f64::consts::PI / 30.0;
        let gear = (0..self.engine.gears.len()).find(|&g| self.ratio(g) * self.rates[REAR - 6] < top * 0.75).unwrap_or(self.engine.gears.len() - 1);
        self.gear = gear.max(1);
        self.rates[CRANK - 6] = (self.ratio(gear.max(1)) * self.rates[REAR - 6]).max(self.engine.idle * std::f64::consts::PI / 30.0);
        (self.foot, self.slid) = (None, [None; 2]);
    }

    fn ratio(&self, gear: usize) -> f64 {
        self.body.last * self.engine.ratio(gear, self.setup.sprockets.0, self.setup.sprockets.1)
    }

    pub fn rpm(&self) -> f64 {
        self.rates[CRANK - 6] * 30.0 / std::f64::consts::PI
    }

    /// How far over it is, to the right.
    pub fn lean(&self) -> f64 {
        f64::atan2(-(self.turn * DVec3::X).y, (self.turn * DVec3::Y).y)
    }

    /// How fast the rider goes, who is thrown about with the bike and moves on it.
    pub fn riders(&self) -> DVec3 {
        let r = DVec3::new(0.0, self.rider.x, self.rider.y);
        self.go + self.turn * (self.spin.cross(r) + DVec3::new(0.0, self.rates[UP - 6], self.rates[BACK - 6]))
    }

    /// Whether it is on its wheels, more or less.
    pub fn up(&self) -> bool {
        (self.turn * DVec3::Y).y > 0.2
    }

    pub fn fork_share(&self) -> f64 {
        (self.fork / self.setup.fork.long).clamp(0.0, 1.0)
    }

    pub fn shock_share(&self) -> f64 {
        ((self.arm - LOW) / (HIGH - LOW)).clamp(0.0, 1.0)
    }

    /// The middle of each wheel.
    pub fn axles(&self) -> [DVec3; 2] {
        let s = self.shape();
        s.axles.map(|a| self.at + s.to * a)
    }

    pub fn state(&self) -> State {
        let turns = |a: f64| (a / std::f64::consts::TAU).rem_euclid(1.0);
        State {
            time: 0.0, at: self.at, turn: self.turn, bars: self.bars, fork: self.fork_share(), shock: self.shock_share(), rider: self.turn * DVec3::new(0.0, self.rider.x, self.rider.y),
            front: turns(self.wheels[0]), rear: turns(self.wheels[1]), throttle: self.hand, foot: self.foot.is_some(), gear: Some(self.gear), rpm: self.rpm(),
        }
    }

    /// What tyres, landing damping, foot and gears still know of the last moments.
    pub fn recent(&self) -> [f64; 12] {
        let [a, b] = self.slid.map(|s| s.unwrap_or(DVec2::INFINITY));
        [self.hold[0], self.hold[1], self.rolls[0], self.rolls[1], a.x, a.y, b.x, b.y, self.land, self.calm, self.held, self.shifted]
    }

    pub fn recall(&mut self, r: [f64; 12]) {
        let slid = |k: usize| Some(DVec2::new(r[k], r[k + 1])).filter(|s| s.is_finite());
        (self.hold, self.rolls, self.slid) = ([r[0], r[1]], [r[2], r[3]], [slid(4), slid(6)]);
        (self.land, self.calm, self.held, self.shifted) = (r[8], r[9], r[10], r[11]);
    }

    /// Goes on from where another bike is.
    pub fn carry(&mut self, b: &Bike) {
        (self.at, self.turn, self.go, self.spin, self.rates, self.wheels) = (b.at, b.turn, b.go, b.spin, b.rates, b.wheels);
        (self.bars, self.fork, self.arm, self.rider, self.foot, self.empty) = (b.bars, b.fork, b.arm, b.rider, b.foot, b.empty);
        (self.load, self.hold, self.rolls, self.slid, self.land, self.calm) = (b.load, b.hold, b.rolls, b.slid, b.land, b.calm);
        self.whip = b.whip;
        self.gear = b.gear.min(self.engine.gears.len() - 1);
    }

    /// Takes over a recorded moment, and how fast it was going.
    pub fn take(&mut self, s: &State, go: DVec3, spin: DVec3, rates: [f64; N - 6]) {
        (self.at, self.turn, self.go, self.spin, self.rates) = (s.at, s.turn, go, spin, rates);
        (self.bars, self.fork, self.arm) = (s.bars, s.fork * self.setup.fork.long, LOW + s.shock * (HIGH - LOW));
        let r = s.turn.inverse() * s.rider;
        self.rider = DVec2::new(r.y, r.z);
        self.gear = s.gear.unwrap_or(self.gear);
        self.foot = s.foot.then(|| if self.lean() < 0.0 { -1.0 } else { 1.0 });
        (self.load, self.hold, self.rolls, self.slid, self.land, self.calm) = ([0.0; 2], [0.0; 2], [0.0; 2], [None; 2], 0.0, 1.0);
        (self.wheels, self.shifted) = ([s.front * std::f64::consts::TAU, s.rear * std::f64::consts::TAU], 9.0);
    }

    fn shape(&self) -> Shape {
        let (sr, cr) = RAKE.sin_cos();
        let (column, ahead) = (DVec3::new(0.0, cr, sr), DVec3::new(0.0, sr, -cr));
        let (sb, cb) = self.bars.sin_cos();
        let (out, over) = (ahead * cb - DVec3::X * sb, -ahead * sb - DVec3::X * cb); // where the axle lies from that line, and how it goes along
        let axis = DVec3::X * cb + ahead * sb;
        let front = AXLE + (out - ahead) * self.body.offset + column * self.fork;
        let (sa, ca) = self.arm.sin_cos();
        let rear = PIVOT + LONG * DVec3::new(0.0, sa, ca);
        let pound = 1.0 / GRAVITY;
        // measured for one weight of bike; a lighter one is as much easier to turn
        let bike = self.engine.weight / (ALL - 150.0);
        let size = ALL * pound * (0.55 * bike + 0.45);
        let moving = if self.empty { 0.5 } else { RIDER * self.setup.share } * pound;
        let rest = if self.empty { 0.0 } else { RIDER * (1.0 - self.setup.share) } * pound;
        let wheels = [WHEELS[0] * pound * bike, WHEELS[1] * pound * bike];
        let frame = (self.engine.weight - WHEELS[0] * bike - WHEELS[1] * bike) * pound + rest;
        let (rf, rr) = (ROUND[0] * ALL * pound * bike, ROUND[1] * ALL * pound * bike);
        let none = (0, DVec3::ZERO);
        Shape {
            to: DMat3::from_quat(self.turn), column, axles: [front, rear], axes: [axis, DVec3::X],
            lumps: [
                Lump { mass: frame, at: DVec3::ZERO, ways: [none; 2], bent: DVec3::ZERO },
                Lump { mass: wheels[0], at: front, ways: [(BAR, over * self.body.offset), (FORK, column)], bent: -out * self.body.offset },
                Lump { mass: wheels[1], at: rear, ways: [(ARM, LONG * DVec3::new(0.0, ca, -sa)), none], bent: -LONG * DVec3::new(0.0, sa, ca) },
                Lump { mass: moving, at: DVec3::new(0.0, self.rider.x, self.rider.y), ways: [(UP, DVec3::Y), (BACK, DVec3::Z)], bent: DVec3::ZERO },
            ],
            rotors: [
                Rotor { axis: column, round: BARS * ALL * pound, flat: 0.0, ways: [(BAR, column), none] },
                Rotor { axis, round: rf, flat: rf / 2.0, ways: [(BAR, column), (FRONT, -axis)] },
                Rotor { axis: DVec3::X, round: rr, flat: rr / 2.0, ways: [(REAR, -DVec3::X), none] },
            ],
            frame: DMat3::from_cols(DVec3::new(0.84, 0.0, 0.0), DVec3::new(0.0, 0.639, 0.153), DVec3::new(0.0, 0.153, 0.34)) * size,
            offset: self.body.offset,
        }
    }

    /// How hard it is to move every way at once.
    fn masses(s: &Shape) -> Square {
        let mut m = [[0.0; N]; N];
        m[CRANK][CRANK] = 1.0;
        for i in 0..3 {
            for j in 0..3 {
                m[3 + i][3 + j] = s.frame.col(j)[i];
            }
        }
        for l in &s.lumps {
            let mut ways = [(0, DVec3::ZERO); 8];
            for (i, e) in [DVec3::X, DVec3::Y, DVec3::Z].into_iter().enumerate() {
                (ways[i], ways[3 + i]) = ((i, e), (3 + i, e.cross(l.at)));
            }
            (ways[6], ways[7]) = (l.ways[0], l.ways[1]);
            for &(i, a) in &ways {
                ways.iter().for_each(|&(j, b)| m[i][j] += l.mass * a.dot(b));
            }
        }
        for r in &s.rotors {
            let ways = [(3, DVec3::X), (4, DVec3::Y), (5, DVec3::Z), r.ways[0], r.ways[1]];
            for &(i, a) in &ways {
                ways.iter().for_each(|&(j, b)| m[i][j] += r.flat * a.dot(b) + (r.round - r.flat) * r.axis.dot(a) * r.axis.dot(b));
            }
        }
        m
    }

    /// Weight, and what swinging and spinning about does by itself.
    fn swing(s: &Shape, u: &Row) -> Row {
        let mut f = [0.0; N];
        let (w, down) = (DVec3::new(u[3], u[4], u[5]), s.to.transpose() * DVec3::new(0.0, -GRAVITY, 0.0));
        let own = -w.cross(s.frame * w);
        (0..3).for_each(|i| f[3 + i] += own[i]);
        for l in &s.lumps {
            let rate = l.ways[0].1 * u[l.ways[0].0] + l.ways[1].1 * u[l.ways[1].0];
            let pull = l.mass * (down - w.cross(w.cross(l.at)) - 2.0 * w.cross(rate) - l.bent * u[l.ways[0].0].powi(2));
            let about = l.at.cross(pull);
            (0..3).for_each(|i| { f[i] += pull[i]; f[3 + i] += about[i]; });
            l.ways.iter().for_each(|&(i, a)| f[i] += pull.dot(a));
        }
        for r in &s.rotors {
            let first = r.ways[0].1 * u[r.ways[0].0];
            let second = r.ways[1].1 * u[r.ways[1].0];
            let all = w + first + second;
            // the first is fixed to the frame, the second to what the first turns
            let change = w.cross(first) + (w + first).cross(second);
            let times = |v: DVec3| r.flat * v + (r.round - r.flat) * r.axis * r.axis.dot(v);
            let pull = -(times(change) + all.cross(times(all)));
            (0..3).for_each(|i| f[3 + i] += pull[i]);
            r.ways.iter().for_each(|&(i, a)| f[i] += pull.dot(a));
        }
        f
    }

    fn speeds(&self, s: &Shape) -> Row {
        let v = s.to.transpose() * self.go;
        std::array::from_fn(|i| match i { 0..=2 => v[i], 3..=5 => self.spin[i - 3], _ => self.rates[i - 6] })
    }

    /// What it all weighs, where its balance point is, and how much it moves and turns about that.
    pub fn momentum(&self) -> (f64, DVec3, DVec3, DVec3) {
        let s = self.shape();
        let (m, u) = (Self::masses(&s), self.speeds(&s));
        let p = |i: usize| (0..N).filter(|&k| k != CRANK).map(|k| m[i][k] * u[k]).sum::<f64>();
        let (go, turn) = (s.to * DVec3::new(p(0), p(1), p(2)), s.to * DVec3::new(p(3), p(4), p(5)));
        let mass: f64 = s.lumps.iter().map(|l| l.mass).sum();
        let mid = s.to * (s.lumps.iter().map(|l| l.at * l.mass).sum::<DVec3>() / mass);
        (mass, self.at + mid, go, turn - mid.cross(go))
    }

    /// How a point of one of its parts goes along a direction, both seen from the frame.
    fn way(s: &Shape, of: Of, at: DVec3, along: DVec3) -> Row {
        let mut r = [0.0; N];
        let about = at.cross(along);
        (0..3).for_each(|i| { r[i] = along[i]; r[3 + i] = about[i]; });
        match of {
            Of::Wheel(0) => {
                r[BAR] = along.dot(s.column.cross(at - AXLE)) - along.dot(DVec3::X) * s.offset; // the line lies behind the axle
                r[FORK] = along.dot(s.column);
                r[FRONT] = along.dot((at - s.axles[0]).cross(s.axes[0]));
            }
            Of::Wheel(_) => {
                r[ARM] = along.dot(s.lumps[2].ways[0].1);
                r[REAR] = along.dot((at - s.axles[1]).cross(DVec3::X));
            }
            Of::Rider => (r[UP], r[BACK]) = (along.y, along.z),
            _ => {}
        }
        r
    }

    fn touch(&self, s: &Shape, of: Of, at: DVec3, up: DVec3, along: DVec3, (force, stiff, drag): (f64, f64, f64), grip: Option<f64>) -> Touch {
        let back = s.to.transpose();
        let along = (along - up * along.dot(up)).try_normalize().unwrap_or(up.any_orthonormal_vector());
        let across = along.cross(up);
        let from = back * (at - self.at);
        Touch { of, at, up, along, ways: [up, along, across].map(|d| Self::way(s, of, from, back * d)), force, stiff, drag, grip, load: 0.0, on: true }
    }

    /// Where a ring of a tyre lies in the ground deepest: once, or twice before a face. The ground holds the outside of
    /// the tyre, as round as it is: a wheel rolls as far with every turn however hard it is pressed.
    fn tyre(g: &Ground, middle: DVec3, axis: DVec3, ring: f64, lift: f64, out: &mut Vec<(DVec3, DVec3, f64)>) {
        let far = ring + TYRE;
        let (top, wall) = g.around(middle.x, middle.z, far);
        if middle.y - top > far {
            return;
        }
        let n = g.normal(middle.x, middle.z);
        let Some(down) = (axis * n.dot(axis) - n).try_normalize() else { return };
        let ahead = down.cross(axis);
        let look = |a: f64| {
            let s = middle + (down * a.cos() + ahead * a.sin()) * ring;
            let (n, d) = if wall { g.off(s, far) } else {
                let n = g.normal(s.x, s.z);
                let q = s - n * ((s.y - g.height(s.x, s.z)) * n.y);
                let n = g.normal(q.x, q.z);
                (n, (s - DVec3::new(q.x, g.height(q.x, q.z), q.z)).dot(n))
            };
            (s - n * TYRE, n, TYRE + lift - d)
        };
        const WIDE: f64 = 10.0 * std::f64::consts::PI / 180.0;
        // its lower half, or all the way round where something may stand beside it
        let many = if wall { 36 } else { 21 };
        let all: [_; 36] = std::array::from_fn(|i| if i < many { look((i as f64 - 10.0) * WIDE) } else { (middle, n, f64::MIN) });
        for i in 0..many {
            let (a, b, c) = (all[(i + 35) % 36].2, all[i].2, all[(i + 1) % 36].2);
            if b <= -0.02 || b < a || b <= c {
                continue;
            }
            let mut best = all[i];
            if a > f64::MIN && c > f64::MIN {
                let t = look((i as f64 - 10.0 + ((a - c) / (2.0 * (a - 2.0 * b + c)).min(-1e-9)).clamp(-0.5, 0.5)) * WIDE);
                if t.2 >= best.2 { best = t; }
            }
            if best.2 > 0.0 { out.push(best); }
        }
    }

    /// How deep each tyre lies in the ground, below nothing if it is above.
    pub fn deep(&self, g: &Ground) -> [f64; 2] {
        let s = self.shape();
        [0, 1].map(|w| {
            let (middle, axis) = (self.at + s.to * s.axles[w], s.to * s.axes[w]);
            let n = g.normal(middle.x, middle.z);
            let Some(down) = (axis * n.dot(axis) - n).try_normalize() else { return -9.0 };
            (-9..10).map(|i| {
                let a = i as f64 * 0.17;
                let p = middle + (down * a.cos() + down.cross(axis) * a.sin()) * RING[w];
                let n = g.normal(p.x, p.z);
                TYRE - (p.y - g.height(p.x, p.z)) * n.y
            }).fold(f64::MIN, f64::max)
        })
    }

    fn touches(&self, s: &Shape, g: &Ground, solid: &Solid) -> Vec<Touch> {
        let mut out = Vec::new();
        let world = |p: DVec3| self.at + s.to * p;
        // of two things that touch, the softer one gives
        let hard = |deep: f64, a: (f64, f64), b: (f64, f64)| (a.0.min(b.0) * deep, a.0.min(b.0), a.1.min(b.1));
        let mut found = Vec::new();
        for w in 0..2 {
            let (middle, axis) = (world(s.axles[w]), s.to * s.axes[w]);
            found.clear();
            Self::tyre(g, middle, axis, RING[w], self.body.lift[w], &mut found);
            out.extend(found.iter().map(|&(at, up, deep)| {
                let along = up.cross(axis).normalize_or(up.any_orthonormal_vector());
                self.touch(s, Of::Wheel(w), at, up, along, self.body.dirt(deep), None)
            }));
            for b in solid.near(middle) {
                let from = b.at - middle;
                let ring = (from - axis * from.dot(axis)).normalize_or(-DVec3::Y) * RING[w];
                let far = |c: DVec3, r: f64| (c, r + b.radius - c.distance(b.at));
                let (c, deep) = [far(middle + ring, TYRE), far(middle, 0.5)].into_iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
                if deep > 0.0 {
                    let up = (c - b.at).normalize_or(DVec3::Y);
                    out.push(self.touch(s, Of::Wheel(w), b.at + up * b.radius, up, up.cross(axis), hard(deep, (b.spring, b.damping), THINGS), Some(b.friction)));
                }
            }
        }
        // the frame's own shape and the rider's
        const FRAME: [(f64, f64, f64); 6] = [(-0.25, -0.1, 0.5), (-0.275, 0.5, 0.5), (0.8, -0.9, 0.84375), (0.6, 1.4, 0.75), (0.6, 2.3, 0.75), (0.7, 0.3, 0.75)];
        const BODY: [(f64, f64, f64); 3] = [(0.5, 0.5, 0.6), (1.0, 0.0, 0.6), (2.0, -0.5, 0.6)];
        let rider = DVec3::new(0.0, self.rider.x, self.rider.y);
        let balls = FRAME.iter().map(|b| (Of::Frame, DVec3::new(0.0, b.0, b.1), b.2, THINGS, 0.4))
            .chain(BODY.iter().filter(|_| !self.empty).map(|b| (Of::Rider, rider + DVec3::new(0.0, b.0, b.1), b.2, (2500.0, 250.0), 0.7)));
        for (of, at, radius, stiff, grip) in balls {
            // a frame is narrower than its balls are round
            let wide = if of == Of::Frame { radius - 0.4 } else { 0.0 };
            for side in if wide > 0.0 { &[-1.0, 1.0][..] } else { &[0.0][..] } {
                let c = world(at);
                let n = g.normal(c.x, c.z);
                let lean = (s.to * DVec3::X).dot(n) * side;
                if *side != 0.0 && lean > 0.0 {
                    continue;
                }
                let deep = radius - wide * lean.abs().min(1.0) - (c.y - g.height(c.x, c.z)) * n.y;
                if deep > 0.0 {
                    out.push(self.touch(s, of, c - n * (radius - deep), n, self.go, hard(deep, stiff, stiff), Some(grip)));
                }
            }
            let c = world(at);
            for b in solid.near(c) {
                let deep = radius + b.radius - c.distance(b.at);
                if deep > 0.0 {
                    let up = (c - b.at).normalize_or(DVec3::Y);
                    out.push(self.touch(s, of, b.at + up * b.radius, up, self.go, hard(deep, (b.spring, b.damping), stiff), Some(b.friction.min(grip))));
                }
            }
        }
        // the leg on the side it leans to, which only ever pushes it up
        let far = self.foot.map_or(0.0, |side| side * self.lean());
        let wheels: Vec<DVec3> = out.iter().filter(|t| matches!(t.of, Of::Wheel(_))).map(|t| t.at).collect();
        if let (Some(side), false, false, true) = (self.foot, self.empty, wheels.is_empty(), far < 1.45) {
            let (b, v) = (&self.body.boot, self.go.length());
            // at a walk it holds the bike whatever the rider does; faster than that only while the bars are turned into the lean,
            // or the bike would steer like one with three wheels
            let part = |x: f64, [from, to]: [f64; 2]| ((x - from) / (to - from)).clamp(0.0, 1.0);
            let steers = if v < b.fades[1] { b.steers * far.sin().max(0.0) * part(-self.bars * side, b.bars) * (1.0 - (1.0 - b.left) * part(v, b.fades)) } else { 0.0 };
            let most = b.most * (1.0 - smooth(part(v, b.walk))).max(steers);
            let n = g.normal(self.at.x, self.at.z);
            let right = (s.to * DVec3::X - n * (s.to * DVec3::X).dot(n)).normalize_or(DVec3::X) * side;
            let p = self.at + right * b.out + n.cross(right) * side * b.ahead;
            let p = DVec3::new(p.x, g.height(p.x, p.z), p.z);
            let up = (n - right * b.slant).normalize();
            let mut leg = self.touch(s, Of::Foot, p, up, self.go, (0.0, 0.0, 0.0), Some(0.0));
            // the rider feels how fast the bike tips, and not how it sinks on its springs
            let tips = -self.spin.z * side;
            leg.force = most * (((b.rate * (far - 0.02)).clamp(0.0, b.fast) + tips) / b.give).clamp(0.0, 1.0);
            if most > 1.0 { out.push(leg); }
        }
        out
    }

    /// Pound-feet the rider puts on the bars, to the left.
    fn push_on_bars(&self, c: &Controls) -> f64 {
        let (s, v, lean, rate) = (&self.setup, self.go.length(), self.lean(), -self.spin.z);
        let want = if s.reverse { c.steer } else { -c.steer };
        // the same way at any speed, so at a walk the bike seems to steer the wrong way round, as it does in the simulator
        let own = s.direct * want + (1.0 - s.direct) * ((want * 1.05 - lean) / 0.35).clamp(-1.0, 1.0);
        // a rider who helps stops pushing once it leans as far as the stick, or it would never go round the corner
        let goal = ((want * self.furthest(want.signum()) - lean) / 0.35).clamp(-1.0, 1.0);
        let own = if self.rolls[0] < 0.06 { own + (goal - own) * s.help } else { own };
        let mut t = s.strength * own;
        if self.rolls[0] < STEP {
            let slow = if v < s.slow.0 { s.slow.1 } else { 1.0 };
            // past the limit, and only on the way further over: at 25 degrees past it the damping has doubled for a factor of 5
            let over = (lean.abs() - s.roll_limit.0).max(0.0);
            let far = if rate * lean > 0.0 { 1.0 + s.roll_limit.1.max(0.0) * over * over } else { 1.0 };
            let land = 1.0 + (s.land.2 - 1.0) * self.land;
            t -= s.roll_damping * slow * far * land * rate + s.leveling * lean;
        }
        t.clamp(-s.most, s.most)
    }

    /// Whether the gas is open and the rear follows the front, 0 to 1: then a bike holds a deeper lean than it could be braked
    /// or slid in.
    fn drives(&self) -> f64 {
        let way = self.turn.inverse() * self.go;
        smooth((self.hand - 0.3) / 0.5) * (1.0 - smooth((f64::atan2(-way.x, -way.z.min(-1.0)) * self.lean().signum() - 0.15) / 0.2))
    }

    /// Whether it is about to leave the ground off a lip, 0 to 1: where it flies to in a quarter of a second, the ground is
    /// further below it than now.
    fn leaves(&self, g: &Ground) -> f64 {
        let to = self.at + self.go * 0.25 - DVec3::Y;
        smooth((to.y - g.height(to.x, to.z) - self.at.y + g.height(self.at.x, self.at.z)) / 1.5)
    }

    /// Whether it is on the gas in a corner that is no slow one any more, 0 to 1.
    fn presses(&self) -> f64 {
        smooth((self.go.length() - 20.0) / 15.0) * self.drives()
    }

    /// How much further than on a shut gas it leans.
    fn deeper(&self) -> f64 {
        DEEPER * self.presses()
    }

    /// How far over the bike can go to one side, 1 for the right: further into a berm, which holds it.
    fn limit(&self, side: f64) -> f64 {
        (FURTHEST + self.deeper() + (self.bank * side).max(0.0)).min(1.3)
    }

    /// How far over a helping rider goes to that side at a speed.
    pub fn furthest(&self, side: f64) -> f64 {
        (self.go.length_squared() / (32.0 * TIGHT)).atan().min(self.limit(side))
    }

    /// How fast it goes round to the left, seen from above.
    fn world_yaw(&self) -> f64 {
        (self.turn * self.spin).y
    }

    /// How the ground lies under both wheels, across the way it goes, now or where it will be in so many seconds.
    fn banked(&self, g: &Ground, soon: f64) -> f64 {
        let ahead = self.turn * DVec3::NEG_Z;
        let (ahead, at) = (DVec2::new(ahead.x, ahead.z).normalize_or_zero(), self.at + self.go * soon);
        let n: DVec3 = [-2.0, 2.0].map(|far| g.normal(at.x + ahead.x * far, at.z + ahead.y * far)).iter().sum();
        f64::atan2(n.x * -ahead.y + n.z * ahead.x, n.y)
    }

    /// Seconds until it comes down, where, and how fast it goes there.
    fn lands(&self, g: &Ground) -> (f64, DVec3, DVec3) {
        let (mut left, mut at, mut go) = (0.0, self.at, self.go);
        // far over on a lip its middle is that low already
        let low = (self.at.y - g.height(self.at.x, self.at.z) - 0.2).min(2.0);
        for _ in 0..60 {
            left += 0.05;
            (at, go) = (at + go * 0.05, go - DVec3::Y * 1.6);
            if at.y < g.height(at.x, at.z) + low { break; }
        }
        (left, at, go)
    }

    /// A whip is thrown on the lip: the stick is over there, for a tenth of a second at least or with the bike
    /// leaning as well. Over only in the air it throws a small one. It goes round for as long as the
    /// stick is held, and comes back in time.
    fn throws(&mut self, g: &Ground, c: &Controls) {
        let want = if self.setup.reverse { c.steer } else { -c.steer };
        // the stick is held over for a moment, or it is only a twitch
        let asked = if want.abs() < 0.4 { 0.0 } else if want * self.whip.asked < 0.0 { want.signum() * STEP } else { self.whip.asked + want.signum() * STEP };
        self.whip.asked = asked;
        let air = self.rolls[0].min(self.rolls[1]);
        // on the ground, or just off it
        if air == 0.0 || self.whip.thrown == 0.0 && air < 0.5 {
            let (lean, ahead) = (self.lean(), self.turn * DVec3::NEG_Z);
            let off = f64::atan2(self.go.x * ahead.z - self.go.z * ahead.x, self.go.x * ahead.x + self.go.z * ahead.z).clamp(-0.6, 0.6);
            let sure = if air > 0.0 { ASKED.1 * f64::from(u8::from(asked.abs() > 0.1)) } else { smooth((lean * want.signum() - 0.05) / 0.25).max(ASKED.0 * smooth((asked.abs() - 0.02) / 0.1)) };
            let over = smooth((want.abs() - 0.2) / 0.3) * sure * want.signum();
            // not over a bump, and there is time for little on a small jump
            let long = if over != 0.0 { self.lands(g).0 } else { 0.0 };
            let thrown = over * smooth((long - 0.6) / 0.5);
            let firm = if air > 0.0 { f64::from(u8::from(thrown != 0.0)) } else { smooth(thrown.abs() / 0.5) };
            self.whip = Whip { thrown, firm, from: (lean, off), size: ((long - 0.3) / 1.1).clamp(0.5, 1.0), asked, out: (0.28 * long).max(OUT), back: (0.6 * long).max(COMES), ..Whip::default() };
            if air == 0.0 { return; }
        }
        if self.whip.thrown == 0.0 { return; }
        let left = self.lands(g).0;
        let w = &mut self.whip;
        // a small one takes as long for each degree on its way back as a big one
        let most = w.most.max(w.round).max(0.05);
        let back = w.back * (most * std::f64::consts::FRAC_PI_2).sin() / most;
        let to = (want * w.thrown.signum()).max(0.0).powf(1.8).min((left - 0.1) / back);
        w.goes = ((to - w.round) / STEP).clamp(-1.0 / back, 1.0 / w.out);
        w.round = (w.round + w.goes * STEP).max(0.0);
        w.most = w.most.max(w.round);
        if w.goes <= 0.0 { w.from = (w.from.0 * (1.0 - STEP / 0.4), w.from.1 * (1.0 - STEP / 0.4)); }
    }

    /// How a rider who throws a whip turns the bike: how much of that it is, 0 to 1, and how fast about its own axes.
    fn whirls(&self, c: &Controls, left: f64, up: DVec3) -> (f64, DVec3) {
        let w = &self.whip;
        let (side, much, back) = (w.thrown.signum(), w.thrown.abs(), c.lean.max(0.0));
        let over = w.over(0.18);
        // from what the stick does in the air alone, to all of it
        let grows = |least: f64, (most, more): (f64, f64)| side * (least + ((most + more * back) * w.size - least) * much);
        let stands = if w.goes < 0.0 { 1.0 - STANDS * (1.0 - (over / w.most.max(0.05)).min(1.0)) } else { 1.0 };
        let lean = w.from.0 + (grows(WHIPS.0 * (1.0 + PULLS.0 * back), (FLAT.0 / w.size.sqrt(), FLAT.1)) - w.from.0) * over * stands;
        let off = w.from.1 + (grows(WHIPS.1 * (1.0 + PULLS.1 * back), SWEEPS) - w.from.1) * over;
        // the front goes up with the flight and down with it, and at last to both wheels
        let level = self.go.x.hypot(self.go.z);
        let path = f64::atan2(self.go.y, level);
        let slope = f64::atan2(-up.dot(self.go * DVec3::new(1.0, 0.0, 1.0)) / level.max(1.0), up.y);
        // ground that rises where it lands is further to go for the front
        let soon = LEVELS.0 + LEVELS.1 * (w.back - COMES) + slope.max(0.0);
        let near = smooth((soon - left) / (soon - LEVELS.2));
        // it is one sweep: the front up on the way out, and on the way back the rear over the top and the front down
        let round = (w.round + w.goes * 0.18).clamp(0.0, 1.0);
        let sweeps = if w.goes >= 0.0 { TIPS.0 * (round * std::f64::consts::PI).sin() } else { -TIPS.1 * w.most * (round / w.most.max(0.05) * std::f64::consts::PI).sin().max(0.0) } - TIPS.2 * round.powi(3);
        let nose = (0.12 + 0.6 * path + 0.25 * c.lean + sweeps * w.size * much).max(-DEEPEST) * (1.0 - near) + (slope + 0.05) * near;
        let to = DQuat::from_rotation_y(f64::atan2(-self.go.x, -self.go.z) - off) * DQuat::from_rotation_x(nose) * DQuat::from_rotation_z(-lean);
        let by = self.turn.inverse() * to;
        let by = if by.w < 0.0 { -by } else { by }.to_scaled_axis();
        (w.firm, (by * TURNS.0).clamp_length_max(5.0))
    }

    fn feels(&mut self, g: &Ground) {
        self.bank += (self.banked(g, 0.0) - self.bank) * STEP / 0.08;
    }

    /// How far a helping rider stays more upright on that side, as the ground there rises towards the bike or soon will.
    fn rises(&self, g: &Ground, side: f64) -> f64 {
        // a little of it is left to the player, and nothing of a steep bank
        let rise = [0.0, 0.15, 0.3].iter().map(|t| -side * self.banked(g, *t)).fold(0.0, f64::max);
        ((rise - SLANTS) * 1.4).clamp(0.0, rise).min(FURTHEST - 0.25) + self.deeper() * smooth(rise / 0.12)
    }

    /// What the rider does without being told, which the simulator leaves to the player: feet times pounds about the bike's own
    /// axes and on the bars. No recording shows it. It was chosen by how people with a gamepad ride: they see late, and point the
    /// stick where they want to go. It holds the bike loosely: bars, rear wheel and flight are its own until a fall is near.
    fn helps(&self, g: &Ground, c: &Controls) -> Help {
        let (v, lean, want) = (self.go.length(), self.lean(), if self.setup.reverse { c.steer } else { -c.steer });
        // how much the rider steers for the player, and how much they keep it from falling
        let (help, catch) = (self.setup.help, self.setup.catches());
        let flies = self.rolls[0].min(self.rolls[1]) > if self.whip.thrown == 0.0 { 0.06 } else { 0.0 };
        let back = self.turn.inverse();
        // the ground it is over, or the one it will come down on
        let (left, at, _) = if flies { self.lands(g) } else { (0.0, self.at, self.go) };
        let up = back * g.normal(at.x, at.z);
        let nose = f64::atan2(-up.z, up.y); // how much further up it points than the ground
        if flies {
            // free at first; before it lands upright, along the flight, and with both wheels to the ground
            let way = back * self.go;
            let off = if way.x.hypot(way.z) > 5.0 { f64::atan2(-way.x, -way.z) } else { 0.0 };
            // a whip that is far round takes longer to come back
            let far = smooth((off.abs().max(lean.abs()) - 0.6) / 0.7);
            let near = smooth((0.65 + 0.35 * far - left) / 0.35);
            // it is held still up there, but not over a bump in a corner, where the wheels are off for a moment only
            let calms = (help * 8.0).min(1.0) * smooth((self.rolls[0].min(self.rolls[1]) - 0.1) / 0.15);
            // pulled back with the stick over, the front comes up and the bike goes right round, the more so on the gas
            let pulls = c.lean.max(0.0) * want.abs();
            let bigger = |back: f64| 1.0 + 0.1 * c.throttle + back * pulls * (0.7 + 0.3 * c.throttle);
            let ahead = self.turn * DVec3::NEG_Z;
            let lifts = back * ahead.cross(DVec3::Y).normalize_or_zero() * (100.0 * pulls * calms * (1.0 - near) * (0.2 - ahead.y.clamp(-1.0, 1.0).asin()));
            // and caught when it turns over
            let soon = lean - self.spin.z * 0.2;
            let caught = near.max(smooth((soon.abs() - 0.8 - 0.5 * (want * soon.signum()).max(0.0) - 0.5 * pulls) / 0.5));
            // to be there just before it touches, at an even pace; a little crooked stays the player's
            let pace = |off: f64, most: f64| ((off - off.clamp(-CROOKED, CROOKED)) / (left - 0.05).max(0.12)).clamp(-most, most);
            // until then the stick lays it over with the nose the same way, as whips go, and spin nobody asked for dies away
            // the nose follows gas and brakes, but not until it is over
            let tips = smooth(((nose + self.spin.x * 0.3).abs() - 0.45) / 0.35);
            let (whips, early) = ((1.0 - caught) * want.abs(), tips.max(smooth((0.95 - left) / 0.4)));
            // the bars are held firmly then, whatever the stick says, or they come down at the stop and throw it over
            let holds = (near * (catch * 2.0).min(1.0)).max(calms * 0.7);
            let points = off - 0.4 * want * (1.0 - near);
            let stills = CALMS * calms * (1.0 - caught); // not while it is put right for the landing
            // let go, it comes back in a second or so, but for the little that is the player's
            let rest = |off: f64| off - off.clamp(-CROOKED, CROOKED);
            let comes = CALMS * 2.5 * calms * (1.0 - caught) * (1.0 - smooth(want.abs() / 0.3));
            // and spin the way the stick points is a whip, and the player's
            let own = |spin: f64| 1.0 - smooth(-spin * want.signum() / 0.3) * want.abs();
            let (caught, early, near, whips) = (caught * catch, early * catch, near * catch, whips * help);
            let help = Help {
                roll: (caught * 400.0 * pace(0.4 * want - lean, 3.0) + whips * 700.0 * (WHIPS.0 * want * bigger(PULLS.0) - lean) - comes * rest(lean) - lifts.z, caught * 400.0 + whips * 170.0 + stills * own(self.spin.z)),
                nose: (early * 450.0 * pace(0.05 + 0.3 * c.lean - nose, 1.5) + lifts.x, early * 450.0),
                yaw: (near * 550.0 * pace(off, 3.0) + whips * 900.0 * (off - WHIPS.1 * want * bigger(PULLS.1)) + comes * rest(off) + lifts.y, near * 550.0 + whips * 260.0 + stills * own(self.spin.y)),
                bars: (holds * 120.0 * (points - self.bars), holds * 8.0), less: holds,
            };
            let (whirls, by) = self.whirls(c, left, g.normal(at.x, at.z));
            let whirls = whirls * (self.setup.help * 8.0).min(1.0);
            if whirls == 0.0 { return help; }
            let mix = |a: (f64, f64), by: f64| (a.0 + (TURNS.1 * by - a.0) * whirls, a.1 + (TURNS.1 - a.1) * whirls);
            let help = Help { roll: mix(help.roll, -by.z), nose: mix(help.nose, by.x), yaw: mix(help.yaw, by.y), ..help };
            // the bars stay nearly straight in a whip, whatever the stick says, and are straight as it lands
            let holds = holds.max(whirls);
            return Help { bars: (holds * 120.0 * ((AIMS.0 * off).clamp(-AIMS.1, AIMS.1) - self.bars), holds * 8.0), less: holds, ..help };
        }
        // as far over as the stick, but no further than for the tightest corner there is at this speed
        // and only as far as leaves the bike clear of ground that rises inside the corner
        let (right, left) = (self.rises(g, 1.0), self.rises(g, -1.0));
        let inside = if want > 0.0 { right } else { left };
        let to = want * self.furthest(want.signum()).min(self.limit(want.signum()) - inside);
        // the bars where this lean needs them, or where the stick points at a walk
        let (walks, needs) = (-want * LOCK * 0.8, -(32.0 * 4.9 * lean.clamp(-1.35, 1.35).tan() * (lean - self.bank).cos() / (v * v * 0.88).max(1.0)).clamp(-LOCK, LOCK));
        // and into a slide, which is caught before the rear comes round
        let way = back * self.go;
        let off = f64::atan2(-way.x, -way.z.min(-1.0));
        let bars = walks + ((needs + off).clamp(-LOCK, LOCK) - walks) * smooth((v - 5.0) / 12.0);
        // with nothing under the wheels it would only spin the bike
        let stands = if self.load[0] + self.load[1] > 0.0 { 1.0 } else { 0.0 };
        // where it will be in a moment, if that is too far
        let soon = lean - self.spin.z * 0.25;
        let past = (soon - self.limit(1.0) + right).max(0.0) + (soon + self.limit(-1.0) - left).min(0.0);
        let slide = |from: f64, over: f64| stands * smooth((off.abs() - from) / over) * smooth((v - 6.0) / 8.0);
        // a slide is the player's to play with, until it is about to go round
        let (slides, spins) = (slide(0.3, 0.4), slide(0.6, 0.3));
        // a nose that swings out of the corner is nothing to play with, and is brought back at once. In a slow, tight one it
        // points out a little by itself, as the middle of the bike goes round ahead of the rear wheel
        let itself = (77.0 * lean.abs().min(1.2).tan() / (v * v).max(1.0)).atan().min(0.6);
        let out = if off * lean < 0.0 { (off.abs() - itself).clamp(0.0, 0.8) } else { 0.0 };
        let brings = 2.0 * (help * 5.0).min(1.0) * stands * smooth((lean.abs() - 0.3) / 0.3) * smooth(out / 0.2);
        // in either trouble the bars go where they bring it back, whatever the stick says
        let worry = (spins + stands * smooth(past.abs() / 0.2)).min(1.0) * catch;
        // once it leans well towards where the stick points, the bars go with it: a stick that is held pushes them outward,
        // and a bike that is held up as well would lie over and hardly turn
        let rolls = smooth((v - 15.0) / 8.0);
        // the turn that carries the bike at this lean, and a little more to come up where it lies further over than the stick asks.
        // At a walk the bars go where they point, and a slide stays the player's
        let round = 32.2 * lean.clamp(-1.2, 1.2).tan() * (1.0 + FIRMER * self.presses()) / v.max(8.0) + (lean - to).clamp(-0.4, 0.4);
        let misses = round + self.world_yaw();
        let holds = (1.0 - smooth((off.abs() - 0.1) / 0.15)) * (1.0 - smooth((-misses * lean.signum() - 0.4) / 0.6)); // unless the rear comes round
        let turns = ((catch - help) * 1.5).max(catch.max((help * 5.0).min(1.0) * holds) * rolls) * stands * smooth((lean * want.signum() - 0.5 * to.abs()) / (0.4 * to.abs()).max(0.05)) * smooth(want.abs() / 0.15);
        let bends = worry.max(turns);
        // the stick lays it over at once and sets it up again. Upright, with the stick let go, it is as loose as ever
        let tilt = help.max(catch * smooth(want.abs() / 0.3).max(smooth((lean.abs() - 0.25) / 0.3)));
        // but only while the front wheel stands firmly and answers. Over a bump the bars would go round to the stop and dig in as it
        // comes down, so they go no further than a little past what the lean needs, and the rider's hips keep the bike going round
        let light = 1.0 - smooth(self.load[0] / ANSWERS);
        let short = if misses * lean > 0.0 { misses.clamp(-3.0, 3.0) } else { 0.0 }; // turning more than that is a slide, and the player's
        let past_it = if short != 0.0 { smooth(((needs - self.bars) * lean.signum() - 0.12) / 0.15) } else { 0.0 };
        let hips = HIPS * bends * light * short;
        let lacks = turns * rolls * (1.0 - light) * (1.0 - past_it) * (1.0 - smooth((off.abs() - 0.15) / 0.2)) * STEERS * misses.clamp(-1.5, 1.5);
        // a rear that steps out in a deep lean is loose for a little way. Further out it only scrubs off the speed, long before it
        // would come round, so there the rider brings it back, unless the rear brake asks for it
        let wide = if off * lean > 0.0 { (off.abs() - LOOSE).max(0.0) } else { 0.0 };
        let gathers = 0.8 * (help * 5.0).min(1.0) * stands * smooth((lean.abs() - 0.4) / 0.3) * smooth((v - 15.0) / 10.0) * smooth(wide / 0.25) * (1.0 - self.leaves(g)) * (1.0 - smooth(c.rear / 0.3));
        // and neither over backwards nor over the bars
        let (high, low) = ((nose - 0.45).max(0.0), (nose + 0.3).min(0.0));
        let tips = if self.load[0] == 0.0 { high } else { 0.0 } + if self.load[1] == 0.0 { low } else { 0.0 };
        // let go, it comes up fast, and is held there before it falls to the other side
        let sets = (help * 5.0).min(1.0) * stands * (1.0 - smooth(want.abs() / 0.15)) * smooth(self.spin.z.abs() - 0.8) * smooth((0.9 - lean.abs()) / 0.4);
        // a whip is carved: it goes round before the wheels leave the lip
        let carves = {
            let much = self.whip.thrown * (help * 8.0).min(1.0);
            CARVES.1 * much.abs() * (-CARVES.0 * much.signum() - self.world_yaw()).clamp(-3.0, 3.0)
        };
        Help {
            roll: (stands * (tilt * 2200.0 * (to - lean).clamp(-0.7, 0.7) - catch * 10000.0 * past.clamp(-0.6, 0.6)), tilt * 250.0 + sets * SETTLES + if past != 0.0 { catch * 800.0 } else { 0.0 }),
            nose: (-catch * 2500.0 * tips, if tips != 0.0 { catch * 300.0 } else { 0.0 }),
            yaw: ((help * slides * 1400.0 + catch * spins * 3000.0) * off.clamp(-0.8, 0.8) + brings * 3000.0 * out * off.signum() - hips + carves + gathers * 3000.0 * wide * off.signum(), help * slides * 250.0 + catch * spins * 540.0 + brings * 500.0 + gathers * 540.0),
            bars: ((help + bends) * 60.0 * (bars - self.bars).clamp(-0.5, 0.5) - lacks, (help + bends) * 2.0), less: (help * 0.3).max(bends),
        }
    }

    /// Gears, the foot, and whatever else is decided once a step.
    fn habits(&mut self, c: &Controls) {
        let (v, down, lean) = (self.go.length(), self.load[0] + self.load[1] > 1.0, self.lean());
        let s = &self.setup;
        self.shifted += STEP;
        let top = self.engine.gears.len() - 1;
        if c.up { (self.gear, self.shifted) = ((self.gear + 1).min(top), 0.0); }
        if c.down { (self.gear, self.shifted) = (self.gear.saturating_sub(1), 0.0); }
        if s.auto_shift && self.shifted > 0.3 && c.clutch < 0.5 {
            let (g, turns) = (self.gear, self.rates[REAR - 6] * 30.0 / std::f64::consts::PI);
            let (limit, rpm) = (self.engine.limit, turns * self.ratio(g));
            // the next gear must be able to pull at the speed the bike itself has, however fast its wheel spins
            let ready = |g: usize| v / (RING[1] + TYRE) * 30.0 / std::f64::consts::PI * self.ratio(g) > limit * 0.36;
            let pull = |g: usize| self.engine.torque(turns * self.ratio(g), 1.0) * self.ratio(g);
            let next = if down && g < top && ready(g + 1) && pull(g + 1) > pull(g) { Some(g + 1) }
                else if g > 0 && rpm < limit * 0.5 && turns * self.ratio(g - 1) < limit * 0.8 { Some(g - 1) } else { None };
            if let Some(n) = next { (self.gear, self.shifted) = (n, 0.0); }
        }
        // from recorded laps: out below fifteen feet a second and past 45 degrees of lean, and for a quarter of a second more
        let far = lean.abs();
        let own = s.auto_foot && (v < 15.0 || v < s.foot_speed && far > FRAC_PI_4);
        self.held = if c.foot || own { if s.sticky_foot { 0.25 } else { 0.0 } } else { self.held - STEP };
        self.foot = (down && (c.foot || own || self.held > 0.0)).then(|| if far > 0.03 || self.foot.is_none() { if lean < 0.0 { -1.0 } else { 1.0 } } else { self.foot.unwrap() });
        let step = |v: &mut f64, to: f64, time: f64| *v += (to - *v).clamp(-STEP / time.max(STEP), STEP / time.max(STEP));
        if self.rolls[0] > 0.0 { step(&mut self.land, 1.0, s.land.0) } else { step(&mut self.land, 0.0, s.land.1) }
        self.calm = if down { self.calm + STEP } else { 0.0 };
    }

    /// One tick of 1/128 s.
    pub fn step(&mut self, g: &Ground, solid: &Solid, c: &Controls) {
        self.habits(c);
        self.feels(g);
        if self.setup.help > 0.0 { self.throws(g, c); }
        self.prints.clear();
        self.hit = [0.0; 2];
        let mut load = [0.0; 2];
        for k in 0..PARTS {
            self.part(g, solid, c, STEP / PARTS as f64, k + 1 == PARTS);
            (0..2).for_each(|w| load[w] += self.load[w] / PARTS as f64);
        }
        self.load = load;
    }

    fn part(&mut self, g: &Ground, solid: &Solid, c: &Controls, h: f64, last: bool) {
        let s = self.shape();
        let mut mass = Self::masses(&s);
        mass[CRANK][CRANK] = self.engine.inertia;
        let was = self.speeds(&s);
        let mut touches = self.touches(&s, g, solid);
        let (set, v) = (self.setup.clone(), self.go.length());
        let c = if self.empty { &Controls::default() } else { c };

        let mut pulls: Vec<Pull> = Vec::with_capacity(12);
        // a spring and a damper along one way: at the place and speed it will have at the end
        let mut spring = |k: usize, by: f64, (f, stiff): (f64, f64), (d, drag): (f64, f64)| {
            let mut way = unit(k);
            way[k] = by;
            pulls.push(Pull { way, force: -f - d + drag * by * was[k], drag: drag + stiff * h });
        };
        spring(FORK, 1.0, set.fork.force(self.fork), set.fork.damping(self.fork, was[FORK]));
        let (up, by) = (LONG * (self.arm.sin() - LOW.sin()), LONG * self.arm.cos());
        spring(ARM, by, set.shock.force(up), set.shock.damping(up, by * was[ARM]));
        let (rubber, oil) = set.cushion(up, by * was[ARM], self.calm);
        spring(ARM, by, rubber, oil);

        // the rider: up on the pegs or on the seat, forward and back with the stick
        let sit = self.foot.is_some() || self.calm > 0.3 && c.lean < -0.35;
        let tall = if sit && self.calm > 0.0 { SEAT - 0.05 } else { 2.71 };
        let far = if self.foot.is_some() { NEAR + if c.lean < 0.0 { 0.3 } else { 0.5 } * c.lean } else { BACK_ON + 0.76 * c.lean };
        let line = |x: f64, to: f64, (k, d): (f64, f64), low: f64, high: f64, v: f64| {
            let over = (x - low).min(0.0) + (x - high).max(0.0);
            let hard = if over != 0.0 && over * v > 0.0 { 250.0 } else { 0.0 };
            ((k * (x - to) + 5500.0 * over, k + if over != 0.0 { 5500.0 } else { 0.0 }), ((d + hard) * v, d + hard))
        };
        if let Some(l) = self.lead {
            let hold = |x: f64, v: f64, (to, go): (f64, f64)| ((4000.0 * (x - to), 4000.0), (190.0 * (v - go), 190.0));
            let (f, d) = hold(self.rider.x, was[UP], (l.rider.0.x, l.rider.1.x));
            spring(UP, 1.0, f, d);
            let (f, d) = hold(self.rider.y, was[BACK], (l.rider.0.y, l.rider.1.y));
            spring(BACK, 1.0, f, d);
        } else {
            let (f, d) = line(self.rider.x, tall, set.rider_up, SEAT, TALL, was[UP]);
            spring(UP, 1.0, f, d);
            let (f, d) = line(self.rider.y, far, set.rider_back, -0.3, 1.34, was[BACK]);
            spring(BACK, 1.0, f, d);
        }

        // the bars: what the rider does, and how far they turn
        let on = self.rolls[0] < STEP;
        let part = ((v - set.lock.0) / (set.lock.1 - set.lock.0).max(1e-6)).clamp(0.0, 1.0);
        let less = (LOCK + (set.lock.2 - LOCK) * part).min(LOCK);
        let past = |most: f64| (self.bars - most).max(0.0) + (self.bars + most).min(0.0);
        let (soft, hard) = (if on { past(less) } else { 0.0 }, past(LOCK));
        let (mut t, mut stiff) = (400.0 * soft + 6000.0 * hard, if soft != 0.0 { 400.0 } else { 0.0 } + if hard != 0.0 { 6000.0 } else { 0.0 });
        let help = if self.empty || self.lead.is_some() { 0.0 } else { set.help };
        let helps = if help > 0.0 { self.helps(g, c) } else { Help::default() };
        t -= if self.empty { 0.0 } else { self.push_on_bars(c) * (1.0 - helps.less) + helps.bars.0 };
        // rolling over, the spinning front wheel turns a real bike's bars into the roll. In the simulator it does not
        let (sr, cr) = RAKE.sin_cos();
        let wheel = s.rotors.iter().find(|r| r.ways[1].0 == FRONT).map_or(0.0, |r| r.round);
        t += EASES * wheel * self.rates[FRONT - 6] * (self.spin.z * cr - self.spin.y * sr);
        if set.auto_align && !self.empty && self.load[0] + self.load[1] == 0.0 {
            // straight along the flight before it comes down
            let to = s.to.transpose() * self.go;
            if to.z < -5.0 {
                let want = f64::atan2(-to.x, -to.z).clamp(-LOCK, LOCK);
                t += 60.0 * (self.bars - want) * (1.0 - c.steer.abs());
                stiff += 60.0 * (1.0 - c.steer.abs());
            }
        }
        let drag = set.bar_damping + if hard != 0.0 { 60.0 } else { 0.0 };
        match self.lead.and_then(|l| l.bars) {
            Some(b) => spring(BAR, 1.0, (3000.0 * (self.bars - b.0), 3000.0), (80.0 * (was[BAR] - b.1), 80.0)),
            None => spring(BAR, 1.0, (t, stiff), ((drag + helps.bars.1) * was[BAR], drag + helps.bars.1)),
        }
        if help > 0.0 {
            for (n, by, (force, drag)) in [(3, 1.0, helps.nose), (4, 1.0, helps.yaw), (5, -1.0, helps.roll)] {
                let mut way = [0.0; N];
                way[n] = by;
                pulls.push(Pull { way, force, drag });
            }
        }
        if let Some(to) = self.lead.and_then(|l| l.wheels) {
            for w in 0..2 {
                let mut way = unit(FRONT + w);
                if w == 1 { way[ARM] = -self.body.caliper; }
                pulls.push(Pull { way, force: 200.0 * to[w], drag: 200.0 });
            }
        }

        // the engine, cut for as long as the front wheel is off the ground and still rising
        // a stick right over asks for the corner before the speed, so a rider who helps eases a gas that would carry it wide
        let asks = smooth((c.steer.abs() - 0.6) / 0.35) * smooth((self.lean().abs() - 0.4) / 0.4) * smooth((v - 24.0) / 15.0);
        let eases = if self.load[1] > 0.0 { EASED * (help * 5.0).min(1.0) * asks } else { 0.0 };
        let gas = if set.no_loop && self.load[1] > 0.0 && self.load[0] == 0.0 && self.spin.x > self.body.rise { 0.0 } else { c.throttle.min(1.0 - eases) };
        (self.hand, self.gas) = (c.throttle, gas);
        pulls.push(Pull { way: unit(CRANK), force: self.engine.torque(self.rpm(), gas), drag: 0.0 });

        let mut rubs: Vec<Rub> = Vec::with_capacity(6);
        // the chain pulls along the swingarm's top, which straightens it
        let ratio = self.ratio(self.gear);
        let mut way = unit(CRANK);
        (way[REAR], way[ARM]) = (-ratio, ratio * self.body.chain);
        let mut most = (0.034 * (self.rpm() - set.clutch)).clamp(0.0, 120.0) * (1.0 - c.clutch.clamp(0.0, 1.0));
        // with the gas shut the engine holds the rear wheel back, which in a corner pulls it round as soon as it is light: a
        // rider who helps lets the clutch slip then, and leaves only what the tyre can spare. In the air the wheel is the player's
        let slips = (set.help * 8.0).min(1.0) * smooth((self.lean().abs() - 0.05) / 0.25) * (1.0 - smooth(c.throttle / 0.2)) * (1.0 - smooth((self.rolls[1] - 0.15) / 0.1));
        if slips > 0.0 { most = most.min(DRAGS * self.hold[1] * (RING[1] + TYRE) / ratio / (slips * slips)); }
        rubs.push(Rub { way, most, slow: 6.0 });
        for (w, pressed) in [c.front, c.rear].into_iter().enumerate() {
            let mut most = set.brakes[w] * pressed.clamp(0.0, 1.0);
            if w == 0 {
                // a front brake pulled hard in a corner washes the front out, so a rider who helps only squeezes it there
                most *= 1.0 - SQUEEZED * (set.help * 5.0).min(1.0) * smooth((self.lean().abs() - 0.1) / 0.4);
            }
            if set.antilock[w] && self.rolls[w] < 0.12 {
                // what the tyre can hold, less what the ground takes already, and less again once the wheel falls behind
                let (reach, at) = (RING[w] + TYRE, self.at + s.to * s.axles[w]);
                let held = held(g.kind(at.x, at.z), v, self.load[w]);
                let turns = self.rates[FRONT + w - 6] * reach / v.max(3.0);
                most = most.min((self.hold[w] * 0.95 - held).max(0.0) * reach * ((turns - 0.5) / 0.35).clamp(0.0, 1.0));
            }
            if w == 0 && set.no_endo && self.load[1] == 0.0 && self.load[0] > 0.0 && self.spin.x < -self.body.rise {
                most = 0.0; // the same the other way round
            }
            if most > 0.0 {
                let mut way = unit(FRONT + w);
                if w == 1 { way[ARM] = -self.body.caliper; }
                rubs.push(Rub { way, most, slow: 1.0 });
            }
        }
        for w in 0..2 {
            let load: f64 = self.load[w];
            if load > 0.0 {
                // held back by the ground it rolls over
                let at = self.at + s.to * s.axles[w];
                rubs.push(Rub { way: s.rolls(w), most: held(g.kind(at.x, at.z), v, load) * (1.0 - self.body.haul) * (RING[w] + TYRE), slow: 1.0 });
            }
        }
        if c.back && self.foot.is_some() && v < 4.0 {
            let mut way = [0.0; N];
            way[2] = 1.0;
            pulls.push(Pull { way, force: 60.0, drag: 30.0 });
        }
        if set.arcade && !self.empty {
            // it holds itself where the stick leans it
            let want = if set.reverse { c.steer } else { -c.steer } * smooth(v / 25.0) * 0.95;
            let mut way = [0.0; N];
            way[5] = -1.0;
            pulls.push(Pull { way, force: 900.0 * (want - self.lean()).clamp(-0.6, 0.6), drag: 220.0 });
        }

        let share = |n: usize| touches.iter().filter(|t| t.of == Of::Wheel(n)).count().max(1) as f64;
        let first = [self.load[0] / share(0), self.load[1] / share(1)];
        for t in &mut touches {
            t.load = match t.of { Of::Wheel(w) if first[w] > 0.0 => first[w], _ => (t.force - t.drag * dot(&t.ways[0], &was)).max(0.0) };
        }
        // a rider who helps stands on the outer peg in a deep lean, and the tyres bite
        let holds = 1.0 + HOLDS * (self.setup.help * 8.0).min(1.0) * self.drives() * smooth((self.lean().abs() - 0.5) / 0.35) * (1.0 - self.leaves(g));
        // off a lip with the stick over, the rear is let go
        let swings = if self.empty || self.lead.is_some() { 0.0 } else { (self.setup.help * 8.0).min(1.0) * self.leaves(g) * smooth((c.steer.abs() - 0.4) / 0.5) * smooth((self.go.length() - 20.0) / 15.0) };
        let mut now = was;
        let kinds: Vec<Option<&crate::dirt::Kind>> = touches.iter().map(|t| t.grip.is_none().then(|| g.kind(t.at.x, t.at.z))).collect();
        let mut treads: Vec<Option<Tread>> = touches.iter().zip(&kinds).map(|(t, kind)| match t.of {
            Of::Wheel(w) => kind.map(|k| Tread::new(&s, w, t, &was, held(k, v, t.load) * self.body.haul, self.slid[w], h)),
            _ => None,
        }).collect();
        for _ in 0..4 {
            let mid: Row = std::array::from_fn(|i| (was[i] + now[i]) / 2.0);
            let mut a = mass;
            let mut b = Self::swing(&s, &mid);
            let mut add = |way: &Row, force: f64, drag: f64| {
                for i in 0..N {
                    if way[i] != 0.0 {
                        b[i] += force * way[i];
                        let k = h * drag * way[i];
                        (0..=i).for_each(|j| a[i][j] += k * way[j]);
                    }
                }
            };
            pulls.iter().for_each(|p| add(&p.way, p.force, p.drag));
            for r in rubs.iter().filter(|r| r.most > 0.0) {
                add(&r.way, 0.0, r.most / dot(&r.way, &now).abs().max(r.slow));
            }
            for ((t, kind), tread) in touches.iter().zip(&kinds).zip(&mut treads).filter(|((t, _), _)| t.on) {
                add(&t.ways[0], t.force, t.drag + t.stiff * h);
                let slide = DVec2::new(dot(&t.ways[1], &now), dot(&t.ways[2], &now));
                let slip = slide.length();
                let across = t.along.cross(t.up);
                let grip = kind.map_or_else(|| t.grip.unwrap(), |k| k.grip(slip, slip * if (t.along * slide.x + across * slide.y).dot(self.go) < 0.0 { -1.0 } else { 1.0 }));
                let grip = if tread.is_some() { grip * holds * if t.of == Of::Wheel(1) { 1.0 - LETS * swings } else { 1.0 } } else { grip };
                if let Some(d) = tread {
                    // along its slide a tyre gets no more than what presses on it, nor than the dirt takes at that lean
                    let along = (grip.min(1.0) * d.press).min(grip + DIGS * (1.0 / d.up.x.max(0.3) - FROM).max(0.0));
                    d.hold([along * t.load, grip * d.press * t.load], [self.body.creep, self.body.keeps], &now, h);
                    add(&d.axle, -d.haul, 0.0);
                    (0..2).for_each(|i| add(&d.rows[i], d.drags[i] * d.drifts[i], d.drags[i]));
                } else {
                    let k = grip * t.load / slip.max(self.body.creep);
                    add(&t.ways[1], 0.0, k);
                    add(&t.ways[2], 0.0, k);
                }
            }
            (0..N).for_each(|i| b[i] = b[i] * h + (0..N).map(|j| mass[i][j] * was[j]).sum::<f64>());
            split(&mut a);
            solve(&a, &mut b);
            now = b;
            for (t, tread) in touches.iter_mut().zip(&mut treads) {
                let f = t.force - (t.drag + t.stiff * h) * dot(&t.ways[0], &now);
                (t.on, t.load) = (f > 0.0, f.max(0.0));
                if let Some(d) = tread { d.pressed(t.load, &now, &a, h); }
            }
        }

        // what came of it
        (self.load, self.hold) = ([0.0; 2], [0.0; 2]);
        for ((t, kind), tread) in touches.iter().zip(&kinds).zip(&treads) {
            match t.of {
                Of::Wheel(w) => {
                    self.load[w] += t.load;
                    self.hold[w] += t.load * kind.map_or(t.grip.unwrap_or(1.0), |k| k.grip(1.5, 1.5).min(1.0));
                    if let Some(d) = tread.as_ref().filter(|_| last && t.load > 0.0) {
                        let flat = |v: DVec2| t.along * v.x + t.along.cross(t.up) * v.y;
                        let slide = flat(DVec2::new(dot(&t.ways[1], &now), dot(&t.ways[2], &now)));
                        self.prints.push(Print { wheel: w, at: t.at, up: t.up, along: t.along, load: t.load, force: -flat(d.force(&now)), slide });
                    }
                }
                Of::Frame => self.hit[0] = self.hit[0].max(t.load),
                Of::Rider => self.hit[1] = self.hit[1].max(t.load),
                Of::Foot => {}
            }
        }
        self.slid = [0, 1].map(|w| touches.iter().filter(|t| t.of == Of::Wheel(w) && t.load > 0.0).max_by(|a, b| a.load.total_cmp(&b.load)).and_then(|t| Tread::slid(t, &now)));
        for w in 0..2 {
            self.rolls[w] = if self.load[w] > 0.0 { 0.0 } else { self.rolls[w] + h };
        }
        self.go = s.to * DVec3::new(now[0], now[1], now[2]);
        self.spin = DVec3::new(now[3], now[4], now[5]);
        (0..N - 6).for_each(|i| self.rates[i] = now[i + 6]);
        self.at += self.go * h;
        if touches.is_empty() {
            self.at.y += GRAVITY * h * h / 2.0; // it fell from rest to this speed, not at it all along
        }
        let mean = (self.spin + DVec3::new(was[3], was[4], was[5])) / 2.0;
        self.turn = (self.turn * DQuat::from_scaled_axis(mean * h)).normalize();
        self.bars += now[BAR] * h;
        self.fork += now[FORK] * h;
        self.arm += now[ARM] * h;
        self.rider += DVec2::new(now[UP], now[BACK]) * h;
        self.wheels[0] += now[FRONT] * h;
        self.wheels[1] += now[REAR] * h;
    }
}

#[cfg(test)]
#[path = "tests/bike.rs"]
mod tests;
