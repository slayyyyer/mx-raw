//! Hard parts: what is turned, bent, cut out or pressed. Each is a closed shell that is made to face outward, with an edge
//! wherever it turns sharply.
use std::collections::HashMap;

use glam::{Affine3A, Mat3, Vec2, Vec3};
use rayon::prelude::*;

use crate::figure::Point;

/// The design on it: how far inside of a panel a place is, how far from a thin line, where above 0 that line is at all, and
/// where in a print, above 0 or below 0 for which one.
pub type Mark<'a> = &'a dyn Fn(Vec3, Vec3) -> ([f32; 3], [f32; 2], f32);

pub const PLAIN: ([f32; 3], [f32; 2], f32) = ([-1.0, 9.0, 1.0], [-9.0; 2], 0.0);

#[derive(Default)]
pub struct Build {
    pub points: Vec<Point>, // the fourth panel is what it is made of
    pub index: Vec<u32>,
    pub left: bool, // everything is mirrored
    pub small: bool, // it is too small to keep light from anything else
    pub smalls: Vec<std::ops::Range<usize>>, // where in the index such are
    pub corner: f32, // how round the corners of pressed plastic are, feet
}

/// A place with its y along `way`, and its z as near to `ahead` as can be.
pub fn place(at: Vec3, way: Vec3, ahead: Vec3) -> Affine3A {
    let y = way.normalize();
    let x = y.cross(ahead).normalize_or(y.any_orthonormal_vector());
    Affine3A::from_mat3_translation(Mat3::from_cols(x, y, x.cross(y)), at)
}

/// A smooth way through some points, `n` steps between two of them.
pub fn through<T: Copy + std::ops::Add<Output = T> + std::ops::Mul<f32, Output = T>>(some: &[T], n: usize) -> Vec<T> {
    creased(some, n, &|_| false)
}

/// The same with a corner wherever a point is given twice.
fn creased<T: Copy + std::ops::Add<Output = T> + std::ops::Mul<f32, Output = T>>(some: &[T], n: usize, twice: &dyn Fn(usize) -> bool) -> Vec<T> {
    let get = |k: isize| some[k.clamp(0, some.len() as isize - 1) as usize];
    let mut out = vec![];
    for k in 0..some.len() as isize - 1 {
        if twice(k as usize) { continue; }
        for i in 0..n {
            let t = i as f32 / n as f32;
            let (t2, t3) = (t * t, t * t * t);
            out.push(get(k - 1) * (-0.5 * t + t2 - 0.5 * t3) + get(k) * (1.0 - 2.5 * t2 + 1.5 * t3) + get(k + 1) * (0.5 * t + 2.0 * t2 - 1.5 * t3) + get(k + 2) * (0.5 * t3 - 0.5 * t2));
        }
    }
    out.push(some[some.len() - 1]);
    out
}

impl Build {
    /// A closed shell of squares, any way round. `crease` is the cosine from which an edge is seen.
    pub fn shell(&mut self, stuff: u8, at: &[Vec3], squares: &[[usize; 4]], crease: f32, mark: Option<Mark>) {
        let from = self.index.len();
        // the same place is the same point
        let mut known: HashMap<[i32; 3], usize> = HashMap::new();
        let mut places: Vec<Vec3> = vec![];
        let which: Vec<usize> = at.iter().map(|p| {
            *known.entry((*p * 20000.0).round().as_ivec3().to_array()).or_insert_with(|| { places.push(*p); places.len() - 1 })
        }).collect();
        let mut faces: Vec<[usize; 3]> = squares.iter().flat_map(|q| {
            let q = q.map(|k| which[k]);
            [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]
        }).filter(|t| t[0] != t[1] && t[1] != t[2] && t[2] != t[0]).collect();
        let whole: f32 = faces.iter().map(|t| places[t[0]].dot(places[t[1]].cross(places[t[2]]))).sum();
        if whole < 0.0 { faces.iter_mut().for_each(|t| t.swap(1, 2)); }
        let ways: Vec<Vec3> = faces.iter().map(|t| (places[t[1]] - places[t[0]]).cross(places[t[2]] - places[t[0]])).collect();
        let mut around: Vec<Vec<usize>> = vec![vec![]; places.len()];
        for (k, t) in faces.iter().enumerate() { for c in t { around[*c].push(k); } }
        let mut made: HashMap<(usize, [i32; 3]), u32> = HashMap::new();
        let side = if self.left { Vec3::new(-1.0, 1.0, 1.0) } else { Vec3::ONE };
        for (k, t) in faces.iter().enumerate() {
            let own = ways[k].normalize_or_zero();
            if own == Vec3::ZERO { continue; }
            let mut corner = t.map(|c| {
                let out = around[c].iter().map(|f| ways[*f]).filter(|w| w.normalize_or_zero().dot(own) > crease).sum::<Vec3>().normalize_or(own);
                *made.entry((c, (out * 500.0).round().as_ivec3().to_array())).or_insert_with(|| {
                    let ([a, b, c2], mut print, face) = mark.map_or(PLAIN, |m| m(places[c], out));
                    if self.left && print[0] > -1.0 { print[0] = 1.0 - print[0]; } // letters still read the right way
                    self.points.push(Point { at: places[c] * side, out: out * side, open: 1.0, panels: [a, b, c2, stuff as f32], print, face, loose: 0.0, bones: [0; 4], shares: [1.0, 0.0, 0.0, 0.0] });
                    self.points.len() as u32 - 1
                })
            });
            if self.left { corner.swap(1, 2); }
            self.index.extend(corner);
        }
        if self.small { self.smalls.push(from..self.index.len()); }
    }

