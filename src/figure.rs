//! The game's own rider and gear, sculpted where they are ridden: hands round the grips, boots on the pegs. The right side
//! is made and the left is its mirror, but for the folds of the cloth.
use std::sync::OnceLock;

use glam::{DAffine3, Vec3};
use rayon::prelude::*;

use crate::cloth::{drape, faces, soften, Sheet};
use crate::rig::{rest, ARM, BONES, CHEST, FOOT, FOREARM, HAND, HEAD, HIPS, LOWER_ARM, LOWER_LEG, NECK, SHIN, THIGH, UPPER_ARM, UPPER_LEG, WAIST, Who};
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
    Hair,
}

const STUFF: [Stuff; 10] = [Stuff::Jersey, Stuff::Pants, Stuff::Boots, Stuff::Gloves, Stuff::Neck, Stuff::Shell, Stuff::Peak, Stuff::Goggles, Stuff::Lens, Stuff::Strap];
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

#[path = "hard.rs"]
mod hard;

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
    bust: Option<Vec3>, // the middle of the right one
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
    fn new(who: Who) -> Body {
        let at = *rest(who);
        let man = who == Who::Man;
        let j = |k: usize| at[k].translation.as_vec3();
        let up = |k: usize| at[k].matrix3.y_axis.as_vec3();
        let arm = Limb::new(j(ARM + 1), j(FOREARM + 1), j(HAND + 1), Vec3::X);
        let leg = Limb::new(j(THIGH + 1), j(SHIN + 1), j(FOOT + 1), Vec3::X);
        let shoulders = (j(ARM) + j(ARM + 1)) / 2.0;
        let place = |at: Vec3, up: Vec3| Ring { at, right: Vec3::X, ahead: up.cross(Vec3::X).normalize(), wide: Vec3::ONE };
        let hips = j(HIPS);
        let spine = vec![place(hips - up(HIPS) * 0.3, up(HIPS)), place(hips, up(HIPS)), place(j(WAIST), up(WAIST)), place(j(CHEST), up(CHEST)),
            place(shoulders, up(CHEST)), place(j(NECK), (up(CHEST) + up(NECK)).normalize()), place(at[HEAD].transform_point3(glam::DVec3::new(0.0, 0.16, 0.05)).as_vec3(), up(NECK))];
        let some = |from: usize, wide: &[[f32; 3]]| wide.iter().enumerate().map(|(k, w)| Ring { wide: (*w).into(), ..spine[from + k] }).collect::<Vec<_>>();
        // she is narrower at the waist and the shoulders and wider at the hips
        let trunk = if man { [[0.455, 0.33, 0.33], [0.45, 0.345, 0.29], [0.56, 0.39, 0.35], [0.46, 0.27, 0.31], [0.205, 0.20, 0.22]] }
            else { [[0.45, 0.31, 0.33], [0.365, 0.27, 0.245], [0.465, 0.31, 0.31], [0.385, 0.23, 0.27], [0.18, 0.18, 0.20]] };
        let below = if man { [[0.33, 0.2, 0.25], [0.468, 0.338, 0.345], [0.485, 0.375, 0.31]] } else { [[0.33, 0.2, 0.25], [0.478, 0.32, 0.328], [0.395, 0.295, 0.26]] };
        let torso = Tube::soft(&some(1, &trunk), 8, if man { 2.3 } else { 2.1 });
        let seat = Tube::soft(&some(0, &below), 8, if man { 2.2 } else { 2.0 });
        let thin = |some: &[(f32, [f32; 3])], by: f32| some.iter().map(|(t, w)| (*t, w.map(|w| if man { w } else { w * by }))).collect::<Vec<_>>();
        let throat = Tube::soft(&some(4, &[[0.24, 0.2, 0.2], [0.19, 0.19, 0.2], [0.2, 0.21, 0.21]]), 6, 2.0);
        let sleeve = arm.tube(&thin(&[(0.0, [0.225, 0.235, 0.215]), (0.3, [0.22, 0.225, 0.205]), (0.7, [0.18, 0.18, 0.18]), (1.0, [0.162, 0.155, 0.17]),
            (1.3, [0.165, 0.165, 0.165]), (1.7, [0.136, 0.136, 0.134]), (1.9, [0.115, 0.115, 0.114]), (1.99, [0.108, 0.108, 0.107])], 0.86));
        let trouser = leg.tube(&thin(&[(0.0, [0.29, 0.31, 0.30]), (0.3, [0.295, 0.32, 0.30]), (0.7, [0.25, 0.27, 0.255]), (1.0, [0.225, 0.225, 0.225]),
            (1.2, [0.22, 0.225, 0.235]), (1.45, [0.205, 0.205, 0.235]), (1.6, [0.19, 0.19, 0.21])], 0.95));
        let shaft = leg.tube(&[(1.27, [0.235, 0.225, 0.262]), (1.42, [0.235, 0.215, 0.27]), (1.62, [0.222, 0.205, 0.25]), (1.85, [0.188, 0.19, 0.205]), (2.0, [0.178, 0.2, 0.19]), (2.08, [0.172, 0.2, 0.19])]);
        let b = &at[FOOT + 1];
        let (fx, fy) = (b.matrix3.x_axis.as_vec3(), b.matrix3.y_axis.as_vec3());
        let sole = |y: f32, z: f32, wide: [f32; 3]| Ring { at: b.transform_point3(glam::DVec3::new(0.0, y as f64, z as f64)).as_vec3(), right: fx, ahead: fy, wide: wide.into() };
        let foot = Tube::soft(&[sole(-0.16, 0.17, [0.125, 0.16, 0.13]), sole(-0.15, 0.03, [0.145, 0.19, 0.13]), sole(-0.155, -0.15, [0.15, 0.185, 0.13]), sole(-0.18, -0.34, [0.168, 0.14, 0.11]),
            sole(-0.195, -0.52, [0.18, 0.115, 0.095]), sole(-0.205, -0.68, [0.155, 0.09, 0.085]), sole(-0.21, -0.74, [0.12, 0.07, 0.07])], 5, 2.7);
        // on her chest
        let c = &spine[3];
        let bust = (!man).then(|| c.at + c.ahead * 0.235 + v(0.158, 0.0, 0.0) - (spine[4].at - c.at) * 0.08);
        Body { bust, at, spine, arm, leg, torso, sleeve, seat, trouser, throat, shaft, foot }
    }

    /// The jersey as it is cut, wide and without a fold.
    fn jersey(&self, p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let (t, a) = (self.torso.by(q), self.sleeve.by(q));
        let mut d = join(t.far, a.far, 0.2);
        if let Some(b) = self.bust { d = join(d, ball(q - b, v(0.168, 0.172, 0.18)), 0.07); }
        if d.abs() > 0.12 { return d; }
        let share = step(-0.1, 0.12, t.far - a.far);
        d += 0.03 * step(0.75 * S, 0.5 * S, t.ring) * (1.0 - share); // out of the way under the waistband
        // the collar and the cuffs are bands
        let collar = step(0.35, 0.0, (t.ring - 3.62 * S).abs());
        let cuff = step(0.025, 0.012, ((self.sleeve.along(&a) - 1.95) * self.arm.long[1]).abs());
        d - 0.014 * collar * (1.0 - share) - 0.008 * cuff * share
    }

    /// The pants as they are cut.
    fn pants(&self, p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let (s, l) = (self.seat.by(q), self.trouser.by(q));
        let h = self.at[HIPS].matrix3;
        let (up, ahead) = (h.y_axis.as_vec3(), -h.z_axis.as_vec3());
        let c = self.leg.joint - self.leg.ways[0] * self.leg.long[0]; // the joint of the hip
        let cheek = ball(q - (c - ahead * 0.13 - up * 0.02 - Vec3::X * 0.05), v(0.235, 0.255, 0.24));
        let knee = ball(q - (self.leg.joint + (self.leg.fronts[0] + self.leg.fronts[1]).normalize() * 0.035), v(0.205, 0.25, 0.22));
        let mut d = join(join(join(s.far, l.far, 0.2), cheek, 0.12), knee, 0.1);
        if d.abs() > 0.12 { return d; }
        // it is no egg: drawn in along the middle behind
        d += 0.045 * step(0.13, 0.0, q.x) * step(0.05, 0.3, -(q - c).dot(ahead)) * step(0.22, 0.0, (q - c).dot(up));
        // panels sewn on: the knee and the band round the waist
        d -= 0.01 * step(-0.004, 0.012, self.knee(q).min(0.05));
        let band = 0.05 - (s.ring / S - 1.86).abs();
        // open at the top, where the jersey comes out
        let top = &self.spine[2];
        d = meet(d, (q - top.at).dot(top.ahead.cross(-Vec3::X).normalize() * self.at[WAIST].matrix3.y_axis.as_vec3().dot(top.ahead.cross(-Vec3::X)).signum()) + 0.045, 0.012);
        d - 0.018 * step(-0.02, 0.0, band) * (1.0 - step(-0.1, 0.15, s.far - l.far))
    }

    /// How a garment is worn at a place: how much room there is under it, feet, whether it is sewn or strapped on there,
    /// and where that place is in its patterns, that of the body and that of the limb, and how much it is of the limb's.
    fn worn(&self, stuff: Stuff, p: Vec3) -> (f32, bool, [Vec3; 2], f32) {
        let (q, side) = (v(p.x.abs(), p.y, p.z), v(if p.x < 0.0 { -1.0 } else { 1.0 }, 1.0, 1.0));
        if stuff == Stuff::Jersey {
            let (t, a) = (self.torso.by(q), self.sleeve.by(q));
            let (s, arm) = (t.ring / S, self.sleeve.along(&a));
            let share = step(-0.1, 0.12, t.far - a.far);
            // it lies on the shoulders and hangs from the chest and the arms
            let trunk = 0.012 + if self.bust.is_some() { 0.05 } else { 0.075 } * step(3.3, 2.4, s) * step(0.75, 1.3, s) * (0.6 + 0.4 * step(-0.5, 0.3, t.ahead))
                + 0.03 * step(0.95, 1.1, s) * step(1.7, 1.35, s); // and what was pulled out of the waistband hangs over it
            let limb = 0.012 + 0.045 * step(0.0, 0.35, arm) * step(1.93, 1.75, arm);
            let fixed = (share < 0.5 && (s < 0.97 || s > 3.42)) || (share > 0.5 && arm > 1.9);
            return (trunk + (limb - trunk) * share, fixed, [self.torso.straight(&t) * side, self.sleeve.tube.straight(&a)], share);
        }
        let (s, l) = (self.seat.by(q), self.trouser.by(q));
        let t = self.trouser.along(&l);
        let share = step(-0.1, 0.15, s.far - l.far);
        let brace = step(0.1, 0.6, l.ahead) * step(0.3, 0.12, (t - 1.03).abs()); // which fills the knee
        let limb = 0.01 + 0.05 * step(0.0, 0.3, t) * step(1.5, 1.3, t) * (1.0 - brace);
        let fixed = (share < 0.6 && s.ring / S > 1.78) || t > 1.5 && share > 0.5 || share > 0.9 && self.knee(q) > 0.008;
        (0.02 + (limb - 0.02) * share, fixed, [self.seat.straight(&s) * side, self.trouser.tube.straight(&l)], share)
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
        // the toe is one round cap
        let toe = ball(l - v(0.0, -0.215, -0.60), v(0.182, 0.112, 0.185));
        let mut d = join(join(s.far, f.far + 0.12 * step(-0.54, -0.70, l.z), 0.09), toe, 0.03);
        if d.abs() > 0.14 { return d; }
        let t = self.shaft.along(&s);
        let on = (s.far < f.far + 0.03) as u8 as f32;
        // pleats where it bends
        let pleat = step(0.16, 0.04, (t - 1.94).abs()) * step(0.75, 0.35, s.ahead) * on;
        d -= 0.007 * pleat * ((t - 1.94) * 95.0).sin();
        // a collar that keeps the dirt out
        d -= 0.012 * step(0.02, 0.0, (t - 1.29).abs()) * on;
        d -= 0.010 * step(-0.015, 0.015, -0.505 - l.z) * step(0.12, 0.05, l.y);
        // it stands on its sole
        d.max(-0.262 - l.y)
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
        for k in 0..4 {
            // thick at the joints and thin between them
            let some = finger(k);
            let get = |n: isize| some[n.clamp(0, 3) as usize];
            let mut f = f32::MAX;
            let mut last = some[0];
            for n in 0..12 {
                // a soft bend through the joints
                let t = (n % 4 + 1) as f32 / 4.0;
                let [a, b, c, e] = [-1, 0, 1, 2].map(|i| get(n / 4 + i));
                let at = b.0 + 0.5 * t * (c.0 - a.0 + t * (2.0 * a.0 - 5.0 * b.0 + 4.0 * c.0 - e.0 + t * (3.0 * (b.0 - c.0) + e.0 - a.0)));
                let next = (at, b.1 + (c.1 - b.1) * t - 0.004 * (t * std::f32::consts::PI).sin());
                f = f.min(rod(l, last.0, next.0, last.1, next.1));
                last = next;
            }
            // the leather creases where a finger bends
            let bent = some[1..3].iter().map(|(at, r)| { let w = l - *at; step(r * 1.5, r * 0.6, w.length()) * (w.y * 420.0 - w.z * 420.0).sin() }).sum::<f32>();
            d = join(d, f - 0.0016 * bent, 0.009);
        }
        let thumb = join(rod(l, v(-0.12, 0.07, 0.015), v(-0.178, 0.19, -0.055), 0.052, 0.046), rod(l, v(-0.178, 0.19, -0.055), v(-0.145, 0.3, -0.105), 0.045, 0.038), 0.015);
        d = join(d, thumb, 0.035);
        // a cuff that goes into the sleeve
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
                // a yoke that ends straight across the chest and in a point between the shoulders, and the sleeves down to past the elbow
                let front = step(-0.15, 0.25, t.ahead);
                let edge = (1.74 - q.x * 0.62) * (1.0 - front) + (1.43 + 0.10 * q.x) * front;
                let yoke = (s - edge) * 0.8;
                let sleeve = (1.22 - arm) * 0.88 + a.ahead * 0.05;
                // on the body it has a clean edge, and on the arm one that fades
                let clean = yoke * 9.0;
                let main = clean + (sleeve - clean) * share;
                // one line under it
                let on_arm = step(0.25, 0.5, share);
                let light = (yoke + 0.034) * (1.0 - on_arm) - 0.4 * on_arm;
                // mesh down the sides and in the crook of the arm
                let mesh = ((t.right.abs() - 0.86) * 0.4).min((1.7 - s) * 0.8) * (1.0 - share) - share;
                let trim = ((t.ring - 3.5 * S) * 0.03).max(-1.0) * (1.0 - share) + share * ((arm - 1.925) * 0.88);
                let front = if t.ahead > 0.0 { [0.5 - p.x / 0.72, (1.56 - s) / 0.24 + 0.5] } else { [0.5 + p.x / 0.9, (1.12 - s) / 0.78 + 0.5] };
                // the name goes down the outside of each arm. What lies between that and the other prints is far above or below them all, so none is smeared across
                let side = p.x.signum();
                let along = 0.5 - (arm - 0.55) * 0.88 / 0.74 * side;
                let far = 0.5 + 9.0 * (front[1] - 0.5).signum();
                let print = match share {
                    x if x < 0.3 => front,
                    x if x < 0.5 => [front[0], far],
                    x if x < 0.9 => [0.5 + 9.0 * side, far],
                    _ if a.right > -0.3 => [along, 0.5 - if a.right > 0.0 { a.ahead } else { a.ahead.signum() * (2.0 - a.ahead.abs()) } * 0.22 / 0.30],
                    _ => [0.5 + 9.0 * side, 0.5 - 9.0 * a.ahead.signum()],
                };
                ([main, mesh, trim, light], print, if share > 0.5 { 1.0 } else { t.ahead }, 1.0 - 0.75 * step(1.6, 1.9, arm) * share)
            }
            Stuff::Pants => {
                let (s, l) = (self.seat.by(q), self.trouser.by(q));
                let t = self.trouser.along(&l);
                let share = step(-0.1, 0.1, s.far - l.far);
                let band = 0.055 - (s.ring / S - 1.86).abs() * 0.6 - share;
                // a blade along the outside of the thigh, and the knee
                let across = l.ahead * 0.3 + (t - 0.5) * 0.3;
                let outside = ((l.right - 0.15) * 0.3).min((0.77 - t) * 1.2) - (1.0 - share) * 0.1;
                let blade = (0.05 - (across - 0.135).abs()).min(outside);
                let back = ((-l.ahead - 0.45) * 0.25).min((1.35 - t) * 1.0) - (1.0 - share);
                // the letters read from the front to the back on the right, and the other way on the left
                let u = (t - 0.44) * 1.42 / 0.72;
                let print = if q.x > 0.0 && l.right > 0.1 { [0.5 + u * p.x.signum(), 0.5 - (l.ahead * 0.3 + (t - 0.44) * 0.3 + 0.03) * 4.6] } else { NO };
                // ribs that stretch: over the seat, and above the knee. The way across them goes where other garments keep which side it is
                let r = s.ring / S;
                let yoke = ((1.77 - r) * 0.55).min((r - 1.22) * 0.55).min((-s.ahead - 0.3) * 0.3) - share;
                let above = ((t - 0.60) * 1.42).min((0.745 - t) * 1.42).min((l.ahead - 0.2) * 0.25) - (1.0 - share);
                let across = if share < 0.5 { r * 0.55 } else { t * 1.42 };
                ([blade, self.knee(q).max(band), back, yoke.max(above)], print, 1.0 + across, 0.7)
            }
            Stuff::Boots => {
                let l = self.at[FOOT + 1].inverse().transform_point3(q.as_dvec3()).as_vec3();
                let toe = (-0.505 - l.z).min(0.1 - l.y);
                let s = self.shaft.by(q);
                let collar = (1.335 - self.shaft.along(&s)) * 1.36;
                let toe = toe.max(collar);
                ([-1.0, toe, -1.0, -1.0], NO, 1.0, 0.0)
            }
            Stuff::Gloves => {
                let l = self.at[HAND + 1].inverse().transform_point3(q.as_dvec3()).as_vec3();
                let back = l.z - 0.045 - 0.35 * (l.y - 0.2).max(0.0);
                let fingers = (l.y - 0.33).max(-0.03 - l.z);
                // the name lies across the back of the hand, to be read from behind it
                let print = if back > -0.01 && l.y < 0.3 { [0.5 + p.x.signum() * (l.x + 0.022) / 0.215, 0.5 - (l.y - 0.125) / 0.070] } else { NO };
                ([back.min(l.y - 0.02), fingers, -0.02 - l.y, -1.0], print, 1.0, 0.0)
            }
            _ => ([-1.0; 4], NO, 1.0, 0.0),
        }
    }
}

