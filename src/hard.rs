//! What is hard on boots and gloves: plates, straps, buckles, soles and pads. They have sharp edges, which nothing sculpted
//! has, so they are put together like the bike. Each keeps its shape and goes with the bones that hold its middle.
use glam::Affine3A;

use super::*;
use crate::build::{place, Build, Mark, Shade};

// which of its panels each is coloured like, plus one, and 0 for the piece itself
const MAIN: u8 = 1;
const RUBBER: u8 = 2;
const SLATE: u8 = 3;
const PALE: u8 = 4;

/// Out from a place until the skin of something solid is reached, and so much further.
fn onto(solid: &dyn Fn(Vec3) -> f32, from: Vec3, way: Vec3, further: f32) -> Vec3 {
    let mut r = 0.46;
    for _ in 0..60 {
        let d = solid(from + way * r);
        r -= d * 0.7;
        if d.abs() < 2e-4 { break; }
    }
    from + way * (r + further)
}

fn turned(x: Vec3, y: Vec3, degrees: f32) -> Vec3 {
    let (s, c) = degrees.to_radians().sin_cos();
    x * c + y * s
}

/// A buckle on a strap: its base, a lever that lies on it, and the pin that the lever turns on.
fn buckle(b: &mut Build, at: Vec3, out: Vec3, along: Vec3) {
    let on = place(at, out, along);
    b.brick(SLATE, on, v(0.043, 0.010, 0.064), 0.006);
    let lever = on * Affine3A::from_translation(v(0.0, 0.017, 0.006)) * Affine3A::from_rotation_x(0.07);
    b.brick(MAIN, lever, v(0.027, 0.007, 0.052), 0.005);
    for x in [-0.036, 0.036] { b.brick(SLATE, on * Affine3A::from_translation(v(x, 0.018, -0.032)), v(0.006, 0.012, 0.022), 0.003); }
    let (a, c) = (on.transform_point3(v(-0.044, 0.020, -0.040)), on.transform_point3(v(0.044, 0.020, -0.040)));
    b.rod(PALE, a, c, 0.008, 10);
}

