//! The game's own rider and gear, sculpted where they are ridden: hands round the grips, boots on the pegs. The right side
//! is made and the left is its mirror, but for the folds of the cloth.
use std::sync::OnceLock;

use glam::{DAffine3, Vec3};
use rayon::prelude::*;

use crate::rig::{rest, ARM, BONES, CHEST, FOOT, FOREARM, HAND, HEAD, HIPS, LOWER_ARM, LOWER_LEG, NECK, SHIN, THIGH, UPPER_ARM, UPPER_LEG, WAIST};
use crate::sculpt::{ball, brick, cut, hills, join, meet, rod, skin, step, way, By, Ring, Tube};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stuff {
    Jersey,
    Pants,
    Boots,
    Gloves,
    Neck,
    Shell,
    Peak,
    Goggles,
    Lens,
    Strap,
}

pub const HELMET: [Stuff; 5] = [Stuff::Shell, Stuff::Peak, Stuff::Goggles, Stuff::Lens, Stuff::Strap];

#[derive(Clone, Copy, Debug)]
pub struct Point {
    pub at: Vec3,
    pub out: Vec3,
    pub open: f32,        // how much light gets there
    pub panels: [f32; 4], // how far inside of four differently coloured panels it is, feet
    pub print: [f32; 2],  // where in a print, which goes from 0 to 1
    pub face: f32,        // above 0 is the print on the front, below it the one on the back
    pub loose: f32,       // how much the wind moves it
    pub bones: [u8; 4],
    pub shares: [f32; 4],
}

pub struct Piece {
    pub stuff: Stuff,
    pub points: Vec<Point>,
    pub index: Vec<u32>,
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// An arm or a leg of the right side: two bones, and which side of the joint sticks out.
struct Limb {
    joint: Vec3,
    end: Vec3,
    ways: [Vec3; 2],
    fronts: [Vec3; 2],
    side: Vec3,
    long: [f32; 2],
}

impl Limb {
    fn new(from: Vec3, joint: Vec3, end: Vec3, outer: Vec3) -> Limb {
        let ways = [(joint - from).normalize(), (end - joint).normalize()];
        let bump = ways[0] - ways[1];
        let front = bump.normalize();
        let mut side = front.cross(ways[0]).normalize();
        if side.dot(outer) < 0.0 { side = -side; }
        let fronts = ways.map(|w| (front - w * front.dot(w)).normalize());
        Limb { joint, end, ways, fronts, side, long: [from.distance(joint), joint.distance(end)] }
    }

    /// A ring so far along: up to 1 is the upper part, up to 2 the lower one. It is so wide to the side, ahead and behind.
    fn ring(&self, t: f32, wide: [f32; 3]) -> Ring {
        let k = (t > 1.0) as usize;
        let at = self.joint + self.ways[k] * self.long[k] * (t - 1.0);
        let front = if (t - 1.0).abs() < 1e-3 { (self.fronts[0] + self.fronts[1]).normalize() } else { self.fronts[k] };
        Ring { at, right: self.side, ahead: front, wide: wide.into() }
    }

    fn tube(&self, some: &[(f32, [f32; 3])]) -> Sheath {
        Sheath { tube: Tube::soft(&some.iter().map(|(t, w)| self.ring(*t, *w)).collect::<Vec<_>>(), 6, 2.0), at: some.iter().map(|s| s.0).collect() }
    }

    /// How far past the bend a point is, feet.
    fn past(&self, p: Vec3) -> f32 {
        (p - self.joint).dot((self.ways[0] + self.ways[1]).normalize())
    }
}

/// What a limb wears.
struct Sheath {
    tube: Tube,
    at: Vec<f32>, // where along the limb every sixth of its rings is
}

impl Sheath {
    fn by(&self, p: Vec3) -> By {
        self.tube.by(p)
    }

