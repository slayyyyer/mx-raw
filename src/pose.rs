//! Where every part of a bike and its rider is at one moment, for drawing them. The parts and the figure are those of the
//! simulator's own models, each drawn about a point of its own.
use std::f64::consts::{PI, TAU};

use glam::{DAffine3, DMat3, DQuat, DVec3};

use crate::bike::{AXLE, HIGH, LONG, LOW, OFFSET, PIVOT, RAKE};
use crate::demo::State;
use crate::setup::TRAVEL;

pub const FRAME: usize = 0;
pub const UPPER: usize = 1; // what turns with the bars
pub const LOWER: usize = 2; // and goes up and down with the front wheel
pub const ARM: usize = 3;
pub const FRONT: usize = 4;
pub const REAR: usize = 5;

/// The bones that move the figure.
pub const BONES: [&str; 9] = ["armlowerleft", "armlowerright", "armupperleft", "armupperright", "leglowerleft", "leglowerright", "legupperleft", "legupperright", "torso"];

/// Which of them a model means by a name. The stock figure has `armlowerleft`, and many others `armlower_L`.
pub fn bone(name: &str) -> usize {
    let name = name.to_lowercase();
    let has = |s: &str| name.contains(s);
    let side = |long: &str, short: &str| has(long) || name.split(|c: char| !c.is_alphanumeric()).any(|w| w == short);
    let limb = if has("arm") { 0 } else if has("leg") { 4 } else { return BONES.len() - 1 };
    let half = if has("lower") { 0 } else if has("upper") { 2 } else { return BONES.len() - 1 };
    match (side("left", "l"), side("right", "r")) {
        (true, false) => limb + half,
        (false, true) => limb + half + 1,
        _ => BONES.len() - 1,
    }
}

// points of the models, as they are drawn: the figure stands with its arms held out, and these are on its right
const SHOULDER: DVec3 = DVec3::new(0.62, 0.85, 0.0);
const ELBOW: DVec3 = DVec3::new(1.45, 0.85, 0.02);
const HAND: DVec3 = DVec3::new(2.56, 0.9, -0.02);
const HIP: DVec3 = DVec3::new(0.27, -1.08, 0.0);
const KNEE: DVec3 = DVec3::new(0.265, -2.197, -0.08);
const SOLE: DVec3 = DVec3::new(0.27, -3.9, -0.17);
const NECK: DVec3 = DVec3::new(0.0, 1.49, 0.0);
const CROWN: DVec3 = DVec3::new(0.0, 0.6, 0.0); // of the head
pub const GRIP: DVec3 = DVec3::new(1.1, 1.13, 0.745); // of the upper fork, which has the bars
pub const PEG: DVec3 = DVec3::new(0.58, -0.28, 0.45); // of the frame
const LOWER_AXLE: DVec3 = DVec3::new(0.0, -0.748, -0.452);
pub const ARM_AXLE: DVec3 = DVec3::new(0.0, -0.2745, 0.9355);
const TUBES: f64 = 27.0 * PI / 180.0; // how far back the fork leans in its models
const CLAMPS: (f64, f64) = (2.148, 0.018); // from the front axle, fork out, up along the fork to the middle of its upper part, and back
const EYE: DVec3 = DVec3::new(0.0, 0.95, 0.1); // from the rider's middle; a little behind the real one, so that the bars can be seen
const BOW: f64 = 49.0 * PI / 180.0; // how far the rider bends forward
const WAIST: DVec3 = DVec3::new(0.0, -0.75, 0.0); // what the back bends about
// the back is a weight on a spring: it swings this fast, comes to rest this soon, and so much of what the bike turns passes it by
const SWING: f64 = 10.0;
const REST: f64 = 0.45;
const PASSES: f64 = 0.65;
const NECKS: f64 = 0.85; // radians a head turns away from where the bike points
const MOST: DVec3 = DVec3::new(0.6, 0.6, 0.85);
// how a rider lets the bike swing round under them in a whip, for each radian it leans: bent down more, more upright than the bike, and off the seat to the upper side
const STAYS: (f64, f64, DVec3) = (0.45, 0.3, DVec3::new(-1.0, 0.18, 0.0));
// and hangs back from the bars until it is on its way back: the back that much straighter, the hips down and back, and less to the side
const HANGS: (f64, DVec3, f64) = (0.7, DVec3::new(0.0, -0.45, 0.8), 0.8);
// and while it dives stays over the bars, not ahead of them: the chest a little higher, and the hips back over the seat
const DIVES: (f64, DVec3) = (0.25, DVec3::new(0.0, 0.1, 1.3));

