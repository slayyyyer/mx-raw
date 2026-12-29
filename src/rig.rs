//! The skeleton of the game's own rider. It follows the joints of the pose, which the ride and the falls know, but has a
//! back that bends, wrists that turn about the grips and ankles that keep the boots level on the pegs.
//!
//! Every bone has its joint at nothing, x to the rider's right, and y along it: up in the body, down the limbs.
use std::f64::consts::PI;
use std::sync::OnceLock;

use glam::{DAffine3, DMat3, DQuat, DVec3};

use crate::bike::{Bike, Setup};
use crate::config::Config;
use crate::demo::State;
use crate::pose::{bend, Limbs, Pose, FRAME, GRIP, PEG, UPPER};

pub const HIPS: usize = 0;
pub const WAIST: usize = 1;
pub const CHEST: usize = 2;
pub const NECK: usize = 3;
pub const HEAD: usize = 4;
pub const ARM: usize = 5; // from here on left before right
pub const FOREARM: usize = 7;
pub const HAND: usize = 9;
pub const THIGH: usize = 11;
pub const SHIN: usize = 13;
pub const FOOT: usize = 15;
pub const BONES: usize = 17;

pub const UPPER_ARM: f64 = 0.96;
pub const LOWER_ARM: f64 = 0.88;
pub const PALM: f64 = 0.27; // from the wrist to the middle of what is held
pub const UPPER_LEG: f64 = 1.42;
pub const LOWER_LEG: f64 = 1.36;
pub const ANKLE: DVec3 = DVec3::new(0.0, 0.31, 0.17); // from where the sole stands on the peg, along the boot
pub const SEAT: f64 = 1.6; // how high the hips are above the middle of the bike when sitting

/// Whose body it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Who {
    Man,
    Woman,
}

impl Who {
    /// How far shoulders and hips are from the middle.
    fn wide(self) -> (f64, f64) {
        match self { Who::Man => (0.57, 0.29), Who::Woman => (0.49, 0.30) }
    }
}

fn smooth(x: f64) -> f64 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// A bone at a place, along `y`, with its x as near to `x` as that lets it.
fn bone(at: DVec3, y: DVec3, x: DVec3) -> DAffine3 {
    let y = y.normalize_or(DVec3::Y);
    let x = (x - y * x.dot(y)).normalize_or(y.any_orthonormal_vector());
    DAffine3 { matrix3: DMat3::from_cols(x, y, x.cross(y)), translation: at }
}

fn mix(a: DMat3, b: DMat3, much: f64) -> DMat3 {
    DMat3::from_quat(DQuat::from_mat3(&a).slerp(DQuat::from_mat3(&b), much).normalize())
}