    /// How far along the limb that is, 0 to 2, with the joint at 1.
    fn along(&self, b: &By) -> f32 {
        let k = ((b.ring / 6.0) as usize).min(self.at.len() - 2);
        self.at[k] + (self.at[k + 1] - self.at[k]) * (b.ring / 6.0 - k as f32)
    }
}

struct Body {
    at: [DAffine3; BONES],
    spine: Vec<Ring>, // hips, waist, chest, shoulders and neck, without their width
    arm: Limb,
    leg: Limb,
    torso: Tube,
    sleeve: Sheath,
    seat: Tube,
    trouser: Sheath,
    throat: Tube,
    shaft: Sheath,
    foot: Tube,
}

/// Which of its rings each place of the spine has in a tube of it, eight for each.
const S: f32 = 8.0;

impl Body {
    fn new() -> Body {
        let at = *rest();
        let j = |k: usize| at[k].translation.as_vec3();
        let up = |k: usize| at[k].matrix3.y_axis.as_vec3();
        let arm = Limb::new(j(ARM + 1), j(FOREARM + 1), j(HAND + 1), Vec3::X);
        let leg = Limb::new(j(THIGH + 1), j(SHIN + 1), j(FOOT + 1), Vec3::X);
        let shoulders = (j(ARM) + j(ARM + 1)) / 2.0;
        let place = |at: Vec3, up: Vec3| Ring { at, right: Vec3::X, ahead: up.cross(Vec3::X).normalize(), wide: Vec3::ONE };
        let hips = j(HIPS);
        let spine = vec![place(hips - up(HIPS) * 0.4, up(HIPS)), place(hips, up(HIPS)), place(j(WAIST), up(WAIST)), place(j(CHEST), up(CHEST)),
            place(shoulders, up(CHEST)), place(j(NECK), (up(CHEST) + up(NECK)).normalize()), place(at[HEAD].transform_point3(glam::DVec3::new(0.0, 0.16, 0.05)).as_vec3(), up(NECK))];
        let some = |from: usize, wide: &[[f32; 3]]| wide.iter().enumerate().map(|(k, w)| Ring { wide: (*w).into(), ..spine[from + k] }).collect::<Vec<_>>();
        let torso = Tube::soft(&some(1, &[[0.47, 0.33, 0.34], [0.475, 0.37, 0.30], [0.57, 0.41, 0.35], [0.47, 0.28, 0.31], [0.215, 0.21, 0.22]]), 8, 2.3);
        let seat = Tube::soft(&some(0, &[[0.20, 0.14, 0.18], [0.51, 0.36, 0.40], [0.485, 0.375, 0.31]]), 8, 2.2);
        let throat = Tube::soft(&some(4, &[[0.24, 0.2, 0.2], [0.19, 0.19, 0.2], [0.2, 0.21, 0.21]]), 6, 2.0);
        let sleeve = arm.tube(&[(0.0, [0.235, 0.25, 0.22]), (0.3, [0.225, 0.235, 0.205]), (0.7, [0.195, 0.20, 0.185]), (1.0, [0.18, 0.18, 0.18]),
            (1.3, [0.18, 0.19, 0.17]), (1.7, [0.145, 0.15, 0.14]), (1.9, [0.118, 0.12, 0.118]), (1.99, [0.115, 0.117, 0.115])]);
        let trouser = leg.tube(&[(0.0, [0.29, 0.31, 0.30]), (0.3, [0.30, 0.33, 0.30]), (0.7, [0.265, 0.285, 0.26]), (1.0, [0.245, 0.25, 0.235]),
            (1.2, [0.235, 0.235, 0.245]), (1.45, [0.205, 0.205, 0.235]), (1.6, [0.19, 0.19, 0.21])]);
        let shaft = leg.tube(&[(1.27, [0.235, 0.225, 0.262]), (1.42, [0.235, 0.215, 0.27]), (1.62, [0.222, 0.205, 0.25]), (1.85, [0.188, 0.19, 0.205]), (2.0, [0.178, 0.2, 0.19]), (2.08, [0.172, 0.2, 0.19])]);
        let b = &at[FOOT + 1];
        let (fx, fy) = (b.matrix3.x_axis.as_vec3(), b.matrix3.y_axis.as_vec3());
        let sole = |y: f32, z: f32, wide: [f32; 3]| Ring { at: b.transform_point3(glam::DVec3::new(0.0, y as f64, z as f64)).as_vec3(), right: fx, ahead: fy, wide: wide.into() };
        let foot = Tube::soft(&[sole(-0.16, 0.17, [0.125, 0.16, 0.13]), sole(-0.15, 0.03, [0.145, 0.19, 0.13]), sole(-0.155, -0.15, [0.15, 0.185, 0.13]), sole(-0.18, -0.34, [0.168, 0.14, 0.11]),
            sole(-0.195, -0.52, [0.18, 0.115, 0.095]), sole(-0.205, -0.68, [0.155, 0.09, 0.085]), sole(-0.21, -0.74, [0.12, 0.07, 0.07])], 5, 2.7);
        Body { at, spine, arm, leg, torso, sleeve, seat, trouser, throat, shaft, foot }
    }

    /// Folds of cloth along a limb: many and deep in the crook of its joint, few elsewhere.
    fn folds(&self, p: Vec3, l: &Limb, b: (f32, f32), deep: f32) -> f32 {
        let (t, ahead) = b;
        let k = (t > 1.0) as usize;
        let feet = (t - 1.0) * l.long[k];
        let crook = (-feet * feet / 0.09).exp();
        let inner = 0.35 + 0.65 * step(0.5, -0.8, ahead);
        let q = p - l.joint;
        // they run across the limb and sweep up toward the outside of the joint
        let run = v(q.dot(l.side) * 1.6, feet * 7.5 + ahead * 0.55 * feet.signum(), q.dot(l.fronts[k]) * 1.6);
        let ridge = |s: f32| { let x = 1.0 - (2.0 * hills(run * s + v(p.x.signum() * 9.0, 3.0, 5.0)) - 1.0).abs(); x * x };
        (ridge(1.0) - 0.45) * deep * (0.35 + 1.4 * crook * inner) + (ridge(2.1) - 0.45) * deep * 0.3
    }

    fn jersey(&self, p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let (t, a) = (self.torso.by(q), self.sleeve.by(q));
        let mut d = join(t.far, a.far, 0.22);
        if d.abs() > 0.12 { return d; }
        let arm = self.sleeve.along(&a);
        let share = step(-0.1, 0.12, t.far - a.far);
        // gathered above the waistband, stretched over the back
        let low = step(1.6 * S, 0.7 * S, t.ring);
        let run = v(p.x * 2.2, t.ring / S * 5.0 + p.x * p.x * 3.0, p.z * 2.0);
        d += 0.045 * step(1.0 * S, 0.8 * S, t.ring) * (1.0 - share); // out of the way under the waistband
        let calm = 1.0 - 0.7 * step(2.9 * S, 3.5 * S, t.ring); // it lies flat on the shoulders
        let ridge = |s: f32| { let x = 1.0 - (2.0 * hills(run * s) - 1.0).abs(); x * x };
        let front = step(-0.2, 0.6, t.ahead);
        d -= (1.0 - share) * ((ridge(1.0) - 0.45) * (0.014 + 0.03 * low + 0.02 * front * (1.0 - low)) + (ridge(2.3) - 0.45) * 0.006) * calm;
        // pulled from the armpit to the chest
        d -= share * self.folds(p, &self.arm, (arm, a.ahead), 0.026);
        // the collar and the cuffs are ribbed bands
        let collar = step(0.35, 0.0, (t.ring - 3.62 * S).abs());
        let cuff = step(0.025, 0.012, ((arm - 1.95) * self.arm.long[1]).abs());
        d - 0.014 * collar * (1.0 - share) - 0.01 * cuff * share
    }