/// The joints of a finger, from the hand to its tip, and how thick it is there. The first one lies on the lever.
fn finger(k: usize) -> [(Vec3, f32); 4] {
    let (x, r) = [(-0.122f32, 0.040f32), (-0.041, 0.042), (0.040, 0.041), (0.116, 0.036)][k];
    let short = if k == 3 { 0.92 } else { 1.0 };
    let way: [(f32, f32); 4] = if k == 0 { [(0.27, 0.095), (0.415, 0.085), (0.515, 0.035), (0.545, -0.045)] } else { [(0.27, 0.095), (0.40, 0.035), (0.385, -0.07), (0.29, -0.102)] };
    let thick = [r + 0.004, r + 0.002, r, r - 0.007];
    std::array::from_fn(|n| { let (y, z) = way[n]; (v(x * if y > 0.3 { 0.97 } else { 1.0 }, 0.27 + (y - 0.27) * short, z * short), thick[n]) })
}

/// The helmet stands about its own point, where the neck ends: x to the right, y up and the way it looks at -z.
struct Helmet {
    chin: Tube,
}

const EYES: Vec3 = Vec3::new(0.0, 0.445, -0.42);

impl Helmet {
    fn new() -> Helmet {
        let ring = |x: f32, y: f32, z: f32, right: Vec3, wide: [f32; 3]| Ring { at: v(x, y, z), right: right.normalize(), ahead: Vec3::Y, wide: wide.into() };
        let half = [ring(0.325, 0.25, 0.04, Vec3::X, [0.075, 0.17, 0.19]), ring(0.32, 0.18, -0.2, v(1.0, 0.0, -0.12), [0.068, 0.115, 0.15]), ring(0.245, 0.12, -0.46, v(1.0, 0.0, -0.55), [0.062, 0.095, 0.115]),
            ring(0.11, 0.105, -0.665, v(0.6, 0.0, -1.0), [0.062, 0.1, 0.09]), ring(0.0, 0.105, -0.72, v(0.0, 0.0, -1.0), [0.07, 0.108, 0.082])];
        let mut all = half.to_vec();
        all.extend(half[..4].iter().rev().map(|r| Ring { at: r.at * v(-1.0, 1.0, 1.0), right: r.right * v(-1.0, 1.0, 1.0), ..*r }));
        Helmet { chin: Tube::soft(&all, 6, 3.4) }
    }

