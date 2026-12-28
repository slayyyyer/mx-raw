//! What tyres do to the look of the ground: the dirt they throw and the marks they leave, as a track's `tileinfo` asks.
use std::f64::consts::TAU;

use glam::{DVec2, DVec3};

use crate::bike::{Print, GRAVITY, STEP};
use crate::dirt::{Ground, Kind, Roost};

/// A picture laid on the ground: a decal, or the mark of a tyre.
#[derive(Clone, Copy)]
pub struct Laid {
    pub mid: [f32; 2],
    pub turn: f32,
    pub size: [f32; 2], // across and along
}

/// A bit of dirt in the air.
#[derive(Clone, Copy, Debug)]
pub struct Speck {
    pub at: [f32; 3],
    pub size: f32,
    pub colour: [u8; 4],
    pub turn: f32,
}

const LIFE: f64 = 1.0; // seconds a bit of dirt lasts at most
const MOST: usize = 30_000;
const LENS: (f64, f64) = (2.0, 7.0); // feet from the eye within which dirt is not seen, and beyond which all of it is
const APART: f64 = 0.15; // seconds without touching the ground after which a mark begins anew

/// Numbers that look like chance, and are the same each time.
#[derive(Clone)]
pub struct Dice(u32);

impl Default for Dice {
    fn default() -> Dice {
        Dice(0x9e37_79b9)
    }
}

impl Dice {
    pub fn new(seed: u32) -> Dice {
        Dice(seed.max(1))
    }

    /// From 0 to just below 1.
    pub fn roll(&mut self) -> f64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f64 / 4294967296.0
    }
}

/// A bit of dirt in the air.
pub struct Bit {
    pub at: DVec3,
    pub go: DVec3,
    age: f64,
    turn: f32,
    size: f64,
    grow: f64,
    drag: f64,
    colour: [f64; 4],
    fade: [f64; 4],
    pic: usize,
}

/// Where a wheel left its last mark of each sort, and when it last touched the ground.
#[derive(Default, Clone)]
struct Trail {
    last: Vec<DVec2>,
    away: f64,
}

#[derive(Default)]
pub struct Spray {
    pub bits: Vec<Bit>,
    pub marks: Vec<(usize, Laid)>, // new ones, until someone takes them
    trails: [Trail; 2],
    dice: Dice,
}

impl Spray {
    /// A tyre on this kind of ground for one step, on a bike that goes so fast. `density` is how much of the dirt that
    /// the track asks for flies.
    pub fn print(&mut self, kind: &Kind, p: &Print, go: DVec3, density: f64) {
        for r in kind.roost.iter().filter(|r| p.slide.length() >= r.slip_threshold) {
            let many = (r.count * density + self.dice.roll()) as usize;
            for _ in 0..many.min(MOST - self.bits.len().min(MOST)) {
                let b = self.thrown(r, p, go);
                self.bits.push(b);
            }
        }

        let (at, speed) = (DVec2::new(p.at.x, p.at.z), go.length());
        let trail = &mut self.trails[p.wheel];
        if trail.away > APART || trail.last.len() != kind.marks.len() {
            trail.last = vec![at; kind.marks.len()];
        }
        trail.away = 0.0;
        let over = |v: f64, limit: f64| if limit < 0.0 { v < -limit } else { v >= limit };
        for (m, last) in kind.marks.iter().zip(&mut trail.last) {
            let far = at.distance(*last);
            if m.front >= 0 && (m.front == 1) != (p.wheel == 0) || !over(p.slide.length(), m.slip_threshold) || !over(speed, m.speed_threshold) || far > 20.0 {
                *last = at;
            } else if far >= m.spacing.max(0.25) {
                let way = (at - *last) / far;
                *last += way * m.spacing.max(0.25);
                let mid = *last - way * (m.size / 2.0 + m.offset);
                self.marks.push((m.pic, Laid { mid: mid.as_vec2().into(), turn: f64::atan2(-way.x, -way.y) as f32, size: [(m.size * m.aspect) as f32, m.size as f32] }));
            }
        }
    }

    /// It sticks to the tyre some way round, less far the faster that turns, and leaves the way the tyre goes there.
    fn thrown(&mut self, r: &Roost, p: &Print, go: DVec3) -> Bit {
        let mut roll = || self.dice.roll() * 2.0 - 1.0;
        let round = (go - p.slide).dot(p.along); // how fast the tyre goes round
        let go = if r.splash {
            let side = p.along.cross(p.up) * roll().signum();
            (side + p.up) * go.length() * std::f64::consts::FRAC_1_SQRT_2
        } else {
            let (turns, slow, fast) = ((round / 1.1).powi(2), r.slow_speed.powi(2), r.fast_speed.powi(2));
            let on = r.slow_angle + (r.fast_angle - r.slow_angle) * ((turns - slow) / (fast - slow).max(1e-6)).clamp(0.0, 1.0);
            p.slide + (p.along * (1.0 - on.cos()) + p.up * on.sin()) * round
        } * r.vscale;
        let stray = DVec3::new(roll(), roll(), roll()) * r.randomize / 2.0;
        let turn = (roll() * TAU) as f32;
        Bit { at: p.at + p.up * 0.05, go: go + stray, age: 0.0, turn, size: r.size, grow: r.grow, drag: r.drag, colour: r.colour, fade: r.fade, pic: r.pic }
    }

    pub fn step(&mut self, g: &Ground) {
        self.trails.iter_mut().for_each(|t| t.away += STEP);
        self.bits.retain_mut(|b| {
            b.go *= (-b.drag * STEP).exp();
            b.go.y -= GRAVITY * STEP;
            b.at += b.go * STEP;
            b.age += STEP;
            b.age < LIFE && b.colour[3] + b.fade[3] * b.age > 0.0 && b.at.y > g.height(b.at.x, b.at.z)
        });
    }

    /// The dirt in the air by picture, part of a step on, as it is seen from `eye`.
    pub fn specks(&self, part: f64, eye: DVec3) -> Vec<(usize, Vec<Speck>)> {
        let mut out: Vec<(usize, Vec<Speck>)> = Vec::new();
        for b in &self.bits {
            let (age, at) = (b.age + part * STEP, b.at + b.go * part * STEP);
            let clear = ((at.distance(eye) - LENS.0) / (LENS.1 - LENS.0)).clamp(0.0, 1.0);
            let s = Speck {
                at: at.as_vec3().into(), size: (b.size + b.grow * age).max(0.0) as f32, turn: b.turn,
                colour: std::array::from_fn(|i| ((b.colour[i] + b.fade[i] * age).clamp(0.0, 255.0) * if i == 3 { clear } else { 1.0 }).round() as u8),
            };
            match out.iter_mut().find(|o| o.0 == b.pic) {
                Some(o) => o.1.push(s),
                None => out.push((b.pic, vec![s])),
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "tests/spray.rs"]
mod tests;
