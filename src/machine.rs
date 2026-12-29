//! The game's own bike, built where the simulator's parts move: its wheels, pegs, grips and seat are where the rider and
//! the ground expect them. Every part is about the point it is drawn about in `pose`, in feet, with z to the rear.
use std::sync::OnceLock;

use glam::{Affine3A, Quat, Vec2, Vec3};
use rayon::prelude::*;

use crate::bike::LONG;
use crate::build::{place, through, Build, Mark, Shade, PLAIN};
use crate::figure::Point;
use crate::pose::{Pose, ARM, FRAME, FRONT, GRIP, LOWER, PEG, REAR, UPPER};
use crate::rig::rest_pose;

// what it is made of
pub const MAIN: u8 = 0; // coloured plastic
pub const DARK: u8 = 1; // dark plastic
pub const WHITE: u8 = 2; // behind the numbers
pub const ALLOY: u8 = 3; // frame and swingarm
pub const CAST: u8 = 4; // engine cases
pub const STEEL: u8 = 5;
pub const BLACK: u8 = 6; // painted metal
pub const RUBBER: u8 = 7;
pub const SEAT: u8 = 8;
pub const BRIGHT: u8 = 9; // coloured metal
pub const PIPE: u8 = 10; // the exhaust, where it is hot
pub const COVER: u8 = 11; // dark magnesium
pub const STUFFS: usize = 12;

pub const WHEELS: [f32; 2] = [1.16, 1.08]; // how far out the knobs reach

pub struct Part {
    pub part: usize, // as in `pose`
    pub points: Vec<Point>,
    pub index: Vec<u32>,
}

fn v(x: f32, y: f32, z: f32) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The same with a sharp line through the middle of every row, and across it at some of them.
fn creased(rows: &[&[[f32; 3]]], at: &[usize]) -> Vec<Vec<Vec3>> {
    let mut out = vec![];
    for (k, row) in net(rows).into_iter().enumerate() {
        let mut row = row;
        let middle = row.len() / 2;
        row.insert(middle, row[middle]);
        if at.contains(&k) { out.push(row.clone()); }
        out.push(row);
    }
    out
}

/// A shape with its corners rounded.
fn smooth(some: &[[f32; 2]], n: usize) -> Vec<[f32; 2]> {
    let k = some.len();
    let round: Vec<Vec2> = (0..k + 4).map(|i| Vec2::from_array(some[(i + k - 2) % k])).collect();
    through(&round, n)[2 * n..(k + 2) * n].iter().map(|p| p.to_array()).collect()
}

/// The inside of a panel, which nobody painted.
const INSIDE: ([f32; 3], [f32; 2], f32) = ([1.0, 9.0, 1.0], [-9.0; 2], 0.0);

fn net(rows: &[&[[f32; 3]]]) -> Vec<Vec<Vec3>> {
    rows.iter().map(|r| r.iter().map(|p| Vec3::from_array(*p)).collect()).collect()
}

/// Across the bike, for what is turned about a line from side to side.
fn across(x: f32, y: f32, z: f32) -> Affine3A {
    place(v(x, y, z), Vec3::X, Vec3::Z)
}

fn bolt(b: &mut Build, at: Vec3, way: Vec3, r: f32) {
    b.turned(STEEL, place(at, way, Vec3::Z), &[[-0.01, r], [r * 0.7, r], [r, r * 0.75], [r, r * 0.5], [r * 0.5, r * 0.45]], 6);
}

/// A hose or a cable.
fn cable(b: &mut Build, line: &[[f32; 3]], r: f32) {
    b.pipe(RUBBER, line, r, 6, 6);
}

fn seat(b: &mut Build) {
    // how high its middle is, half its width at the top, how low it goes and how wide it is there
    let some = [(-0.60f32, 1.515f32, 0.115f32, 1.30f32, 0.17f32), (-0.35, 1.462, 0.14, 1.17, 0.22), (0.0, 1.345, 0.155, 1.06, 0.255), (0.4, 1.255, 0.175, 1.0, 0.275), (0.9, 1.225, 0.20, 0.97, 0.29), (1.4, 1.27, 0.215, 1.02, 0.29),
        (1.85, 1.345, 0.205, 1.14, 0.265), (2.08, 1.385, 0.15, 1.28, 0.20)];
    let rows: Vec<Vec<Vec3>> = some.iter().map(|(z, y, w, low, wide)| {
        let d = y - low;
        vec![v(-wide, *low, *z), v(-(w + wide) * 0.52, low + d * 0.55, *z), v(-w * 0.93, y - 0.045, *z), v(-w * 0.55, y - 0.006, *z), v(0.0, *y, *z), v(w * 0.55, y - 0.006, *z), v(w * 0.93, y - 0.045, *z), v((w + wide) * 0.52, low + d * 0.55, *z), v(*wide, *low, *z)]
    }).collect();
    // ribs across it that hold the rider, and a stripe along the sides
    let mark = |p: Vec3, _: Vec3| {
        let rib = 0.012 - ((p.z / 0.15).fract().abs() - 0.5).abs() * 0.15;
        ([rib.min(p.z - 0.15).min(1.75 - p.z), 9.0, 1.0], [-9.0; 2], 0.0)
    };
    b.pressed(SEAT, &rows, (12, 4), 0.03, Some(&mark));
}