    fn egg(p: Vec3) -> f32 {
        let q = p - v(0.0, 0.42, 0.03);
        // longer behind, narrower at the top and at the back
        let r = v(0.395 - 0.03 * step(0.1, 0.45, q.z), if q.y > 0.0 { 0.405 } else { 0.47 }, if q.z > 0.0 { 0.47 } else { 0.435 });
        ball(q, r)
    }

    /// The line that sweeps back along the side of the shell: above 0 is above it.
    fn sweep(p: Vec3) -> f32 {
        // up from the temple, and down again behind
        p.y - (0.70 + join(0.62 * (p.z - 0.12), -0.75 * (p.z - 0.12), 0.05)).max(0.44)
    }

    /// How far below the line along the jaw.
    fn jaw(p: Vec3) -> f32 {
        0.215 + 0.13 * step(-0.5, 0.3, p.z) - 0.1 * step(0.15, 0.5, p.z) - p.y
    }

    fn shell(&self, p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let c = self.chin.by(p);
        let egg = Helmet::egg(p);
        let mut d = join(egg, c.far, 0.1);
        if d > 0.2 { return d; }
        // creases: the shell above the sweep stands out, and a spine runs over the top
        d -= 0.02 * step(-0.020, 0.020, Helmet::sweep(p)) * step(0.05, 0.12, q.x);
        d -= 0.022 * step(0.1, 0.07, q.x - 0.03 * step(0.0, 0.4, p.z)) * step(0.5, 0.62, p.y);
        // the jaw stands out below a line from the mouth to behind the ear
        d -= 0.016 * step(-0.018, 0.018, Helmet::jaw(p)) * step(0.06, 0.1, q.x);
        // a lip at the back
        d -= 0.03 * step(0.06, 0.0, (p.y - 0.17 - 0.1 * step(0.3, 0.0, p.z)).abs()) * step(0.18, 0.34, p.z);
        // two vents behind, two on top and three slits at the mouth
        for (at, half) in [(v(0.16, 0.5, 0.45), v(0.06, 0.024, 0.09)), (v(0.16, 0.80, 0.02), v(0.02, 0.06, 0.09)), (v(0.155, 0.13, -0.66), v(0.05, 0.03, 0.09))] {
            d = cut(d, brick(q - at, half, 0.02), 0.02);
        }
        for k in 0..3 { d = cut(d, brick(p - v(0.0, 0.06 + 0.043 * k as f32, -0.79), v(0.07 - 0.012 * k as f32, 0.012, 0.055), 0.008), 0.008); }
        // the hole to look out of, and the room for a head
        let port = { let m = p - EYES; let w = v(m.x / 0.325, (m.y + 0.03 * (m.x / 0.3).powi(2)) / 0.172, 0.0); ((w.x.powi(4) + w.y.powi(4)).powf(0.25) - 1.0) * 0.16 };
        d = cut(d, port.max(p.z + 0.12), 0.03);
        let room = ball(p - v(0.0, 0.40, 0.0), v(0.335, 0.36, 0.40)).min(rod(p, v(0.0, 0.3, 0.0), v(0.0, -0.4, 0.03), 0.31, 0.29)).min(ball(p - v(0.0, 0.19, -0.36), v(0.235, 0.13, 0.27)));
        d = cut(d, room, 0.012);
        // cut off below, lower at the back
        meet(d, 0.03 - 0.02 * step(0.0, 0.3, p.z) + 0.02 * step(-0.3, -0.5, p.z) - p.y, 0.02)
    }

