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
pub const TUBE: u8 = 12; // the fork's tubes, which are bronze
pub const STUFFS: usize = 13;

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

/// A fender's cross rows, from one side to the other: a raised middle with a sharp line to either side of it.
fn ridged(some: &[(f32, f32, f32, f32)]) -> Vec<Vec<Vec3>> {
    some.iter().map(|&(z, y, w, lip)| {
        let up = 0.10 * w;
        [(-1.0, y - lip), (-0.92, y - lip * 0.35), (-0.60, y - 0.002), (-0.46, y + up), (-0.46, y + up), (0.0, y + up + 0.006), (0.46, y + up), (0.46, y + up), (0.60, y - 0.002), (0.92, y - lip * 0.35), (1.0, y - lip)].map(|(x, y)| v(x * w, y, z)).to_vec()
    }).collect()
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
    b.little(|b| b.turned(STEEL, place(at, way, Vec3::Z), &[[-0.01, r], [r * 0.7, r], [r, r * 0.75], [r, r * 0.5], [r * 0.5, r * 0.45]], 6));
}

/// The same with a wide head, as holds plastic.
fn screw(b: &mut Build, at: Vec3, way: Vec3, stuff: u8) {
    b.little(|b| b.turned(stuff, place(at, way, Vec3::Z), &[[-0.02, 0.034], [0.003, 0.034], [0.008, 0.029], [0.020, 0.024], [0.024, 0.019], [0.024, 0.012], [0.012, 0.011]], 16));
}

/// Metal that has run along a joint, bead by bead.
fn weld(b: &mut Build, line: &[Vec3], r: f32) {
    let line = through(line, 12);
    let mut owed = 0.0;
    for w in line.windows(2) {
        let (long, way) = (w[0].distance(w[1]), (w[1] - w[0]).normalize_or(Vec3::Y));
        let mut at = -owed;
        while at + r * 1.1 <= long {
            at += r * 1.1;
            b.little(|b| b.turned(ALLOY, place(w[0] + way * at, way + Vec3::Y * 0.12, Vec3::X), &[[-r * 0.75, r * 0.55], [-r * 0.2, r], [r * 0.35, r * 0.95], [r * 0.8, r * 0.5]], 6));
        }
        owed = long - at;
    }
}

/// The same all round a beam that goes along `way` and is `wide` and `high`, half of each.
fn round_weld(b: &mut Build, at: Vec3, way: Vec3, side: Vec3, [wide, high]: [f32; 2], r: f32) {
    let up = way.normalize().cross(side).normalize();
    let side = up.cross(way).normalize();
    let line: Vec<Vec3> = (0..=16).map(|k| {
        let (s, c) = (k as f32 / 16.0 * std::f32::consts::TAU).sin_cos();
        at + side * wide * c.signum() * c.abs().powf(0.45) + up * high * s.signum() * s.abs().powf(0.45)
    }).collect();
    weld(b, &line, r);
}

/// What holds a hose to a pipe: a band with its screw.
fn band(b: &mut Build, at: Vec3, way: Vec3, r: f32) {
    let on = place(at, way, Vec3::X);
    b.turned(STEEL, on, &[[-0.013, r], [-0.013, r + 0.005], [0.013, r + 0.005], [0.013, r]], 22);
    let to = on.transform_point3(Vec3::Z * (r + 0.008));
    b.brick(STEEL, place(to, way, on.transform_vector3(Vec3::Z)), v(0.022, 0.012, 0.008), 0.003);
}

/// A hose or a cable.
fn cable(b: &mut Build, line: &[[f32; 3]], r: f32) {
    b.pipe(RUBBER, line, r, 6, 6);
}

fn seat(b: &mut Build) {
    // how high its middle is, half its width at the top, how low it goes and how wide it is there
    let some = [(-0.475f32, 1.478f32, 0.05f32, 1.36f32, 0.085f32), (-0.445, 1.488, 0.10, 1.30, 0.155), (-0.34, 1.465, 0.135, 1.18, 0.215), (0.0, 1.348, 0.15, 1.06, 0.245), (0.4, 1.255, 0.165, 1.0, 0.262), (0.9, 1.225, 0.195, 0.97, 0.282), (1.4, 1.275, 0.215, 1.02, 0.29),
        (1.82, 1.375, 0.205, 1.14, 0.268), (2.02, 1.428, 0.165, 1.25, 0.215), (2.10, 1.428, 0.105, 1.28, 0.145), (2.13, 1.41, 0.05, 1.31, 0.075)];
    let rows: Vec<Vec<Vec3>> = some.iter().map(|(z, y, w, low, wide)| {
        let d = y - low;
        vec![v(-wide, *low, *z), v(-(w + wide) * 0.52, low + d * 0.55, *z), v(-w * 0.93, y - 0.045, *z), v(-w * 0.55, y - 0.006, *z), v(0.0, *y, *z), v(w * 0.55, y - 0.006, *z), v(w * 0.93, y - 0.045, *z), v((w + wide) * 0.52, low + d * 0.55, *z), v(*wide, *low, *z)]
    }).collect();
    let first = b.index.len();
    b.pressed(SEAT, &rows, (6, 3), 0.03, None);
    // ribs across it that hold the rider
    for k in 0..12 {
        let z = 0.16 + k as f32 * 0.135;
        let line: Vec<_> = (0..=12).filter_map(|n| {
            let (s, c) = (18.0 + n as f32 * 12.0f32).to_radians().sin_cos();
            let way = v(c, s, 0.0);
            let at = b.cast(first, v(0.0, 1.10, z) + way * 0.7, -way)?;
            Some((at, if n == 0 || n == 12 { [0.005, 0.002] } else { [0.009, 0.008] }))
        }).collect();
        b.little(|b| b.beam(SEAT, &line, Vec3::ZERO, 2.0, (2, 8), None));
    }
}

/// A sheet laid on the side of what was made from `first` on. Seen from the side it has four corners, each up and back: two
/// along its front and two along its rear, from below. It stands out so far.
fn laid(b: &mut Build, first: usize, stuff: u8, [a, c, d, e]: [[f32; 2]; 4], (n, m): (usize, usize), high: f32, thick: f32, mark: Option<Mark>) {
    let mix = |p: [f32; 2], q: [f32; 2], t: f32| [p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t];
    let net: Option<Vec<Vec<Vec3>>> = (0..=n).map(|i| {
        let t = i as f32 / n as f32;
        let (low, top) = (mix(a, d, t), mix(c, e, t));
        (0..=m).map(|j| {
            let [y, z] = mix(low, top, j as f32 / m as f32);
            let at = b.cast(first, v(1.5, y, z), -Vec3::X)?;
            let edge = i == 0 || j == 0 || i == n || j == m;
            Some(at + Vec3::X * if edge && high > 0.01 { high * 0.6 } else { high })
        }).collect()
    }).collect();
    let net = net.expect("a sheet lies on something all over");
    b.little(|b| b.pressed(stuff, &net, (1, 1), thick, mark));
}