    fn pants(&self, p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let (s, l) = (self.seat.by(q), self.trouser.by(q));
        let h = self.at[HIPS + 1 - 1].matrix3;
        let (up, ahead) = (h.y_axis.as_vec3(), -h.z_axis.as_vec3());
        let c = self.leg.joint - self.leg.ways[0] * self.leg.long[0]; // the joint of the hip
        let cheek = ball(q - (c - ahead * 0.17 - up * 0.03 - Vec3::X * 0.06), v(0.26, 0.275, 0.27));
        let knee = ball(q - (self.leg.joint + (self.leg.fronts[0] + self.leg.fronts[1]).normalize() * 0.045), v(0.235, 0.27, 0.25));
        let mut d = join(join(join(s.far, l.far, 0.2), cheek, 0.16), knee, 0.1);
        if d.abs() > 0.12 { return d; }
        let t = self.trouser.along(&l);
        let share = step(-0.1, 0.15, s.far - l.far);
        let bare = 1.0 - 0.75 * step(0.2, 0.75, l.ahead) * step(0.2, 0.05, ((t - 1.03) * 1.4).abs()); // the brace fills the knee
        d -= share * bare * self.folds(p, &self.leg, (t, l.ahead), 0.03);
        // where the leg meets the belly
        let run = v(p.x * 3.0, (q - c).dot(ahead) * 5.0 - q.x * 3.0, (q - c).dot(up) * 5.0);
        let ridge = { let x = 1.0 - (2.0 * hills(run) - 1.0).abs(); x * x };
        d -= (ridge - 0.4) * 0.03 * step(0.42, 0.1, (t * self.leg.long[0]).abs()) ;
        // panels sewn on: the knee and the band round the waist
        let pad = self.knee(q).min(0.05);
        d -= 0.012 * step(-0.004, 0.012, pad);
        let band = 0.05 - (s.ring / S - 1.86).abs();
        d - 0.022 * step(-0.02, 0.0, band) * (1.0 - share)
    }

    /// How far inside of the panel over the knee.
    fn knee(&self, q: Vec3) -> f32 {
        let l = self.trouser.by(q);
        let t = (self.trouser.along(&l) - 1.0) * 1.4;
        (l.ahead - 0.28 - 0.5 * (t - 0.02).max(0.0) - 0.35 * (-t).max(0.0)).min((0.36 - t) * 1.5).min((t + 0.33) * 1.5) * 0.22
    }

    fn boots(&self, p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let l = self.at[FOOT + 1].inverse().transform_point3(q.as_dvec3()).as_vec3();
        let (s, f) = (self.shaft.by(q), self.foot.by(q));
        let mut d = join(s.far, f.far, 0.09);
        if d.abs() > 0.14 { return d; }
        let t = self.shaft.along(&s);
        let on = (s.far < f.far + 0.03) as u8 as f32;
        // the plate over the shin and the one round the calf
        let plate = (s.ahead - 0.42).min((1.93 - t) * 2.0).min((t - 1.31) * 3.0);
        let calf = (-s.ahead - 0.25).min((1.72 - t) * 2.0).min((t - 1.33) * 3.0);
        d -= on * 0.016 * (step(-0.03, 0.03, plate) + step(-0.03, 0.03, calf));
        // pleats where it bends
        let pleat = step(0.16, 0.04, (t - 1.94).abs()) * step(0.45, 0.1, plate + 0.45);
        d -= 0.007 * pleat * ((t - 1.94) * 95.0).sin();
        // a collar that keeps the dirt out
        d -= 0.012 * step(0.02, 0.0, (t - 1.29).abs());
        // three straps round the leg and one over the foot, with their buckles outside
        for (k, at) in [1.41f32, 1.57, 1.74].into_iter().enumerate() {
            let y = (t - at) * self.leg.long[1] + s.ahead * 0.03;
            d = d.min(meet(meet(s.far - 0.022, y.abs() - 0.034, 0.012), -0.1 - s.right, 0.02));
            let r = self.leg.ring(at, [0.0; 3]);
            let out = r.at + r.right * (0.247 - 0.012 * k as f32) + r.ahead * 0.06;
            let b = q - out;
            let b = v(b.dot(r.right), b.dot(self.leg.ways[1]), b.dot(r.ahead));
            d = d.min(brick(b, v(0.024, 0.045, 0.078), 0.014)).min(brick(b - v(0.02, 0.0, -0.01), v(0.02, 0.022, 0.06), 0.012));
        }
        let y = (l.z + 0.2) * 0.8 + (l.y + 0.05) * 0.6;
        d = d.min(meet(meet(f.far.min(s.far) - 0.02, y.abs() - 0.034, 0.012), -0.2 - l.y, 0.02));
        d = d.min(brick(l - v(0.165, -0.1, -0.17), v(0.024, 0.045, 0.07), 0.014));
        // the toe is capped
        d -= 0.012 * step(-0.02, 0.02, -0.5 - l.z + 0.25 * (l.y + 0.2).max(0.0)) * step(0.0, 0.05, l.y + 0.26);
        // and the sole: flat, with an edge that stands out
        let wide = if l.z > -0.1 { 0.128 + 0.02 * step(0.05, -0.1, l.z) } else { 0.148 + 0.05 * step(-0.1, -0.45, l.z) - 0.065 * step(-0.55, -0.78, l.z) };
        let (heel, toe) = (0.23 - l.z, l.z + 0.80);
        let round = |x: f32, r: f32| if x < r { r - (r * r - (r - x) * (r - x)).max(0.0).sqrt() } else { 0.0 };
        let edge = l.x.abs() - wide + round(heel.max(0.0), 0.12) + round(toe.max(0.0), 0.16) * 0.8;
        let flat = meet(edge, (-heel).max(-toe), 0.02);
        let teeth = 0.006 * ((l.z * 70.0).sin() > 0.3) as u8 as f32;
        let sole = meet(flat + teeth * step(-0.27, -0.29, l.y), (l.y + 0.281).abs() - 0.031, 0.012);
        join(d.max(-0.3 - l.y), sole, 0.012)
    }