    fn peak(p: Vec3) -> f32 {
        let q = v(p.x.abs(), p.y, p.z);
        let t = (-0.16 - p.z) / 0.74; // from the forehead to its tip
        // nearly level, its tip bent down, with a raised middle and sides that fall away
        let high = 0.80 + 0.055 * t.max(0.0) - 0.10 * t.max(0.0).powi(3) - 0.42 * q.x * q.x - 0.1 * step(0.17, 0.34, q.x);
        let wide = 0.33 - 0.03 * t - 0.13 * step(0.7, 1.08, t);
        let rib = 0.024 * step(0.125, 0.095, q.x - 0.03 * t);
        let plate = (p.y - high - rib).abs() - 0.014;
        // its sides come down to the shell
        let side = brick(q - v(wide - 0.012, high - 0.06 * (1.0 - t), p.z), v(0.013, 0.07 * (1.0 - t).max(0.12), 1.0), 0.01);
        let hole = brick(v(q.x - 0.2 - 0.2 * (p.z + 0.5), 0.0, p.z + 0.5), v(0.022, 1.0, 0.1), 0.02);
        meet(meet(cut(plate.min(side), hole, 0.01), q.x - wide, 0.016), (-t * 0.74).max((t - 1.0) * 0.74 + 0.5 * q.x * q.x), 0.016)
    }