/// Where every bone is.
pub fn joints(p: &Pose, who: Who) -> [DAffine3; BONES] {
    let (wide, hips) = who.wide();
    let j = p.joints();
    let (bike, bars) = (p.parts[FRAME], p.parts[UPPER]);
    let sided = |v: DVec3, k: usize| v * DVec3::new([-1.0, 1.0][k], 1.0, 1.0);
    let grips = [0, 1].map(|k| bars.transform_point3(sided(GRIP, k)));
    let pegs = [0, 1].map(|k| bike.transform_point3(sided(PEG, k)));
    // how much each still holds on
    let holds = [0, 1].map(|k| 1.0 - smooth((j[7 + k].distance(grips[k]) - 0.12) / 0.4));
    let stands = [0, 1].map(|k| 1.0 - smooth((j[11 + k].distance(pegs[k]) - 0.1) / 0.6));
    let on = holds.into_iter().chain(stands).fold(0.0, f64::max);

    let body = p.bones[8].matrix3;
    let high = (j[1] + j[2]) / 2.0;
    let up = bike.matrix3.y_axis;
    let mut low = (j[3] + j[4]) / 2.0 + body.y_axis * 0.22 + up * 0.1 * on;
    // the seat carries whoever sits on it
    let above = (low - bike.translation).dot(up) - SEAT;
    let soft = 0.12;
    low += up * on * (((above * above + soft * soft).sqrt() - above) / 2.0);

    let mean = (high - low).normalize_or(body.y_axis);
    let right = (body.x_axis - mean * body.x_axis.dot(mean)).normalize_or(mean.any_orthonormal_vector());
    // the shorter the way from hips to shoulders, the rounder the back
    let round = 0.24 + 0.5 * smooth((1.7 - high.distance(low)) / 0.5);
    let bowed = |a: f64| DQuat::from_axis_angle(right, a) * mean;
    let (first, last) = (bowed(round * 0.9), bowed(-round));
    let long = high.distance(low);
    let spine = |s: f64| {
        let (a, b) = (s * s * (3.0 - 2.0 * s), s * (1.0 - s));
        let at = low.lerp(high, a) + (first * (1.0 - s) - last * s) * b * long;
        (at, first.lerp(last, s))
    };
    let along = |s: f64| { let (at, y) = spine(s); bone(at, y, right) };
    let chest = along(0.72);
    let (up_chest, front) = (last, last.cross(right).normalize());
    let front = if front.dot(-body.z_axis) < 0.0 { -front } else { front };
    let base = high + up_chest * 0.15 + front * 0.03;
    let look = p.head.matrix3;
    let head = DAffine3 { matrix3: look, translation: base + look.y_axis * 0.08 - look.z_axis * 0.07 };
    let neck = bone(base, head.transform_point3(DVec3::new(0.0, 0.3, 0.05)) - base, right + look.x_axis);

    let mut out = [DAffine3::IDENTITY; BONES];
    (out[HIPS], out[WAIST], out[CHEST], out[NECK], out[HEAD]) = (along(0.0), along(0.4), chest, neck, head);
    for k in 0..2 {
        let side = [-1.0, 1.0][k];
        let (elbow, hand) = (j[5 + k], j[7 + k]);
        let shoulder = high + right * side * wide;
        let axis = (bars.matrix3 * sided(DVec3::new(0.98, 0.02, 0.19), k)).normalize() * side; // of the grip, to the right
        let flat = |v: DVec3| (v - axis * v.dot(axis)).normalize_or(axis.any_orthonormal_vector());
        // the wrist is behind and above the grip, more toward where the arm comes from
        let back = flat(flat(bars.matrix3 * DVec3::new(0.0, 0.42, 0.9)) + 0.55 * flat(shoulder + up * 0.1 - grips[k]));
        let wrist = hand.lerp(grips[k] + back * PALM, holds[k]);
        let (elbow, wrist, h) = bend(shoulder, wrist, (UPPER_ARM, LOWER_ARM), elbow - (shoulder + hand) / 2.0 - up * 0.5);
        out[ARM + k] = bone(shoulder, elbow - shoulder, h * -side);
        out[FOREARM + k] = bone(elbow, wrist - elbow, h * -side);
        let free = bone(wrist, wrist - elbow, h * -side).matrix3;
        let held = bone(wrist, grips[k] - wrist, axis).matrix3;
        out[HAND + k] = DAffine3 { matrix3: mix(free, held, holds[k]), translation: wrist };

        let (knee, sole) = (j[9 + k], j[11 + k]);
        let hip = low + right * side * hips;
        let shin = (knee - sole).normalize_or(up);
        let free = bone(sole, shin, right).matrix3;
        let level = bike.matrix3 * DMat3::from_quat(DQuat::from_rotation_y(-side * 0.12) * DQuat::from_rotation_x(0.05));
        let boot = mix(free, level, stands[k]);
        let (knee, ankle, h) = bend(hip, sole + boot * ANKLE, (UPPER_LEG, LOWER_LEG), knee - (hip + sole) / 2.0 + right.cross((sole - hip).normalize_or(-up)) * 0.3);
        out[THIGH + k] = bone(hip, knee - hip, -h);
        out[SHIN + k] = bone(knee, ankle - knee, -h);
        out[FOOT + k] = DAffine3 { matrix3: boot, translation: ankle };
    }
    out
}

/// How the figure is made: a little off the seat of a bike that stands level at nothing.
pub fn rest_pose() -> Pose {
    let s = State { at: DVec3::ZERO, turn: DQuat::IDENTITY, bars: 0.0, fork: 0.3, shock: 0.3, rider: DVec3::new(0.0, 2.25, 0.45), ..Bike::new("crf450", Setup::of(&Config::default())).state() };
    Pose::of(&s, &Limbs::default(), 30.0, &|_, _| -PI)
}

pub fn rest(who: Who) -> &'static [DAffine3; BONES] {
    static REST: [OnceLock<[DAffine3; BONES]>; 2] = [const { OnceLock::new() }; 2];
    REST[who as usize].get_or_init(|| joints(&rest_pose(), who))
}

/// What brings each part of the figure from where it was made to where it is.
pub fn moves(p: &Pose, who: Who) -> [DAffine3; BONES] {
    let now = joints(p, who);
    std::array::from_fn(|k| now[k] * rest(who)[k].inverse())
}

#[cfg(test)]
#[path = "tests/rig.rs"]
mod tests;