    fn gloves(&self, p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let l = self.at[HAND + 1].inverse().transform_point3(q.as_dvec3()).as_vec3();
        if l.length() > 1.0 { return l.length() - 0.85; }
        let palm = {
            // it slopes up from the wrist to the knuckles
            let m = l - v(-0.005, 0.15, 0.052);
            let (n, c) = 0.36f32.sin_cos();
            brick(v(m.x, m.y * c + m.z * n, m.z * c - m.y * n), v(0.158 - 0.03 * step(0.02, -0.16, m.y), 0.175, 0.056), 0.05)
        };
        let mut d = palm;
        for (k, (x, r)) in [(-0.122f32, 0.042), (-0.041, 0.044), (0.040, 0.043), (0.116, 0.038)].into_iter().enumerate() {
            let short = if k == 3 { 0.92 } else { 1.0 };
            let way: [(f32, f32); 4] = if k == 0 { [(0.29, 0.105), (0.415, 0.085), (0.515, 0.035), (0.545, -0.045)] } else { [(0.29, 0.105), (0.40, 0.035), (0.385, -0.07), (0.29, -0.102)] };
            let at = way.map(|(y, z)| v(x * if y > 0.3 { 0.97 } else { 1.0 }, 0.27 + (y - 0.27) * short, z * short));
            let f = join(join(rod(l, at[0], at[1], r + 0.004, r), rod(l, at[1], at[2], r, r - 0.002), 0.012), rod(l, at[2], at[3], r - 0.002, r - 0.006), 0.012);
            // each has a pad on its back
            let pad = brick({ let m = l - (at[0] + at[1]) / 2.0; let (n, c) = f32::atan2(at[0].z - at[1].z, at[1].y - at[0].y).sin_cos(); v(m.x, m.y * c - m.z * n, m.y * n + m.z * c - r) }, v(0.024, 0.045, 0.012), 0.01);
            d = join(d, f, 0.022).min(pad);
        }
        let thumb = join(rod(l, v(-0.12, 0.07, 0.015), v(-0.178, 0.19, -0.055), 0.052, 0.046), rod(l, v(-0.178, 0.19, -0.055), v(-0.145, 0.3, -0.105), 0.045, 0.038), 0.015);
        d = join(d, thumb, 0.035);
        // knuckles, and a cuff that goes into the sleeve
        d = join(d, brick(l - v(0.0, 0.255, 0.118), v(0.14, 0.035, 0.014), 0.012), 0.012);
        let back = -self.at[HAND + 1].matrix3.transpose().mul_vec3(self.arm.ways[1].as_dvec3()).as_vec3();
        let cuff = Tube::of([(-0.03f32, 0.104f32), (0.06, 0.1), (0.24, 0.098)].map(|(t, w)| Ring { at: v(0.0, 0.03, 0.01) + back * t, right: Vec3::X, ahead: Vec3::X.cross(back).normalize(), wide: v(w, w * 0.88, w * 0.88) }).to_vec(), 2.0);
        let c = cuff.by(l);
        d = join(d, c.far - 0.006 * step(0.012, 0.0, (c.ring - 1.1).abs() * 0.1), 0.05);
        let run = l * v(9.0, 14.0, 9.0) + v(p.x.signum() * 3.0, 0.0, 0.0);
        d - 0.006 * (1.0 - (2.0 * hills(run) - 1.0).abs() - 0.5)
    }

    /// Which bones hold a point of the trunk, all adding up to one: hips, waist, chest and neck.
    fn trunk(&self, p: Vec3, to: &mut [f32; BONES]) {
        let q = v(0.0, p.y, p.z);
        // how far along the spine
        let mut best = (f32::MAX, 0.0);
        for (k, w) in self.spine.windows(2).enumerate() {
            let way = w[1].at - w[0].at;
            let t = (q - w[0].at).dot(way) / way.length_squared();
            let t = if k == 0 { t.min(1.0) } else if k + 2 == self.spine.len() { t.max(0.0) } else { t.clamp(0.0, 1.0) };
            let far = (q - w[0].at - way * t).length();
            if far < best.0 { best = (far, k as f32 + t); }
        }
        let s = best.1;
        let (a, b, c) = (step(1.0, 2.1, s), step(2.0, 3.2, s), step(4.3, 5.1, s));
        to[HIPS] += 1.0 - a;
        to[WAIST] += a * (1.0 - b);
        to[CHEST] += b * (1.0 - c);
        to[NECK] += b * c;
    }