fn boot(b: &mut Build, own: &Body) {
    let solid = |p: Vec3| own.boots(p);
    let leg = |t: f32, degrees: f32, further: f32| {
        let r = own.leg.ring(t, [0.0; 3]);
        onto(&solid, r.at, turned(r.right, r.ahead, degrees), further)
    };
    let net = |ts: &[f32], some: &[(f32, f32)], less: &dyn Fn(f32) -> f32| ts.iter().map(|t| some.iter().map(|(a, h)| leg(*t, 90.0 + (a - 90.0) * less(*t), *h)).collect::<Vec<_>>()).collect::<Vec<_>>();
    // the plate over the shin, with an edge down either side, and another on top of it
    let narrow = |t: f32| 1.0 - 0.28 * step(1.5, 1.8, t);
    b.pressed(PALE, &net(&[1.325, 1.36, 1.45, 1.55, 1.65, 1.755, 1.785], &[(18.0, 0.011), (30.0, 0.017), (48.0, 0.020), (48.0, 0.020), (90.0, 0.030), (132.0, 0.020), (132.0, 0.020), (150.0, 0.017), (162.0, 0.011)], &narrow), (3, 4), 0.016, None);
    b.pressed(MAIN, &net(&[1.36, 1.385, 1.5, 1.61, 1.635], &[(60.0, 0.026), (68.0, 0.036), (90.0, 0.043), (112.0, 0.036), (120.0, 0.026)], &narrow), (4, 4), 0.012, None);
    // the name on the plate behind, in the middle of it
    let back = own.leg.ring(1.52, [0.0; 3]);
    let middle = leg(1.52, 276.0, 0.0);
    let name: Mark = &|p, o| {
        if o.dot(back.ahead) > -0.3 { return crate::build::PLAIN; }
        let q = p - middle;
        (crate::build::PLAIN.0, [0.5 + q.dot(back.right) / 0.34, 0.5 + q.dot(own.leg.ways[1]) / 0.105], 1.0)
    };
    // round the calf, and rubber inside where the leg holds the bike
    b.pressed(PALE, &net(&[1.335, 1.37, 1.55, 1.70, 1.74], &[(222.0, 0.012), (236.0, 0.017), (280.0, 0.020), (324.0, 0.017), (338.0, 0.012)], &|_| 1.0), (3, 4), 0.016, Some(name));
    b.pressed(RUBBER, &net(&[1.40, 1.43, 1.62, 1.83, 1.86], &[(172.0, 0.009), (180.0, 0.012), (196.0, 0.014), (210.0, 0.012), (217.0, 0.009)], &|_| 1.0), (3, 3), 0.012, None);
    for k in 0..7 {
        let t = 1.45 + k as f32 * 0.06;
        b.beam(RUBBER, &[(leg(t, 181.0, 0.015), [0.006, 0.010]), (leg(t, 196.0, 0.019), [0.006, 0.010]), (leg(t, 210.0, 0.015), [0.006, 0.010])], own.leg.ways[1], 3.0, (3, 8), None);
    }
    // three straps from the inside round the front to a buckle on the outside, with the teeth it holds them by
    for at in [1.41f32, 1.55, 1.70] {
        let high = |a: f32| 0.031 + 0.022 * step(22.0, 62.0, a) * step(158.0, 118.0, a);
        let lean = |a: f32| at + (a - 90.0) / 90.0 * 0.012;
        let rows: Vec<Vec<Vec3>> = [-0.024f32, 0.024].map(|w| (0..=15).map(|k| { let a = -14.0 + k as f32 * 12.0; leg(lean(a) + w, a, high(a)) }).collect()).to_vec();
        b.pressed(SLATE, &rows, (2, 2), 0.013, None);
        let r = own.leg.ring(at, [0.0; 3]);
        for k in 0..6 {
            let a = 27.0 + k as f32 * 6.0;
            b.brick(SLATE, place(leg(lean(a), a, high(a) + 0.008), turned(r.right, r.ahead, a), own.leg.ways[1]), v(0.0055, 0.004, 0.024), 0.002);
        }
        let out = turned(r.right, r.ahead, 4.0);
        buckle(b, leg(lean(4.0), 4.0, 0.044), out, out.cross(own.leg.ways[1]).normalize() * out.cross(own.leg.ways[1]).dot(r.ahead).signum());
        b.brick(SLATE, place(leg(lean(163.0), 163.0, 0.030), turned(r.right, r.ahead, 163.0), own.leg.ways[1]), v(0.024, 0.009, 0.036), 0.005);
    }
    // the foot, whose y is up and whose z is behind
    let on = Affine3A::from_mat3_translation(own.at[FOOT + 1].matrix3.as_mat3(), own.at[FOOT + 1].translation.as_vec3());
    let foot = |p: Vec3| own.boots(on.transform_point3(p));
    // it goes over the instep, in front of the leg: the leg itself is in the way of a ray from outside
    let (up, along) = (v(0.0, 0.62, -0.785), v(0.0, 0.785, 0.62));
    let middle = v(0.0, -0.16, -0.16);
    let instep = |a: f32, w: f32, h: f32| {
        let (from, way) = (middle + along * w, turned(Vec3::X, up, a));
        let far = (10..400).map(|k| k as f32 * 0.001).find(|r| foot(from + way * *r) > 0.0).unwrap_or(0.4);
        on.transform_point3(from + way * (far + h))
    };
    let rows: Vec<Vec<Vec3>> = [-0.034f32, 0.034].map(|w| (0..=16).map(|k| instep(-20.0 + k as f32 * 13.75, w, 0.014)).collect()).to_vec();
    b.pressed(SLATE, &rows, (2, 2), 0.013, None);
    let out = turned(Vec3::X, up, 14.0);
    buckle(b, instep(14.0, 0.0, 0.028), on.transform_vector3(out), on.transform_vector3(turned(Vec3::X, up, 104.0)));
    for k in 0..5 {
        let a = 46.0 + k as f32 * 7.0;
        b.brick(SLATE, place(instep(a, 0.0, 0.022), on.transform_vector3(turned(Vec3::X, up, a)), on.transform_vector3(along)), v(0.0055, 0.004, 0.026), 0.002);
    }
    // a cup round the heel
    let rows: Vec<Vec<Vec3>> = [-0.243f32, -0.20, -0.125, -0.065, -0.045].map(|y| (0..=10).map(|k| {
        let a = (-12.0 + k as f32 * 20.4f32).to_radians();
        // lower at its ends than behind
        let low = y - 0.05 * (1.0 - a.sin().max(0.0)) * ((y + 0.228) / 0.183);
        on.transform_point3(onto(&foot, v(0.0, low, 0.02), v(a.cos(), 0.0, a.sin()), 0.010))
    }).collect()).to_vec();
    b.pressed(SLATE, &rows, (3, 2), 0.013, None);
    // an arm on either side from the ankle up to the shaft, which only lets it bend forward
    for (s, a) in [(1.0f32, 352.0f32), (-1.0, 190.0)] {
        let low = on.transform_point3(onto(&foot, v(0.0, 0.0, 0.05), Vec3::X * s, 0.006));
        let line = [(low, [0.040, 0.008]), (low.lerp(leg(1.86, a, 0.016), 0.55), [0.030, 0.008]), (leg(1.86, a, 0.016), [0.028, 0.008]), (leg(1.76, a, 0.014), [0.036, 0.008])];
        b.beam(PALE, &line, on.transform_vector3(Vec3::X * s), 3.0, (5, 12), None);
        b.turned(SLATE, place(leg(1.785, a, 0.020), on.transform_vector3(Vec3::X * s), Vec3::Y), &[[-0.01, 0.017], [0.006, 0.017], [0.010, 0.012], [0.010, 0.004]], 12);
    }
    // where the ankle turns
    for s in [1.0f32, -1.0] {
        let at = on.transform_point3(onto(&foot, v(0.0, 0.0, 0.05), Vec3::X * s, 0.010));
        b.turned(SLATE, place(at, on.transform_vector3(Vec3::X * s), Vec3::Y), &[[-0.02, 0.058], [0.006, 0.058], [0.013, 0.050], [0.013, 0.036], [0.008, 0.033], [0.008, 0.022], [0.014, 0.019], [0.014, 0.004]], 28);
    }
    // the sole: a thick one with bars across, and a thin one on top that stands out a little
    let round = |x: f32, r: f32| if x < r { r - (r * r - (r - x.max(0.0)).powi(2)).max(0.0).sqrt() } else { 0.0 };
    let wide = |z: f32| {
        let w = if z > -0.1 { 0.128 + 0.02 * step(0.05, -0.1, z) } else { 0.148 + 0.05 * step(-0.1, -0.45, z) - 0.065 * step(-0.55, -0.78, z) };
        w - round(0.23 - z, 0.12) - round(z + 0.80, 0.16) * 0.8
    };
    let zs: Vec<f32> = (0..=36).map(|k| { let c = 1.0 - (k as f32 / 36.0 * std::f32::consts::PI).cos(); -0.80 + 1.03 * c / 2.0 }).collect();
    let around = |more: f32| zs.iter().map(|z| [wide(*z) + more, *z * (1.0 + more)]).chain(zs.iter().rev().map(|z| [-wide(*z) - more, *z * (1.0 + more)])).collect::<Vec<_>>();
    let layer = |b: &mut Build, stuff: u8, more: f32, low: f32, high: f32, bevel: f32| b.plate(stuff, on * Affine3A::from_translation(v(0.0, (low + high) / 2.0, 0.0)), &around(more), (high - low) / 2.0, bevel, None);
    layer(b, RUBBER, 0.004, -0.300, -0.258, 0.006);
    layer(b, SLATE, 0.010, -0.258, -0.240, 0.005);
    // coloured where the peg goes
    b.plate(MAIN, on * Affine3A::from_translation(v(0.0, -0.279, -0.145)), &[[-0.153, -0.060], [-0.153, 0.060], [0.153, 0.060], [0.153, -0.060]], 0.013, 0.004, None);
    for k in 0..15 {
        let z = -0.745 + k as f32 * 0.066;
        if (-0.20..-0.09).contains(&z) { continue; } // the arch
        b.brick(RUBBER, on * Affine3A::from_translation(v(0.0, -0.304, z)), v(wide(z) * 0.94, 0.008, 0.019), 0.004);
    }
    // the cap on the toe has an edge of its own
    b.beam(SLATE, &(0..=14).map(|k| { let a = -28.0 + k as f32 * 16.857; (on.transform_point3(onto(&foot, v(0.0, -0.17, -0.505), turned(Vec3::X, Vec3::Y, a), 0.001)), [0.010, 0.006]) }).collect::<Vec<_>>(), on.transform_vector3(Vec3::Z), 2.6, (2, 8), None);
}