pub const JOINTS: usize = 14;

/// What only the drawing needs to know from one moment to the next: how far each foot is off its peg, left and right, and
/// how the back bends. The bike does not feel it.
#[derive(Clone, Copy, Default, Debug)]
pub struct Limbs {
    pub out: [f64; 2],
    sway: DVec3, // of the back from its usual place, about the axes of the frame
    going: DVec3, // how fast it does
    was: DVec3,  // a step before
    round: (f64, f64), // how far the bike leans into a corner, to the right, a step before and now; nothing in the air
    looks: DVec3, // where the rider looks as it flies: the way it goes, as long as they mind it, 0 to 1
    last: Option<(DVec3, DQuat, DVec3, f64)>, // where the bike and the body on it were, and its shock
}

impl Limbs {
    pub fn step(&mut self, s: Option<&State>, side: Option<f64>, dt: f64) {
        for (k, o) in self.out.iter_mut().enumerate() {
            let want = side.is_some_and(|s| (s > 0.0) == (k == 1)) as u8 as f64;
            *o += (want - *o).clamp(-dt / 0.22, dt / 0.22);
        }
        self.was = self.sway;
        self.round.0 = self.round.1;
        let Some(s) = s else {
            self.last = None;
            return;
        };
        let body = s.turn.inverse() * s.rider;
        let last = self.last.replace((s.at, s.turn, body, s.shock));
        let (rest, dt) = (self.rest(s, body), dt.max(1e-4));
        let Some((at, turn, was, shock)) = last.filter(|l| l.0.distance(s.at) < 10.0 + 200.0 * dt) else {
            (self.sway, self.was, self.going, self.round, self.looks) = (rest, rest, DVec3::ZERO, (0.0, 0.0), DVec3::ZERO);
            return;
        };
        // off the lip the fork is out at once, and the shock on its way
        let flies = s.fork < 0.012 && (s.shock < 0.012 || (shock - s.shock) / dt > 1.0);
        let (corner, looks) = if !flies { (over(s.turn), DVec3::ZERO) } else { (0.0, ((s.at - at) / dt / 15.0).clamp_length_max(1.0)) };
        self.looks += (looks - self.looks) * (1.0 - (-dt / 0.15).exp());
        self.round.1 += (corner - self.round.1) * (1.0 - (-dt / 0.12).exp());
        let spin = ((turn.inverse() * s.turn).to_scaled_axis() / dt).clamp_length_max(9.0);
        // the body goes down and the back bends with it
        let nods = DVec3::X * (0.09 * (body.y - was.y) / dt).clamp(-0.4, 0.2);
        // on stretched arms the bike does not take the back along
        let holds = 1.0 - self.hangs(s.turn);
        let n = (dt * 128.0).ceil().max(1.0);
        let h = dt / n;
        for _ in 0..n as usize {
            self.going += ((rest + nods - self.sway) * SWING * SWING - self.going * 2.0 * REST * SWING) * h;
            self.sway = (self.sway + (self.going - spin * PASSES * holds) * h).clamp(-MOST, MOST);
        }
    }

    /// How much the rider hangs back from the bars in a whip, 0 to 1: as long as the front is not down yet.
    fn hangs(&self, turn: DQuat) -> f64 {
        let up = |v: DVec3| v.normalize_or_zero().y.clamp(-1.0, 1.0).asin();
        let nose = up(turn * DVec3::NEG_Z);
        let high = ((nose - up(self.looks)) / 0.45).max((nose + 0.3) / 0.4).clamp(0.0, 1.0);
        self.looks.length() * (over(turn).abs() / 0.5).min(1.0) * high * high * (3.0 - 2.0 * high)
    }

    /// And how far the front dives below the way they fly.
    fn dives(&self, turn: DQuat) -> f64 {
        let up = |v: DVec3| v.normalize_or_zero().y.clamp(-1.0, 1.0).asin();
        let low = ((up(self.looks) - up(turn * DVec3::NEG_Z) - 0.1) / 0.35).clamp(0.0, 1.0);
        self.looks.length() * low * low * (3.0 - 2.0 * low)
    }