    fn held(&self, stuff: Stuff, p: Vec3) -> [f32; BONES] {
        let (q, k) = (v(p.x.abs(), p.y, p.z), (p.x > 0.0) as usize);
        let mut to = [0.0; BONES];
        let share = |some: [f32; BONES], by: f32, to: &mut [f32; BONES]| (0..BONES).for_each(|k| to[k] += some[k] * by);
        match stuff {
            Stuff::Jersey => {
                let a = (q - self.at[ARM + 1].translation.as_vec3()).dot(self.arm.ways[0]) / UPPER_ARM as f32;
                let near = step(0.3, 0.05, self.sleeve.by(q).far - self.torso.by(q).far);
                let on = step(-0.12, 0.3, a) * near;
                let low = step(-0.17, 0.17, self.arm.past(q));
                let mut body = [0.0; BONES];
                self.trunk(p, &mut body);
                share(body, 1.0 - on, &mut to);
                to[ARM + k] += on * (1.0 - low);
                to[FOREARM + k] += on * low;
            }
            Stuff::Pants => {
                let a = (q - (self.leg.joint - self.leg.ways[0] * self.leg.long[0])).dot(self.leg.ways[0]);
                let on = step(-0.12, 0.45, a) * step(0.0, 0.1, q.x);
                let low = step(-0.2, 0.2, self.leg.past(q));
                let mut body = [0.0; BONES];
                self.trunk(p, &mut body);
                share(body, 1.0 - on, &mut to);
                to[THIGH + k] += on * (1.0 - low);
                to[SHIN + k] += on * low;
            }
            Stuff::Boots => {
                let l = self.at[FOOT + 1].inverse().transform_point3(q.as_dvec3()).as_vec3();
                let on = step(0.16, -0.04, l.y);
                to[SHIN + k] = 1.0 - on;
                to[FOOT + k] = on;
            }
            Stuff::Gloves => {
                let l = self.at[HAND + 1].inverse().transform_point3(q.as_dvec3()).as_vec3();
                let on = step(-0.12, 0.05, l.y);
                to[FOREARM + k] = 1.0 - on;
                to[HAND + k] = on;
            }
            Stuff::Neck => {
                let on = step(5.0, 5.8, { let w = &self.spine; 5.0 + (p - w[5].at).dot(w[6].at - w[5].at) / (w[6].at - w[5].at).length_squared() });
                let low = step(4.2, 5.0, { let w = &self.spine; 4.0 + (p - w[4].at).dot(w[5].at - w[4].at) / (w[5].at - w[4].at).length_squared() });
                to[CHEST] = 1.0 - low;
                to[NECK] = low * (1.0 - on);
                to[HEAD] = low * on;
            }
            _ => to[HEAD] = 1.0,
        }
        to
    }

    /// The panels, prints and looseness of a point.
    fn sewn(&self, stuff: Stuff, p: Vec3) -> ([f32; 4], [f32; 2], f32, f32) {
        let q = v(p.x.abs(), p.y, p.z);
        const NO: [f32; 2] = [-9.0, -9.0];
        match stuff {
            Stuff::Jersey => {
                let (t, a) = (self.torso.by(q), self.sleeve.by(q));
                let share = step(-0.06, 0.1, t.far - a.far);
                let arm = self.sleeve.along(&a);
                let s = t.ring / S * 0.55; // about feet from the hips
                // a yoke that comes to a point in the middle, and the sleeves down to past the elbow
                let yoke = (s - 1.52 + q.x * 0.55) * 0.8;
                let sleeve = (1.42 - arm) * 0.88 + a.ahead * 0.06;
                let main = yoke + (sleeve - yoke) * share;
                // mesh down the sides and in the crook of the arm
                let mesh = ((t.right.abs() - 0.86) * 0.4).min((1.7 - s) * 0.8) * (1.0 - share) + share * ((-a.ahead - 0.7) * 0.15).min((arm - 0.15) * 0.5);
                let trim = ((t.ring - 3.5 * S) * 0.03).max(-1.0) * (1.0 - share) + share * ((arm - 1.925) * 0.88);
                let front = if t.ahead > 0.0 { [0.5 - p.x / 0.72, (1.47 - s) / 0.24 + 0.5] } else { [0.5 + p.x / 0.9, (1.12 - s) / 0.78 + 0.5] };
                ([main, mesh, trim, -1.0], if share > 0.5 { NO } else { [front[0], front[1]] }, t.ahead, 1.0 - 0.75 * step(1.6, 1.9, arm) * share)
            }
            Stuff::Pants => {
                let (s, l) = (self.seat.by(q), self.trouser.by(q));
                let t = self.trouser.along(&l);
                let share = step(-0.1, 0.1, s.far - l.far);
                let band = 0.055 - (s.ring / S - 1.86).abs() * 0.6 - share;
                // a blade along the outside of the thigh, and the knee
                let blade = (0.16 - (l.ahead * 0.3 + (t - 0.5) * 0.22).abs() * 1.0).min((l.right - 0.15) * 0.3).min((0.86 - t) * 1.2) - (1.0 - share) * 0.1;
                let back = ((-l.ahead - 0.45) * 0.25).min((1.35 - t) * 1.0) - (1.0 - share);
                // the letters read from the front to the back on the right, and the other way on the left
                let u = (t - 0.44) * 1.42 / 0.72;
                let print = if q.x > 0.0 && l.right > 0.1 { [0.5 + u * p.x.signum(), 0.5 + (l.ahead * 0.3 + (t - 0.44) * 0.22) * -4.6 * 1.0] } else { NO };
                ([blade, self.knee(q), back, band], print, 1.0, 0.7)
            }
            Stuff::Boots => {
                let l = self.at[FOOT + 1].inverse().transform_point3(q.as_dvec3()).as_vec3();
                let s = self.shaft.by(q);
                let t = self.shaft.along(&s);
                let plate = (s.ahead - 0.42).min((1.93 - t) * 2.0).min((t - 1.31) * 3.0) * 0.2;
                let calf = (-s.ahead - 0.25).min((1.72 - t) * 2.0).min((t - 1.33) * 3.0) * 0.2;
                let toe = (-0.5 - l.z + 0.25 * (l.y + 0.2).max(0.0)).min(l.y + 0.25).min(-l.y - 0.02);
                let strap = [1.41f32, 1.57, 1.74].into_iter().map(|at| 0.036 - ((t - at) * 1.36 + s.ahead * 0.03).abs()).fold(-1.0, f32::max).min((s.far - 0.012) * 4.0)
                    .max((0.036 - ((l.z + 0.2) * 0.8 + (l.y + 0.05) * 0.6).abs()).min((self.foot.by(q).far.min(s.far) - 0.012) * 4.0).min(l.y + 0.24));
                ([plate.max(toe), -0.247 - l.y, strap, calf], NO, 1.0, 0.0)
            }
            Stuff::Gloves => {
                let l = self.at[HAND + 1].inverse().transform_point3(q.as_dvec3()).as_vec3();
                let back = l.z - 0.045 - 0.35 * (l.y - 0.2).max(0.0);
                let fingers = (l.y - 0.33).max(-0.03 - l.z);
                ([back.min(l.y - 0.02), fingers, 0.03 - (l.y - 0.255).abs().max((l.z - 0.125).abs()), -0.02 - l.y], NO, 1.0, 0.0)
            }
            _ => ([-1.0; 4], NO, 1.0, 0.0),
        }
    }
}

/// The helmet stands about its own point, where the neck ends: x to the right, y up and the way it looks at -z.
struct Helmet {
    chin: Tube,
}

const EYES: Vec3 = Vec3::new(0.0, 0.445, -0.42);

impl Helmet {
    fn new() -> Helmet {
        let ring = |x: f32, y: f32, z: f32, right: Vec3, wide: [f32; 3]| Ring { at: v(x, y, z), right: right.normalize(), ahead: Vec3::Y, wide: wide.into() };
        let half = [ring(0.33, 0.24, 0.02, Vec3::X, [0.075, 0.16, 0.15]), ring(0.32, 0.2, -0.2, v(1.0, 0.0, -0.15), [0.07, 0.115, 0.13]), ring(0.255, 0.15, -0.42, v(1.0, 0.0, -0.6), [0.065, 0.1, 0.115]),
            ring(0.13, 0.125, -0.585, v(0.5, 0.0, -1.0), [0.07, 0.105, 0.105]), ring(0.0, 0.12, -0.63, v(0.0, 0.0, -1.0), [0.075, 0.11, 0.1])];
        let mut all = half.to_vec();
        all.extend(half[..4].iter().rev().map(|r| Ring { at: r.at * v(-1.0, 1.0, 1.0), right: r.right * v(-1.0, 1.0, 1.0), ..*r }));
        Helmet { chin: Tube::soft(&all, 6, 2.6) }
    }

