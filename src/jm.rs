//! Models, `.jm`, and the balls they are made of when something runs into them, `.shp`.
use bytemuck::{Pod, Zeroable};
use glam::DVec3;
#[cfg(test)]
use rayon::prelude::*;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable, Debug)]
pub struct Corner {
    pub at: [f32; 3],
    pub out: [f32; 3], // which way its surface faces
    pub uv: [f32; 2],
}

#[derive(Clone, Default)]
pub struct Mesh {
    pub corners: Vec<Corner>,
    pub index: Vec<u32>,
    pub bones: Vec<String>,
    pub weights: Vec<f32>, // for each corner, how much each bone moves it
    pub shine: [f32; 5],
}

/// There are three kinds. `JM1` has a line about its shine, how many corners and triangles, then those. The oldest begins
/// with the numbers of corners and triangles. `JM2` names its bones, and each corner ends with a share for every one.
pub fn read(data: &[u8]) -> Option<Mesh> {
    let mut words = data.split(|b| b.is_ascii_whitespace()).filter(|w| !w.is_empty()).map(|w| std::str::from_utf8(w).unwrap_or(""));
    let mut m = Mesh { shine: [1.0, 1.0, 1.0, 0.0, 0.0], ..Default::default() };
    let first = words.next()?;
    let n: usize = match first {
        "JM1" | "JM2" => {
            if first == "JM2" {
                let count: usize = words.next()?.parse().ok()?;
                m.bones = words.next()?.split(',').map(String::from).collect();
                if m.bones.len() != count {
                    return None;
                }
            }
            for v in &mut m.shine {
                let Some(w) = words.next() else { return Some(m) }; // nothing is drawn from this far away
                *v = w.parse().ok()?;
            }
            let Some(n) = words.next() else { return Some(m) };
            n.parse().ok()?
        }
        n => n.parse().ok()?,
    };
    let faces: usize = words.next()?.parse().ok()?;
    if n.checked_add(faces)? > data.len() {
        return None; // each takes at least one byte
    }
    m.corners.reserve(n);
    let (mut v, mut alone) = ([0f32; 8], Vec::new());
    for _ in 0..n {
        for q in &mut v {
            *q = words.next()?.parse().ok()?;
        }
        m.corners.push(Corner { at: [v[0], v[1], v[2]], out: [v[3], v[4], v[5]], uv: [v[6], 1.0 - v[7]] }); // counted from the bottom of the picture
        let from = m.weights.len();
        for _ in 0..m.bones.len() {
            m.weights.push(words.next()?.parse().ok()?);
        }
        let sum: f32 = m.weights[from..].iter().sum();
        if sum > 0.0 {
            m.weights[from..].iter_mut().for_each(|w| *w /= sum);
        } else {
            alone.push(m.corners.len() - 1);
        }
    }
    // a corner that no bone holds goes with the nearest one that has some
    let (bones, held) = (m.bones.len(), m.weights.clone());
    for k in alone.into_iter().filter(|_| bones > 0) {
        let far = |c: &Corner| (0..3).map(|i| (c.at[i] - m.corners[k].at[i]).powi(2)).sum::<f32>();
        let some = (0..n).filter(|j| held[j * bones..][..bones].iter().any(|w| *w > 0.0)).min_by(|a, b| far(&m.corners[*a]).total_cmp(&far(&m.corners[*b])));
        match some {
            Some(j) => m.weights[k * bones..][..bones].copy_from_slice(&held[j * bones..][..bones]),
            None => m.weights[k * bones] = 1.0,
        }
    }
    for _ in 0..3 * faces {
        m.index.push(words.next()?.parse().ok().filter(|&k: &u32| (k as usize) < n)?);
    }
    Some(m)
}

#[derive(Clone, Copy, Debug)]
pub struct Ball {
    pub at: DVec3,
    pub radius: f64,
    pub friction: f64,
    pub spring: f64, // pounds a foot
    pub damping: f64, // pounds for each foot a second
}

pub fn shape(text: &str) -> Vec<Ball> {
    let rows = text.lines().skip(1).map(|l| l.split_whitespace().filter_map(|w| w.parse().ok()).collect::<Vec<f64>>());
    rows.filter(|v| v.len() >= 4).map(|v| Ball {
        at: DVec3::new(v[0], v[1], v[2]), radius: v[3], friction: v.get(4).copied().unwrap_or(1.0),
        spring: v.get(5).copied().unwrap_or(2500.0), damping: v.get(6).copied().unwrap_or(250.0),
    }).collect()
}

#[cfg(test)]
#[path = "tests/jm.rs"]
mod tests;