    /// How far a point is ahead of the glass of the goggles, and outside of its rim.
    fn glass(p: Vec3) -> (f32, f32) {
        let q = v(p.x.abs(), p.y, p.z);
        let bent = ((q.x / 0.42).powi(2) + ((p.z + 0.02) / 0.42).powi(2)).sqrt() - 1.0;
        let m = q - EYES;
        let nose = 0.055 * step(0.13, 0.0, q.x) * step(0.0, -0.1, m.y);
        let w = v(m.x / 0.302, m.y / (0.152 - nose * 0.6), 0.0);
        (bent * 0.42 + 0.12 * m.y * m.y, ((w.x.abs().powf(3.2) + w.y.abs().powf(3.2)).powf(1.0 / 3.2) - 1.0) * 0.118)
    }

    fn goggles(p: Vec3) -> f32 {
        let (ahead, rim) = Helmet::glass(p);
        let ring = (rim - 0.004).abs() - 0.013;
        let frame = { let q = v(ring.max(0.0), ((ahead + 0.022).abs() - 0.03).max(0.0), 0.0); q.length() - 0.007 };
        // the wings that hold the strap
        let wing = brick(v(p.x.abs() - 0.318, p.y - EYES.y, p.z + 0.235), v(0.03, 0.05, 0.075), 0.015);
        // foam between it and the face, which is all there is to see in there
        meet(frame.min(wing).min((rim - 0.06).max((ahead + 0.12).abs() - 0.025)), p.z + 0.06, 0.02)
    }