    fn egg(p: Vec3) -> f32 {
        let q = p - v(0.0, 0.42, 0.03);
        // longer behind, narrower at the top and at the back
        let r = v(0.395 - 0.03 * step(0.1, 0.45, q.z), if q.y > 0.0 { 0.405 } else { 0.47 }, if q.z > 0.0 { 0.47 } else { 0.435 });
        ball(q, r)
    }

    /// The line that sweeps back along the side of the shell: above 0 is above it.
    fn sweep(p: Vec3) -> f32 {
        p.y - 0.50 - 0.16 * (p.z * 2.4 + 0.4).sin() * (1.0 - 0.5 * step(0.2, 0.5, p.z))
    }

    fn shell(&self, p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let c = self.chin.by(p);
        let egg = Helmet::egg(p);
        let mut d = join(egg, c.far, 0.1);
        if d > 0.2 { return d; }
        // creases: the shell above the sweep stands out, and a spine runs over the top
        d -= 0.016 * step(-0.012, 0.012, Helmet::sweep(p)) * step(0.05, 0.12, q.x);
        d -= 0.02 * step(0.085, 0.055, q.x) * step(0.5, 0.62, p.y);
        // a lip at the back
        d -= 0.03 * step(0.06, 0.0, (p.y - 0.17 - 0.1 * step(0.3, 0.0, p.z)).abs()) * step(0.18, 0.34, p.z);
        // two vents behind, two on top and three slits at the mouth
        for (at, half) in [(v(0.15, 0.52, 0.47), v(0.05, 0.028, 0.09)), (v(0.13, 0.80, -0.06), v(0.028, 0.06, 0.1)), (v(0.14, 0.155, -0.63), v(0.045, 0.04, 0.05))] {
            d = cut(d, brick(q - at, half, 0.02), 0.02);
        }
        for k in 0..3 { d = cut(d, brick(p - v(0.0, 0.075 + 0.045 * k as f32, -0.7), v(0.062 - 0.008 * k as f32, 0.013, 0.05), 0.008), 0.008); }
        // the hole to look out of, and the room for a head
        let port = { let m = p - EYES; let w = v(m.x / 0.315, (m.y + 0.03 * (m.x / 0.3).powi(2)) / 0.158, 0.0); ((w.x.powi(4) + w.y.powi(4)).powf(0.25) - 1.0) * 0.16 };
        d = cut(d, port.max(p.z + 0.12), 0.03);
        let room = ball(p - v(0.0, 0.40, 0.0), v(0.335, 0.36, 0.40)).min(rod(p, v(0.0, 0.3, 0.0), v(0.0, -0.4, 0.03), 0.31, 0.29)).min(ball(p - v(0.0, 0.2, -0.33), v(0.24, 0.13, 0.235)));
        d = cut(d, room, 0.012);
        // cut off below, lower at the back
        meet(d, 0.03 - 0.02 * step(0.0, 0.3, p.z) + 0.02 * step(-0.3, -0.5, p.z) - p.y, 0.02)
    }