    /// How the back is held when nothing shakes it.
    fn rest(&self, s: &State, body: DVec3) -> DVec3 {
        // flat when standing or right at the back, more upright on the seat; and up to a point as it would be on level ground
        let bow = 0.25 * ((2.3 - body.y) / 0.3).clamp(-1.0, 1.0) - 0.15 * (body.z - 0.5).clamp(-0.7, 0.8);
        let nose = (s.turn * DVec3::NEG_Z).y.clamp(-1.0, 1.0).asin();
        // in a whip the bike swings round under them, and the chest stays more upright
        let whip = self.looks.length() * over(s.turn);
        let hangs = self.hangs(s.turn);
        DVec3::new(bow - 0.35 * nose.clamp(-0.7, 0.7) - STAYS.0 * whip.abs() * (1.0 - hangs) + HANGS.0 * hangs + DIVES.0 * self.dives(s.turn), (0.35 + hangs) * s.bars, 0.4 * over(s.turn) + STAYS.1 * whip)
    }

    /// The same part of the way from the step before last to the last one.
    pub fn between(&self, part: f64) -> Limbs {
        let round = self.round.0 + (self.round.1 - self.round.0) * part;
        Limbs { sway: self.was.lerp(self.sway, part), round: (round, round), ..*self }
    }
}

/// How far a bike leans to the right.
fn over(turn: DQuat) -> f64 {
    f64::atan2(-(turn * DVec3::X).y, (turn * DVec3::Y).y).clamp(-0.9, 0.9)
}

pub struct Pose {
    pub parts: [DAffine3; 6],
    pub bones: [DAffine3; 9], // in the order of BONES
    pub head: DAffine3,
    pub eye: DVec3,
}

/// The joint of a limb of two parts that reaches from one place toward another, bent toward `out`: where it is, where
/// the limb ends, and the line it bends about.
pub fn bend(from: DVec3, to: DVec3, (a, b): (f64, f64), out: DVec3) -> (DVec3, DVec3, DVec3) {
    let along = (to - from).normalize_or(DVec3::NEG_Y);
    let d = to.distance(from).clamp((a - b).abs() + 0.01, a + b - 0.001);
    let side = (out - along * out.dot(along)).normalize_or(along.any_orthonormal_vector());
    let x = (a * a - b * b + d * d) / (2.0 * d);
    (from + along * x + side * (a * a - x * x).max(0.0).sqrt(), from + along * d, side.cross(along))
}

/// Moves a part of a limb, which goes from one point to another and bends about `hinge`, to where it is now.
fn moved((from, to, hinge): (DVec3, DVec3, DVec3), (now_from, now_to, now_hinge): (DVec3, DVec3, DVec3)) -> DAffine3 {
    let basis = |a: DVec3, b: DVec3, h: DVec3| {
        let way = (b - a).normalize();
        let h = (h - way * h.dot(way)).normalize();
        DMat3::from_cols(way, h, way.cross(h))
    };
    let turn = basis(now_from, now_to, now_hinge) * basis(from, to, hinge).transpose();
    DAffine3 { matrix3: turn, translation: now_from - turn * from }
}

/// The line a limb of two parts is bent about, or close to its usual one while it is straight.
fn hinge(from: DVec3, joint: DVec3, end: DVec3, usual: DVec3) -> DVec3 {
    let along = (end - from).normalize_or(usual.any_orthonormal_vector());
    let out = joint - from;
    ((out - along * out.dot(along)).cross(along) + usual * 0.02).normalize_or(usual)
}

fn about(at: DVec3, turn: DQuat, point: DVec3) -> DAffine3 {
    DAffine3::from_translation(at) * DAffine3::from_quat(turn) * DAffine3::from_translation(-point)
}