    fn lens(p: Vec3) -> f32 {
        let (ahead, rim) = Helmet::glass(p);
        if p.z > 0.0 { return 1.0; }
        meet(rim - 0.004, (ahead - 0.004 + 0.12 * rim.max(-0.05)).abs() - 0.013, 0.008)
    }

    fn strap(&self, p: Vec3) -> f32 {
        let d = join(Helmet::egg(p), self.chin.by(p).far, 0.1) - 0.02 * step(-0.020, 0.020, Helmet::sweep(p)) * step(0.05, 0.12, p.x.abs());
        let y = p.y - EYES.y + 0.04 * step(-0.2, 0.4, p.z);
        meet(meet(d - 0.016, y.abs() - 0.05, 0.012), (-0.27 - p.z).max(-0.012 - d), 0.01)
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
                // the colours meet where a crease ends, not on its slope
                let main = ((s - 0.022) * 0.8).min((q.x - 0.1 - 0.03 * step(0.0, 0.4, p.z)) * 0.8).min(p.y - 0.53 + 2.0 * (0.36 - p.z).max(0.0));
                let low = (Helmet::jaw(p) - 0.018) * 0.9;
                // dark inside, in the vents and behind the mouth
                let egg = join(Helmet::egg(p), self.chin.by(p).far, 0.1);
                let dark = -0.026 - egg;
                let line = (0.013 - (s + 0.065).abs() * 0.8).max(0.012 - (Helmet::jaw(p) + 0.045).abs() * 0.9);
                let print = [0.5 - (p.z - 0.17) * p.x.signum() / 0.36, (0.36 - p.y) / 0.2 + 0.5];
                ([main, low, dark, line], if q.x > 0.2 { print } else { [-9.0, -9.0] }, 1.0, 0.0)
            }
            Stuff::Peak => ([(q.x - 0.15 - 0.03 * (-0.16 - p.z) / 0.74).min(p.z + 0.74 - 0.5 * q.x), -1.0, -1.0, 0.01 - (q.x - 0.13 - 0.03 * (-0.16 - p.z) / 0.74).abs()], [-9.0, -9.0], 1.0, 0.0),
            Stuff::Strap => ([0.018 - (p.y - EYES.y + 0.04 * step(-0.2, 0.4, p.z)).abs(), -1.0, -1.0, -1.0], [-9.0, -9.0], 1.0, 0.0),
            Stuff::Goggles => ([-0.09 - Helmet::glass(p).0, -1.0, -1.0, -1.0], [-9.0, -9.0], 1.0, 0.0),
            _ => ([-1.0; 4], [-9.0, -9.0], 1.0, 0.0),
        }
    }
}

/// The four bones that hold it most.
fn strongest(all: &[f32; BONES]) -> ([u8; 4], [f32; 4]) {
    let mut most: Vec<(f32, u8)> = all.iter().zip(0..).map(|(s, k)| (*s, k)).collect();
    most.sort_by(|a, b| b.0.total_cmp(&a.0));
    let sum: f32 = most[..4].iter().map(|m| m.0).sum();
    (std::array::from_fn(|k| most[k].1), std::array::from_fn(|k| most[k].0 / sum))
}

type Sewn<'a> = &'a (dyn Fn(Vec3) -> ([f32; 4], [f32; 2], f32, f32) + Sync);

fn piece(stuff: Stuff, solid: impl Fn(Vec3) -> f32 + Sync, (low, high): (Vec3, Vec3), size: f32, held: &(dyn Fn(Vec3) -> [f32; BONES] + Sync), sewn: Sewn) -> Piece {
    let (at, squares) = skin(&solid, low, high, size);
    let points: Vec<Point> = at.into_par_iter().map(|mut p| {
        // onto the skin, where the grid only came near it
        for _ in 0..2 { p -= way(&solid, p, size * 0.3) * solid(p).clamp(-size, size) * 0.8; }
        let out = way(&solid, p, size * 0.45);
        let open = [0.05f32, 0.12, 0.25].into_iter().map(|h| (solid(p + out * h) / h).clamp(0.0, 1.0)).sum::<f32>() / 3.0;
        let (bones, shares) = strongest(&held(p));
        let (panels, print, face, loose) = sewn(p);
        Point { at: p, out, open: (open * 1.25).min(1.0), panels, print, face, loose, bones, shares }
    }).collect();
    // each square is parted along its shorter diagonal
    let index = squares.iter().flat_map(|&[a, b, c, d]| {
        let far = |a: u32, b: u32| points[a as usize].at.distance_squared(points[b as usize].at);
        if far(a, c) <= far(b, d) { [a, b, c, a, c, d] } else { [a, b, d, b, c, d] }
    }).collect();
    Piece { stuff, points, index }
}