    fn peak(p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let t = (-0.22 - p.z) / 0.62; // from the forehead to its tip
        let high = 0.765 + 0.115 * (t * 1.9).clamp(0.0, 3.0).sin() - 0.75 * q.x * q.x - 0.03 * step(0.6, 1.0, t);
        let wide = 0.335 - 0.05 * t - 0.12 * step(0.72, 1.05, t);
        let rib = 0.014 * step(0.012, -0.004, (q.x - 0.1 - 0.05 * t).abs() - 0.012) + 0.012 * step(0.045, 0.03, q.x);
        let plate = (p.y - high - rib / 2.0).abs() - 0.013 - rib / 2.0;
        // its sides come down to the shell
        let side = brick(q - v(wide - 0.012, high - 0.05 * (1.0 - t), p.z), v(0.013, 0.05 * (1.0 - t).max(0.2), 1.0), 0.01);
        let hole = brick(v(q.x - 0.185, 0.0, p.z + 0.52), v(0.035, 1.0, 0.07), 0.02);
        meet(meet(cut(plate.min(side), hole, 0.01), q.x - wide, 0.016), (-t * 0.62).max((t - 1.0) * 0.62), 0.016)
    }

    /// How far a point is ahead of the glass of the goggles, and outside of its rim.
    fn glass(p: Vec3) -> (f32, f32) {
        let q = v(p.x.abs(), p.y, p.z);
        let bent = ((q.x / 0.42).powi(2) + ((p.z + 0.02) / 0.42).powi(2)).sqrt() - 1.0;
        let m = q - EYES;
        let nose = 0.055 * step(0.13, 0.0, q.x) * step(0.0, -0.1, m.y);
        let w = v(m.x / 0.288, m.y / (0.138 - nose * 0.6), 0.0);
        (bent * 0.42 + 0.12 * m.y * m.y, ((w.x.abs().powf(3.2) + w.y.abs().powf(3.2)).powf(1.0 / 3.2) - 1.0) * 0.118)
    }

    fn goggles(p: Vec3) -> f32 {
        let (ahead, rim) = Helmet::glass(p);
        let ring = (rim - 0.008).abs() - 0.019;
        let frame = { let q = v(ring.max(0.0), ((ahead + 0.02).abs() - 0.034).max(0.0), 0.0); q.length() - 0.008 };
        // the wings that hold the strap
        let wing = brick(v(p.x.abs() - 0.315, p.y - EYES.y, p.z + 0.235), v(0.035, 0.062, 0.075), 0.02);
        // foam between it and the face, which is all there is to see in there
        meet(frame.min(wing).min((rim - 0.06).max((ahead + 0.12).abs() - 0.025)), p.z + 0.06, 0.02)
    }

    fn lens(p: Vec3) -> f32 {
        let (ahead, rim) = Helmet::glass(p);
        if p.z > 0.0 { return 1.0; }
        meet(rim - 0.004, (ahead - 0.004 + 0.12 * rim.max(-0.05)).abs() - 0.013, 0.008)
    }

    fn strap(&self, p: Vec3) -> f32 {
        let d = join(Helmet::egg(p), self.chin.by(p).far, 0.1) - 0.016 * step(-0.012, 0.012, Helmet::sweep(p)) * step(0.05, 0.12, p.x.abs());
        let y = p.y - EYES.y + 0.04 * step(-0.2, 0.4, p.z);
        meet(meet(d - 0.022, y.abs() - 0.058, 0.016), (-0.27 - p.z).max(-0.012 - d), 0.01)
    }

    fn solid(&self, stuff: Stuff, p: Vec3) -> f32 {
        match stuff {
            Stuff::Shell => self.shell(p),
            Stuff::Peak => Helmet::peak(p),
            Stuff::Goggles => Helmet::goggles(p),
            Stuff::Lens => Helmet::lens(p),
            _ => self.strap(p),
        }
    }