    /// What is made in here is small.
    pub fn little(&mut self, f: impl FnOnce(&mut Build)) {
        let was = std::mem::replace(&mut self.small, true);
        f(self);
        self.small = was;
    }

    /// Rows of points, each a ring, one after another. A ring of its own at each end closes it, unless it bites its tail.
    fn rings(&mut self, stuff: u8, rows: &[Vec<Vec3>], tail: bool, crease: f32, mark: Option<Mark>) {
        let n = rows[0].len();
        let mut at: Vec<Vec3> = rows.iter().flatten().copied().collect();
        let mut squares = vec![];
        let last = rows.len() - if tail { 0 } else { 1 };
        for r in 0..last { for k in 0..n {
            let (a, b, l) = (r * n, (r + 1) % rows.len() * n, (k + 1) % n);
            squares.push([a + k, a + l, b + l, b + k]);
        } }
        if !tail {
            for (r, back) in [(0, true), (rows.len() - 1, false)] {
                let middle = rows[r].iter().sum::<Vec3>() / n as f32;
                at.push(middle);
                let m = at.len() - 1;
                for k in 0..n { let (a, b) = (r * n + k, r * n + (k + 1) % n); squares.push(if back { [m, b, a, m] } else { [m, a, b, m] }); }
            }
        }
        self.shell(stuff, &at, &squares, crease, mark);
    }

    /// Turned about the y of a place: how far along and how thick, one after another.
    pub fn turned(&mut self, stuff: u8, on: Affine3A, some: &[[f32; 2]], sides: usize) {
        let tail = some[0] == some[some.len() - 1];
        let some = if tail { &some[1..] } else { some };
        // a long part has points between its ends too: those are often inside of something, where no light comes
        let mut more = vec![some[0]];
        for w in some.windows(2) {
            let ([y0, r0], [y1, r1]) = (w[0], w[1]);
            let long = (y1 - y0).abs();
            if long > 0.2 {
                let n = (long / 0.40).ceil() as usize;
                let end = 0.05 / long;
                more.extend((0..=n).map(|k| { let t = end + (1.0 - 2.0 * end) * k as f32 / n as f32; [y0 + (y1 - y0) * t, r0 + (r1 - r0) * t] }));
            }
            more.push(w[1]);
        }
        let some = more;
        let rows: Vec<Vec<Vec3>> = some.iter().map(|[y, r]| (0..sides).map(|k| {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            on.transform_point3(Vec3::new(a.cos() * r, *y, a.sin() * r))
        }).collect()).collect();
        self.rings(stuff, &rows, tail, 0.82, None);
    }

    /// A round bar between two places, its ends a little broken.
    pub fn rod(&mut self, stuff: u8, a: Vec3, b: Vec3, r: f32, sides: usize) {
        let (long, e) = (a.distance(b), r * 0.2);
        self.turned(stuff, place(a, b - a, Vec3::Z), &[[0.0, r - e], [e, r], [long - e, r], [long, r - e]], sides);
    }

