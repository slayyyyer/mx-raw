//! Hair that comes out below the helmet: locks that hang, swing and blow about in the world the rider goes through, and the
//! strands that follow them.
use glam::{DAffine3, DMat3, DVec3, Vec3};

use crate::figure::{Piece, Point, Stuff};
use crate::rig::{ARM, BONES, CHEST, HEAD, HIPS, NECK, WAIST};
use crate::sculpt::step;
use crate::spray::Dice;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Ponytail,
    Loose,
    Braid,
    Braids,
}

pub const PARTS: usize = 9; // that each lock bends in
const TICK: f64 = 1.0 / 240.0; // the longest it goes in one step

impl Style {
    pub fn named(name: &str) -> Option<Style> {
        Some(match name { "Ponytail" => Style::Ponytail, "Loose" => Style::Loose, "Braid" => Style::Braid, "Two braids" => Style::Braids, _ => return None })
    }

    /// Where its locks begin, about the point of the head, and how long each is of the whole.
    fn roots(self) -> Vec<(DVec3, f64)> {
        let v = DVec3::new;
        match self {
            Style::Ponytail => [(0.0, 0.0, 1.0), (-0.035, 0.01, 0.95), (0.035, 0.01, 0.92), (-0.018, -0.025, 0.86), (0.02, -0.025, 0.89)].map(|(x, y, l)| (v(x, 0.06 + y, 0.31), l)).to_vec(),
            Style::Loose => (0..9).map(|k| { let x = (k as f64 - 4.0) / 4.0; (v(x * 0.27, 0.06, 0.33 - 0.17 * x * x), 1.0 - 0.13 * x * x - 0.05 * (k % 2) as f64) }).collect(),
            Style::Braid => vec![(v(0.0, 0.05, 0.31), 1.0)],
            Style::Braids => vec![(v(-0.19, 0.05, 0.25), 0.9), (v(0.19, 0.05, 0.25), 0.9)],
        }
    }
}

struct Lock {
    root: DVec3,
    long: f64,
    at: [DVec3; PARTS + 1],
    go: [DVec3; PARTS + 1],
    beat: f64, // where in its flutter it is
}

pub struct Hair {
    pub style: Style,
    locks: Vec<Lock>,
    head: Option<DAffine3>,
}

impl Hair {
    /// `long` is in feet.
    pub fn new(style: Style, long: f64) -> Hair {
        let locks = style.roots().into_iter().enumerate().map(|(k, (root, l))| Lock { root, long: l * long, at: [DVec3::ZERO; PARTS + 1], go: [DVec3::ZERO; PARTS + 1], beat: k as f64 * 1.7 }).collect();
        Hair { style, locks, head: None }
    }

    pub fn bones(&self) -> usize {
        self.locks.len() * PARTS
    }

    /// Hanging behind the head, as before anything moved it.
    fn hang(&mut self, body: &[DAffine3; BONES]) {
        let back = body[CHEST].matrix3.z_axis;
        for l in &mut self.locks {
            let from = body[HEAD].transform_point3(l.root);
            l.at = std::array::from_fn(|k| from + (DVec3::NEG_Y * 0.9 + back * 0.45).normalize() * (l.long * k as f64 / PARTS as f64));
            l.go = [DVec3::ZERO; PARTS + 1];
        }
    }

    /// Some time goes by, seconds, and the body is there now. `floor` is how high the ground is at x and z.
    pub fn go(&mut self, body: &[DAffine3; BONES], time: f64, floor: &dyn Fn(f64, f64) -> f64) {
        let now = body[HEAD];
        let before = self.head.replace(now);
        let jumped = before.is_none_or(|b| b.translation.distance(now.translation) > 8.0 || !now.is_finite());
        if jumped {
            if !now.is_finite() { self.head = None; return; }
            self.hang(body);
            // so that it is not first seen as a plank
            for _ in 0..240 { self.tick(body, &now, DVec3::ZERO, TICK, floor); }
            return;
        }
        let before = before.unwrap();
        let time = time.min(0.1);
        if time < 1e-5 {
            // no time, but it stays on the head
            let by = now.translation - before.translation;
            for p in self.locks.iter_mut().flat_map(|l| &mut l.at) { *p += by; }
            return;
        }
        let n = (time / TICK).ceil() as usize;
        let step = time / n as f64;
        for i in 1..=n {
            // the head goes there evenly
            let t = i as f64 / n as f64;
            let mut head = now;
            head.translation = before.translation.lerp(now.translation, t);
            let turn = |m: &DMat3| glam::DQuat::from_mat3(m);
            head.matrix3 = DMat3::from_quat(turn(&before.matrix3).slerp(turn(&now.matrix3), t));
            self.tick(body, &head, (now.translation - before.translation) / time, step, floor);
        }
    }