    fn sewn(&self, stuff: Stuff, p: Vec3) -> ([f32; 4], [f32; 2], f32, f32) {
        let q = v(p.x.abs(), p.y, p.z);
        let s = Helmet::sweep(p);
        match stuff {
            Stuff::Shell => {
                let main = (s * 0.8).min((q.x - 0.09) * 0.8);
                let low = (0.27 + 0.12 * p.z - p.y) * 0.8;
                // dark inside, in the vents and behind the mouth
                let egg = join(Helmet::egg(p), self.chin.by(p).far, 0.1);
                let dark = -0.026 - egg;
                let line = 0.022 - (s + 0.09).abs() * 0.8;
                let print = [0.5 - (p.z - 0.17) * p.x.signum() / 0.36, (0.36 - p.y) / 0.2 + 0.5];
                ([main, low, dark, line], if q.x > 0.2 { print } else { [-9.0, -9.0] }, 1.0, 0.0)
            }
            Stuff::Peak => ([(0.1 + 0.05 * (-0.22 - p.z) / 0.62 - q.x) * 0.9, 0.18 - (p.z + 0.9).abs(), -1.0, -1.0], [-9.0, -9.0], 1.0, 0.0),
            Stuff::Strap => ([0.018 - (p.y - EYES.y + 0.04 * step(-0.2, 0.4, p.z)).abs(), -1.0, -1.0, -1.0], [-9.0, -9.0], 1.0, 0.0),
            Stuff::Goggles => ([-0.09 - Helmet::glass(p).0, -1.0, -1.0, -1.0], [-9.0, -9.0], 1.0, 0.0),
            _ => ([-1.0; 4], [-9.0, -9.0], 1.0, 0.0),
        }
    }
}

type Sewn<'a> = &'a (dyn Fn(Vec3) -> ([f32; 4], [f32; 2], f32, f32) + Sync);

fn piece(stuff: Stuff, solid: impl Fn(Vec3) -> f32 + Sync, (low, high): (Vec3, Vec3), size: f32, held: &(dyn Fn(Vec3) -> [f32; BONES] + Sync), sewn: Sewn) -> Piece {
    let (at, squares) = skin(&solid, low, high, size);
    let points: Vec<Point> = at.into_par_iter().map(|mut p| {
        // onto the skin, where the grid only came near it
        for _ in 0..2 { p -= way(&solid, p, size * 0.3) * solid(p).clamp(-size, size) * 0.8; }
        let out = way(&solid, p, size * 0.45);
        let open = [0.05f32, 0.12, 0.25].into_iter().map(|h| (solid(p + out * h) / h).clamp(0.0, 1.0)).sum::<f32>() / 3.0;
        let all = held(p);
        let mut most: Vec<(f32, u8)> = all.iter().zip(0..).map(|(s, k)| (*s, k)).collect();
        most.sort_by(|a, b| b.0.total_cmp(&a.0));
        let sum: f32 = most[..4].iter().map(|m| m.0).sum();
        let (panels, print, face, loose) = sewn(p);
        Point { at: p, out, open: (open * 1.25).min(1.0), panels, print, face, loose, bones: std::array::from_fn(|k| most[k].1), shares: std::array::from_fn(|k| most[k].0 / sum) }
    }).collect();
    // each square is parted along its shorter diagonal
    let index = squares.iter().flat_map(|&[a, b, c, d]| {
        let far = |a: u32, b: u32| points[a as usize].at.distance_squared(points[b as usize].at);
        if far(a, c) <= far(b, d) { [a, b, c, a, c, d] } else { [a, b, d, b, c, d] }
    }).collect();
    Piece { stuff, points, index }
}

fn round(at: Vec3, by: f32) -> (Vec3, Vec3) {
    (at - Vec3::splat(by), at + Vec3::splat(by))
}

fn make() -> Vec<Piece> {
    let (b, h) = (Body::new(), Helmet::new());
    let (low, high) = {
        let all = b.at.iter().map(|a| a.translation.as_vec3());
        let (l, h) = all.fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
        (l - Vec3::splat(0.45), h + Vec3::splat(0.45))
    };
    let mirrored = |(l, h): (Vec3, Vec3)| (v(-h.x, l.y, l.z), h);
    let foot = b.at[FOOT + 1].translation.as_vec3();
    let ends = (foot - v(0.4, 0.45, 1.0), foot + v(0.45, 1.35, 0.55));
    let knee = b.leg.joint;
    let body = |s: Stuff| (move |p: Vec3| b_held(s, p), move |p: Vec3| b_sewn(s, p));
    // so that each piece can be made by itself
    static BODY: OnceLock<Body> = OnceLock::new();
    let own = BODY.get_or_init(|| b);
    fn b_held(s: Stuff, p: Vec3) -> [f32; BONES] { BODY.get().unwrap().held(s, p) }
    fn b_sewn(s: Stuff, p: Vec3) -> ([f32; 4], [f32; 2], f32, f32) { BODY.get().unwrap().sewn(s, p) }
    let head = |_: Vec3| { let mut to = [0.0; BONES]; to[HEAD] = 1.0; to };
    let all = [Stuff::Jersey, Stuff::Pants, Stuff::Boots, Stuff::Gloves, Stuff::Neck, Stuff::Shell, Stuff::Peak, Stuff::Goggles, Stuff::Lens, Stuff::Strap];
    all.into_par_iter().map(|s| {
        let (held, sewn) = body(s);
        match s {
            // the jersey goes into the pants, and the pants into the boots
            Stuff::Jersey => piece(s, |p| own.jersey(p), (v(low.x, low.y + 1.0, low.z), high), 0.028, &held, &sewn),
            Stuff::Pants => piece(s, |p| own.pants(p), mirrored((v(0.0, foot.y + 0.15, knee.z - 0.6), v(knee.x + 0.6, own.spine[2].at.y + 0.5, own.spine[0].at.z + 0.8))), 0.028, &held, &sewn),
            Stuff::Boots => piece(s, |p| own.boots(p), mirrored(ends), 0.0195, &held, &sewn),
            Stuff::Gloves => { let w = own.arm.end; piece(s, |p| own.gloves(p), mirrored((w - v(0.45, 0.6, 0.75), w + v(0.45, 0.55, 0.55))), 0.0145, &held, &sewn) }
            Stuff::Neck => {
                let to = own.at[HEAD].inverse();
                let face = |p: Vec3| { let q = to.transform_point3(p.as_dvec3()).as_vec3(); join(ball(q - v(0.0, 0.40, -0.02), v(0.29, 0.34, 0.33)), rod(q, v(0.0, 0.40, -0.33), v(0.0, 0.31, -0.375), 0.03, 0.045), 0.06) };
                piece(s, |p| join(own.throat.by(p).far, face(p), 0.08), round(own.spine[6].at, 0.75), 0.03, &held, &sewn)
            }
            Stuff::Shell => piece(s, |p| h.solid(s, p), round(v(0.0, 0.42, -0.1), 0.72), 0.018, &head, &|p| h.sewn(s, p)),
            Stuff::Peak => piece(s, |p| h.solid(s, p), round(v(0.0, 0.75, -0.5), 0.45), 0.013, &head, &|p| h.sewn(s, p)),
            _ => piece(s, |p| h.solid(s, p), round(v(0.0, 0.42, -0.1), 0.65), 0.0155, &head, &|p| h.sewn(s, p)),
        }
    }).collect()
}

/// All of it, made once. The helmet's pieces are about the point of the head, the others where the body rests.
pub fn figure() -> &'static [Piece] {
    static ALL: OnceLock<Vec<Piece>> = OnceLock::new();
    ALL.get_or_init(make)
}

const _: (f64, f64, f64) = (LOWER_ARM, LOWER_LEG, UPPER_LEG);

#[cfg(test)]
#[path = "tests/figure.rs"]
mod tests;