/// Side plastics, on the right.
fn plastics(b: &mut Build) {
    // the shroud, from the radiator back to the seat; the letters go along it
    let shroud: Mark = &|p, o| {
        if o.x < -0.2 { return INSIDE; }
        let (y, z) = (p.y, p.z);
        // a dark blade below the crease, a thin line along it, and the letters above
        let up = y - 0.93 - 0.075 * (z + 0.85);
        let (u, w) = (0.5 - (z + 0.52) / 1.16, 0.5 - (y - 1.115 + 0.03 * (z + 0.52)) / 0.41);
        ([-0.055 - up, up + 0.018, z + 1.08], [u, w], 1.0)
    };
    let first = b.index.len();
    b.corner = 0.14;
    b.pressed(MAIN, &creased(&[
        &[[0.50, 0.68, -1.13], [0.57, 0.81, -1.17], [0.605, 0.94, -1.20], [0.545, 1.14, -1.20], [0.43, 1.31, -1.17]],
        &[[0.46, 0.40, -0.80], [0.56, 0.62, -0.84], [0.63, 0.91, -0.90], [0.50, 1.17, -0.93], [0.33, 1.405, -0.93]],
        &[[0.435, 0.70, -0.42], [0.495, 0.82, -0.43], [0.535, 0.965, -0.45], [0.42, 1.18, -0.49], [0.25, 1.40, -0.53]],
        &[[0.35, 0.86, 0.03], [0.385, 0.94, 0.02], [0.40, 1.03, 0.01], [0.345, 1.14, -0.01], [0.255, 1.275, -0.04]],
        &[[0.31, 1.0, 0.46], [0.322, 1.03, 0.46], [0.325, 1.06, 0.46], [0.312, 1.09, 0.46], [0.292, 1.125, 0.46]],
    ], &[1]), (12, 10), 0.022, Some(shroud));
    b.corner = 0.0;
    for (at, way) in [(v(0.55, 1.115, -1.12), v(0.8, 0.55, -0.2)), (v(0.462, 0.755, -0.44), v(1.0, -0.4, 0.25)), (v(0.362, 1.045, 0.24), v(1.0, 0.05, 0.12))] { screw(b, at, way.normalize(), BRIGHT); }
    // a wing of its own over the lower half, with ribs that lead air past the knees
    let daisy: Mark = &|p, _| ([-1.0, 9.0, -1.0], [0.5 - (p.z + 0.88) / 0.46, 0.5 - (p.y - 0.715) / 0.255], 2.0);
    laid(b, first, DARK, [[0.50, -0.88], [0.835, -1.115], [0.86, -0.20], [0.925, -0.16]], (16, 8), 0.024, 0.016, Some(daisy));
    for f in [0.22f32, 0.44, 0.66] {
        let (low, high) = (0.66 + 0.21 * f, 0.81 + 0.10 * f);
        laid(b, first, DARK, [[low + 0.05, -0.655], [low + 0.069, -0.655], [high, -0.30], [high + 0.014, -0.30]], (10, 2), 0.036, 0.010, None);
    }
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
        &[[0.375, 0.37, -0.64], [0.42, 0.48, -0.63], [0.44, 0.66, -0.62]],
        &[[0.37, 0.66, -0.36], [0.40, 0.73, -0.36], [0.42, 0.82, -0.37]],
    ]), (5, 5), 0.02, None);
    // the side panel, with the number
    let plate: Mark = &|p, o| {
        if o.x < -0.2 { return INSIDE; }
        let edge = (0.98 - p.z) * 0.8 + (p.y - 0.62) * 0.42;
        let tail = (p.z - 1.93) * 0.8 - (p.y - 0.95) * 0.35;
        ([edge.max(tail), edge + 0.045, 1.0], [0.5 - (p.z - 1.44) / 0.62, 0.5 - (p.y - 0.70 - 0.22 * (p.z - 1.44)) / 0.52], -1.0)
    };
    let first = b.index.len();
    b.corner = 0.10;
    b.pressed(WHITE, &creased(&[
        &[[0.31, 0.40, 0.80], [0.345, 0.53, 0.77], [0.36, 0.66, 0.745], [0.345, 0.82, 0.715], [0.315, 0.96, 0.69]],
        &[[0.37, 0.34, 1.16], [0.405, 0.51, 1.15], [0.425, 0.68, 1.14], [0.385, 0.85, 1.13], [0.325, 0.985, 1.12]],
        &[[0.385, 0.56, 1.60], [0.415, 0.69, 1.60], [0.43, 0.82, 1.60], [0.385, 0.95, 1.60], [0.315, 1.06, 1.60]],
        &[[0.36, 0.83, 2.06], [0.38, 0.92, 2.08], [0.39, 1.01, 2.09], [0.35, 1.10, 2.10], [0.285, 1.20, 2.11]],
        &[[0.31, 1.10, 2.46], [0.315, 1.15, 2.49], [0.315, 1.20, 2.52], [0.30, 1.26, 2.54], [0.265, 1.34, 2.56]],
    ], &[1]), (10, 9), 0.02, Some(plate));
    b.corner = 0.0;
    for (at, way) in [(v(0.362, 0.66, 0.80), v(1.0, 0.0, -0.1)), (v(0.39, 1.01, 2.03), v(1.0, 0.25, 0.1))] { screw(b, at, way.normalize(), BRIGHT); }
    // an opening that lets air in behind it, with slats across
    laid(b, first, DARK, [[0.655, 0.835], [0.875, 0.775], [0.735, 1.045], [0.905, 1.085]], (8, 8), 0.007, 0.004, None);
    for k in 0..4 {
        let t = 0.10 + k as f32 * 0.235;
        let (low, high) = (0.655 + 0.220 * t, 0.735 + 0.170 * t);
        let (z0, z1) = (0.835 - 0.060 * t, 1.045 + 0.040 * t);
        laid(b, first, MAIN, [[low, z0 - 0.012], [low + 0.026, z0 - 0.016], [high, z1 + 0.012], [high + 0.020, z1 + 0.014]], (7, 2), 0.020, 0.010, None);
    }
    // the box for the air behind the engine
    b.pressed(DARK, &net(&[
        &[[0.24, 0.42, 0.28], [0.27, 0.70, 0.24], [0.27, 1.02, 0.20]],
        &[[0.28, 0.36, 0.60], [0.31, 0.68, 0.56], [0.29, 1.0, 0.54]],
        &[[0.285, 0.40, 0.90], [0.315, 0.68, 0.90], [0.29, 0.98, 0.90]],
    ]), (4, 5), 0.02, None);
}

fn rear_fender(b: &mut Build) {
    let some = [(1.85f32, 1.31f32, 0.265f32, 0.14f32), (2.2, 1.375, 0.27, 0.13), (2.6, 1.425, 0.262, 0.105), (3.0, 1.462, 0.235, 0.08), (3.28, 1.475, 0.195, 0.055), (3.42, 1.474, 0.14, 0.028), (3.485, 1.468, 0.08, 0.012), (3.51, 1.464, 0.03, 0.004)];
    let rows: Vec<Vec<Vec3>> = ridged(&some);
    let mark: Mark = &|p, o| if o.y < 0.2 { PLAIN } else { ([(2.5 + p.x.abs() * 1.3 - p.z) * 0.6, (2.60 + p.x.abs() * 1.3 - p.z) * 0.6, 1.0], [-9.0; 2], 0.0) };
    b.pressed(MAIN, &rows, (7, 2), 0.02, Some(mark));
}