/// Lets a garment fall over the body.
fn dressed(b: &Body, mut g: Piece, solid: impl Fn(Vec3) -> f32 + Sync) -> Piece {
    // without the creases that come from how the shapes were put together
    let first: Vec<Vec3> = g.points.iter().map(|p| p.at).collect();
    let at: Vec<Vec3> = soften(&first, &g.index, 5, 0.6);
    let worn: Vec<_> = at.par_iter().map(|p| b.worn(g.stuff, *p)).collect();
    // what is sewn on keeps its shape, but for the knee, which is one round
    let round = soften(&at, &g.index, 30, 0.6);
    let knee = |p: Vec3| if g.stuff == Stuff::Pants { step(0.0, 0.03, b.knee(v(p.x.abs(), p.y, p.z))) } else { 0.0 };
    let at: Vec<Vec3> = at.iter().zip(&first).zip(&worn).zip(&round).map(|(((a, f), w), r)| if w.1 { let k = knee(*a); a.lerp(*f, 0.7 * (1.0 - k)).lerp(*r, k) } else { *a }).collect();
    let fixed: Vec<bool> = worn.iter().map(|w| w.1).collect();
    // it is cut longer than the body, as one has to bend in it
    let long = |i: usize, k: usize| {
        let (a, c, far) = (&worn[i], &worn[k], at[i].distance(at[k]));
        let [trunk, limb] = [0, 1].map(|n| ((a.2[n] - c.2[n]) * v(1.04, [1.42, 1.34][n], 1.04)).length());
        let share = (a.3 + c.3) / 2.0;
        // the panel over the knee is stretched tight
        let tight = if g.stuff == Stuff::Pants { step(-0.16, 0.0, b.knee(v(at[i].x.abs(), at[i].y, at[i].z)).max(b.knee(v(at[k].x.abs(), at[k].y, at[k].z)))) } else { 0.0 };
        let loose = (trunk + (limb - trunk) * share).clamp(far * 0.95, far * 1.6);
        loose + (far * 0.99 - loose) * tight
    };
    let flesh = |p: Vec3| { let d = solid(p); if d > 0.05 { d } else { d + b.worn(g.stuff, p).0 } };
    let sheet = Sheet { at: &at, index: &g.index, fixed: &fixed };
    let x = drape(&sheet, &long, &flesh, v(0.0, -0.0002, 0.00012), 0.0002, 260);
    let mut x = crate::cloth::unknot(soften(&x, &g.index, 1, 0.35), &g.index);
    for (x, (at, f)) in x.iter_mut().zip(at.iter().zip(&fixed)) { if *f { *x = *at; } }
    let out = faces(&x, &g.index);
    // it is darker down in the folds
    let level = soften(&x, &g.index, 14, 0.7);
    // the design runs straight across the folds
    let design: Vec<_> = level.par_iter().map(|p| b.sewn(g.stuff, *p)).collect();
    for (k, p) in g.points.iter_mut().enumerate() {
        (p.panels, p.print, p.face, p.loose) = design[k];
        let deep = (level[k] - x[k]).dot(out[k]);
        p.open = (p.open * (1.0 - deep * 22.0)).clamp(0.12, 1.0);
        (p.at, p.out) = (x[k], out[k]);
    }
    g
}

fn round(at: Vec3, by: f32) -> (Vec3, Vec3) {
    (at - Vec3::splat(by), at + Vec3::splat(by))
}

/// All of it anew. It takes a while: `examples/sew.rs` does it and keeps it for the game.
pub fn make(who: Who) -> Vec<Piece> {
    let (b, h) = (Body::new(who), Helmet::new());
    let (low, high) = {
        let all = b.at.iter().map(|a| a.translation.as_vec3());
        let (l, h) = all.fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(p), h.max(p)));
        (l - Vec3::splat(0.45), h + Vec3::splat(0.45))
    };
    let mirrored = |(l, h): (Vec3, Vec3)| (v(-h.x, l.y, l.z), h);
    let foot = b.at[FOOT + 1].translation.as_vec3();
    let ends = (foot - v(0.4, 0.45, 1.0), foot + v(0.45, 1.35, 0.55));
    let knee = b.leg.joint;
    let own = &b;
    let head = |_: Vec3| { let mut to = [0.0; BONES]; to[HEAD] = 1.0; to };
    STUFF.into_par_iter().map(|s| {
        let held = move |p: Vec3| own.held(s, p);
        let sewn = move |p: Vec3| own.sewn(s, p);
        match s {
            // the jersey goes into the pants, and the pants into the boots
            Stuff::Jersey => dressed(own, piece(s, |p| own.jersey(p), (v(low.x, low.y + 1.0, low.z), high), 0.025, &held, &sewn), |p| own.jersey(p)),
            Stuff::Pants => dressed(own, piece(s, |p| own.pants(p), mirrored((v(0.0, foot.y + 0.15, knee.z - 0.6), v(knee.x + 0.6, own.spine[2].at.y + 0.5, own.spine[0].at.z + 0.8))), 0.026, &held, &sewn), |p| own.pants(p)),
            Stuff::Boots => hard::worn(own, piece(s, |p| own.boots(p), mirrored(ends), 0.0195, &held, &sewn)),
            Stuff::Gloves => { let w = own.arm.end; hard::worn(own, piece(s, |p| own.gloves(p), mirrored((w - v(0.45, 0.6, 0.75), w + v(0.45, 0.55, 0.55))), 0.0135, &held, &sewn)) }
            Stuff::Neck => {
                let to = own.at[HEAD].inverse();
                let face = |p: Vec3| { let q = to.transform_point3(p.as_dvec3()).as_vec3(); join(ball(q - v(0.0, 0.40, -0.02), v(0.29, 0.34, 0.33)), rod(q, v(0.0, 0.40, -0.33), v(0.0, 0.31, -0.375), 0.03, 0.045), 0.06) };
                piece(s, |p| join(own.throat.by(p).far, face(p), 0.08), round(own.spine[6].at, 0.75), 0.03, &held, &sewn)
            }
            Stuff::Shell => piece(s, |p| h.solid(s, p), round(v(0.0, 0.42, -0.1), 0.72), 0.0170, &head, &|p| h.sewn(s, p)),
            Stuff::Peak => piece(s, |p| h.solid(s, p), round(v(0.0, 0.75, -0.5), 0.45), 0.013, &head, &|p| h.sewn(s, p)),
            _ => piece(s, |p| h.solid(s, p), round(v(0.0, 0.42, -0.1), 0.65), 0.0155, &head, &|p| h.sewn(s, p)),
        }
    }).collect()
}