/// Side plastics, on the right.
fn plastics(b: &mut Build) {
    // the shroud, from the radiator back to the seat; the letters go along it
    let shroud: Mark = &|p, o| {
        if o.x < -0.2 { return INSIDE; }
        let (y, z) = (p.y, p.z);
        // a dark blade below the crease, a thin line along it, and the letters above
        let up = y - 0.93 - 0.075 * (z + 0.85);
        let (u, w) = (0.5 - (z + 0.62) / 0.80, 0.5 - (up - 0.13) / 0.27);
        ([-0.055 - up, up + 0.018, z + 1.08], [u, w], 1.0)
    };
    b.pressed(MAIN, &creased(&[
        &[[0.50, 0.68, -1.13], [0.57, 0.81, -1.17], [0.605, 0.94, -1.20], [0.545, 1.14, -1.20], [0.43, 1.31, -1.17]],
        &[[0.45, 0.34, -0.76], [0.56, 0.62, -0.84], [0.63, 0.91, -0.90], [0.50, 1.17, -0.93], [0.33, 1.405, -0.93]],
        &[[0.425, 0.60, -0.37], [0.495, 0.78, -0.41], [0.535, 0.965, -0.45], [0.42, 1.18, -0.49], [0.25, 1.40, -0.53]],
        &[[0.35, 0.86, 0.03], [0.385, 0.94, 0.02], [0.40, 1.03, 0.01], [0.345, 1.14, -0.01], [0.255, 1.275, -0.04]],
        &[[0.31, 1.0, 0.46], [0.322, 1.03, 0.46], [0.325, 1.06, 0.46], [0.312, 1.09, 0.46], [0.292, 1.125, 0.46]],
    ], &[1]), (8, 7), 0.022, Some(shroud));
    // a dark scoop inside its front edge
    b.pressed(DARK, &net(&[
        &[[0.41, 0.42, -0.95], [0.50, 0.70, -1.07], [0.52, 0.95, -1.13], [0.44, 1.24, -1.13]],
        &[[0.345, 0.45, -0.83], [0.37, 0.70, -0.88], [0.37, 0.95, -0.90], [0.34, 1.22, -0.90]],
    ]), (4, 5), 0.02, None);
    for k in 0..7 {
        let y = 0.50 + k as f32 * 0.105;
        b.brick(DARK, place(v(0.43, y, -0.96 - 0.02 * (3.0 - (k as f32 - 3.0).abs())), v(0.0, 1.0, 0.55), Vec3::Z), v(0.085, 0.007, 0.05), 0.003);
    }
    b.pressed(DARK, &net(&[
        &[[0.41, 0.42, -0.80], [0.45, 0.52, -0.84], [0.45, 0.70, -0.88]],
        &[[0.375, 0.24, -0.62], [0.42, 0.42, -0.62], [0.44, 0.66, -0.62]],
        &[[0.37, 0.50, -0.28], [0.40, 0.62, -0.30], [0.42, 0.76, -0.32]],
    ]), (5, 5), 0.02, None);
    // the side panel, with the number
    let plate: Mark = &|p, o| {
        if o.x < -0.2 { return INSIDE; }
        let edge = (0.98 - p.z) * 0.8 + (p.y - 0.62) * 0.42;
        let tail = (p.z - 1.93) * 0.8 - (p.y - 0.95) * 0.35;
        ([edge.max(tail), edge + 0.045, 1.0], [0.5 - (p.z - 1.44) / 0.62, 0.5 - (p.y - 0.70 - 0.22 * (p.z - 1.44)) / 0.52], -1.0)
    };
    b.pressed(WHITE, &creased(&[
        &[[0.31, 0.40, 0.80], [0.345, 0.53, 0.77], [0.36, 0.66, 0.745], [0.345, 0.82, 0.715], [0.315, 0.96, 0.69]],
        &[[0.37, 0.34, 1.16], [0.405, 0.51, 1.15], [0.425, 0.68, 1.14], [0.385, 0.85, 1.13], [0.325, 0.985, 1.12]],
        &[[0.385, 0.56, 1.60], [0.415, 0.69, 1.60], [0.43, 0.82, 1.60], [0.385, 0.95, 1.60], [0.315, 1.06, 1.60]],
        &[[0.36, 0.83, 2.06], [0.38, 0.92, 2.08], [0.39, 1.01, 2.09], [0.35, 1.10, 2.10], [0.285, 1.20, 2.11]],
        &[[0.31, 1.10, 2.46], [0.315, 1.15, 2.49], [0.315, 1.20, 2.52], [0.30, 1.26, 2.54], [0.265, 1.34, 2.56]],
    ], &[1]), (7, 6), 0.02, Some(plate));
    // the box for the air behind the engine
    b.pressed(DARK, &net(&[
        &[[0.24, 0.42, 0.28], [0.27, 0.70, 0.24], [0.27, 1.02, 0.20]],
        &[[0.28, 0.36, 0.60], [0.31, 0.68, 0.56], [0.29, 1.0, 0.54]],
        &[[0.285, 0.40, 0.90], [0.315, 0.68, 0.90], [0.29, 0.98, 0.90]],
    ]), (4, 5), 0.02, None);
}

fn rear_fender(b: &mut Build) {
    let some = [(1.85f32, 1.31f32, 0.265f32, 0.14f32), (2.2, 1.375, 0.27, 0.13), (2.6, 1.425, 0.262, 0.105), (3.0, 1.462, 0.235, 0.08), (3.28, 1.475, 0.195, 0.055), (3.42, 1.474, 0.14, 0.028), (3.485, 1.468, 0.08, 0.012), (3.51, 1.464, 0.03, 0.004)];
    let rows: Vec<Vec<Vec3>> = some.iter().map(|(z, y, w, lip)| vec![v(-w, y - lip, *z), v(-w * 0.94, y - 0.03, *z), v(-w * 0.62, y + 0.004, *z), v(0.0, y + 0.012, *z), v(w * 0.62, y + 0.004, *z), v(w * 0.94, y - 0.03, *z), v(*w, y - lip, *z)]).collect();
    let mark: Mark = &|p, o| if o.y < 0.2 { PLAIN } else { ([(2.5 + p.x.abs() * 1.3 - p.z) * 0.6, (2.60 + p.x.abs() * 1.3 - p.z) * 0.6, 1.0], [-9.0; 2], 0.0) };
    b.pressed(MAIN, &rows, (7, 4), 0.02, Some(mark));
}