fn frame(b: &mut Build) {
    // the line the bars turn about
    let column = v(0.0, 0.882, 0.471);
    let head = v(0.0, 0.913, -1.40);
    b.turned(ALLOY, place(head, column, Vec3::Z), &[[0.38, 0.085], [0.42, 0.098], [0.50, 0.092], [0.62, 0.092], [0.70, 0.098], [0.74, 0.085]], 24);
    // two beams from there down to the swingarm, and a cradle under the engine
    b.both(|b| {
        b.beam(ALLOY, &[(v(0.055, 1.36, -1.13), [0.045, 0.13]), (v(0.17, 1.30, -0.92), [0.042, 0.135]), (v(0.262, 1.12, -0.52), [0.04, 0.128]), (v(0.295, 0.88, -0.08), [0.04, 0.122]), (v(0.30, 0.56, 0.28), [0.04, 0.128]), (v(0.30, 0.18, 0.50), [0.042, 0.145]),
            (v(0.29, -0.20, 0.56), [0.045, 0.14]), (v(0.26, -0.50, 0.50), [0.04, 0.10])], v(0.0, 0.6, 0.8), 5.0, (7, 20), None);
        b.beam(ALLOY, &[(v(0.035, 0.80, -0.95), [0.045, 0.05]), (v(0.045, 0.48, -0.82), [0.042, 0.045]), (v(0.075, 0.10, -0.72), [0.038, 0.042]), (v(0.15, -0.28, -0.70), [0.036, 0.04]), (v(0.205, -0.56, -0.60), [0.034, 0.036]), (v(0.205, -0.68, -0.34), [0.034, 0.034]), (v(0.205, -0.68, 0.10), [0.034, 0.034]), (v(0.245, -0.62, 0.36), [0.036, 0.04]), (v(0.262, -0.50, 0.52), [0.036, 0.04])],
            Vec3::X, 4.0, (6, 14), None);
        // what the seat is on
        b.beam(ALLOY, &[(v(0.27, 0.92, 0.10), [0.024, 0.04]), (v(0.25, 0.99, 0.70), [0.022, 0.034]), (v(0.26, 1.10, 1.45), [0.022, 0.034]), (v(0.238, 1.275, 2.20), [0.016, 0.03])], Vec3::Y, 4.0, (5, 12), None);
        b.beam(ALLOY, &[(v(0.29, 0.30, 0.52), [0.022, 0.03]), (v(0.285, 0.68, 1.15), [0.022, 0.03]), (v(0.255, 1.12, 1.95), [0.02, 0.028])], Vec3::Y, 4.0, (5, 12), None);
        b.beam(ALLOY, &[(v(0.182, 1.30, -0.92), [0.040, 0.05]), (v(0.274, 1.12, -0.52), [0.040, 0.066]), (v(0.307, 0.88, -0.08), [0.040, 0.070]), (v(0.312, 0.56, 0.28), [0.040, 0.074]), (v(0.312, 0.20, 0.495), [0.040, 0.080]), (v(0.302, -0.02, 0.545), [0.036, 0.04])], v(0.0, 0.6, 0.8), 7.0, (7, 20), None);
        round_weld(b, v(0.10, 1.335, -1.05), v(0.115, -0.06, 0.21), Vec3::X, [0.048, 0.132], 0.011);
        round_weld(b, v(0.295, 0.30, 0.55), v(-0.05, 0.4, 0.6), Vec3::X, [0.026, 0.036], 0.010);
        round_weld(b, v(0.268, 0.925, 0.13), v(0.0, 0.05, 0.6), Vec3::X, [0.028, 0.044], 0.010);
        round_weld(b, v(0.262, -0.515, 0.49), v(0.0, 0.4, 0.5), Vec3::X, [0.040, 0.044], 0.010);
        round_weld(b, v(0.045, 0.70, -0.905), v(0.0, -0.4, 0.15), Vec3::X, [0.048, 0.053], 0.010);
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
        b.pipe(RUBBER, &[[0.33, 0.50, -0.74], [0.30, 0.36, -0.66], [0.245, 0.10, -0.52], [0.235, -0.08, -0.36], [0.225, -0.16, -0.26]], 0.034, 7, 14);
        band(b, v(0.32, 0.445, -0.71), v(-0.03, -0.14, 0.08), 0.034);
        band(b, v(0.232, -0.105, -0.325), v(-0.01, -0.09, 0.10), 0.034);
        b.pipe(RUBBER, &[[0.30, 1.09, -0.74], [0.22, 1.06, -0.66], [0.13, 0.90, -0.52], [0.10, 0.70, -0.40]], 0.032, 6, 12);
        band(b, v(0.265, 1.08, -0.70), v(-0.08, -0.03, 0.08), 0.032);
    });
    // tank and its cap
    let tank = [(-1.06f32, 1.40f32, 0.12f32, 1.0f32, 0.18f32), (-0.92, 1.475, 0.20, 0.95, 0.27), (-0.66, 1.485, 0.225, 0.95, 0.29), (-0.40, 1.44, 0.20, 0.95, 0.28), (-0.15, 1.34, 0.15, 0.95, 0.25)];
    let rows: Vec<Vec<Vec3>> = tank.iter().map(|(z, y, w, low, wide)| vec![v(-wide, *low, *z), v(-(w + wide) * 0.55, (y + low) / 2.0, *z), v(-w, y - 0.06, *z), v(0.0, *y, *z), v(*w, y - 0.06, *z), v((w + wide) * 0.55, (y + low) / 2.0, *z), v(*wide, *low, *z)]).collect();
    b.pressed(CAST, &rows, (6, 5), 0.03, None);
    let cap = place(v(0.0, 1.465, -0.76), v(0.0, 1.0, -0.05), Vec3::Z);
    b.turned(ALLOY, cap, &[[0.0, 0.148], [0.022, 0.148], [0.030, 0.138], [0.030, 0.10]], 28);
    b.turned(BLACK, cap, &[[0.0, 0.118], [0.062, 0.118], [0.074, 0.106], [0.074, 0.070], [0.066, 0.062], [0.066, 0.030], [0.092, 0.022]], 28);
    for k in 0..14 {
        let (s, c) = (k as f32 / 14.0 * std::f32::consts::TAU).sin_cos();
        b.brick(BLACK, cap * place(v(0.118 * c, 0.046, 0.118 * s), Vec3::Y, v(c, 0.0, s)), v(0.009, 0.018, 0.007), 0.003);
    }
    cable(b, &[[0.0, 1.545, -0.765], [0.0, 1.66, -0.90], [0.0, 1.66, -1.08], [0.0, 1.60, -1.10]], 0.011);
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
    let scaled = |k: f32| case.map(|[y, z]| [(y + 0.25) * k - 0.25, z * k]);
    // two halves that meet in the middle, with a rim where they do
    b.plate(CAST, across(0.0, 0.0, 0.0), &side(&smooth(&scaled(0.955), 5)), 0.178, 0.035, None);
    b.plate(CAST, across(0.0, 0.0, 0.0), &side(&smooth(&case, 5)), 0.028, 0.006, None);
    b.plate(STEEL, across(0.0, 0.0, 0.0), &side(&smooth(&scaled(1.004), 5)), 0.003, 0.001, None);
    // rounds with a screw in each along that rim, and along the covers
    let rim = smooth(&case, 3);
    for [y, z] in rim.iter().skip(1).step_by(3) {
        b.rod(CAST, v(-0.06, *y, *z), v(0.06, *y, *z), 0.027, 10);
        bolt(b, v(0.06, *y, *z), Vec3::X, 0.017);
    }
    // cover plates on either side, each with a flat rim of its own
    let right = [[-0.55, -0.30], [-0.56, 0.05], [-0.50, 0.36], [-0.28, 0.46], [-0.04, 0.38], [0.03, 0.12], [0.02, -0.18], [-0.06, -0.38], [-0.30, -0.44]];
    let left = [[-0.52, -0.30], [-0.53, 0.0], [-0.42, 0.16], [-0.22, 0.20], [-0.03, 0.10], [0.02, -0.12], [-0.05, -0.32], [-0.28, -0.42]];
    for (some, way) in [(&right[..], 1.0f32), (&left[..], -1.0)] {
        let some = smooth(some, 3);
        let (y0, z0) = (some.iter().map(|p| p[0]).sum::<f32>() / some.len() as f32, some.iter().map(|p| p[1]).sum::<f32>() / some.len() as f32);
        let less = |k: f32| some.iter().map(|[y, z]| [y0 + (y - y0) * k, z0 + (z - z0) * k]).collect::<Vec<_>>();
        b.plate(COVER, across(0.193 * way, 0.0, 0.0), &side(&some), 0.018, 0.006, None);
        b.plate(COVER, across(0.205 * way, 0.0, 0.0), &side(&less(0.90)), 0.030, 0.022, None);
        for [y, z] in less(0.955).iter().step_by(3) {
            b.rod(COVER, v(0.18 * way, *y, *z), v(0.221 * way, *y, *z), 0.026, 10);
            bolt(b, v(0.221 * way, *y, *z), Vec3::X * way, 0.017);
        }
    }
    let round = |b: &mut Build, at: Vec3, r: f32, out: f32, stuff: u8| b.turned(stuff, place(at, Vec3::X * at.x.signum(), Vec3::Z), &[[-0.05, r * 1.04], [out * 0.45, r * 1.04], [out * 0.5, r], [out * 0.85, r * 0.97], [out * 0.97, r * 0.90], [out, r * 0.80], [out, r * 0.62], [out * 0.90, r * 0.58], [out * 0.90, r * 0.30], [out * 0.94, r * 0.27], [out * 0.94, r * 0.05]], 44);
    let ring = |b: &mut Build, at: Vec3, r: f32, n: usize| for k in 0..n {
        let a = k as f32 / n as f32 * std::f32::consts::TAU + 0.3;
        let (at, way) = (at + v(0.0, a.cos(), a.sin()) * r, Vec3::X * at.x.signum());
        b.rod(COVER, at - way * 0.05, at, 0.027, 10);
        bolt(b, at, way, 0.017);
    };
    // clutch, oil filter and water pump on the right, the generator and the chain's cover on the left
    // a wide smooth lid over the clutch, half of it a little higher, with the name on it
    let lid = v(0.225, -0.235, 0.12);
    b.turned(COVER, place(lid, Vec3::X, Vec3::Z), &[[-0.05, 0.282], [0.040, 0.282], [0.048, 0.276], [0.052, 0.264], [0.080, 0.258], [0.094, 0.247], [0.101, 0.228], [0.103, 0.200], [0.103, 0.0]], 56);
    let half: Vec<[f32; 2]> = (0..=20).map(|k| { let (s, c) = (-0.55 + k as f32 / 20.0 * 2.65f32).sin_cos(); [lid.y + c * 0.212, lid.z + s * 0.212] }).collect();
    let name: Mark = &|p, o| if o.x < 0.5 { PLAIN } else { ([-1.0, 9.0, -1.0], [0.5 - (p.z - 0.205) / 0.21, 0.5 - (p.y + 0.150) / 0.068], 1.0) };
    b.plate(COVER, across(lid.x + 0.104, 0.0, 0.0), &side(&half), 0.007, 0.005, Some(name));
    ring(b, lid + v(0.050, 0.0, 0.0), 0.296, 7);
    round(b, v(0.225, -0.42, -0.215), 0.078, 0.055, COVER);
    ring(b, v(0.262, -0.42, -0.215), 0.090, 3);
    round(b, v(0.215, -0.17, -0.285), 0.098, 0.09, CAST);
    ring(b, v(0.25, -0.17, -0.285), 0.105, 4);
    b.rod(CAST, v(0.24, -0.18, -0.28), v(0.234, -0.09, -0.355), 0.029, 14);
    b.turned(BRIGHT, across(0.200, 0.055, -0.10), &[[0.0, 0.045], [0.02, 0.045], [0.03, 0.036], [0.03, 0.02]], 14);
    round(b, v(-0.225, -0.26, -0.11), 0.185, 0.085, COVER);
    ring(b, v(-0.265, -0.26, -0.11), 0.20, 6);
    b.turned(STEEL, across(-0.31, -0.26, -0.11), &[[-0.012, 0.03], [0.0, 0.034], [0.03, 0.034]], 6);
    b.turned(COVER, across(-0.30, -0.13, -0.11), &[[-0.008, 0.02], [0.0, 0.024], [0.04, 0.024]], 12);
    b.pressed(DARK, &net(&[&[[-0.27, -0.06, 0.22], [-0.29, 0.0, 0.38], [-0.27, -0.07, 0.53]], &[[-0.30, -0.18, 0.18], [-0.32, -0.19, 0.38], [-0.30, -0.19, 0.55]], &[[-0.27, -0.33, 0.24], [-0.29, -0.37, 0.38], [-0.27, -0.33, 0.52]]]), (4, 5), 0.02, None);
    for (y, z) in [(-0.09, 0.30), (-0.29, 0.30)] { bolt(b, v(-0.303, y, z), -Vec3::X, 0.02); }
    // the gears behind, and the motor that starts it
    b.beam(CAST, &[(v(-0.17, 0.0, 0.34), [0.12, 0.13]), (v(0.0, 0.02, 0.35), [0.13, 0.15]), (v(0.17, 0.0, 0.34), [0.12, 0.13])], Vec3::Y, 3.0, (4, 18), None);
    b.turned(COVER, across(-0.17, 0.19, 0.22), &[[0.0, 0.06], [0.008, 0.075], [0.03, 0.078], [0.03, 0.072], [0.24, 0.072], [0.24, 0.078], [0.27, 0.078], [0.28, 0.06]], 24);
    cable(b, &[[-0.12, 0.25, 0.26], [-0.10, 0.36, 0.32], [-0.18, 0.50, 0.34], [-0.24, 0.72, 0.22]], 0.012);
    // cylinder and head lean ahead a little; water cools them, so they are smooth
    let up = v(0.0, 1.0, -0.13);
    let at = |h: f32| place(v(0.0, 0.0, -0.13) + up.normalize() * h, up, Vec3::Z);
    let block = |x: f32, z: f32| smooth(&[[x, z * 0.62], [x * 0.70, z], [-x * 0.70, z], [-x, z * 0.62], [-x, -z * 0.62], [-x * 0.70, -z], [x * 0.70, -z], [x, -z * 0.62]], 3);
    b.plate(CAST, at(0.105), &block(0.192, 0.212), 0.018, 0.005, None);
    b.plate(CAST, at(0.21), &block(0.165, 0.185), 0.11, 0.012, None);
    b.plate(CAST, at(0.305), &block(0.186, 0.206), 0.016, 0.005, None);
    b.plate(STEEL, at(0.3245), &block(0.184, 0.204), 0.004, 0.001, None);
    b.plate(CAST, at(0.41), &block(0.180, 0.200), 0.084, 0.016, None);
    b.plate(STEEL, at(0.4985), &block(0.172, 0.192), 0.004, 0.001, None);
    b.plate(BLACK, at(0.515), &block(0.176, 0.196), 0.014, 0.005, None);
    b.plate(BLACK, at(0.575), &block(0.152, 0.176), 0.055, 0.035, None);
    for z in [-0.08, 0.0, 0.08] { let on = at(0.632); b.beam(BLACK, &[(on.transform_point3(v(-0.09, 0.0, z)), [0.007, 0.008]), (on.transform_point3(v(0.09, 0.0, z)), [0.007, 0.008])], up, 3.0, (2, 8), None); }
    b.both(|b| for z in [-0.15, 0.15] {
        for (h, x) in [(0.522f32, 0.150f32), (0.12, 0.170)] {
            let p = at(h).transform_point3(v(x, 0.0, z * 0.95));
            b.rod(COVER, p - up * 0.03, p + up * 0.006, 0.026, 10);
            bolt(b, p + up * 0.006, up, 0.018);
        }
        // and one from the side, low in the head
        let p = at(0.37).transform_point3(v(0.176, 0.0, z * 0.6));
        b.rod(CAST, p - Vec3::X * 0.03, p + Vec3::X * 0.008, 0.026, 10);
        bolt(b, p + Vec3::X * 0.008, Vec3::X, 0.018);
    });
    // the chain that turns the cams goes up inside this
    b.beam(CAST, &[(at(0.06).transform_point3(v(-0.165, 0.0, 0.0)), [0.036, 0.085]), (at(0.30).transform_point3(v(-0.165, 0.0, 0.0)), [0.034, 0.085]), (at(0.49).transform_point3(v(-0.158, 0.0, 0.0)), [0.032, 0.085])], Vec3::X, 5.0, (4, 18), None);
    b.turned(STEEL, across(-0.195, 0.24, 0.0), &[[-0.01, 0.02], [0.02, 0.02], [0.026, 0.014]], 6);
    b.plate(CAST, across(-0.192, 0.40, -0.17), &side(&smooth(&[[0.045, 0.0], [0.0, 0.045], [-0.045, 0.0], [0.0, -0.045]], 4)), 0.014, 0.005, None);
    // spark, breather, and the wires that go along
    b.turned(RUBBER, at(0.60), &[[0.0, 0.042], [0.05, 0.042], [0.06, 0.03], [0.12, 0.026], [0.13, 0.015]], 14);
    cable(b, &[[0.0, 0.70, -0.21], [0.05, 0.80, -0.26], [0.02, 0.95, -0.40]], 0.012);
    cable(b, &[[0.10, 0.60, -0.12], [0.16, 0.72, -0.04], [0.20, 0.82, 0.10], [0.21, 0.86, 0.30]], 0.020);
    // the way in for the air
    let along = v(0.0, 0.12, 1.0);
    b.turned(RUBBER, place(v(0.0, 0.50, 0.0), along, Vec3::Y), &[[0.0, 0.080], [0.075, 0.080]], 24);
    band(b, v(0.0, 0.506, 0.055), along, 0.080);
    b.turned(ALLOY, place(v(0.0, 0.509, 0.075), along, Vec3::Y), &[[0.0, 0.068], [0.01, 0.075], [0.03, 0.075], [0.035, 0.068], [0.10, 0.068], [0.105, 0.075], [0.125, 0.075]], 24);
    b.brick(DARK, place(v(0.085, 0.515, 0.13), Vec3::Y, Vec3::Z), v(0.022, 0.05, 0.04), 0.008);
    b.brick(DARK, place(v(-0.085, 0.515, 0.13), Vec3::Y, Vec3::Z), v(0.02, 0.055, 0.045), 0.008);
    b.rod(DARK, v(0.02, 0.56, 0.12), v(0.05, 0.68, 0.17), 0.022, 12);
    b.turned(RUBBER, place(v(0.0, 0.524, 0.20), along, Vec3::Y), &[[0.0, 0.082], [0.05, 0.082], [0.06, 0.092], [0.075, 0.092], [0.085, 0.084], [0.095, 0.084], [0.105, 0.098], [0.16, 0.12]], 24);
    band(b, v(0.0, 0.527, 0.225), along, 0.083);
    for x in [0.105, -0.10] { cable(b, &[[x, 0.54, 0.13], [x * 1.4, 0.64, 0.10], [x * 1.9, 0.80, -0.10], [x * 1.6, 0.95, -0.40]], 0.011); }
    // the exhaust: out of the head, down beside the front wheel, round and up again and back past the cylinder
    let pipe: Vec<(Vec3, [f32; 2])> = [([0.06, 0.42, -0.36], 0.056), ([0.10, 0.39, -0.55], 0.057), ([0.21, 0.285, -0.725], 0.058), ([0.255, 0.11, -0.845], 0.059), ([0.272, -0.07, -0.86], 0.060), ([0.312, -0.135, -0.765], 0.061), ([0.347, -0.03, -0.65], 0.062), ([0.360, 0.12, -0.545], 0.063), ([0.366, 0.225, -0.38], 0.064), ([0.372, 0.245, -0.10], 0.066),
        ([0.380, 0.255, 0.20], 0.068), ([0.385, 0.285, 0.55], 0.07), ([0.38, 0.36, 0.95], 0.072), ([0.375, 0.475, 1.40], 0.073), ([0.375, 0.575, 1.72], 0.074)].map(|(p, r)| (Vec3::from_array(p), [r; 2])).to_vec();
    b.beam(PIPE, &pipe, Vec3::ZERO, 2.0, (7, 18), None);
    // a chamber on it that swallows some of the noise, with a flat face
    let chamber: Vec<(Vec3, [f32; 2])> = [(-0.335f32, 0.060f32, 0.060f32), (-0.29, 0.072, 0.082), (-0.24, 0.080, 0.112), (-0.02, 0.082, 0.114), (0.03, 0.074, 0.084), (0.075, 0.066, 0.066)].map(|(z, w, h)| (v(0.374 + 0.012 * z, 0.245 + 0.03 * (z + 0.1), z), [w, h])).to_vec();
    b.beam(PIPE, &chamber, Vec3::Y, 3.4, (4, 24), None);
    let name: Mark = &|p, o| if o.x < 0.5 { PLAIN } else { ([-1.0, 9.0, -1.0], [0.5 - (p.z + 0.13) / 0.27, 0.5 - (p.y - 0.245) / 0.085], 1.0) };
    b.plate(PIPE, across(0.455, 0.0, 0.0), &side(&smooth(&[[0.31, -0.21], [0.318, -0.05], [0.245, -0.005], [0.18, -0.05], [0.172, -0.21], [0.245, -0.255]], 3)), 0.005, 0.003, Some(name));
    b.turned(STEEL, place(v(0.06, 0.42, -0.34), v(0.35, -0.1, -1.0), Vec3::Y), &[[0.0, 0.085], [0.025, 0.085]], 16);
    // springs hold it to the head
    b.both(|b| b.pipe(STEEL, &(0..=40).map(|k| { let (t, a) = (k as f32 / 40.0, k as f32 * 1.1); [0.085 + a.cos() * 0.011, 0.42 - 0.03 * t + a.sin() * 0.011, -0.33 - 0.13 * t] }).collect::<Vec<_>>(), 0.0045, 2, 5));
    // where its two halves meet
    let (joint, way) = (v(0.3755, 0.50, 1.50), v(0.0, 0.30, 0.95));
    b.turned(STEEL, place(joint, way, Vec3::Y), &[[-0.05, 0.074], [-0.05, 0.081], [0.05, 0.081], [0.05, 0.074]], 24);
    band(b, joint + way.normalize() * 0.02, way, 0.081);
    b.beam(ALLOY, &[(v(0.375, 0.56, 1.66), [0.074, 0.074]), (v(0.382, 0.598, 1.78), [0.112, 0.140]), (v(0.392, 0.665, 1.97), [0.122, 0.168]), (v(0.405, 0.733, 2.18), [0.125, 0.174]), (v(0.413, 0.797, 2.37), [0.122, 0.168])], Vec3::Y, 3.6, (5, 24), Some(&|p, _| ([-1.0, p.z - 2.22, 1.0], [-9.0; 2], 0.0)));
    let end = place(v(0.413, 0.797, 2.37), v(0.04, 0.33, 1.0), Vec3::Y);
    // its end is drawn in to a hole a hand wide
    b.beam(BLACK, &[(-0.035f32, [0.128f32, 0.174f32]), (0.02, [0.128, 0.174]), (0.07, [0.118, 0.155]), (0.14, [0.085, 0.100])].map(|(y, r)| (end.transform_point3(v(0.0, y, 0.0)), r)), Vec3::Y, 3.6, (5, 32), None);
    b.turned(STEEL, end, &[[0.10, 0.030], [0.10, 0.066], [0.165, 0.066], [0.165, 0.058], [0.10, 0.056]], 28);
    // rivets round it, and the strap it hangs on
    for k in 0..14 {
        let (s, c) = ((k as f32 + 0.5) / 14.0 * std::f32::consts::TAU).sin_cos();
        let round = |a: f32| a.signum() * a.abs().powf(2.0 / 3.6);
        let (x, y) = (0.128 * round(c), 0.174 * round(s));
        let out = v(c.signum() * (x / 0.128).abs().powf(2.6) / 0.128, 0.0, s.signum() * (y / 0.174).abs().powf(2.6) / 0.174).normalize();
        b.turned(STEEL, place(end.transform_point3(v(x, -0.012, y)), end.transform_vector3(out), Vec3::Y), &[[0.0, 0.009], [0.004, 0.007], [0.006, 0.003]], 8);
    }
    b.beam(BLACK, &[(v(0.3985, 0.700, 2.075), [0.130, 0.179]), (v(0.4015, 0.716, 2.125), [0.131, 0.180])], Vec3::Y, 3.6, (2, 28), None);
    b.beam(BLACK, &[(v(0.34, 0.85, 2.10), [0.014, 0.03]), (v(0.275, 1.05, 2.02), [0.012, 0.028]), (v(0.25, 1.20, 1.98), [0.012, 0.03])], Vec3::Z, 4.0, (4, 10), None);
    bolt(b, v(0.30, 1.04, 2.02), Vec3::X, 0.02);
    // what the right foot pushes: a small pump, what it drinks from, and its hose
    b.turned(BLACK, place(v(0.352, -0.20, 0.66), v(0.0, 1.0, 0.10), Vec3::Z), &[[0.0, 0.018], [0.02, 0.030], [0.16, 0.030], [0.17, 0.036], [0.20, 0.036], [0.21, 0.026]], 16);
    b.turned(RUBBER, place(v(0.352, -0.29, 0.651), v(0.0, 1.0, 0.10), Vec3::Z), &[[0.0, 0.010], [0.02, 0.022], [0.03, 0.017], [0.045, 0.024], [0.055, 0.019], [0.07, 0.027], [0.095, 0.026]], 12);
    b.rod(STEEL, v(0.352, -0.40, 0.62), v(0.352, -0.27, 0.652), 0.010, 8);
    b.plate(BLACK, across(0.352, 0.05, 0.70), &side(&smooth(&[[0.06, 0.0], [0.04, 0.04], [-0.05, 0.04], [-0.06, 0.0], [-0.05, -0.04], [0.04, -0.04]], 3)), 0.030, 0.008, None);
    for y in [-0.12, -0.03] { bolt(b, v(0.382, y, 0.672 + 0.1 * (y + 0.12)), Vec3::X, 0.016); }
    cable(b, &[[0.352, 0.01, 0.675], [0.33, 0.06, 0.62], [0.27, 0.02, 0.58], [0.25, -0.10, 0.62]], 0.012);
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
        b.turned(TUBE, on(0.0), &[[-0.80, 0.088], [-0.795, 0.102], [-0.70, 0.104], [-0.69, 0.097], [0.22, 0.099], [0.44, 0.102], [0.70, 0.099], [0.86, 0.097], [0.87, 0.085], [0.89, 0.085], [0.895, 0.05], [0.875, 0.045]], 28);
        b.turned(BRIGHT, on(0.862), &[[0.0, 0.088], [0.02, 0.088], [0.03, 0.075]], 24);
        b.turned(STEEL, on(0.89), &[[0.0, 0.035], [0.02, 0.035], [0.025, 0.02]], 6);
        // the seal at its end, and a ring that says how far it went
        b.turned(RUBBER, on(-0.80), &[[-0.028, 0.080], [-0.026, 0.092], [-0.012, 0.099], [0.0, 0.099]], 28);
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
        for h in [-0.028, 0.028] { bolt(b, perch + along * h + v(0.0, 0.035, -0.052), Vec3::Y, 0.011); }
        bolt(b, perch + v(0.045, 0.028, -0.14), Vec3::Y, 0.015);
        // straps that keep the hoses at the bars
        for k in [0.62f32, 1.05] { let p = v(0.50, 1.045, 0.54).lerp(v(0.33, 0.945, 0.455), k - 0.5); b.turned(RUBBER, place(p, v(0.17, 0.10, 0.085), Vec3::Y), &[[-0.010, 0.046], [-0.010, 0.051], [0.010, 0.051], [0.010, 0.046]], 14); }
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
    // on the right the brake's pump with its lid, and what the gas cable goes into; on the left a button to stop the engine
    let perch = grip - along * 0.36;
    let to = perch + v(-0.085, 0.022, -0.085);
    b.beam(COVER, &[(to + v(0.10, 0.0, -0.02), [0.026, 0.026]), (to + v(0.02, 0.0, 0.0), [0.034, 0.034]), (to + v(-0.10, -0.006, 0.02), [0.030, 0.030])], Vec3::Y, 3.0, (4, 14), None);
    b.brick(COVER, place(to + v(0.0, 0.045, 0.0), v(0.04, 1.0, 0.1), Vec3::Z), v(0.068, 0.026, 0.042), 0.010);
    b.brick(BLACK, place(to + v(0.003, 0.076, 0.007), v(0.04, 1.0, 0.1), Vec3::Z), v(0.071, 0.006, 0.045), 0.003);
    for x in [-0.052, 0.052] { b.turned(STEEL, place(to + v(x, 0.082, 0.007), Vec3::Y, Vec3::Z), &[[0.0, 0.011], [0.005, 0.009], [0.006, 0.004]], 10); }
    let on = place(grip - along * 0.285, along, Vec3::Y);
    b.turned(DARK, on, &[[-0.035, 0.052], [-0.032, 0.076], [-0.004, 0.080], [0.0, 0.070], [0.004, 0.080], [0.030, 0.076], [0.034, 0.055]], 26);
    b.rod(DARK, on.transform_point3(v(0.0, 0.0, 0.06)), on.transform_point3(v(0.0, 0.0, 0.06)) + v(-0.09, -0.035, -0.06), 0.024, 12);
    let (left, way) = (v(-1.0, 1.0, 1.0) * (grip - along * 0.29), v(-1.0, 1.0, 1.0) * along);
    b.turned(DARK, place(left, way, Vec3::Y), &[[-0.022, 0.052], [-0.020, 0.062], [0.020, 0.062], [0.022, 0.052]], 20);
    b.brick(DARK, place(left + v(0.0, 0.035, 0.055), v(0.0, 0.5, 1.0), Vec3::X), v(0.024, 0.020, 0.028), 0.007);
    b.turned(MAIN, place(left + v(0.0, 0.045, 0.074), v(0.0, 0.5, 1.0), Vec3::X), &[[0.0, 0.017], [0.012, 0.017], [0.016, 0.012]], 14);
    // a pad on the bars
    b.beam(MAIN, &[(v(-0.21, 0.975, 0.43), [0.06, 0.035]), (v(-0.17, 0.985, 0.43), [0.085, 0.05]), (v(0.17, 0.985, 0.43), [0.085, 0.05]), (v(0.21, 0.975, 0.43), [0.06, 0.035])], Vec3::Y, 4.0, (5, 20), Some(&|p, o| ([p.x.abs() - 0.145, 9.0, 1.0], [0.5 + p.x / 0.33, 0.5 + (p.z - 0.425) / 0.115], if o.y > 0.3 { 1.0 } else { 0.0 })));
    // the plate with the number: how far along the fork, how far ahead at the middle and the sides, how wide
    let some = [(0.17f32, 0.255f32, 0.20f32, 0.17f32), (0.27, 0.295, 0.19, 0.235), (0.45, 0.325, 0.17, 0.29), (0.63, 0.328, 0.155, 0.318), (0.82, 0.305, 0.145, 0.335), (0.96, 0.265, 0.14, 0.31), (1.04, 0.23, 0.14, 0.27)];
    let rows: Vec<Vec<Vec3>> = some.iter().map(|(a, m, s, w)| vec![fork(-w, *a, *s), fork(-w * 0.66, *a, m - 0.012), fork(-w * 0.66, *a, m - 0.012), fork(0.0, *a, *m), fork(w * 0.66, *a, m - 0.012), fork(w * 0.66, *a, m - 0.012), fork(*w, *a, *s)]).collect();
    let plate: Mark = &|p, o| {
        if o.z > -0.2 { return PLAIN; }
        let along = p.dot(fork(0.0, 1.0, 0.0));
        ([(0.20 - along).max(along - 0.985 + p.x.abs() * 0.25), along - 0.235, 1.0], [0.5 - p.x / 0.64, 0.5 - (along - 0.60) / 0.58], -1.0)
    };
    b.corner = 0.09;
    b.pressed(WHITE, &rows, (9, 6), 0.022, Some(plate));
    b.corner = 0.0;
    // the front fender: how high it is at the middle, how wide, and how far down its lips go
    let some = [(-1.91f32, -0.085f32, 0.03f32, 0.004f32), (-1.875, -0.062, 0.09, 0.012), (-1.78, -0.005, 0.14, 0.024), (-1.62, 0.08, 0.185, 0.036), (-1.42, 0.165, 0.215, 0.05), (-1.08, 0.275, 0.25, 0.065), (-0.72, 0.358, 0.265, 0.085), (-0.38, 0.375, 0.24, 0.08), (-0.10, 0.31, 0.20, 0.05), (0.14, 0.198, 0.19, 0.035), (0.32, 0.06, 0.18, 0.03)];
    let rows: Vec<Vec<Vec3>> = ridged(&some);
    let mark: Mark = &|p, o| if o.y < 0.2 { PLAIN } else { ([(p.z + 0.62 - p.x.abs() * 1.4) * 0.6, (p.z + 0.72 - p.x.abs() * 1.4) * 0.6, 1.0], [0.5 + p.x / 0.40, 0.5 + (p.z + 1.22) / 0.222], 2.0) };
    b.pressed(MAIN, &rows, (6, 2), 0.02, Some(mark));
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
        b.turned(CAST, on, &[[axle - 0.10, 0.05], [axle - 0.09, 0.07], [axle + 0.12, 0.085], [axle + 0.24, 0.098], [axle + 0.30, 0.098], [axle + 0.315, 0.085]], 20);
        b.turned(CAST, across(LEG - 0.06, fork(0.0, axle, 0.063).y, fork(0.0, axle, 0.063).z), &[[0.0, 0.088], [0.12, 0.088], [0.13, 0.078]], 20);
        bolt(b, fork(LEG + 0.07, axle, 0.063), Vec3::X, 0.045);
        // two screws pinch the axle, and three hold the guard
        for a in [-0.075, 0.075] { bolt(b, fork(LEG + 0.03, axle + a, 0.135), fork(0.0, 0.0, 1.0), 0.016); }
        for (a, x) in [(axle + 0.20, 0.118), (axle + 0.36, 0.122)] { screw(b, fork(LEG + x, a, 0.055), fork(1.0, 0.0, 0.15).normalize(), STEEL); }
        for h in [axle + 0.17, axle + 0.27] { b.rod(STEEL, fork(LEG - 0.05, h, LIES[1] - 0.085), fork(LEG + 0.05, h, LIES[1] - 0.085), 0.012, 8); }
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
    for y in [-0.06, 0.055] { b.turned(BLACK, place(to + v(-0.070, y, 0.0 - 0.25 * y), -Vec3::X, Vec3::Y), &[[0.0, 0.040], [0.012, 0.038], [0.014, 0.022], [0.010, 0.020]], 18); }
    for y in [-0.105, 0.105] { bolt(b, to + v(-0.055, y, 0.03), -Vec3::X, 0.014); }
    b.turned(STEEL, place(to + v(-0.03, 0.135, 0.04), v(0.0, 1.0, 0.3), Vec3::X), &[[0.0, 0.020], [0.02, 0.020], [0.024, 0.013], [0.05, 0.013]], 8);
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
    b.both(|b| {
        round_weld(b, v(0.291, 0.077, -0.29), v(0.025, -0.15, 0.5), Vec3::X, [0.043, 0.112], 0.011);
        round_weld(b, v(0.31, -0.205, 0.68), v(0.0, -0.08, 0.32), Vec3::X, [0.038, 0.076], 0.010);
        weld(b, &[v(0.247, 0.215, -0.56), v(0.250, 0.218, -0.50), v(0.249, 0.213, -0.44)], 0.010);
        b.turned(STEEL, place(axle + v(0.31, -0.054, 0.205), v(0.0, -0.12, 1.0), Vec3::X), &[[0.0, 0.022], [0.018, 0.022], [0.022, 0.014]], 6);
        bolt(b, v(0.349, -0.175, 0.56), Vec3::X, 0.014);
    });
    bolt(b, v(CHAIN - 0.028, -0.30, 0.34), -Vec3::X, 0.014);
    bolt(b, v(CHAIN - 0.028, -0.32, 0.46), -Vec3::X, 0.014);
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
        let on = place((a + c) / 2.0, c - a, Vec3::X);
        for s in [-1.0, 1.0] { b.brick(CAST, on * Affine3A::from_translation(v(0.0, 0.0, s * wide)), v(0.021, 0.036, 0.0035), 0.0015); }
        b.turned(STEEL, place(a, Vec3::X, Vec3::Y), &[[-0.026, 0.007], [-0.0155, 0.007], [-0.015, 0.013], [0.015, 0.013], [0.0155, 0.007], [0.026, 0.007]], 7);
    }
    // it slides over this, and through that
    b.beam(DARK, &[(pivot() + v(x, 0.075, 0.04), [0.05, 0.014]), (pivot() + v(x, 0.045, 0.22), [0.05, 0.014]), (v(x, 0.16, -0.24), [0.026, 0.010])], Vec3::Y, 4.0, (4, 10), None);
    b.brick(DARK, place(v(x - 0.002, -0.315, 0.40), v(0.0, 1.0, 0.1), Vec3::Z), v(0.025, 0.07, 0.13), 0.012);
    // the brake on the right
    b.brick(COVER, place(axle + v(0.20, 0.20, -0.30), v(0.0, 0.8, 0.5), Vec3::Z), v(0.05, 0.10, 0.06), 0.022);
    b.turned(BLACK, place(axle + v(0.248, 0.20, -0.30), Vec3::X, Vec3::Y), &[[0.0, 0.040], [0.012, 0.038], [0.014, 0.022], [0.010, 0.020]], 18);
    b.beam(ALLOY, &[(axle + v(0.235, 0.0, 0.0), [0.012, 0.06]), (axle + v(0.235, 0.10, -0.16), [0.012, 0.05]), (axle + v(0.235, 0.17, -0.30), [0.012, 0.06])], Vec3::Y, 4.0, (4, 12), None);
    for y in [-0.08, 0.08] { bolt(b, axle + v(0.250, 0.20 + y, -0.30 + 0.05 * y.signum()), Vec3::X, 0.014); }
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
    let wall = b.points.len();
    b.turned(RUBBER, on, &skin, 120);
    let wall = b.points.len() - wall;
    // the name is moulded into its walls four times round, on the bare part between the rim and the knobs
    let on_wall = |r: f32| ((r - rim) / deep).clamp(0.0, 1.0);
    let long = 0.44 / rim; // how much of a turn the letters take
    let from = b.points.len() - wall;
    for p in &mut b.points[from..] {
        let t = on_wall(p.at.y.hypot(p.at.z));
        if p.at.x.abs() < wide * 0.55 || t > 0.6 { continue; }
        let turn = p.at.y.atan2(p.at.z).rem_euclid(std::f32::consts::FRAC_PI_2) - std::f32::consts::FRAC_PI_4;
        let u = 0.5 + turn / long * p.at.x.signum();
        let near = (-0.4..1.4).contains(&u);
        p.print = [if near { u } else { 9.0 * (u - 0.5).signum() }, 0.5 - (t - 0.23) * deep / 0.22];
        p.face = near as u8 as f32;
    }
    for t in [0.12f32, 0.36] {
        // where the wall is at that height
        let k = (0..200).map(|k| shape(0.4 + 0.6 * k as f32 / 200.0)).min_by(|a, b| (on_wall(a[1]) - t).abs().total_cmp(&(on_wall(b[1]) - t).abs())).unwrap();
        for s in [-1.0f32, 1.0] { b.turned(RUBBER, on, &[[k[0] * s - 0.004, k[1]], [k[0] * s, k[1] - 0.005], [k[0] * s + 0.006 * s, k[1]], [k[0] * s, k[1] + 0.005], [k[0] * s - 0.004, k[1]]], 96); }
    }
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
                b.brick(RUBBER, place(turn * v(x, r, 0.0) + out * knob * 0.40, out, turn * Vec3::Z), v(*half, knob * 0.62, *long * if k % 2 == 0 { 1.10 } else { 0.90 }), 0.009);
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
        b.turned(CAST, place(from, to - from, Vec3::X), &[[0.0, 0.0085], [from.distance(to), 0.0095]], 5);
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
    b.rod(STEEL, v(0.0, rim - 0.12, 0.02), v(0.0, rim, 0.02), 0.012, 8);
    b.turned(STEEL, place(v(0.0, rim - 0.05, 0.02), -Vec3::Y, Vec3::X), &[[0.0, 0.026], [0.014, 0.026], [0.018, 0.018]], 6);
    // and what keeps the tyre from creeping round
    let turn = Quat::from_rotation_x(1.9);
    b.rod(STEEL, turn * v(0.0, rim - 0.10, 0.0), turn * v(0.0, rim, 0.0), 0.014, 8);
    b.turned(STEEL, place(turn * v(0.0, rim - 0.045, 0.0), turn * -Vec3::Y, Vec3::X), &[[0.0, 0.030], [0.016, 0.030], [0.022, 0.020]], 6);
}