/// What it was made from: anything that changes how the figure comes out changes this.
pub fn stamp() -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    let mut add = |b: u8| h = (h ^ b as u64).wrapping_mul(0x100000001b3);
    for text in [include_str!("figure.rs"), include_str!("hard.rs"), include_str!("build.rs"), include_str!("sculpt.rs"), include_str!("cloth.rs"), include_str!("rig.rs")] { text.bytes().filter(|b| *b != b'\r').for_each(&mut add); }
    for who in [Who::Man, Who::Woman] { for b in rest(who) { for v in b.translation.to_array() { ((v * 200.0).round() as i32).to_le_bytes().into_iter().for_each(&mut add); } } }
    h
}

/// Small enough to keep: each number of every point after the other, as two bytes.
pub fn pack(all: &[Piece]) -> Vec<u8> {
    let mut out = vec![];
    out.extend(stamp().to_le_bytes());
    out.extend((all.len() as u32).to_le_bytes());
    for p in all {
        out.push(p.stuff as u8);
        out.extend((p.points.len() as u32).to_le_bytes());
        out.extend((p.index.len() as u32).to_le_bytes());
        for (k, by) in SCALES.iter().enumerate() {
            let mut last = 0i16;
            for q in &p.points {
                let now = (numbers(q)[k] * by).round().clamp(-32767.0, 32767.0) as i16;
                out.extend(now.wrapping_sub(last).to_le_bytes());
                last = now;
            }
        }
        for k in 0..4 { out.extend(p.points.iter().map(|q| q.bones[k])); }
        for k in 0..4 { out.extend(p.points.iter().map(|q| (q.shares[k] * 255.0).round() as u8)); }
        let mut last = 0u32;
        for i in &p.index { out.extend(i.wrapping_sub(last).to_le_bytes()); last = *i; }
    }
    let mut z = flate2::write::ZlibEncoder::new(vec![], flate2::Compression::best());
    std::io::Write::write_all(&mut z, &out).unwrap();
    z.finish().unwrap()
}

const SCALES: [f32; 15] = [6000.0, 6000.0, 6000.0, 32000.0, 32000.0, 32000.0, 32000.0, 8000.0, 8000.0, 8000.0, 8000.0, 3000.0, 3000.0, 8000.0, 32000.0];

fn numbers(p: &Point) -> [f32; 15] {
    let (a, o, l) = (p.at, p.out, p.panels);
    [a.x, a.y, a.z, o.x, o.y, o.z, p.open, l[0], l[1], l[2], l[3], p.print[0], p.print[1], p.face, p.loose]
}

/// What was packed, and what it was made from.
pub fn unpack(z: &[u8]) -> Option<(u64, Vec<Piece>)> {
    let mut all = vec![];
    std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(z), &mut all).ok()?;
    let mut rest = &all[..];
    let mut take = |n: usize| { let (a, b) = rest.split_at_checked(n)?; rest = b; Some(a) };
    let long = |b: &[u8]| u32::from_le_bytes(b.try_into().unwrap());
    let stamp = u64::from_le_bytes(take(8)?.try_into().ok()?);
    let count = long(take(4)?);
    let mut out = vec![];
    for _ in 0..count {
        let stuff = *STUFF.get(take(1)?[0] as usize)?;
        let (n, corners) = (long(take(4)?) as usize, long(take(4)?) as usize);
        let mut some = vec![[0f32; 15]; n];
        for (k, by) in SCALES.iter().enumerate() {
            let mut last = 0i16;
            for (q, b) in some.iter_mut().zip(take(n * 2)?.chunks_exact(2)) {
                last = last.wrapping_add(i16::from_le_bytes([b[0], b[1]]));
                q[k] = last as f32 / by;
            }
        }
        let (bones, shares) = (take(n * 4)?, take(n * 4)?);
        let points = some.iter().enumerate().map(|(i, q)| {
            let shares: [f32; 4] = std::array::from_fn(|k| shares[k * n + i] as f32);
            let sum: f32 = shares.iter().sum::<f32>().max(1.0);
            Point { at: v(q[0], q[1], q[2]), out: v(q[3], q[4], q[5]).normalize_or(Vec3::Y), open: q[6].clamp(0.0, 1.0), panels: [q[7], q[8], q[9], q[10]], print: [q[11], q[12]], face: q[13], loose: q[14],
                bones: std::array::from_fn(|k| bones[k * n + i]), shares: shares.map(|s| s / sum) }
        }).collect();
        let mut last = 0u32;
        let index: Vec<u32> = take(corners * 4)?.chunks_exact(4).map(|b| { last = last.wrapping_add(long(b)); last }).collect();
        if index.iter().any(|i| *i as usize >= n) { return None; }
        out.push(Piece { stuff, points, index });
    }
    Some((stamp, out))
}

const MADE: [&[u8]; 2] = [include_bytes!("man.bin"), include_bytes!("woman.bin")];

/// Rider and gear, read once. The helmet's pieces are about the point of the head, the others where the body rests.
pub fn figure(who: Who) -> &'static [Piece] {
    static ALL: [OnceLock<Vec<Piece>>; 2] = [const { OnceLock::new() }; 2];
    ALL[who as usize].get_or_init(|| unpack(MADE[who as usize]).map(|f| f.1).unwrap_or_default())
}

const _: (f64, f64, f64) = (LOWER_ARM, LOWER_LEG, UPPER_LEG);

#[cfg(test)]
#[path = "tests/figure.rs"]
mod tests;