fn frame(b: &mut Build) {
    // the line the bars turn about
    let column = v(0.0, 0.882, 0.471);
    let head = v(0.0, 0.913, -1.40);
    b.turned(ALLOY, place(head, column, Vec3::Z), &[[0.38, 0.085], [0.42, 0.098], [0.50, 0.092], [0.62, 0.092], [0.70, 0.098], [0.74, 0.085]], 24);
    // two beams from there down to the swingarm, and a cradle under the engine
    b.both(|b| {
        b.beam(ALLOY, &[(v(0.055, 1.36, -1.13), [0.045, 0.13]), (v(0.17, 1.30, -0.92), [0.042, 0.13]), (v(0.262, 1.12, -0.52), [0.04, 0.115]), (v(0.295, 0.88, -0.08), [0.04, 0.10]), (v(0.30, 0.56, 0.28), [0.04, 0.10]), (v(0.30, 0.18, 0.50), [0.042, 0.115]),
            (v(0.29, -0.20, 0.56), [0.045, 0.14]), (v(0.26, -0.50, 0.50), [0.04, 0.10])], v(0.0, 0.6, 0.8), 5.0, (7, 20), None);
        b.beam(ALLOY, &[(v(0.035, 0.80, -0.95), [0.045, 0.05]), (v(0.045, 0.48, -0.82), [0.042, 0.045]), (v(0.075, 0.10, -0.72), [0.038, 0.042]), (v(0.15, -0.28, -0.70), [0.036, 0.04]), (v(0.205, -0.56, -0.60), [0.034, 0.036]), (v(0.205, -0.68, -0.34), [0.034, 0.034]), (v(0.205, -0.68, 0.10), [0.034, 0.034]), (v(0.245, -0.62, 0.36), [0.036, 0.04]), (v(0.262, -0.50, 0.52), [0.036, 0.04])],
            Vec3::X, 4.0, (6, 14), None);
        // what the seat is on
        b.beam(ALLOY, &[(v(0.27, 0.92, 0.10), [0.024, 0.04]), (v(0.25, 0.99, 0.70), [0.022, 0.034]), (v(0.26, 1.10, 1.45), [0.022, 0.034]), (v(0.238, 1.275, 2.20), [0.016, 0.03])], Vec3::Y, 4.0, (5, 12), None);
        b.beam(ALLOY, &[(v(0.29, 0.30, 0.52), [0.022, 0.03]), (v(0.285, 0.68, 1.15), [0.022, 0.03]), (v(0.255, 1.12, 1.95), [0.02, 0.028])], Vec3::Y, 4.0, (5, 12), None);
        // plates that hold the engine
        b.plate(ALLOY, across(0.215, 0.47, -0.52), &[[0.17, -0.07], [0.05, 0.12], [-0.13, 0.08], [-0.17, -0.02], [0.0, -0.10]], 0.012, 0.004, None);
        for (y, z) in [(0.60, -0.56), (0.34, -0.47)] { bolt(b, v(0.226, y, z), Vec3::X, 0.024); }
        bolt(b, v(0.34, -0.245, 0.545), Vec3::X, 0.055);
        bolt(b, v(0.335, 0.30, 0.47), Vec3::X, 0.024);
        bolt(b, v(0.30, -0.49, 0.50), Vec3::X, 0.026);
        // the pegs, with teeth
        let peg = PEG.as_vec3();
        b.brick(STEEL, place(v(0.35, peg.y - 0.06, peg.z), Vec3::Y, Vec3::Z), v(0.05, 0.045, 0.045), 0.012);
        for s in [-1.0, 1.0] { b.brick(STEEL, place(v(0.525, peg.y - 0.035, peg.z + 0.068 * s), Vec3::Y, Vec3::Z), v(0.145, 0.028, 0.008), 0.003); }
        for k in 0..5 { b.brick(STEEL, place(v(0.40 + 0.065 * k as f32, peg.y - 0.035, peg.z), Vec3::Y, Vec3::Z), v(0.006, 0.026, 0.068), 0.002); }
        for k in 0..5 { for s in [-1.0, 1.0] { b.turned(STEEL, place(v(0.415 + 0.055 * k as f32, peg.y - 0.012, peg.z + 0.068 * s), Vec3::Y, Vec3::Z), &[[0.0, 0.012], [0.014, 0.004]], 5); } }
        // the radiator, its tanks and hoses
        b.brick(COVER, place(v(0.345, 0.80, -0.78), Vec3::Y, Vec3::Z), v(0.09, 0.31, 0.045), 0.008);
        for k in 0..15 { b.brick(STEEL, place(v(0.345, 0.53 + 0.038 * k as f32, -0.78), Vec3::Y, Vec3::Z), v(0.086, 0.0035, 0.05), 0.001); }
        for y in [0.49, 1.09] { b.brick(ALLOY, place(v(0.345, y, -0.78), Vec3::Y, Vec3::Z), v(0.097, 0.04, 0.055), 0.014); }
        b.pipe(RUBBER, &[[0.33, 0.50, -0.74], [0.30, 0.36, -0.66], [0.245, 0.10, -0.52], [0.235, -0.08, -0.36], [0.225, -0.16, -0.26]], 0.034, 5, 10);
    });
    // tank and its cap
    let tank = [(-1.06f32, 1.40f32, 0.09f32, 1.0f32, 0.15f32), (-0.90, 1.475, 0.15, 0.95, 0.22), (-0.62, 1.485, 0.18, 0.95, 0.25), (-0.40, 1.44, 0.17, 0.95, 0.26), (-0.15, 1.34, 0.15, 0.95, 0.25)];
    let rows: Vec<Vec<Vec3>> = tank.iter().map(|(z, y, w, low, wide)| vec![v(-wide, *low, *z), v(-(w + wide) * 0.55, (y + low) / 2.0, *z), v(-w, y - 0.06, *z), v(0.0, *y, *z), v(*w, y - 0.06, *z), v((w + wide) * 0.55, (y + low) / 2.0, *z), v(*wide, *low, *z)]).collect();
    b.pressed(DARK, &rows, (6, 5), 0.03, None);
    b.turned(BRIGHT, place(v(0.0, 1.465, -0.80), v(0.0, 1.0, -0.05), Vec3::Z), &[[0.0, 0.10], [0.035, 0.10], [0.05, 0.085], [0.052, 0.03], [0.075, 0.022]], 14);
    cable(b, &[[0.0, 1.53, -0.80], [0.0, 1.66, -0.92], [0.0, 1.66, -1.08], [0.0, 1.60, -1.10]], 0.011);
    // the shock and its spring
    let (low, high) = (v(0.0, -0.36, 0.66), v(0.0, 0.62, 0.60));
    b.rod(COVER, low, high, 0.045, 14);
    b.rod(BRIGHT, low.lerp(high, 0.72), high, 0.085, 18);
    let turns = 7.0;
    let line: Vec<[f32; 3]> = (0..=(turns * 10.0) as usize).map(|k| { let t = k as f32 / (turns * 10.0); let a = t * turns * std::f32::consts::TAU; (low.lerp(high, 0.12 + 0.6 * t) + v(a.cos(), 0.0, a.sin()) * 0.105).to_array() }).collect();
    b.pipe(MAIN, &line, 0.02, 2, 8);
    b.rod(BRIGHT, v(0.16, 0.45, 0.68), v(0.16, 0.72, 0.64), 0.05, 14);
}