    fn tick(&mut self, body: &[DAffine3; BONES], head: &DAffine3, goes: DVec3, time: f64, floor: &dyn Fn(f64, f64) -> f64) {
        let shift = head.translation - body[HEAD].translation;
        let at = |k: usize| body[k].translation + shift;
        let shoulders = (at(ARM) + at(ARM + 1)) / 2.0;
        // what it cannot go into: the trunk and the shoulders, and the helmet
        let rods = [(at(HIPS), at(WAIST), 0.36), (at(WAIST), at(CHEST), 0.34), (at(CHEST), shoulders, 0.33), (at(ARM), at(ARM + 1), 0.25), (shoulders, at(NECK), 0.2)];
        let shell = head.transform_point3(DVec3::new(0.0, 0.42, 0.03));
        let down = head.matrix3 * DVec3::new(0.0, -0.75, 0.66);
        // locks beside each other keep together
        let some = self.locks.len() as f64;
        let middle: [DVec3; PARTS + 1] = std::array::from_fn(|k| self.locks.iter().map(|l| l.at[k] - l.at[0]).sum::<DVec3>() / some);
        let tied = match self.style { Style::Ponytail => 9.0, Style::Loose => 7.0, _ => 0.0 };
        for l in &mut self.locks {
            let part = l.long / PARTS as f64;
            let root = head.transform_point3(l.root);
            l.beat += time * (3.0 + 0.42 * l.go[1].length());
            let from = l.at;
            for k in 1..=PARTS {
                let go = l.go[k];
                // the air holds it back the more the faster it goes, and the air behind a rider is never still
                let fast = go.length();
                let t = k as f64 / PARTS as f64;
                let side = head.matrix3.x_axis;
                let shake = side * (l.beat - 4.5 * t).sin() + DVec3::Y * (l.beat * 0.73 - 3.9 * t + 1.3).sin() * 0.45;
                let gust = shake * fast.min(90.0) * 0.4 * t;
                let air = gust - go;
                let push = air * (0.032 * air.length()).min(60.0);
                // and its strands rub on each other, so that it soon stops swinging
                let next = go + (DVec3::Y * -32.0 + push + (goes + gust * 0.7 - go) * 4.0) * time;
                l.at[k] += next.clamp_length_max(300.0) * time;
                l.at[k] = l.at[k].lerp(from[0] + middle[k] + l.go[k] * time, tied * time);
            }
            for _ in 0..6 {
                l.at[0] = root;
                for k in 1..=PARTS {
                    let d = l.at[k] - l.at[k - 1];
                    let by = d * (1.0 - part / d.length().max(1e-9));
                    if k == 1 { l.at[k] -= by; } else { l.at[k - 1] += by * 0.5; l.at[k] -= by * 0.5; }
                }
                // it leaves the helmet downward and does not break in the middle
                l.at[1] = l.at[1].lerp(root + down * part, 0.02);
                for k in 1..PARTS {
                    let by = ((l.at[k - 1] + l.at[k + 1]) / 2.0 - l.at[k]) * 0.004;
                    l.at[k] += by;
                    l.at[k - 1] -= by * 0.5;
                    l.at[k + 1] -= by * 0.5;
                }
                for (k, p) in l.at.iter_mut().enumerate().skip(1) {
                    for (a, b, r) in rods {
                        let t = ((*p - a).dot(b - a) / (b - a).length_squared().max(1e-9)).clamp(0.0, 1.0);
                        let d = *p - a - (b - a) * t;
                        if d.length() < r { *p = a + (b - a) * t + d.normalize_or(DVec3::Y) * r; }
                    }
                    let d = *p - shell;
                    if k > 1 && d.length() < 0.47 { *p = shell + d.normalize_or(DVec3::NEG_Y) * 0.47; }
                }
            }
            for p in &mut l.at[1..] {
                let low = floor(p.x, p.z) + 0.03;
                if p.y < low { p.y = low; }
            }
            // the last word is that nothing is longer than it is
            l.at[0] = root;
            for k in 1..=PARTS { l.at[k] = l.at[k - 1] + (l.at[k] - l.at[k - 1]).normalize_or(down) * part; }
            for k in 0..=PARTS { l.go[k] = (l.at[k] - from[k]) / time; }
        }
    }

