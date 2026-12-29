//! Solid shapes said by how far a point is outside of them, in feet, and what turns them into triangles.
use std::collections::HashMap;

use glam::{IVec3, Vec3};
use rayon::prelude::*;

pub fn step(from: f32, to: f32, x: f32) -> f32 {
    let x = ((x - from) / (to - from)).clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Both together, with a fillet about so wide where they meet.
pub fn join(a: f32, b: f32, soft: f32) -> f32 {
    let h = (soft - (a - b).abs()).max(0.0) / soft;
    a.min(b) - h * h * soft * 0.25
}

/// Only where both are, rounded where they meet.
pub fn meet(a: f32, b: f32, soft: f32) -> f32 {
    -join(-a, -b, soft)
}

/// The first without the second.
pub fn cut(a: f32, b: f32, soft: f32) -> f32 {
    meet(a, -b, soft)
}

pub fn ball(p: Vec3, r: Vec3) -> f32 {
    let (k, l) = ((p / r).length(), (p / (r * r)).length());
    if l < 1e-6 { -r.min_element() } else { k * (k - 1.0) / l }
}

pub fn brick(p: Vec3, half: Vec3, round: f32) -> f32 {
    let q = p.abs() - half + Vec3::splat(round);
    q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - round
}

/// A rod between two points, thicker at one end.
pub fn rod(p: Vec3, a: Vec3, b: Vec3, r: f32, s: f32) -> f32 {
    let t = ((p - a).dot(b - a) / (b - a).length_squared()).clamp(0.0, 1.0);
    (p - a - (b - a) * t).length() - (r + (s - r) * t)
}

/// One place along a tube: where its middle is, which way is right and ahead there, and how wide it is to the right,
/// ahead and behind.
#[derive(Clone, Copy)]
pub struct Ring {
    pub at: Vec3,
    pub right: Vec3,
    pub ahead: Vec3,
    pub wide: Vec3,
}

/// Rings one after another, as limbs and bodies are.
pub struct Tube {
    pub rings: Vec<Ring>,
    ways: Vec<Vec3>, // along it, at each ring
    balls: Vec<(Vec3, f32)>, // around each part between two
    long: Vec<f32>, // how far along each ring is, feet
    square: f32, // 2 is round, more is nearer to a box
}

/// Where a point is by a tube.
#[derive(Clone, Copy)]
pub struct By {
    pub far: f32,
    pub ring: f32, // how many rings along
    pub right: f32, // 1 is on its surface, straight to the right
    pub ahead: f32,
}

impl Tube {
    pub fn of(rings: Vec<Ring>, square: f32) -> Tube {
        let last = rings.len() - 1;
        let ways = (0..=last).map(|k| { let w = rings[k].right.cross(rings[k].ahead); if w.dot(rings[(k + 1).min(last)].at - rings[k.max(1) - 1].at) < 0.0 { -w } else { w } }).collect();
        let balls = rings.windows(2).map(|w| ((w[0].at + w[1].at) / 2.0, w[0].at.distance(w[1].at) / 2.0 + w[0].wide.max(w[1].wide).max_element() * 1.2)).collect();
        let mut long = vec![0.0];
        for w in rings.windows(2) { long.push(long[long.len() - 1] + w[0].at.distance(w[1].at)); }
        Tube { rings, ways, balls, long, square }
    }

    /// Through a few rings, with softly rounded sides and `n` rings between two of them.
    pub fn soft(some: &[Ring], n: usize, square: f32) -> Tube {
        let get = |k: isize| some[k.clamp(0, some.len() as isize - 1) as usize];
        let mut rings = vec![];
        for k in 0..some.len() - 1 {
            for i in 0..n {
                let t = i as f32 / n as f32;
                let (a, b, c, d) = (get(k as isize - 1), get(k as isize), get(k as isize + 1), get(k as isize + 2));
                let of = |f: fn(&Ring) -> Vec3| {
                    let (a, b, c, d) = (f(&a), f(&b), f(&c), f(&d));
                    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
                };
                rings.push(Ring { at: of(|r| r.at), right: of(|r| r.right).normalize(), ahead: of(|r| r.ahead).normalize(), wide: of(|r| r.wide) });
            }
        }
        rings.push(some[some.len() - 1]);
        Tube::of(rings, square)
    }

    /// Where that would be if the tube were straight: to the right, along and ahead, feet.
    pub fn straight(&self, b: &By) -> Vec3 {
        let k = (b.ring as usize).min(self.rings.len() - 2);
        let t = b.ring - k as f32;
        let wide = self.rings[k].wide.lerp(self.rings[k + 1].wide, t);
        Vec3::new(b.right * wide.x, self.long[k] + (self.long[k + 1] - self.long[k]) * t, b.ahead * if b.ahead > 0.0 { wide.y } else { wide.z })
    }

    pub fn by(&self, p: Vec3) -> By {
        const NONE: By = By { far: f32::MAX, ring: 0.0, right: 0.0, ahead: 0.0 };
        // between the planes of two rings it is the smooth way along; past an end, or in a sharp crook, only the nearest
        let (mut near, mut between) = (NONE, NONE);
        for (k, w) in self.rings.windows(2).enumerate() {
            let (middle, wide) = self.balls[k];
            if p.distance(middle) - wide > near.far + 0.1 { continue; }
            let (a, b) = (&w[0], &w[1]);
            let (from, to) = ((p - a.at).dot(self.ways[k]), (p - b.at).dot(self.ways[k + 1]));
            let inside = from >= 0.0 && to <= 0.0 && from - to > 1e-6;
            let way = b.at - a.at;
            let t = if inside { from / (from - to) } else { ((p - a.at).dot(way) / way.length_squared()).clamp(0.0, 1.0) };
            let q = p - a.at - way * t;
            let (right, ahead, wide) = (a.right.lerp(b.right, t), a.ahead.lerp(b.ahead, t), a.wide.lerp(b.wide, t));
            let (x, z) = (q.dot(right), q.dot(ahead));
            let y = if inside { 0.0 } else { (q - right * x - ahead * z).length() };
            let deep = if z > 0.0 { wide.y } else { wide.z };
            let r = Vec3::new(wide.x, wide.x.min(deep) * 0.8, deep);
            let v = Vec3::new(x, y, z) / r;
            let round = v.length();
            let k0 = if self.square > 2.0 { (v.x.abs().powf(self.square) + v.y.abs().powf(self.square) + v.z.abs().powf(self.square)).powf(1.0 / self.square) } else { round };
            let slope = (Vec3::new(x, y, z) / (r * r)).length();
            let far = if slope < 1e-5 { -r.min_element() } else { (k0 - 1.0) * round / slope };
            let it = By { far, ring: k as f32 + t, right: v.x, ahead: v.z };
            if far < near.far { near = it; }
            if inside && far < between.far { between = it; }
        }
        // from one to the other without a step
        let k = step(0.09, 0.02, between.far - near.far);
        if k == 0.0 { return near; }
        let mix = |a: f32, b: f32| a + (b - a) * k;
        By { far: mix(near.far, between.far), ring: mix(near.ring, between.ring), right: mix(near.right, between.right), ahead: mix(near.ahead, between.ahead) }
    }
}

/// The same chance number for the same place every time, 0 to 1.
fn dice(p: IVec3) -> f32 {
    let mut h = (p.x as u32).wrapping_mul(0x8da6b343) ^ (p.y as u32).wrapping_mul(0xd8163841) ^ (p.z as u32).wrapping_mul(0xcb1ab31f);
    h = (h ^ (h >> 13)).wrapping_mul(0x5bd1e995);
    ((h ^ (h >> 15)) & 0xffff) as f32 / 65535.0
}

/// Soft hills and hollows, 0 to 1, about one to a foot.
pub fn hills(p: Vec3) -> f32 {
    let (f, i) = (p - p.floor(), p.floor().as_ivec3());
    let w = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let at = |x, y, z| dice(i + IVec3::new(x, y, z));
    let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let row = |y, z| mix(at(0, y, z), at(1, y, z), w.x);
    mix(mix(row(0, 0), row(1, 0), w.y), mix(row(0, 1), row(1, 1), w.y), w.z)
}

/// Which way a surface faces.
pub fn way(solid: &impl Fn(Vec3) -> f32, p: Vec3, by: f32) -> Vec3 {
    [Vec3::new(1.0, -1.0, -1.0), Vec3::new(-1.0, -1.0, 1.0), Vec3::new(-1.0, 1.0, -1.0), Vec3::ONE].into_iter().map(|v| v * solid(p + v * by)).sum::<Vec3>().normalize_or(Vec3::Y)
}

const BLOCK: i32 = 8;

/// The skin of a solid between two corners of a box, of squares about so large: its points, and four of them a square.
pub fn skin(solid: &(impl Fn(Vec3) -> f32 + Sync), low: Vec3, high: Vec3, size: f32) -> (Vec<Vec3>, Vec<[u32; 4]>) {
    let n = ((high - low) / (size * BLOCK as f32)).ceil().as_ivec3();
    let all: Vec<IVec3> = (0..n.z).flat_map(|z| (0..n.y).flat_map(move |y| (0..n.x).map(move |x| IVec3::new(x, y, z) * BLOCK))).collect();
    let place = |c: IVec3| low + c.as_vec3() * size;
    let reach = size * BLOCK as f32 * 0.87 * 2.0; // to the corners, and some more as the distances are not exact
    let done: Vec<(Vec<(IVec3, Vec3)>, Vec<[IVec3; 4]>)> = all.into_par_iter().filter(|b| solid(place(*b) + size * BLOCK as f32 / 2.0).abs() < reach).map(|b| {
        const M: usize = BLOCK as usize + 1;
        let mut d = [0f32; M * M * M];
        let k = |x: i32, y: i32, z: i32| x as usize + M * (y as usize + M * z as usize);
        for z in 0..=BLOCK { for y in 0..=BLOCK { for x in 0..=BLOCK { d[k(x, y, z)] = solid(place(b + IVec3::new(x, y, z))); } } }
        let (mut points, mut squares) = (vec![], vec![]);
        for z in 0..BLOCK { for y in 0..BLOCK { for x in 0..BLOCK {
            let c = IVec3::new(x, y, z);
            let corner = |i: i32| c + IVec3::new(i & 1, i >> 1 & 1, i >> 2);
            let v: [f32; 8] = std::array::from_fn(|i| { let q = corner(i as i32); d[k(q.x, q.y, q.z)] });
            if v.iter().all(|v| *v > 0.0) || v.iter().all(|v| *v <= 0.0) { continue; }
            let (mut sum, mut some) = (Vec3::ZERO, 0.0);
            for i in 0..8 {
                for by in [1, 2, 4] {
                    if i & by != 0 || (v[i] > 0.0) == (v[i | by] > 0.0) { continue; }
                    let t = v[i] / (v[i] - v[i | by]);
                    sum += corner(i as i32).as_vec3().lerp(corner((i | by) as i32).as_vec3(), t);
                    some += 1.0;
                }
            }
            points.push((b + c, low + (b.as_vec3() + sum / some) * size));
        } } }
        // a square for every line of the grid that goes through the surface, between the four cells around it
        for z in 0..BLOCK { for y in 0..BLOCK { for x in 0..BLOCK {
            let (c, here) = (b + IVec3::new(x, y, z), d[k(x, y, z)] > 0.0);
            for (on, s, t) in [(IVec3::X, IVec3::Y, IVec3::Z), (IVec3::Y, IVec3::Z, IVec3::X), (IVec3::Z, IVec3::X, IVec3::Y)] {
                if here == (d[k(x + on.x, y + on.y, z + on.z)] > 0.0) { continue; }
                let q = [c, c - s, c - s - t, c - t];
                squares.push(if here { [q[3], q[2], q[1], q[0]] } else { q });
            }
        } } }
        (points, squares)
    }).collect();
    let mut index: HashMap<IVec3, u32> = HashMap::new();
    let mut points = vec![];
    for (c, p) in done.iter().flat_map(|d| &d.0) {
        index.insert(*c, points.len() as u32);
        points.push(*p);
    }
    let squares = done.iter().flat_map(|d| &d.1).filter_map(|q| Some([*index.get(&q[0])?, *index.get(&q[1])?, *index.get(&q[2])?, *index.get(&q[3])?])).collect();
    (points, squares)
}

#[cfg(test)]
#[path = "tests/sculpt.rs"]
mod tests;