/// A pad with a rounded outline that rises to a flat top.
fn pad(b: &mut Build, stuff: u8, on: Affine3A, half: Vec3) {
    let outline: Vec<[f32; 2]> = (0..20).map(|k| {
        let (s, c) = (k as f32 / 20.0 * std::f32::consts::TAU).sin_cos();
        [half.x * c.signum() * c.abs().powf(0.6), half.z * s.signum() * s.abs().powf(0.6)]
    }).collect();
    b.plate(stuff, on, &outline, half.y, half.y * 1.1, None);
}

fn glove(b: &mut Build, own: &Body) {
    let on = Affine3A::from_mat3_translation(own.at[HAND + 1].matrix3.as_mat3(), own.at[HAND + 1].translation.as_vec3());
    let solid = |p: Vec3| own.gloves(on.transform_point3(p));
    for k in 0..4 {
        let some = finger(k);
        // pads on the back of each finger, between its joints, and one on its knuckle
        for (n, (from, to)) in [(0.20f32, 0.50f32), (0.58, 0.86)].into_iter().enumerate() {
            let (a, c) = (some[0].0.lerp(some[1].0, from), some[0].0.lerp(some[1].0, to));
            let along = (c - a).normalize();
            let out = Vec3::X.cross(along).normalize();
            let out = if out.z < 0.0 { -out } else { out };
            let at = onto_near(&solid, (a + c) / 2.0, out, -0.001);
            pad(b, PALE, on * place(at, out, along), v(0.024 - 0.003 * n as f32, 0.0035, (c - a).length() * 0.5));
        }
        let x = some[0].0.x;
        let out = v(0.0, 0.35, 1.0).normalize();
        let at = onto_near(&solid, v(x, 0.238, 0.05), out, -0.001);
        pad(b, PALE, on * place(at, out, Vec3::Y), v(0.036, 0.0045, 0.034));
    }
    // what closes it at the wrist
    let back = -on.matrix3.transpose().mul_vec3(own.arm.ways[1]).normalize();
    let front = Vec3::X.cross(back).normalize();
    let front = if front.z < 0.0 { -front } else { front };
    let net: Vec<Vec<Vec3>> = [-0.012f32, 0.042].map(|t| (0..=8).map(|k| on.transform_point3(onto_near(&solid, v(0.0, 0.03, 0.01) + back * t, turned(Vec3::X, front, 20.0 + k as f32 * 16.0), 0.006))).collect()).to_vec();
    b.pressed(PALE, &net, (2, 2), 0.010, None);
    // the end of the strap, that one pulls at, and a loop on the inside to get in by
    let tab: Vec<Vec<Vec3>> = [-0.004f32, 0.034].map(|t| (0..=3).map(|k| on.transform_point3(onto_near(&solid, v(0.0, 0.03, 0.01) + back * t, turned(Vec3::X, front, 26.0 + k as f32 * 15.0), 0.013))).collect()).to_vec();
    b.pressed(MAIN, &tab, (2, 2), 0.008, None);
    let pull: Vec<_> = [(0.040f32, 0.004f32), (0.075, 0.014), (0.115, 0.014), (0.150, 0.004)].map(|(t, h)| (on.transform_point3(onto_near(&solid, v(0.0, 0.03, 0.01) + back * t, -front, h)), [0.022, 0.004])).to_vec();
    b.beam(RUBBER, &pull, on.transform_vector3(-front), 3.0, (4, 8), None);
}

