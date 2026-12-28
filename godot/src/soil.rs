//! The surface of dirt from close by: clods, pebbles and grit on a square that goes on past its edges.
use glam::{IVec2, Vec2};
use rayon::prelude::*;

pub const SIDE: usize = 1024;
pub const FEET: f32 = 8.0; // what the square covers

fn chance(p: IVec2, salt: u32) -> f32 {
    let mut h = (p.x as u32).wrapping_mul(0x9E37_79B1) ^ (p.y as u32).wrapping_mul(0x85EB_CA77) ^ salt.wrapping_mul(0xC2B2_AE3D);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.0
}

/// Hills and hollows without a pattern, `n` of them along a side.
pub fn noise(p: Vec2, n: i32, salt: u32) -> f32 {
    let q = p * n as f32;
    let (c, f) = (q.floor(), q - q.floor());
    let s = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let v = |x, y| chance((c.as_ivec2() + IVec2::new(x, y)).rem_euclid(IVec2::splat(n)), salt) * 2.0 - 1.0;
    let (a, b) = (v(0, 0) + (v(1, 0) - v(0, 0)) * s.x, v(0, 1) + (v(1, 1) - v(0, 1)) * s.x);
    a + (b - a) * s.y
}

/// Lumps lying about, `n` places for one along a side and so many of a hundred taken. Feet high.
fn lumps(p: Vec2, n: i32, share: f32, salt: u32) -> f32 {
    let q = p * n as f32;
    let c = q.floor().as_ivec2();
    let mut most = 0.0f32;
    for (x, y) in (-1..=1).flat_map(|y| (-1..=1).map(move |x| (x, y))) {
        let k = c + IVec2::new(x, y);
        let r = |s| chance(k.rem_euclid(IVec2::splat(n)), salt + s);
        if r(0) > share { continue; }
        let mid = k.as_vec2() + Vec2::new(0.25 + 0.5 * r(1), 0.25 + 0.5 * r(2));
        let d = Vec2::from_angle(r(3) * 6.3).rotate(q - mid) * Vec2::new(1.0, 1.0 + 0.7 * r(4));
        let size = 0.2 + 0.35 * r(5) * r(5) + 0.05 * noise(p, n * 5, salt + 9);
        let up = 1.0 - (d.length() / size).powi(2);
        if up > 0.0 { most = most.max(up.sqrt() * size * 0.7); }
    }
    most * FEET / n as f32
}

/// Which way it faces across and down, how high it is, and how open to the sky: four bytes a pixel.
pub fn make() -> Vec<u8> {
    let h: Vec<f32> = (0..SIDE * SIDE).into_par_iter().map(|k| {
        let p = Vec2::new((k % SIDE) as f32, (k / SIDE) as f32) / SIDE as f32;
        let bend = p + Vec2::new(noise(p, 6, 71), noise(p, 6, 72)) * 0.02;
        let rough: f32 = [(5, 0.05), (11, 0.034), (23, 0.024), (47, 0.017), (97, 0.011), (193, 0.007)].iter().enumerate().map(|(i, (n, a))| noise(bend, *n, i as u32) * a).sum();
        rough + lumps(bend, 13, 0.07, 20).max(lumps(p, 34, 0.12, 40)).max(lumps(p, 80, 0.3, 60)) * 0.6
    }).collect();
    let get = |x: i32, y: i32| h[y.rem_euclid(SIDE as i32) as usize * SIDE + x.rem_euclid(SIDE as i32) as usize];
    let step = FEET / SIDE as f32;
    let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    (0..SIDE * SIDE).into_par_iter().flat_map_iter(|k| {
        let (x, y) = ((k % SIDE) as i32, (k / SIDE) as i32);
        let n = glam::Vec3::new(get(x - 1, y) - get(x + 1, y), 2.0 * step, get(x, y - 1) - get(x, y + 1)).normalize();
        let round: f32 = (0..16).map(|i| { let v = Vec2::from_angle(i as f32 * 2.4) * (2.0 + i as f32 * 1.1); get(x + v.x as i32, y + v.y as i32) }).sum::<f32>() / 16.0;
        [byte(n.x * 0.5 + 0.5), byte(n.z * 0.5 + 0.5), byte(get(x, y) * 2.0 + 0.4), byte(0.5 + (get(x, y) - round) * 9.0)]
    }).collect()
}