fn engine(b: &mut Build) {
    let case = [[-0.60, -0.42], [-0.62, 0.0], [-0.56, 0.34], [-0.36, 0.52], [-0.06, 0.47], [0.08, 0.28], [0.12, 0.02], [0.10, -0.24], [-0.08, -0.47], [-0.36, -0.54]];
    // a shape is given as up and back, and a plate that lies across has its x down and its z ahead
    let side = |some: &[[f32; 2]]| some.iter().map(|[y, z]| { let q = across(0.0, 0.0, 0.0).inverse().transform_vector3(v(0.0, *y, *z)); [q.x, q.z] }).collect::<Vec<_>>();
    b.plate(CAST, across(0.0, 0.0, 0.0), &side(&smooth(&case, 4)), 0.185, 0.03, None);
    b.plate(COVER, across(0.0, 0.0, 0.0), &side(&smooth(&case.map(|[y, z]| [(y + 0.25) * 0.93 - 0.25, z * 0.94]), 4)), 0.215, 0.02, None);
    // seams, the gears behind and the motor that starts it
    b.plate(STEEL, across(0.0, 0.0, 0.0), &side(&smooth(&case, 4)), 0.006, 0.002, None);
    b.beam(CAST, &[(v(-0.17, 0.0, 0.34), [0.12, 0.13]), (v(0.0, 0.02, 0.35), [0.13, 0.15]), (v(0.17, 0.0, 0.34), [0.12, 0.13])], Vec3::Y, 3.0, (4, 18), None);
    b.turned(COVER, across(-0.17, 0.19, 0.20), &[[0.0, 0.07], [0.02, 0.085], [0.26, 0.085], [0.28, 0.07]], 20);
    for (k, z) in [-0.34f32, -0.08, 0.36].into_iter().enumerate() { b.beam(CAST, &[(v(0.205, -0.50 + 0.03 * k as f32, z), [0.012, 0.014]), (v(0.215, -0.25, z * 0.8), [0.014, 0.016]), (v(0.205, 0.02, z * 0.7), [0.012, 0.014])], Vec3::Z, 3.0, (3, 8), None); }
    let round = |b: &mut Build, at: Vec3, r: f32, out: f32, stuff: u8| b.turned(stuff, place(at, Vec3::X * at.x.signum(), Vec3::Z), &[[-0.05, r * 1.04], [out * 0.45, r * 1.04], [out * 0.5, r], [out * 0.85, r * 0.97], [out, r * 0.88], [out, r * 0.62], [out * 0.92, r * 0.58], [out * 0.92, r * 0.1]], 36);
    let ring = |b: &mut Build, at: Vec3, r: f32, n: usize| for k in 0..n { let a = k as f32 / n as f32 * std::f32::consts::TAU + 0.3; bolt(b, at + v(0.0, a.cos(), a.sin()) * r, Vec3::X * at.x.signum(), 0.017); };
    // clutch and pump on the right, the generator and the chain's cover on the left
    round(b, v(0.215, -0.26, 0.20), 0.225, 0.115, COVER);
    ring(b, v(0.265, -0.26, 0.20), 0.232, 8);
    round(b, v(0.215, -0.20, -0.22), 0.125, 0.10, CAST);
    ring(b, v(0.25, -0.20, -0.22), 0.13, 5);
    round(b, v(-0.215, -0.27, -0.12), 0.205, 0.10, COVER);
    ring(b, v(-0.26, -0.27, -0.12), 0.212, 7);
    b.pressed(DARK, &net(&[&[[-0.27, -0.06, 0.22], [-0.29, 0.0, 0.38], [-0.27, -0.07, 0.53]], &[[-0.30, -0.18, 0.18], [-0.32, -0.19, 0.38], [-0.30, -0.19, 0.55]], &[[-0.27, -0.33, 0.24], [-0.29, -0.37, 0.38], [-0.27, -0.33, 0.52]]]), (4, 5), 0.02, None);
    // cylinder and head lean ahead a little
    let up = v(0.0, 1.0, -0.13);
    let at = |h: f32| place(v(0.0, 0.0, -0.13) + up.normalize() * h, up, Vec3::Z);
    b.brick(CAST, at(0.19), v(0.165, 0.14, 0.18), 0.03);
    for k in 0..4 { b.brick(CAST, at(0.13 + 0.05 * k as f32), v(0.178, 0.009, 0.193), 0.004); }
    b.plate(CAST, at(0.42), &smooth(&[[0.185, 0.14], [0.13, 0.205], [-0.13, 0.205], [-0.185, 0.14], [-0.185, -0.14], [-0.13, -0.205], [0.13, -0.205], [0.185, -0.14]], 2), 0.10, 0.022, None);
    b.plate(COVER, at(0.585), &smooth(&[[0.17, 0.12], [0.12, 0.19], [-0.12, 0.19], [-0.17, 0.12], [-0.17, -0.12], [-0.12, -0.19], [0.12, -0.19], [0.17, -0.12]], 2), 0.075, 0.032, None);
    b.brick(COVER, at(0.655), v(0.11, 0.022, 0.12), 0.015);
    b.both(|b| for z in [-0.13, 0.13] { let p = at(0.62).transform_point3(v(0.135, 0.02, z)); bolt(b, p, up, 0.02); });
    b.turned(STEEL, place(v(0.17, 0.32, -0.16), Vec3::X, Vec3::Z), &[[0.0, 0.03], [0.05, 0.03], [0.06, 0.02], [0.10, 0.018]], 8);
    cable(b, &[[0.0, 0.62, -0.2], [0.06, 0.78, -0.24], [0.02, 0.95, -0.4]], 0.012);
    // the way in for the air
    b.turned(RUBBER, place(v(0.0, 0.52, 0.02), v(0.0, 0.12, 1.0), Vec3::Y), &[[0.0, 0.085], [0.06, 0.085], [0.07, 0.10], [0.10, 0.10], [0.11, 0.085], [0.32, 0.12]], 20);
    // the exhaust: out ahead, down the right side and back
    let pipe: Vec<(Vec3, [f32; 2])> = [([0.06, 0.42, -0.36], 0.056), ([0.15, 0.38, -0.53], 0.058), ([0.27, 0.20, -0.63], 0.06), ([0.345, 0.0, -0.55], 0.062), ([0.365, -0.03, -0.28], 0.065), ([0.375, 0.10, 0.10], 0.068), ([0.385, 0.23, 0.50], 0.07), ([0.38, 0.34, 0.95], 0.072), ([0.375, 0.47, 1.40], 0.073), ([0.375, 0.575, 1.72], 0.074)].map(|(p, r)| (Vec3::from_array(p), [r; 2])).to_vec();
    b.beam(PIPE, &pipe, Vec3::ZERO, 2.0, (8, 18), None);
    b.turned(STEEL, place(v(0.06, 0.42, -0.34), v(0.35, -0.1, -1.0), Vec3::Y), &[[0.0, 0.085], [0.025, 0.085]], 16);
    b.beam(BLACK, &[(v(0.44, 0.03, -0.15), [0.012, 0.055]), (v(0.455, 0.14, 0.12), [0.012, 0.07]), (v(0.455, 0.25, 0.38), [0.012, 0.05])], Vec3::Y, 3.0, (6, 14), None);
    b.beam(ALLOY, &[(v(0.375, 0.56, 1.66), [0.074, 0.074]), (v(0.38, 0.60, 1.77), [0.112, 0.125]), (v(0.40, 0.725, 2.15), [0.115, 0.136]), (v(0.42, 0.835, 2.49), [0.110, 0.125])], Vec3::Y, 2.6, (5, 24), Some(&|p, _| ([-1.0, p.z - 1.92, 1.0], [-9.0; 2], 0.0)));
    let end = place(v(0.42, 0.832, 2.48), v(0.04, 0.31, 1.0), Vec3::Y);
    b.turned(BLACK, end, &[[0.0, 0.118], [0.06, 0.112], [0.13, 0.075], [0.15, 0.055], [0.15, 0.042], [0.05, 0.040]], 24);
    // levers for the feet
    b.beam(ALLOY, &[(v(0.36, -0.40, 0.42), [0.016, 0.03]), (v(0.42, -0.42, 0.20), [0.014, 0.026]), (v(0.43, -0.40, -0.05), [0.012, 0.022]), (v(0.44, -0.34, -0.22), [0.014, 0.024])], Vec3::Y, 4.0, (5, 10), None);
    b.brick(STEEL, place(v(0.47, -0.325, -0.24), v(0.0, 1.0, 0.2), Vec3::Z), v(0.05, 0.014, 0.05), 0.005);
    b.beam(ALLOY, &[(v(-0.30, -0.36, 0.26), [0.014, 0.024]), (v(-0.38, -0.36, 0.10), [0.012, 0.02]), (v(-0.40, -0.31, -0.10), [0.012, 0.02])], Vec3::Y, 4.0, (5, 10), None);
    b.rod(STEEL, v(-0.39, -0.305, -0.11), v(-0.52, -0.305, -0.11), 0.024, 10);
    // what it slides over stones on
    b.pressed(DARK, &net(&[&[[-0.21, -0.40, -0.76], [0.0, -0.42, -0.79], [0.21, -0.40, -0.76]], &[[-0.27, -0.62, -0.63], [0.0, -0.66, -0.67], [0.27, -0.62, -0.63]], &[[-0.27, -0.72, -0.36], [0.0, -0.735, -0.36], [0.27, -0.72, -0.36]], &[[-0.27, -0.725, 0.08], [0.0, -0.735, 0.08], [0.27, -0.725, 0.08]], &[[-0.22, -0.66, 0.36], [0.0, -0.69, 0.40], [0.22, -0.66, 0.36]]]), (5, 6), 0.02, None);
}

