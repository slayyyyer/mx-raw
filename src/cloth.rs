//! Lets a garment, cut from straight patterns, fall over the body that wears it. Its folds come from the cloth there is too much of.
use std::collections::HashMap;

use glam::Vec3;
use rayon::prelude::*;

use crate::sculpt::{hills, way};

pub struct Sheet<'a> {
    pub at: &'a [Vec3],
    pub index: &'a [u32],
    pub fixed: &'a [bool], // sewn on where it is
}

/// Every edge once, and for each the two corners across from it.
fn edges(index: &[u32]) -> (Vec<[u32; 2]>, Vec<[u32; 2]>) {
    let mut across: HashMap<[u32; 2], u32> = HashMap::new();
    let (mut sides, mut bends) = (vec![], vec![]);
    for t in index.chunks_exact(3) {
        for k in 0..3 {
            let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
            let e = [a.min(b), a.max(b)];
            match across.insert(e, c) {
                None => sides.push(e),
                Some(d) if d != c => bends.push([c, d]),
                _ => {}
            }
        }
    }
    (sides, bends)
}

/// Each point becomes the middle of its neighbours, so many times.
pub fn soften(at: &[Vec3], index: &[u32], times: usize, much: f32) -> Vec<Vec3> {
    let (sides, _) = edges(index);
    let mut x = at.to_vec();
    for _ in 0..times {
        let mut sum = vec![(Vec3::ZERO, 0.0f32); x.len()];
        for [a, b] in &sides {
            let (a, b) = (*a as usize, *b as usize);
            sum[a].0 += x[b];
            sum[b].0 += x[a];
            sum[a].1 += 1.0;
            sum[b].1 += 1.0;
        }
        for (x, (s, n)) in x.iter_mut().zip(sum) { if n > 0.0 { *x = x.lerp(s / n, much); } }
    }
    x
}

/// Which way each point faces.
pub fn faces(at: &[Vec3], index: &[u32]) -> Vec<Vec3> {
    let mut out = vec![Vec3::ZERO; at.len()];
    for t in index.chunks_exact(3) {
        let [a, b, c] = [0, 1, 2].map(|k| at[t[k] as usize]);
        let n = (b - a).cross(c - a);
        for k in t { out[*k as usize] += n; }
    }
    out.iter().map(|n| n.normalize_or(Vec3::Y)).collect()
}

/// Pulls out what is crumpled so far that the cloth turns back on itself. The other folds stay as they are.
pub fn unknot(mut at: Vec<Vec3>, index: &[u32]) -> Vec<Vec3> {
    for _ in 0..40 {
        let level = faces(&soften(&at, index, 14, 0.7), index);
        let mut knot = vec![false; at.len()];
        for t in index.chunks_exact(3) {
            let [a, b, c] = [0, 1, 2].map(|k| t[k] as usize);
            let way = (at[b] - at[a]).cross(at[c] - at[a]).normalize_or_zero();
            if way.dot((level[a] + level[b] + level[c]).normalize_or_zero()) < 0.3 { for k in [a, b, c] { knot[k] = true; } }
        }
        if !knot.contains(&true) { break; }
        // and what is next to it, so that no edge is left
        for _ in 0..2 {
            let was = knot.clone();
            for t in index.chunks_exact(3) { if t.iter().any(|k| was[*k as usize]) { for k in t { knot[*k as usize] = true; } } }
        }
        let flat = soften(&at, index, 3, 0.6);
        for (k, p) in at.iter_mut().enumerate() { if knot[k] { *p = flat[k]; } }
    }
    at
}

/// Where the points come to rest. `long` is how far apart two of them are in the pattern, `flesh` how far a place is
/// outside of the body, `pull` what draws the cloth and `air` what blows it up, feet a step and step.
pub fn drape(s: &Sheet, long: &dyn Fn(usize, usize) -> f32, flesh: &(impl Fn(Vec3) -> f32 + Sync), pull: Vec3, air: f32, steps: usize) -> Vec<Vec3> {
    let (sides, bends) = edges(s.index);
    let cut = |some: &[[u32; 2]]| -> Vec<(usize, usize, f32)> { some.iter().map(|[a, b]| (*a as usize, *b as usize, long(*a as usize, *b as usize))).collect() };
    let (sides, bends) = (cut(&sides), cut(&bends));
    let weigh: Vec<f32> = s.fixed.iter().map(|f| if *f { 0.0 } else { 1.0 }).collect();
    let mut x: Vec<Vec3> = s.at.iter().zip(&faces(s.at, s.index)).zip(&weigh).map(|((p, out), w)| *p + *out * hills(*p * 9.0) * 0.012 * *w).collect();
    let mut was = x.clone();
    for _ in 0..steps {
        let out = faces(&x, s.index);
        for (((x, was), w), out) in x.iter_mut().zip(&mut was).zip(&weigh).zip(&out) {
            let go = (*x - *was).clamp_length_max(0.03) * 0.94;
            *was = *x;
            *x += (go + pull + *out * air) * *w;
        }
        let hold = |x: &mut [Vec3], some: &[(usize, usize, f32)], stiff: f32| {
            for &(a, b, long) in some {
                let w = weigh[a] + weigh[b];
                if w == 0.0 { continue; }
                let d = x[b] - x[a];
                let far = d.length().max(1e-6);
                let by = d * ((far - long) / far * stiff / w);
                x[a] += by * weigh[a];
                x[b] -= by * weigh[b];
            }
        };
        for _ in 0..9 {
            hold(&mut x, &bends, 0.35);
            hold(&mut x, &sides, 0.8);
        }
        x.par_iter_mut().zip(&was).zip(&weigh).with_min_len(256).for_each(|((x, was), w)| {
            if *w == 0.0 { return; }
            let deep = flesh(*x);
            if deep >= 0.0 { return; }
            let out = way(flesh, *x, 0.01);
            // it does not slide freely on the skin
            let slid = *x - *was;
            *x += out * -deep - (slid - out * slid.dot(out)) * 0.35;
        });
    }
    x
}

#[cfg(test)]
#[path = "tests/cloth.rs"]
mod tests;
