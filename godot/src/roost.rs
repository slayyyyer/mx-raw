//! Clods that a spinning or sliding tyre tears out of the ground. They are only seen.
use glam::{DVec3, Vec2};
use rutline::bike::Print;
use rutline::spray::{Dice, Speck};

use crate::soil::noise;

const SIDE: usize = 64;
const MOST: usize = 1600;
const FLIES: f64 = 2.5; // seconds at most
const LIES: f64 = 0.8; // seconds until a clod on the ground is gone

struct Clod {
    at: DVec3,
    go: DVec3,
    age: f64,
    size: f64,
    turn: f64,
    spin: f64,
    lies: bool,
    colour: [f32; 3],
}

pub struct Roost {
    all: Vec<Clod>,
    owed: [f64; 2],
    dice: Dice,
}

/// What a clod looks like: broken off along a few flat sides, each lit in its own way.
pub fn lump() -> (usize, Vec<u8>) {
    // which way each side faces, how far out it is, and how light
    const SIDES: [(f32, f32, f32); 8] = [(0.2, 0.37, 0.72), (1.1, 0.32, 0.58), (1.75, 0.36, 0.5), (2.7, 0.33, 0.66), (3.6, 0.38, 0.86), (4.3, 0.32, 1.0), (5.0, 0.36, 1.0), (5.8, 0.33, 0.9)];
    let px = (0..SIDE * SIDE).flat_map(|k| {
        let p = Vec2::new((k % SIDE) as f32 + 0.5, (k / SIDE) as f32 + 0.5) / SIDE as f32;
        let q = p - 0.5;
        let (deep, side) = SIDES.iter().map(|s| (s.1 * 0.86 - q.dot(Vec2::from_angle(s.0)), s.2)).fold((1.0, 0.0), |a, b| if b.0 < a.0 { b } else { a });
        let flat = (deep * 6.0).clamp(0.0, 1.0); // the side towards you is the lightest but one
        let tone = ((side + (0.88 - side) * flat) * (0.9 + 0.2 * noise(p, 13, 13))).clamp(0.0, 1.0);
        let a = (deep * 22.0).clamp(0.0, 1.0);
        let c = (tone * a * 255.0) as u8;
        [c, c, c, (a * 255.0) as u8]
    }).collect();
    (SIDE, px)
}

impl Roost {
    pub fn new() -> Roost {
        Roost { all: vec![], owed: [0.0; 2], dice: Dice::new(41) }
    }

    /// A tyre on the ground for a while, on a bike that goes so, over dirt of this stored colour. `much` is how much of it the rider
    /// wants to see fly.
    pub fn throw(&mut self, p: &Print, go: DVec3, ground: [f32; 3], much: f64, dt: f64) {
        let slide = p.slide.length();
        self.owed[p.wheel] += dt * 520.0 * much * ((slide - 1.5) / 8.5).clamp(0.0, 1.6) * (p.load / 250.0).clamp(0.3, 1.2);
        let back = p.slide.normalize_or_zero();
        while self.owed[p.wheel] >= 1.0 {
            self.owed[p.wheel] -= 1.0;
            let mut any = || self.dice.roll();
            // most leave low and fast, some stick to the tyre for longer and go up
            let (up, fast, side) = (any().powi(2), 0.35 + 0.65 * any(), any() + any() - 1.0);
            let speed = slide.min(48.0) * fast;
            let tone = 0.85 + 0.5 * any() as f32;
            self.all.push(Clod {
                at: p.at + p.up * 0.12 + p.along.cross(p.up) * side * 0.22 - go * dt * any(),
                go: go * 0.12 + back * speed * (1.0 - 0.45 * up) + p.up * (3.0 + speed * (0.2 + 0.7 * up)) + p.along.cross(p.up) * side * (1.5 + 0.24 * speed),
                age: 0.0, size: 0.05 + 0.24 * any().powi(4) + 0.08 * any(), turn: any() * 6.3, spin: (any() - 0.5) * 24.0, lies: false,
                colour: ground.map(|v| (v * tone).min(1.0)),
            });
        }
        let over = self.all.len().saturating_sub(MOST);
        self.all.drain(..over);
    }