impl Pose {
    /// `speed` and the height of the ground say how a foot that is out is held.
    pub fn of(s: &State, limbs: &Limbs, speed: f64, ground: &dyn Fn(f64, f64) -> f64) -> Pose {
        let frame = DAffine3::from_rotation_translation(s.turn, s.at);
        let (sr, cr) = RAKE.sin_cos();
        let (column, ahead) = (DVec3::new(0.0, cr, sr), DVec3::new(0.0, sr, -cr));
        let bars = DQuat::from_axis_angle(column, s.bars);
        let turned = |p: DVec3| AXLE - ahead * OFFSET + bars * (p - (AXLE - ahead * OFFSET));
        let tubes = bars * DQuat::from_rotation_x(RAKE - TUBES);
        let front = turned(AXLE) + column * s.fork * TRAVEL;
        let arm = LOW + s.shock * (HIGH - LOW);
        let rear = PIVOT + LONG * DVec3::new(0.0, arm.sin(), arm.cos());
        let drawn = f64::atan2(ARM_AXLE.y, ARM_AXLE.z);
        let parts = [
            DAffine3::IDENTITY,
            about(turned(AXLE + column * CLAMPS.0 - ahead * CLAMPS.1), tubes, DVec3::ZERO),
            about(front, tubes, LOWER_AXLE),
            about(rear, DQuat::from_rotation_x(drawn - arm), ARM_AXLE),
            about(front, bars * DQuat::from_rotation_x(-s.front * TAU), DVec3::ZERO),
            about(rear, DQuat::from_rotation_x(-s.rear * TAU), DVec3::ZERO),
        ];

        let body = s.turn.inverse() * s.rider;
        // in a corner on the outer edge of the seat, turned into it
        let (round, whip) = (limbs.round.1, limbs.looks.length() * over(s.turn));
        let waist = body + DQuat::from_rotation_x(-BOW) * WAIST - DVec3::X * 0.35 * round + STAYS.2 * DVec3::new(whip * (1.0 - HANGS.2 * limbs.hangs(s.turn)), whip.abs(), 0.0) + HANGS.1 * limbs.hangs(s.turn) + DIVES.1 * limbs.dives(s.turn);
        let mut torso = about(waist, DQuat::from_scaled_axis(limbs.sway - DVec3::Y * 0.22 * round) * DQuat::from_rotation_x(-BOW), WAIST);
        // an arm or a leg that is too short pulls the body along
        for _ in 0..24 {
            // all at once, or one side would win
            let pulls = [(0, -1.0), (0, 1.0), (1, -1.0), (1, 1.0)].map(|(k, side)| {
                let m = |p: DVec3| p * DVec3::new(side, 1.0, 1.0);
                let (from, long, to) = if k == 0 {
                    (SHOULDER, SHOULDER.distance(ELBOW) + ELBOW.distance(HAND), parts[UPPER].transform_point3(m(GRIP)))
                } else {
                    (HIP, HIP.distance(KNEE) + KNEE.distance(SOLE), m(PEG))
                };
                let way = to - torso.transform_point3(m(from));
                way.normalize_or_zero() * (way.length() - long + 0.02).max(0.0)
            });
            let short = pulls.iter().filter(|p| **p != DVec3::ZERO).count();
            if short == 0 { break; }
            torso.translation += pulls.iter().sum::<DVec3>() / short as f64;
        }
        let over = over(s.turn);
        // the elbows go with the chest when that stays behind
        let turns = DQuat::from_rotation_z(limbs.sway.z * limbs.looks.length());
        let mut bones = [torso; 9];
        let fast = { let x = ((speed - 5.0) / 10.0).clamp(0.0, 1.0); x * x * (3.0 - 2.0 * x) };
        for (k, side) in [-1.0, 1.0].into_iter().enumerate() {
            let m = |p: DVec3| p * DVec3::new(side, 1.0, 1.0);
            let shoulder = torso.transform_point3(m(SHOULDER));
            let long = (SHOULDER.distance(ELBOW), ELBOW.distance(HAND));
            // straight out from the bike it would point at the sky
            let inner = side * (over - whip);
            let rises = if inner > 0.0 { -0.6 * inner } else { 1.4 * inner };
            let (elbow, hand, hinge) = bend(shoulder, parts[UPPER].transform_point3(m(GRIP)), long, turns * DVec3::new(side, 0.55 - 0.7 * whip.abs() + rises, 0.35)); // the outer one out and level, but not in a whip
            bones[2 + k] = moved((m(SHOULDER), m(ELBOW), DVec3::Y * side), (shoulder, elbow, hinge));
            bones[k] = moved((m(ELBOW), m(HAND), DVec3::Y * side), (elbow, hand, hinge));

            let hip = torso.transform_point3(m(HIP));
            let o = { let x = limbs.out[k]; x * x * (3.0 - 2.0 * x) };
            // ahead and off the ground in a corner, straight down when it stands
            let away = DVec3::new(1.2 - 0.25 * fast, -1.75 + 0.85 * fast, -0.25 - 1.0 * fast);
            let mut to = frame.transform_point3(m(PEG).lerp(m(away), o));
            to.y = to.y.max(ground(to.x, to.z) + 0.02).max(f64::MIN);
            let to = frame.inverse().transform_point3(to);
            let long = (HIP.distance(KNEE), KNEE.distance(SOLE));
            let (knee, sole, hinge) = bend(hip, to, long, DVec3::new(side * (0.35 + 0.3 * o + 0.6 * (side * over).max(0.0)), 0.2, -1.0));
            bones[6 + k] = moved((m(HIP), m(KNEE), -DVec3::X), (hip, knee, hinge));
            bones[4 + k] = moved((m(KNEE), m(SOLE), -DVec3::X), (knee, sole, hinge));
        }
        // the head stays more upright than the bike, and looks where the bars point and round the corner
        let nose = (s.turn * DVec3::NEG_Z).y.clamp(-1.0, 1.0).asin().clamp(-0.7, 0.7);
        let held = DQuat::from_rotation_z(0.6 * over + 0.1 * round) * DQuat::from_rotation_y(0.6 * s.bars - 0.6 * round) * DQuat::from_rotation_x(-0.12 - 0.5 * nose);
        // thrown sideways, it turns to where they will come down as far as a neck does
        let (ahead, way) = (held * DVec3::NEG_Z, s.turn.inverse() * limbs.looks.normalize_or(s.turn * held * DVec3::NEG_Z));
        let off = ahead.angle_between(way);
        let turned = DQuat::from_axis_angle(ahead.cross(way).normalize_or(DVec3::Y), (off - 0.25).clamp(0.0, NECKS) * limbs.looks.length());
        let head = about(torso.transform_point3(NECK), turned * held, DVec3::ZERO);
        let eye = frame.transform_point3(body + EYE);
        Pose { parts: parts.map(|p| frame * p), bones: bones.map(|b| frame * b), head: frame * head, eye }
    }