/// Along the fork from the middle of what turns with the bars, ahead of it, and to the side.
fn fork(x: f32, along: f32, ahead: f32) -> Vec3 {
    let (s, c) = 27f32.to_radians().sin_cos();
    v(x, along * c + ahead * s, along * s - ahead * c)
}

const LEG: f32 = 0.315; // how far to the side each leg of the fork is
const LIES: [f32; 2] = [-0.02, 0.025]; // ahead of the middles of the upper and the lower part, so that they are in line

fn upper(b: &mut Build) {
    let way = fork(0.0, 1.0, 0.0);
    b.both(|b| {
        let on = |along: f32| place(fork(LEG, along, LIES[0]), way, Vec3::Z);
        b.turned(BLACK, on(0.0), &[[-0.80, 0.088], [-0.795, 0.102], [-0.70, 0.104], [-0.69, 0.097], [0.22, 0.099], [0.44, 0.102], [0.70, 0.099], [0.86, 0.097], [0.87, 0.085], [0.89, 0.085], [0.895, 0.05], [0.875, 0.045]], 28);
        b.turned(BRIGHT, on(0.862), &[[0.0, 0.088], [0.02, 0.088], [0.03, 0.075]], 24);
        b.turned(STEEL, on(0.89), &[[0.0, 0.035], [0.02, 0.035], [0.025, 0.02]], 6);
        // clamps round them
        for at in [0.31, 0.75] {
            b.turned(BLACK, on(at), &[[-0.075, 0.118], [-0.06, 0.13], [0.06, 0.13], [0.075, 0.118]], 24);
            for h in [-0.035, 0.035] { b.rod(STEEL, fork(LEG - 0.07, at + h, LIES[0] - 0.13), fork(LEG + 0.05, at + h, LIES[0] - 0.13), 0.016, 8); }
        }
        // grips, levers and what holds them
        let grip = GRIP.as_vec3();
        let along = v(0.98, 0.02, 0.19).normalize();
        let on = place(grip, along, Vec3::Y);
        let mut some = vec![[-0.265, 0.075], [-0.25, 0.082], [-0.235, 0.08], [-0.23, 0.052]];
        for k in 0..11 { let y = -0.215 + k as f32 * 0.04; some.extend([[y, 0.056], [y + 0.026, 0.056], [y + 0.028, 0.051], [y + 0.038, 0.051]]); }
        some.extend([[0.225, 0.066], [0.245, 0.066], [0.25, 0.05]]);
        b.turned(RUBBER, on, &some, 18);
        let perch = grip - along * 0.36;
        b.turned(BLACK, place(perch, along, Vec3::Y), &[[-0.045, 0.06], [-0.04, 0.068], [0.04, 0.068], [0.045, 0.06]], 16);
        b.beam(BLACK, &[(perch + v(0.0, 0.01, -0.05), [0.03, 0.026]), (perch + v(0.05, 0.005, -0.14), [0.026, 0.024])], Vec3::Y, 3.0, (3, 10), None);
        b.beam(ALLOY, &[(perch + v(0.03, 0.005, -0.14), [0.02, 0.012]), (perch + v(0.18, 0.0, -0.16), [0.017, 0.012]), (perch + v(0.36, -0.005, -0.145), [0.015, 0.012]), (perch + v(0.53, -0.005, -0.15), [0.014, 0.012]), (perch + v(0.56, -0.005, -0.155), [0.018, 0.016])], Vec3::Y, 2.6, (5, 10), None);
    });
    // the clamps from leg to leg, with the bars on top
    for (at, thick) in [(0.31f32, 0.062f32), (0.75, 0.05)] {
        let on = place(fork(0.0, at, -0.06), way, Vec3::Z);
        b.plate(BLACK, on, &[[0.33, -0.10], [0.33, 0.06], [0.16, 0.13], [-0.16, 0.13], [-0.33, 0.06], [-0.33, -0.10], [-0.14, -0.13], [0.14, -0.13]], thick, 0.014, None);
    }
    b.turned(STEEL, place(fork(0.0, 0.80, -0.135), way, Vec3::Z), &[[0.0, 0.05], [0.03, 0.05], [0.04, 0.035]], 6);
    b.turned(ALLOY, place(fork(0.0, 0.36, -0.135), way, Vec3::Z), &[[0.0, 0.06], [0.36, 0.06]], 16);
    let grip = GRIP.as_vec3();
    let along = v(0.98, 0.02, 0.19).normalize();
    let half: Vec<Vec3> = vec![v(0.0, 0.905, 0.43), v(0.18, 0.905, 0.43), v(0.33, 0.945, 0.455), v(0.50, 1.045, 0.54), v(0.66, 1.105, 0.635), grip - along * 0.30, grip, grip + along * 0.24];
    let line: Vec<(Vec3, [f32; 2])> = half.iter().skip(1).rev().map(|p| v(-p.x, p.y, p.z)).chain(half.iter().copied()).map(|p| (p, [0.046; 2])).collect();
    b.beam(BLACK, &line, Vec3::ZERO, 2.0, (5, 16), None);
    b.both(|b| {
        let to = v(0.13, 0.905, 0.43);
        b.brick(BRIGHT, place(to - way * 0.045, way, Vec3::Z), v(0.045, 0.085, 0.065), 0.014);
        for s in [-1.0, 1.0] { bolt(b, to + fork(0.0, 0.035, 0.048 * s), way, 0.015); }
    });
    // a pad on the bars
    b.beam(MAIN, &[(v(-0.21, 0.975, 0.43), [0.06, 0.035]), (v(-0.17, 0.985, 0.43), [0.085, 0.05]), (v(0.17, 0.985, 0.43), [0.085, 0.05]), (v(0.21, 0.975, 0.43), [0.06, 0.035])], Vec3::Y, 4.0, (5, 20), Some(&|p, _| ([p.x.abs() - 0.13, 9.0, 1.0], [-9.0; 2], 0.0)));
    // the plate with the number: how far along the fork, how far ahead at the middle and the sides, how wide
    let some = [(0.17f32, 0.25f32, 0.20f32, 0.12f32), (0.25, 0.30, 0.19, 0.22), (0.42, 0.325, 0.18, 0.345), (0.42, 0.325, 0.18, 0.345), (0.80, 0.30, 0.15, 0.375), (0.80, 0.30, 0.15, 0.375), (1.03, 0.235, 0.14, 0.26)];
    let rows: Vec<Vec<Vec3>> = some.iter().map(|(a, m, s, w)| vec![fork(-w, *a, *s), fork(-w * 0.66, *a, m - 0.012), fork(-w * 0.66, *a, m - 0.012), fork(0.0, *a, *m), fork(w * 0.66, *a, m - 0.012), fork(w * 0.66, *a, m - 0.012), fork(*w, *a, *s)]).collect();
    let plate: Mark = &|p, o| {
        if o.z > -0.2 { return PLAIN; }
        let along = p.dot(fork(0.0, 1.0, 0.0));
        ([(0.20 - along).max(along - 0.985 + p.x.abs() * 0.25), along - 0.235, 1.0], [0.5 - p.x / 0.64, 0.5 - (along - 0.60) / 0.58], -1.0)
    };
    b.pressed(WHITE, &rows, (6, 6), 0.022, Some(plate));
    // the front fender: how high it is at the middle, how wide, and how far down its lips go
    let some = [(-1.91f32, -0.085f32, 0.03f32, 0.004f32), (-1.875, -0.062, 0.09, 0.012), (-1.78, -0.005, 0.14, 0.024), (-1.62, 0.08, 0.185, 0.036), (-1.42, 0.165, 0.215, 0.05), (-1.08, 0.275, 0.25, 0.065), (-0.72, 0.358, 0.265, 0.085), (-0.38, 0.375, 0.24, 0.08), (-0.10, 0.31, 0.20, 0.05), (0.14, 0.198, 0.19, 0.035), (0.32, 0.06, 0.18, 0.03)];
    let rows: Vec<Vec<Vec3>> = some.iter().map(|(z, y, w, lip)| vec![v(-w, y - lip, *z), v(-w * 0.92, y - lip * 0.35, *z), v(-w * 0.5, *y, *z), v(0.0, y + 0.018, *z), v(w * 0.5, *y, *z), v(w * 0.92, y - lip * 0.35, *z), v(*w, y - lip, *z)]).collect();
    let mark: Mark = &|p, o| if o.y < 0.2 { PLAIN } else { ([(p.z + 0.62 - p.x.abs() * 1.4) * 0.6, (p.z + 0.72 - p.x.abs() * 1.4) * 0.6, 1.0], [-9.0; 2], 0.0) };
    b.pressed(MAIN, &rows, (6, 4), 0.02, Some(mark));
    // hoses and cables
    cable(b, &[[0.80, 1.13, 0.545], [0.72, 1.14, 0.46], [0.52, 1.08, 0.31], [0.30, 0.90, 0.18], [-0.05, 0.62, 0.02], [-0.30, 0.25, -0.02], [-0.40, -0.10, -0.12], [-0.43, -0.45, -0.28]], 0.013);
    cable(b, &[[-0.80, 1.13, 0.545], [-0.72, 1.12, 0.45], [-0.50, 1.0, 0.30], [-0.27, 0.78, 0.26], [-0.22, 0.52, 0.44], [-0.25, 0.30, 0.62], [-0.24, -0.05, 0.80]], 0.012);
    cable(b, &[[0.80, 1.09, 0.70], [0.62, 0.98, 0.50], [0.32, 0.76, 0.34], [0.22, 0.54, 0.46], [0.25, 0.32, 0.64], [0.24, -0.05, 0.82]], 0.012);
}