    /// Along a smooth way: at each place how far it goes to the side and up. `square` is 2 for round and more for a box.
    pub fn beam(&mut self, stuff: u8, some: &[(Vec3, [f32; 2])], up: Vec3, square: f32, (n, sides): (usize, usize), mark: Option<Mark>) {
        let line = through(&some.iter().map(|s| s.0).collect::<Vec<_>>(), n);
        let wide = through(&some.iter().map(|s| Vec2::from_array(s.1)).collect::<Vec<_>>(), n);
        let last = line.len() - 1;
        let mut high = up;
        let rows: Vec<Vec<Vec3>> = (0..=last).map(|k| {
            let way = (line[(k + 1).min(last)] - line[k.max(1) - 1]).normalize_or(Vec3::Z);
            let x = way.cross(high).normalize_or(way.any_orthonormal_vector());
            high = if up == Vec3::ZERO { x.cross(way) } else { up };
            let y = x.cross(way);
            (0..sides).map(|s| {
                let (sin, cos) = ((s as f32 + 0.5) / sides as f32 * std::f32::consts::TAU).sin_cos();
                let r = (cos.abs().powf(square) + sin.abs().powf(square)).powf(-1.0 / square);
                line[k] + x * cos * r * wide[k].x + y * sin * r * wide[k].y
            }).collect()
        }).collect();
        self.rings(stuff, &rows, false, if square > 2.5 { 0.86 } else { 0.7 }, mark);
    }

    /// A round tube along a smooth way.
    pub fn pipe(&mut self, stuff: u8, line: &[[f32; 3]], r: f32, n: usize, sides: usize) {
        let some: Vec<_> = line.iter().map(|p| (Vec3::from_array(*p), [r; 2])).collect();
        self.beam(stuff, &some, Vec3::ZERO, 2.0, (n, sides), None);
    }

    /// Cut out of a sheet that lies in the x and z of a place: what it looks like from above, around its middle.
    pub fn plate(&mut self, stuff: u8, on: Affine3A, shape: &[[f32; 2]], half: f32, bevel: f32, mark: Option<Mark>) {
        let n = shape.len();
        let at = |k: usize| Vec2::from_array(shape[k % n]);
        // moved in by the bevel at every side
        let inner: Vec<Vec2> = (0..n).map(|k| {
            let (a, b, c) = (at(k + n - 1), at(k), at(k + 1));
            let (s, t) = ((b - a).normalize_or_zero(), (c - b).normalize_or_zero());
            let m = (s.perp() + t.perp()).normalize_or_zero();
            let m = m / m.dot(s.perp()).max(0.4);
            if m.dot(b) > 0.0 { b - m * bevel } else { b + m * bevel }
        }).collect();
        let row = |of: &dyn Fn(usize) -> Vec2, y: f32| (0..n).map(|k| { let p = of(k); on.transform_point3(Vec3::new(p.x, y, p.y)) }).collect::<Vec<_>>();
        let rows = [row(&|k| inner[k], -half), row(&at, bevel - half), row(&at, half - bevel), row(&|k| inner[k], half)];
        self.rings(stuff, &rows, false, 0.86, mark);
    }

    pub fn brick(&mut self, stuff: u8, on: Affine3A, half: Vec3, bevel: f32) {
        let (x, z) = (half.x, half.z);
        self.plate(stuff, on, &[[x, z], [-x, z], [-x, -z], [x, -z]], half.y, bevel, None);
    }

    /// A flat ring about the y of a place: how far out it goes and where its hole begins, at each of as many sides.
    pub fn washer(&mut self, stuff: u8, on: Affine3A, sides: usize, outer: &dyn Fn(f32) -> f32, inner: &dyn Fn(f32) -> f32, half: f32, mark: Option<Mark>) {
        let row = |r: &dyn Fn(f32) -> f32, y: f32| (0..sides).map(|k| {
            let a = k as f32 / sides as f32 * std::f32::consts::TAU;
            on.transform_point3(Vec3::new(a.cos() * r(a), y, a.sin() * r(a)))
        }).collect::<Vec<_>>();
        self.rings(stuff, &[row(outer, half), row(outer, -half), row(inner, -half), row(inner, half)], true, 0.8, mark);
    }

