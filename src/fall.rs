//! A rider who has come off the bike: joints that the bones between them hold together, tumbling over the ground.
use glam::DVec3;

use crate::bike::{Solid, GRAVITY, STEP};
use crate::dirt::Ground;
use crate::pose::{Pose, JOINTS};

// joints are counted as in pose: neck, shoulders, hips, elbows, hands, knees, soles, the top of the head
const BONES: [(usize, usize); 19] = [(0, 1), (0, 2), (0, 3), (0, 4), (1, 2), (1, 3), (1, 4), (2, 3), (2, 4), (3, 4), (1, 5), (2, 6), (5, 7), (6, 8), (3, 9), (4, 10), (9, 11), (10, 12), (0, 13)];
/// And these never come nearer to each other, feet: arms and legs only fold so far, and the head stays on the shoulders.
const APART: [(usize, usize, f64); 14] = [(1, 7, 0.8), (2, 8, 0.8), (3, 11, 1.4), (4, 12, 1.4), (13, 1, 0.75), (13, 2, 0.75), (13, 3, 2.5), (13, 4, 2.5), (9, 10, 0.4), (11, 12, 0.4), (5, 3, 0.6), (6, 4, 0.6), (9, 1, 1.0), (10, 2, 1.0)];
const THICK: [f64; JOINTS] = [0.3, 0.35, 0.35, 0.42, 0.42, 0.2, 0.2, 0.15, 0.15, 0.25, 0.25, 0.12, 0.12, 0.35];
const LIGHT: [f64; JOINTS] = [0.35, 0.35, 0.35, 0.3, 0.3, 0.8, 0.8, 1.2, 1.2, 0.7, 0.7, 1.0, 1.0, 0.7]; // how easily each is moved

pub struct Fall {
    pub at: [DVec3; JOINTS],
    was: [DVec3; JOINTS],
    long: [f64; BONES.len()],
}

impl Fall {
    /// Lets go of the bike, each part as fast as it was going.
    pub fn new(p: &Pose, go: impl Fn(DVec3) -> DVec3) -> Fall {
        let at = p.joints();
        Fall { at, was: at.map(|p| p - go(p) * STEP), long: BONES.map(|(a, b)| at[a].distance(at[b])) }
    }

    /// Where the weight is.
    pub fn middle(&self) -> DVec3 {
        self.at.iter().zip(LIGHT).map(|(p, l)| *p / l).sum::<DVec3>() / LIGHT.iter().map(|l| 1.0 / l).sum::<f64>()
    }

    /// Its joints part of the way through the last step.
    pub fn between(&self, part: f64) -> [DVec3; JOINTS] {
        std::array::from_fn(|k| self.was[k].lerp(self.at[k], part))
    }

    /// Feet a second, all in all.
    pub fn speed(&self) -> f64 {
        self.at.iter().zip(&self.was).map(|(a, b)| a.distance(*b)).sum::<f64>() / STEP / JOINTS as f64
    }

    pub fn step(&mut self, g: &Ground, solid: &Solid) {
        for (p, was) in self.at.iter_mut().zip(&mut self.was) {
            let next = *p + (*p - *was) * 0.9999 - DVec3::Y * GRAVITY * STEP * STEP;
            *was = std::mem::replace(p, next);
        }
        for _ in 0..8 {
            for (&(a, b), long) in BONES.iter().zip(self.long) {
                self.pull(a, b, long);
            }
            for (a, b, least) in APART {
                if self.at[a].distance(self.at[b]) < least {
                    self.pull(a, b, least);
                }
            }
            self.hips();
            self.knees();
            for k in 0..JOINTS {
                self.land(k, g, solid);
            }
        }
    }

    /// Brings two joints to a distance from each other.
    fn pull(&mut self, a: usize, b: usize, long: f64) {
        let d = self.at[b] - self.at[a];
        let far = d.length().max(1e-6);
        let by = d * ((far - long) / far / (LIGHT[a] + LIGHT[b]));
        self.at[a] += by * LIGHT[a];
        self.at[b] -= by * LIGHT[b];
    }

    /// A thigh goes only so far behind the body: it pushes the hips on before it folds up over the back.
    fn hips(&mut self) {
        let right = self.at[2] - self.at[1];
        let ahead = (self.at[0] - (self.at[3] + self.at[4]) / 2.0).cross(right).normalize_or_zero();
        for (hip, knee) in [(3, 9), (4, 10)] {
            let thigh = self.at[knee] - self.at[hip];
            let less = -0.42 * thigh.length() - thigh.dot(ahead);
            if less > 0.0 {
                let by = ahead * (less / (LIGHT[knee] + LIGHT[hip]));
                self.at[knee] += by * LIGHT[knee];
                self.at[hip] -= by * LIGHT[hip];
            }
        }
    }

    /// Knees bend forward.
    fn knees(&mut self) {
        let right = self.at[2] - self.at[1];
        let ahead = (self.at[0] - (self.at[3] + self.at[4]) / 2.0).cross(right).normalize_or_zero();
        for (hip, knee, sole) in [(3, 9, 11), (4, 10, 12)] {
            let less = 0.08 - (self.at[knee] - (self.at[hip] + self.at[sole]) / 2.0).dot(ahead);
            if less > 0.0 {
                let by = ahead * (less / (LIGHT[knee] + (LIGHT[hip] + LIGHT[sole]) / 4.0));
                self.at[knee] += by * LIGHT[knee];
                self.at[hip] -= by * LIGHT[hip] / 2.0;
                self.at[sole] -= by * LIGHT[sole] / 2.0;
            }
        }
    }

    /// Keeps a joint out of the ground and of what stands on it, and lets it scrape along.
    fn land(&mut self, k: usize, g: &Ground, solid: &Solid) {
        let out = |p: &mut DVec3, by: f64, up: DVec3| {
            *p += up * by;
            let gone = *p - self.was[k];
            let along = gone - up * gone.dot(up);
            *p -= along * (0.7 * by / along.length().max(1e-9)).min(1.0);
        };
        let (mut p, r) = (self.at[k], THICK[k]);
        let n = g.normal(p.x, p.z);
        let deep = r - (p.y - g.height(p.x, p.z)) * n.y;
        if deep > 0.0 {
            out(&mut p, deep, n);
        }
        for b in solid.near(p) {
            let deep = r + b.radius - p.distance(b.at);
            if deep > 0.0 {
                let up = (p - b.at).normalize_or(DVec3::Y);
                out(&mut p, deep, up);
            }
        }
        self.at[k] = p;
    }
}

#[cfg(test)]
#[path = "tests/fall.rs"]
mod tests;