fn lower(b: &mut Build) {
    let way = fork(0.0, 1.0, 0.0);
    let axle = -0.872f32; // along the fork
    b.both(|b| {
        let on = place(fork(LEG, 0.0, LIES[1]), way, Vec3::Z);
        b.turned(STEEL, on, &[[axle + 0.20, 0.0785], [0.98, 0.0785]], 24);
        b.turned(BLACK, on, &[[axle - 0.10, 0.05], [axle - 0.09, 0.07], [axle + 0.12, 0.085], [axle + 0.24, 0.098], [axle + 0.30, 0.098], [axle + 0.315, 0.085]], 20);
        b.turned(BLACK, across(LEG - 0.06, fork(0.0, axle, 0.063).y, fork(0.0, axle, 0.063).z), &[[0.0, 0.088], [0.12, 0.088], [0.13, 0.078]], 20);
        bolt(b, fork(LEG + 0.07, axle, 0.063), Vec3::X, 0.045);
        // what keeps stones off the tubes
        let row = |a: f32, w: f32, m: f32| vec![fork(LEG - w * 0.8, a, m - 0.10), fork(LEG - w * 0.55, a, m - 0.02), fork(LEG + 0.01, a, m), fork(LEG + w * 0.75, a, m - 0.03), fork(LEG + w, a, m - 0.13)];
        let mark: Mark = &|p, o| { let a = p.dot(fork(0.0, 1.0, 0.0)); if o.z > 0.3 { PLAIN } else { ([a - 0.22, a - 0.16, 1.0], [-9.0; 2], 0.0) } };
        b.pressed(MAIN, &[row(axle - 0.13, 0.085, 0.13), row(axle + 0.10, 0.125, 0.165), row(axle + 0.55, 0.128, 0.16), row(0.12, 0.125, 0.158), row(0.36, 0.105, 0.155)], (7, 6), 0.018, Some(mark));
    });
    let at = fork(0.0, axle, 0.063);
    b.rod(STEEL, at - Vec3::X * 0.36, at + Vec3::X * 0.36, 0.04, 14);
    // the brake on the left
    let to = at + v(-0.225, 0.12, 0.40);
    b.brick(COVER, place(to, v(0.0, 1.0, 0.25), Vec3::Z), v(0.065, 0.13, 0.075), 0.03);
    b.brick(BLACK, place(to + v(-0.055, 0.0, -0.01), v(0.0, 1.0, 0.25), Vec3::Z), v(0.02, 0.09, 0.05), 0.012);
    b.beam(BLACK, &[(to + v(-0.02, 0.02, -0.05), [0.02, 0.05]), (fork(-LEG, axle + 0.28, LIES[1] - 0.09), [0.02, 0.045])], Vec3::Y, 4.0, (3, 10), None);
    cable(b, &[to.to_array().map(|x| x), [-0.42, -0.45, 0.02], [-0.45, -0.15, 0.02], [-0.44, 0.15, 0.0]], 0.013);
}

/// Where the swingarm turns, about its own point.
fn pivot() -> Vec3 {
    v(0.0, 0.2745, 0.9355 - 2.0 * 0.9355 * (LONG as f32 / 1.95))
}