    /// Pressed plastic: a net of places, smooth through all of them but where a row or a column is there twice, and how thick it is. Its edges are rolled a little.
    /// With `corner` set its four corners are rounded, so many feet.
    pub fn pressed(&mut self, stuff: u8, net: &[Vec<Vec3>], (n, m): (usize, usize), thick: f32, mark: Option<Mark>) {
        let across = |j: usize| net.iter().all(|r| r[j] == r[j + 1]);
        let along = |i: usize| net[i] == net[i + 1];
        let rows: Vec<Vec<Vec3>> = net.iter().map(|r| creased(r, m, &across)).collect();
        let columns = rows[0].len();
        let cols: Vec<Vec<Vec3>> = (0..columns).map(|c| creased(&rows.iter().map(|r| r[c]).collect::<Vec<_>>(), n, &along)).collect();
        let long = cols[0].len();
        let mut grid: Vec<Vec<Vec3>> = (0..long).map(|i| (0..columns).map(|j| cols[j][i]).collect()).collect();
        if self.corner > 0.0 {
            // a square corner becomes a quarter of a disc, and what is near it goes along
            let flat = grid.clone();
            for (i, row) in grid.iter_mut().enumerate() { for (j, at) in row.iter_mut().enumerate() {
                let (a, b) = (if i * 2 < long { 0 } else { long - 1 }, if j * 2 < columns { 0 } else { columns - 1 });
                let (to_a, to_b) = (flat[i][j] - flat[a][j], flat[i][j] - flat[i][b]);
                let (x, y) = (1.0 - to_a.length() / self.corner, 1.0 - to_b.length() / self.corner);
                if x <= 0.0 || y <= 0.0 { continue; }
                let (k, l) = (if a == 0 { 1 } else { long - 2 }, if b == 0 { 1 } else { columns - 2 });
                let (da, db) = ((flat[k][j] - flat[a][j]).normalize_or_zero(), (flat[i][l] - flat[i][b]).normalize_or_zero());
                *at += da * self.corner * x * (1.0 - (1.0 - y * y / 2.0).sqrt()) + db * self.corner * y * (1.0 - (1.0 - x * x / 2.0).sqrt());
            } }
        }
        let get = |i: usize, j: usize| grid[i][j];
        let out = |i: usize, j: usize| {
            let a = get((i + 1).min(long - 1), j) - get(i.max(1) - 1, j);
            let b = get(i, (j + 1).min(columns - 1)) - get(i, j.max(1) - 1);
            a.cross(b).normalize_or_zero()
        };
        let mut at = vec![];
        for face in [0.5f32, -0.5] { for i in 0..long { for j in 0..columns {
            let edge = i == 0 || j == 0 || i == long - 1 || j == columns - 1;
            at.push(get(i, j) + out(i, j) * thick * face * if edge { 0.4 } else { 1.0 });
        } } }
        let k = |f: usize, i: usize, j: usize| (f * long + i) * columns + j;
        let mut squares = vec![];
        for i in 0..long - 1 { for j in 0..columns - 1 {
            squares.push([k(0, i, j), k(0, i + 1, j), k(0, i + 1, j + 1), k(0, i, j + 1)]);
            squares.push([k(1, i, j), k(1, i, j + 1), k(1, i + 1, j + 1), k(1, i + 1, j)]);
        } }
        let mut rim: Vec<(usize, usize)> = (0..columns).map(|j| (0, j)).collect();
        rim.extend((1..long).map(|i| (i, columns - 1)));
        rim.extend((0..columns - 1).rev().map(|j| (long - 1, j)));
        rim.extend((1..long - 1).rev().map(|i| (i, 0)));
        for (a, (i, j)) in rim.iter().enumerate() {
            let (p, q) = rim[(a + 1) % rim.len()];
            squares.push([k(0, *i, *j), k(0, p, q), k(1, p, q), k(1, *i, *j)]);
        }
        self.shell(stuff, &at, &squares, 0.6, mark);
    }