    /// Where the rider's joints are: neck, shoulders, hips, elbows, hands, knees and soles, left before right, and the
    /// top of the head.
    pub fn joints(&self) -> [DVec3; JOINTS] {
        let two = |bone: usize, p: DVec3| [-1.0, 1.0].map(|side| self.bones[if bone == 8 { 8 } else { bone + (side > 0.0) as usize }].transform_point3(p * DVec3::new(side, 1.0, 1.0)));
        let ([a, b], [c, d], [e, f], [g, h], [i, j], [k, l]) = (two(8, SHOULDER), two(8, HIP), two(0, ELBOW), two(0, HAND), two(4, KNEE), two(4, SOLE));
        [self.bones[8].transform_point3(NECK), a, b, c, d, e, f, g, h, i, j, k, l, self.head.transform_point3(CROWN)]
    }

    /// Puts the rider where these joints are, wherever the bike is.
    pub fn hang(&mut self, j: &[DVec3; JOINTS]) {
        let (high, low) = ((j[1] + j[2]) / 2.0, (j[3] + j[4]) / 2.0);
        let upright = |up: DVec3, right: DVec3, at: DVec3, point: DVec3| {
            let up = up.normalize_or(DVec3::Y);
            let x = (right - up * right.dot(up)).normalize_or(up.any_orthonormal_vector());
            let turn = DMat3::from_cols(x, up, x.cross(up));
            DAffine3 { matrix3: turn, translation: at - turn * point }
        };
        let right = j[2] - j[1] + j[4] - j[3];
        let torso = upright(high - low, right, high, SHOULDER * DVec3::new(0.0, 1.0, 1.0));
        self.bones[8] = torso;
        for (k, side) in [-1.0, 1.0].into_iter().enumerate() {
            let m = |p: DVec3| p * DVec3::new(side, 1.0, 1.0);
            let mut limb = |bones: (usize, usize), (a, b, c): (DVec3, DVec3, DVec3), (joint, end): (DVec3, DVec3), usual: DVec3| {
                let from = torso.transform_point3(m(a));
                let h = hinge(from, joint, end, torso.matrix3 * usual);
                self.bones[bones.0 + k] = moved((m(a), m(b), usual), (from, joint, h));
                self.bones[bones.1 + k] = moved((m(b), m(c), usual), (joint, end, h));
            };
            limb((2, 0), (SHOULDER, ELBOW, HAND), (j[5 + k], j[7 + k]), DVec3::Y * side);
            limb((6, 4), (HIP, KNEE, SOLE), (j[9 + k], j[11 + k]), -DVec3::X);
        }
        self.head = upright(j[13] - j[0], right, torso.transform_point3(NECK), DVec3::ZERO);
        self.eye = self.head.transform_point3(DVec3::new(0.0, 0.42, -0.42));
    }
}

#[cfg(test)]
#[path = "tests/pose.rs"]
mod tests;