fn swingarm(b: &mut Build) {
    let axle = v(0.0, -0.2745, 0.9355);
    b.both(|b| {
        b.beam(ALLOY, &[(pivot() + v(0.20, 0.0, -0.02), [0.05, 0.10]), (pivot() + v(0.25, -0.045, 0.22), [0.045, 0.105]), (v(0.30, 0.095, -0.36), [0.040, 0.105]), (v(0.31, -0.05, 0.15), [0.038, 0.088]), (v(0.31, -0.19, 0.62), [0.036, 0.072]), (axle + v(0.31, 0.0, 0.0), [0.036, 0.075]), (axle + v(0.31, -0.03, 0.14), [0.034, 0.06])], Vec3::Y, 5.0, (6, 20), None);
        b.brick(BRIGHT, place(axle + v(0.352, 0.0, 0.0), Vec3::X, v(0.0, -0.27, 0.93)), v(0.05, 0.012, 0.075), 0.006);
        b.turned(STEEL, across(0.36, axle.y, axle.z), &[[0.0, 0.052], [0.03, 0.052], [0.035, 0.035], [0.05, 0.035]], 6);
        b.rod(STEEL, axle + v(0.31, -0.03, 0.12), axle + v(0.31, -0.055, 0.21), 0.014, 8);
    });
    b.beam(ALLOY, &[(v(-0.27, 0.13, -0.50), [0.09, 0.08]), (v(0.0, 0.14, -0.48), [0.09, 0.075]), (v(0.27, 0.13, -0.50), [0.09, 0.08])], Vec3::Y, 5.0, (4, 18), None);
    b.rod(STEEL, pivot() - Vec3::X * 0.27, pivot() + Vec3::X * 0.27, 0.06, 16);
    b.rod(STEEL, axle - Vec3::X * 0.38, axle + Vec3::X * 0.38, 0.038, 14);
    // the chain, link by link, round both wheels it goes over
    let x = CHAIN;
    let (small, big) = (v(x, pivot().y + 0.01, pivot().z - 0.165), v(x, axle.y, axle.z));
    let (r, s) = (0.125f32, TEETH.1);
    let way = (big - small).normalize();
    let up = v(0.0, way.z, -way.y);
    let long = big.distance(small);
    let lean = ((s - r) / long).asin();
    let round = |c: Vec3, r: f32, a: f32| c + (way * a.sin() + up * a.cos()) * r;
    let mut line: Vec<Vec3> = vec![];
    for k in 0..=14 { line.push(round(big, s, -lean + k as f32 / 14.0 * (std::f32::consts::PI + 2.0 * lean))); }
    for k in 0..=6 { line.push(round(small, r, std::f32::consts::PI + lean + k as f32 / 6.0 * (std::f32::consts::PI - 2.0 * lean))); }
    line.push(line[0]);
    let far: Vec<f32> = line.windows(2).scan(0.0, |s, w| { *s += w[0].distance(w[1]); Some(*s) }).collect();
    let all = far[far.len() - 1];
    let get = |t: f32| { let k = far.partition_point(|f| *f < t).min(far.len() - 1); let from = if k == 0 { 0.0 } else { far[k - 1] }; line[k].lerp(line[k + 1], ((t - from) / (far[k] - from)).clamp(0.0, 1.0)) };
    let n = (all / 0.052).round() as usize;
    for k in 0..n {
        let (a, c) = (get(all * k as f32 / n as f32), get(all * ((k as f32 + 1.0) / n as f32).min(0.9999)));
        let wide = if k % 2 == 0 { 0.022 } else { 0.016 };
        b.brick(STEEL, place((a + c) / 2.0, c - a, Vec3::X), v(0.017, 0.033, wide), 0.005);
    }
    // it slides over this, and through that
    b.beam(DARK, &[(pivot() + v(x, 0.075, 0.04), [0.05, 0.014]), (pivot() + v(x, 0.045, 0.22), [0.05, 0.014]), (v(x, 0.16, -0.24), [0.026, 0.010])], Vec3::Y, 4.0, (4, 10), None);
    b.brick(DARK, place(v(x - 0.002, -0.315, 0.40), v(0.0, 1.0, 0.1), Vec3::Z), v(0.025, 0.07, 0.13), 0.012);
    // the brake on the right
    b.brick(COVER, place(axle + v(0.20, 0.20, -0.30), v(0.0, 0.8, 0.5), Vec3::Z), v(0.05, 0.10, 0.06), 0.022);
    b.beam(DARK, &[(axle + v(0.255, -0.20, -0.36), [0.012, 0.08]), (axle + v(0.255, -0.24, -0.08), [0.012, 0.11]), (axle + v(0.255, -0.16, 0.16), [0.012, 0.09])], Vec3::Y, 4.0, (4, 12), None);
    cable(b, &[[0.236, 0.02, 0.60], [0.245, 0.12, 0.30], [0.25, 0.20, -0.10], [0.25, 0.27, -0.55], [0.26, 0.30, -0.90]], 0.012);
}

const CHAIN: f32 = -0.234;
const TEETH: (usize, f32) = (49, 0.36);