    /// Where a ray first meets what was made from `first` in the index on. Both are as they were given, before any mirror.
    pub fn cast(&self, first: usize, from: Vec3, way: Vec3) -> Option<Vec3> {
        let side = if self.left { Vec3::new(-1.0, 1.0, 1.0) } else { Vec3::ONE };
        self.index[first..].chunks_exact(3).filter_map(|t| {
            let [a, b, c] = [0, 1, 2].map(|k| self.points[t[k] as usize].at * side);
            let (e, f) = (b - a, c - a);
            let p = way.cross(f);
            let det = e.dot(p);
            if det.abs() < 1e-12 { return None; }
            let d = from - a;
            let q = d.cross(e);
            let (u, v, far) = (d.dot(p) / det, way.dot(q) / det, f.dot(q) / det);
            (u >= -1e-4 && v >= -1e-4 && u + v <= 1.0002 && far > 0.0).then_some(far)
        }).min_by(f32::total_cmp).map(|far| from + way * far)
    }

    /// The same on both sides.
    pub fn both(&mut self, f: impl Fn(&mut Build)) {
        for left in [false, true] {
            self.left = left;
            f(self);
        }
        self.left = false;
    }
}

/// Triangles, sorted so that a ray soon finds whether one is in its way.
pub struct Shade {
    all: Vec<[Vec3; 3]>,
    boxes: Vec<(Vec3, Vec3, u32, u32)>, // its corners, and which triangles, or with none the box after next to it
}

impl Shade {
    pub fn new(mut all: Vec<[Vec3; 3]>) -> Shade {
        let mut boxes = vec![];
        let n = all.len();
        Self::split(&mut all, 0, n, &mut boxes);
        Shade { all, boxes }
    }

    fn split(all: &mut [[Vec3; 3]], from: usize, to: usize, boxes: &mut Vec<(Vec3, Vec3, u32, u32)>) {
        let (low, high) = all[from..to].iter().flatten().fold((Vec3::MAX, Vec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
        let me = boxes.len();
        boxes.push((low, high, from as u32, to as u32));
        if to - from <= 6 { return; }
        let d = high - low;
        let way = if d.x >= d.y && d.x >= d.z { 0 } else if d.y >= d.z { 1 } else { 2 };
        let middle = (from + to) / 2;
        all[from..to].select_nth_unstable_by((to - from) / 2, |a, b| (a[0][way] + a[1][way] + a[2][way]).total_cmp(&(b[0][way] + b[1][way] + b[2][way])));
        Self::split(all, from, middle, boxes);
        let next = boxes.len() as u32;
        Self::split(all, middle, to, boxes);
        boxes[me].2 = next;
        boxes[me].3 = 0;
    }

    /// Whether something is in the way within so far.
    pub fn hit(&self, from: Vec3, way: Vec3, far: f32) -> bool {
        if self.all.is_empty() { return false; }
        let by = way.recip();
        let mut stack = vec![0u32];
        while let Some(k) = stack.pop() {
            let (low, high, a, b) = self.boxes[k as usize];
            let (s, t) = ((low - from) * by, (high - from) * by);
            if s.min(t).max_element().max(0.0) > s.max(t).min_element().min(far) { continue; }
            if b == 0 { stack.extend([a, k + 1]); continue; }
            for t in &self.all[a as usize..b as usize] {
                let (e, f) = (t[1] - t[0], t[2] - t[0]);
                let p = way.cross(f);
                let det = e.dot(p);
                if det.abs() < 1e-12 { continue; }
                let d = from - t[0];
                let u = d.dot(p) / det;
                let q = d.cross(e);
                let (v, long) = (way.dot(q) / det, f.dot(q) / det);
                if u >= 0.0 && v >= 0.0 && u + v <= 1.0 && long > 0.0 && long < far { return true; }
            }
        }
        false
    }

    /// How much of the light from all around gets to each place past what is within so far, 0 to 1.
    pub fn open(&self, some: &[(Vec3, Vec3)], far: f32) -> Vec<f32> {
        const N: usize = 40;
        some.par_iter().map(|(at, out)| {
            let (x, z) = out.any_orthonormal_pair();
            let mut free = 0;
            for k in 0..N {
                let (r, a) = (((k as f32 + 0.5) / N as f32).sqrt(), k as f32 * 2.399963);
                let way = x * a.cos() * r + z * a.sin() * r + *out * (1.0 - r * r).max(0.0).sqrt();
                if !self.hit(*at + *out * 0.006, way, far) { free += 1; }
            }
            free as f32 / N as f32
        }).collect()
    }
}

#[cfg(test)]
#[path = "tests/build.rs"]
mod tests;