    /// Time goes by over ground so high.
    pub fn fall(&mut self, height: &dyn Fn(f64, f64) -> f64, dt: f64) {
        for c in self.all.iter_mut() {
            c.age += dt;
            if c.lies { continue; }
            c.go *= (-0.5 * dt).exp();
            c.go.y -= 32.2 * dt;
            c.at += c.go * dt;
            c.turn += c.spin * dt;
            let ground = height(c.at.x, c.at.z);
            if c.at.y < ground { (c.at.y, c.lies, c.age) = (ground, true, 0.0); }
        }
        self.all.retain(|c| c.age < if c.lies { LIES } else { FLIES });
    }

    /// As they are seen from there; none right before the lens.
    pub fn specks(&self, eye: DVec3) -> Vec<Speck> {
        self.all.iter().map(|c| {
            let there = ((c.at.distance(eye) - 1.5) / 2.0).clamp(0.0, 1.0) * if c.lies { 1.0 - c.age / LIES } else { 1.0 };
            let [r, g, b] = c.colour.map(|v| (v * 255.0) as u8);
            Speck { at: c.at.as_vec3().into(), size: c.size as f32, colour: [r, g, b, (there * 255.0) as u8], turn: c.turn as f32 }
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn print(slide: f64) -> Print {
        Print { wheel: 1, at: DVec3::ZERO, up: DVec3::Y, along: DVec3::NEG_Z, load: 300.0, force: DVec3::ZERO, slide: DVec3::Z * slide }
    }

    /// Clods in the air after a quarter of a second on the gas, at so many pictures a second.
    fn quarter(slide: f64, much: f64, rate: f64) -> Roost {
        let mut r = Roost::new();
        for _ in 0..(rate * 0.25) as usize {
            r.throw(&print(slide), DVec3::NEG_Z * 20.0, [0.5, 0.35, 0.2], much, 1.0 / rate);
            r.fall(&|_, _| -1000.0, 1.0 / rate);
        }
        r
    }

    #[test]
    fn a_spinning_wheel_throws_clods_back_and_up_and_a_rolling_one_none() {
        let r = quarter(25.0, 1.0, 60.0);
        assert!(r.all.len() > 30, "{}", r.all.len());
        let mut fresh = Roost::new();
        fresh.throw(&print(25.0), DVec3::NEG_Z * 20.0, [0.5; 3], 1.0, 0.1);
        assert!(!fresh.all.is_empty() && fresh.all.iter().all(|c| c.go.z > 0.0 && c.go.y > 0.0));
        assert!(quarter(1.0, 1.0, 60.0).all.is_empty(), "it only rolls");
        assert!(quarter(25.0, 0.0, 60.0).all.is_empty(), "the rider wants none");
    }

    #[test]
    fn a_tyre_that_digs_through_a_corner_throws_dirt_you_can_see() {
        // it slides ten feet a second there; the clods were few and under an inch
        let r = quarter(10.0, 1.0, 60.0);
        let big = r.all.iter().filter(|c| c.size > 0.12).count();
        assert!(r.all.len() > 90 && big > 25, "{} of them, {big} over an inch and a half", r.all.len());
    }

    #[test]
    fn a_clod_ends_before_the_edge_of_its_picture_and_has_light_and_dark_sides() {
        let (n, px) = lump();
        assert!((0..n).all(|k| [k, k * n, k * n + n - 1, (n - 1) * n + k].iter().all(|i| px[i * 4 + 3] == 0)));
        let tones: Vec<u8> = px.chunks_exact(4).filter(|c| c[3] == 255).map(|c| c[0]).collect();
        assert!(tones.len() > n * n / 5 && *tones.iter().max().unwrap() as i32 - *tones.iter().min().unwrap() as i32 > 70);
    }

    #[test]
    fn as_many_fly_at_any_number_of_pictures_a_second() {
        let (slow, fast) = (quarter(25.0, 1.0, 40.0).all.len() as f64, quarter(25.0, 1.0, 160.0).all.len() as f64);
        assert!(slow > 20.0 && (slow / fast - 1.0).abs() < 0.15, "{slow} {fast}");
    }

    #[test]
    fn clods_come_down_lie_for_a_moment_and_are_gone() {
        let mut r = quarter(25.0, 1.0, 60.0);
        assert!(!r.all.is_empty());
        for _ in 0..240 {
            r.fall(&|_, _| -2.0, 1.0 / 60.0);
            assert!(r.all.iter().all(|c| c.at.y >= -2.001), "none under the ground");
        }
        assert!(r.all.is_empty(), "{} are left", r.all.len());
    }
}