/// A wheel turns about the x through its middle.
fn wheel(b: &mut Build, rear: bool) {
    let on = across(0.0, 0.0, 0.0);
    // rim, how wide the tyre is, how high its knobs are
    let (rim, wide, whole, knob) = if rear { (0.79f32, 0.152f32, WHEELS[1], 0.052f32) } else { (0.885, 0.125, WHEELS[0], 0.046) };
    let w = if rear { 0.092 } else { 0.07 };
    b.turned(BLACK, on, &[[-w, rim + 0.035], [-w, rim + 0.01], [-w * 0.75, rim - 0.012], [-w * 0.35, rim - 0.035], [w * 0.35, rim - 0.035], [w * 0.75, rim - 0.012], [w, rim + 0.01], [w, rim + 0.035], [w * 0.7, rim + 0.02], [-w * 0.7, rim + 0.02], [-w, rim + 0.035]], 72);
    let top = whole - knob;
    let deep = top - rim;
    // the tyre: how far across, and how far out
    let shape = |t: f32| { let a = t * std::f32::consts::PI * 0.80; [a.sin() * wide * (1.0 + 0.0 * t), top - deep * 0.5 + a.cos() * deep * 0.5] };
    let mut skin: Vec<[f32; 2]> = (-8..=8).map(|k| shape(k as f32 / 8.0)).collect();
    skin.insert(0, [-w * 0.8, rim + 0.01]);
    skin.push([w * 0.8, rim + 0.01]);
    skin.push(skin[0]);
    b.turned(RUBBER, on, &skin, 96);
    // knobs: rows across it, some of them between the others
    let n = if rear { 34 } else { 38 };
    let rows: &[(f32, f32, f32, f32)] = if rear { &[(0.0, 0.0, 0.052, 0.034), (0.27, 0.5, 0.040, 0.036), (0.50, 0.0, 0.034, 0.040), (0.69, 0.5, 0.024, 0.036)] } else { &[(0.0, 0.0, 0.034, 0.028), (0.33, 0.5, 0.030, 0.032), (0.62, 0.0, 0.026, 0.034)] };
    for (t, late, half, long) in rows {
        for side in if *t == 0.0 { &[1.0f32][..] } else { &[1.0, -1.0] } {
            let ([x, r], [x1, r1]) = (shape(t * side), shape(t * side + 0.02));
            let along = Vec3::new(x1 - x, r1 - r, 0.0).normalize();
            for k in 0..n {
                let a = (k as f32 + late) / n as f32 * std::f32::consts::TAU;
                let turn = Quat::from_rotation_x(a);
                let out = turn * v(-along.y, along.x, 0.0);
                b.brick(RUBBER, place(turn * v(x, r, 0.0) + out * knob * 0.40, out, turn * Vec3::Z), v(*half, knob * 0.62, *long), 0.009);
            }
        }
    }
    // hub, spokes and nipples
    let h = if rear { 0.125 } else { 0.10 };
    b.turned(BRIGHT, on, &[[-h - 0.03, 0.05], [-h - 0.03, 0.10], [-h, 0.125], [-h + 0.03, 0.125], [-h + 0.045, 0.075], [h - 0.045, 0.075], [h - 0.03, 0.125], [h, 0.125], [h + 0.03, 0.10], [h + 0.03, 0.05], [-h - 0.03, 0.05]], 32);
    for k in 0..36 {
        let a = k as f32 / 36.0 * std::f32::consts::TAU;
        let (side, way) = (if k % 2 == 0 { 1.0 } else { -1.0 }, if k % 4 < 2 { 1.0 } else { -1.0 });
        let from = Quat::from_rotation_x(a - way * 1.15) * v(side * (h - 0.015), 0.115, 0.0);
        let to = Quat::from_rotation_x(a) * v(side * 0.018, rim - 0.03, 0.0);
        b.turned(STEEL, place(from, to - from, Vec3::X), &[[0.0, 0.0085], [from.distance(to), 0.0085]], 5);
        let way = (from - to).normalize();
        b.turned(BRIGHT, place(to - way * 0.01, way, Vec3::X), &[[0.0, 0.017], [0.05, 0.015]], 6);
    }
    // brake: in waves, with holes, on arms
    let disc = |b: &mut Build, x: f32, r: f32, deep: f32| {
        let holes: Mark = &|p, _| {
            let (far, a) = (p.y.hypot(p.z), p.y.atan2(p.z) / std::f32::consts::TAU * 24.0);
            let k = (a.rem_euclid(1.0) - 0.5) * far * std::f32::consts::TAU / 24.0;
            let row = if (a.floor() as i32).rem_euclid(2) == 0 { 0.32 } else { 0.68 };
            ([0.016 - k.hypot(far - (r - deep) - deep * row), 9.0, 1.0], [-9.0; 2], 0.0)
        };
        // rows of points between its edges, so that the holes can be seen
        let wave = move |a: f32| r - 0.012 + 0.012 * (a * 12.0).cos();
        const ROWS: usize = 5;
        for k in 0..ROWS {
            let (o, i) = (1.0 - k as f32 / ROWS as f32, 1.0 - (k + 1) as f32 / ROWS as f32);
            b.washer(STEEL, across(x, 0.0, 0.0), 240, &|a| (r - deep) + (wave(a) - r + deep) * o, &|a| (r - deep) + (wave(a) - r + deep) * i, 0.008, Some(holes));
        }
        for k in 0..6 {
            let turn = Quat::from_rotation_x(k as f32 / 6.0 * std::f32::consts::TAU);
            b.beam(BLACK, &[(turn * v(x, 0.10, 0.0), [0.03, 0.010]), (turn * v(x, 0.20, 0.03), [0.018, 0.010]), (turn * v(x, r - deep + 0.015, 0.06), [0.024, 0.010])], Vec3::X, 3.0, (3, 8), None);
        }
        b.washer(BLACK, across(x, 0.0, 0.0), 32, &|_| 0.13, &|_| 0.05, 0.012, None);
    };
    if rear {
        disc(b, 0.185, 0.39, 0.10);
        let n = TEETH.0 as f32;
        b.washer(BRIGHT, across(CHAIN, 0.0, 0.0), TEETH.0 * 6, &|a| TEETH.1 - 0.006 + 0.028 * (a * n).cos().clamp(-0.7, 0.7), &|_| TEETH.1 - 0.075, 0.011, None);
        for k in 0..6 {
            let turn = Quat::from_rotation_x(k as f32 / 6.0 * std::f32::consts::TAU);
            b.beam(BRIGHT, &[(turn * v(CHAIN, 0.09, 0.0), [0.04, 0.011]), (turn * v(CHAIN, 0.18, 0.0), [0.022, 0.011]), (turn * v(CHAIN, TEETH.1 - 0.06, 0.0), [0.036, 0.011])], Vec3::X, 3.0, (3, 8), None);
        }
        b.washer(BRIGHT, across(CHAIN, 0.0, 0.0), 32, &|_| 0.13, &|_| 0.05, 0.012, None);
    } else {
        disc(b, -0.20, 0.445, 0.105);
    }
    // the valve
    b.rod(STEEL, v(0.0, rim - 0.12, 0.02), v(0.0, rim, 0.02), 0.012, 6);
}

fn build() -> Vec<Part> {
    let of: [(usize, fn(&mut Build)); 6] = [
        (FRAME, |b| { frame(b); engine(b); seat(b); b.both(plastics); rear_fender(b); }),
        (UPPER, upper), (LOWER, lower), (ARM, swingarm),
        (FRONT, |b| wheel(b, false)), (REAR, |b| wheel(b, true)),
    ];
    let mut all: Vec<Part> = of.into_par_iter().map(|(part, f)| { let mut b = Build::default(); f(&mut b); Part { part, points: b.points, index: b.index } }).collect();
    // light gets less into what is covered. A wheel turns, so only it itself covers it.
    let at = rest_pose().parts.map(|a| a.as_affine3a_or());
    let some = |parts: &[usize]| Shade::new(all.iter().filter(|p| parts.contains(&p.part)).flat_map(|p| p.index.chunks_exact(3).map(|t| [0, 1, 2].map(|k| at[p.part].transform_point3(p.points[t[k] as usize].at)))).collect());
    let shades = [some(&[FRAME, UPPER, LOWER, ARM, FRONT, REAR]), some(&[FRONT]), some(&[REAR])];
    for p in &mut all {
        let shade = &shades[match p.part { FRONT => 1, REAR => 2, _ => 0 }];
        let places: Vec<_> = p.points.iter().map(|q| (at[p.part].transform_point3(q.at), at[p.part].transform_vector3(q.out))).collect();
        for (q, o) in p.points.iter_mut().zip(shade.open(&places)) { q.open = o; }
    }
    all
}

trait Fine {
    fn as_affine3a_or(&self) -> Affine3A;
}

impl Fine for glam::DAffine3 {
    fn as_affine3a_or(&self) -> Affine3A {
        Affine3A::from_mat3_translation(self.matrix3.as_mat3(), self.translation.as_vec3())
    }
}

/// All of it, made once, which takes a moment.
pub fn machine() -> &'static [Part] {
    static ALL: OnceLock<Vec<Part>> = OnceLock::new();
    ALL.get_or_init(build)
}

/// What the picture of it is taken from, for those who only want to look.
pub fn standing() -> Pose {
    rest_pose()
}

#[cfg(test)]
#[path = "tests/machine.rs"]
mod tests;