    /// What brings the strands of [`strands`] to where the locks are.
    pub fn moves(&self) -> Vec<DAffine3> {
        let mut out = Vec::with_capacity(self.bones());
        let first = self.head.map_or(DVec3::X, |h| h.matrix3.x_axis);
        for l in &self.locks {
            let part = l.long / PARTS as f64;
            let mut right = first;
            for k in 0..PARTS {
                let y = (l.at[k + 1] - l.at[k]).normalize_or(DVec3::NEG_Y);
                right = (right - y * right.dot(y)).normalize_or(y.any_orthonormal_vector());
                // in the strands a whole lock is one long
                let m = DMat3::from_cols(right, y * l.long, right.cross(y));
                out.push(DAffine3 { matrix3: m, translation: l.at[k] - y * (part * k as f64) });
            }
        }
        out
    }
}

/// The strands of a style: x and z across a lock in feet, y along it from 0 to 1. Their bones come after those of the body.
/// The first panel is the shade of a strand, the second how far along it is.
pub fn strands(style: Style) -> Piece {
    let mut luck = Dice::new(7);
    let mut roll = move || luck.roll() as f32;
    let (mut points, mut index) = (vec![], vec![]);
    let braided = matches!(style, Style::Braid | Style::Braids);
    // `lit` is which way the whole lock faces there, so that light lies on it and not on each strand
    let mut tube = |lock: usize, sides: usize, line: &[(Vec3, f32, f32)], shade: f32, lit: Vec3| {
        let first = points.len() as u32;
        for (k, (p, r, open)) in line.iter().enumerate() {
            let (a, b) = (line[k.max(1) - 1].0, line[(k + 1).min(line.len() - 1)].0);
            let way = ((b - a) * Vec3::new(1.0, 1.4, 1.0)).normalize_or(Vec3::Y);
            let right = way.any_orthonormal_vector();
            for s in 0..sides {
                let turn = s as f32 / sides as f32 * std::f32::consts::TAU;
                let out = right * turn.cos() + way.cross(right) * turn.sin();
                // held by the two parts it is nearest to
                let on = (p.y.clamp(0.0, 1.0) * PARTS as f32 - 0.5).clamp(0.0, PARTS as f32 - 1.001);
                let (n, t) = (on as usize, step(0.0, 1.0, on.fract()));
                let bone = |n: usize| (BONES + lock * PARTS + n) as u8;
                points.push(Point { at: *p + out * *r * Vec3::new(1.0, 0.7, 1.0), out: (out * 0.45 + lit).normalize_or(out), open: *open, panels: [shade, p.y, 0.0, 0.0], print: [-9.0; 2], face: 1.0, loose: 0.0, bones: [bone(n), bone(n + 1), 0, 0], shares: [1.0 - t, t, 0.0, 0.0] });
            }
            if k == 0 { continue; }
            let base = first + ((k - 1) * sides) as u32;
            for s in 0..sides as u32 {
                let (a, b) = (base + s, base + (s + 1) % sides as u32);
                index.extend([a, b, b + sides as u32, a, b + sides as u32, a + sides as u32]);
            }
        }
    };
    let locks = style.roots().len();
    for lock in 0..locks {
        if braided {
            const N: usize = 90;
            // three over and under each other, each of a few strands, then a tie and a tuft
            for k in 0..3 {
                for s in 0..9 {
                    let round = s as f32 / 9.0 * std::f32::consts::TAU;
                    let shade = roll();
                    let line: Vec<_> = (0..=N).map(|i| {
                        let t = i as f32 / N as f32;
                        let a = t * 34.0 + k as f32 * std::f32::consts::TAU / 3.0;
                        let big = 0.048 * step(-0.05, 0.12, t) * (1.0 - 0.35 * t);
                        let middle = Vec3::new(a.sin() * big * 1.15, t * 0.84 - 0.03, (2.0 * a).sin() * big * 0.55);
                        let own = Vec3::new(round.cos(), 0.0, round.sin()) * big * 0.52;
                        (middle + own, big * 0.24, 0.35 + 0.65 * step(-0.6, 0.8, own.dot(middle.with_y(0.0)) / (big * big * 0.4).max(1e-6)))
                    }).collect();
                    tube(lock, 5, &line, shade, Vec3::ZERO);
                }
            }
            tube(lock, 10, &[(Vec3::Y * 0.79, 0.02, 1.0), (Vec3::Y * 0.795, 0.045, 1.0), (Vec3::Y * 0.82, 0.045, 1.0), (Vec3::Y * 0.825, 0.02, 1.0)], -1.0, Vec3::ZERO);
        }
        let n = match style { Style::Ponytail => 210, Style::Loose => 135, _ => 80 };
        // the ends run together in tufts, as hair does that the wind has parted
        const TUFTS: usize = 15;
        let tufts: Vec<_> = (0..TUFTS).map(|k| {
            let (far, turn) = (((k as f32 + 0.5) / TUFTS as f32).sqrt() * 0.9, k as f32 * 2.399963);
            (Vec3::new(turn.cos(), 0.0, turn.sin()) * far, Vec3::new(roll() - 0.5, 0.0, roll() - 0.5), 0.86 + 0.1 * roll())
        }).collect();
        for s in 0..n {
            // evenly over the lock, and each goes its own way a little
            let (far, turn) = (((s as f32 + 0.5) / n as f32).sqrt(), s as f32 * 2.399963);
            let own = Vec3::new(turn.cos(), 0.0, turn.sin()) * far;
            // each goes with the tuft it is nearest to, but for a few
            let tuft = tufts.iter().min_by(|a, b| a.0.distance_squared(own).total_cmp(&b.0.distance_squared(own))).unwrap();
            let astray = if s % 17 == 3 { 1.0f32 } else { 0.0 };
            let (dx, dz, end, shade) = (roll() - 0.5, roll() - 0.5, tuft.2 + 0.07 * (roll() - 0.5), roll());
            let beat = roll() * 6.0;
            const N: usize = 9;
            let line: Vec<_> = (0..=N).map(|i| {
                let u = i as f32 / N as f32;
                let (t, wide) = if braided { (0.81 + 0.19 * u * end, 0.022 + 0.035 * step(0.0, 0.5, u)) } else {
                    let t = u * end * 1.03 - 0.03;
                    (t, match style { Style::Ponytail => 0.036 + 0.042 * step(0.0, 0.3, t) - 0.062 * step(0.4, 1.0, t), _ => 0.06 + 0.02 * step(0.0, 0.3, t) - 0.045 * step(0.5, 1.0, t) })
                };
                let loose = style == Style::Loose;
                let out = own.lerp(tuft.0, 0.85 * step(0.35, 1.0, u) * (1.0 - astray)) * Vec3::new(if loose { 1.5 } else { 1.0 }, 0.0, if loose { 0.5 } else { 0.9 }) * wide;
                let stray = (Vec3::new(dx, 0.0, dz) * (0.012 + 0.03 * astray) + tuft.1 * 0.045) * u * u + Vec3::new((t * 9.0 + beat).sin(), 0.0, (t * 7.0 + beat * 1.3).cos()) * 0.007 * u;
                let thin = if braided { 0.0036 } else { 0.0044 };
                (out + stray + Vec3::Y * t, thin * (1.0 - 0.9 * step(0.5, 1.0, u)), 0.5 + 0.5 * step(0.25, 0.95, far))
            }).collect();
            tube(lock, 3, &line, shade, Vec3::new(turn.cos(), 0.0, turn.sin()) * far);
        }
        if !braided {
            // what is under them, so that nothing shows through
            let line: Vec<_> = (0..=12).map(|i| {
                let t = i as f32 / 12.0 * 0.8;
                (Vec3::Y * (t - 0.02), if style == Style::Ponytail { 0.03 + 0.036 * step(0.0, 0.3, t) } else { 0.028 + 0.01 * step(0.0, 0.3, t) } * (1.0 - step(0.35, 0.8, t)) + 0.001, 0.55)
            }).collect();
            tube(lock, 8, &line, 0.35, Vec3::ZERO);
        }
    }
    Piece { stuff: Stuff::Hair, points, index }
}

#[cfg(test)]
#[path = "tests/hair.rs"]
mod tests;