/// The same for something small: it starts nearer.
fn onto_near(solid: &dyn Fn(Vec3) -> f32, from: Vec3, way: Vec3, further: f32) -> Vec3 {
    let mut r = 0.16;
    while r > 0.0 && solid(from + way * r) > 0.0 { r -= 0.001; }
    from + way * (r + further)
}

/// All of them, for both sides. Each is told apart from the others.
pub fn parts(own: &Body, stuff: Stuff) -> Build {
    let mut b = Build { small: true, ..Build::default() };
    b.both(|b| if stuff == Stuff::Boots { boot(b, own) } else { glove(b, own) });
    b
}

/// Puts them on a boot or a glove that has been sculpted.
pub fn worn(own: &Body, mut g: Piece) -> Piece {
    let mut b = parts(own, g.stuff);
    let first = g.points.len();
    for part in &b.smalls {
        let some = &b.index[part.clone()];
        let middle = some.iter().map(|k| b.points[*k as usize].at).sum::<Vec3>() / some.len().max(1) as f32;
        let (bones, shares) = strongest(&own.held(g.stuff, middle));
        for k in some { let p = &mut b.points[*k as usize]; (p.bones, p.shares) = (bones, shares); }
    }
    for p in &mut b.points {
        let what = p.panels[3] as usize;
        p.panels = std::array::from_fn(|k| if k + 1 == what { 1.0 } else { -1.0 });
    }
    g.index.extend(b.index.iter().map(|k| k + first as u32));
    g.points.append(&mut b.points);
    // they keep light from each other and from what they lie on
    let shade = Shade::new(g.index.chunks_exact(3).map(|t| [0, 1, 2].map(|k| g.points[t[k] as usize].at)).collect());
    let open = shade.open(&g.points.iter().map(|p| (p.at, p.out)).collect::<Vec<_>>(), 0.22);
    for (p, o) in g.points.iter_mut().zip(open) { p.open = p.open.min(0.25 + 0.75 * o); }
    g
}