fn build() -> Vec<Part> {
    let of: [(usize, fn(&mut Build)); 6] = [
        (FRAME, |b| { frame(b); engine(b); seat(b); b.both(plastics); rear_fender(b); }),
        (UPPER, upper), (LOWER, lower), (ARM, swingarm),
        (FRONT, |b| wheel(b, false)), (REAR, |b| wheel(b, true)),
    ];
    let all: Vec<(Part, Vec<std::ops::Range<usize>>)> = of.into_par_iter().map(|(part, f)| { let mut b = Build::default(); f(&mut b); (Part { part, points: b.points, index: b.index }, b.smalls) }).collect();
    // light gets less into what is covered. A wheel turns, so only it itself covers it.
    let at = rest_pose().parts.map(|a| a.as_affine3a_or());
    let some = |parts: &[usize]| {
        let mut big = vec![];
        for (p, smalls) in all.iter().filter(|p| parts.contains(&p.0.part)) {
            let mut next = smalls.iter().peekable();
            for (k, t) in p.index.chunks_exact(3).enumerate() {
                while next.peek().is_some_and(|s| s.end <= k * 3) { next.next(); }
                if next.peek().is_some_and(|s| s.start <= k * 3) { continue; }
                big.push([0, 1, 2].map(|c| at[p.part].transform_point3(p.points[t[c] as usize].at)));
            }
        }
        Shade::new(big)
    };
    let shades = [some(&[FRAME, UPPER, LOWER, ARM, FRONT, REAR]), some(&[FRONT]), some(&[REAR])];
    let mut all: Vec<Part> = all.into_iter().map(|p| p.0).collect();
    for p in &mut all {
        let shade = &shades[match p.part { FRONT => 1, REAR => 2, _ => 0 }];
        let places: Vec<_> = p.points.iter().map(|q| (at[p.part].transform_point3(q.at), at[p.part].transform_vector3(q.out))).collect();
        for (q, o) in p.points.iter_mut().zip(shade.open(&places, 1.6)) { q.open = o; }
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
