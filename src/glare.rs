//! The glare of the sun and of lamps on the lens: `flare_element`, `flare_vector` and `flare_point` in a track's `lighting`.
use crate::spray::Speck;
use crate::track::Camera;
use glam::{DVec2, DVec3};

const OFF: f64 = 10.0; // feet from the eye to where they are drawn; how big they look has nothing to do with it

/// Where a light is: some way off without end, or at a place.
#[derive(Clone, Copy, Debug)]
pub enum Light {
    Way(DVec3),
    Place(DVec3),
}

/// One picture that a light leaves on the lens.
#[derive(Clone, Debug)]
pub struct Bit {
    pub across: f64, // beside the line from the light through the middle of the picture
    pub along: f64,  // on that line: 1 at the light, 0 in the middle, less beyond it
    pub colour: [u8; 3],
    pub size: f64, // a share of the picture's height
    pub pic: usize, // of the track's bits
}

/// A light and what it leaves on the lens.
#[derive(Clone, Debug)]
pub struct Glare {
    pub from: Light,
    pub bits: Vec<Bit>,
}

/// Every light in the text of a track's `lighting`. `pic` says which picture a name stands for.
pub fn read(text: &str, pic: &mut impl FnMut(&str) -> usize) -> Vec<Glare> {
    let (mut out, mut some) = (Vec::new(), Vec::<(Vec<f64>, &str)>::new());
    for line in text.lines() {
        let Some((word, rest)) = line.trim().split_once(char::is_whitespace) else { continue };
        let (numbers, name) = rest.split_once('@').unwrap_or((rest, ""));
        let v: Vec<f64> = numbers.split(|c: char| c.is_whitespace() || c == '[' || c == ']').filter_map(|n| n.parse().ok()).collect();
        let from = match word {
            "flare_element" if v.len() >= 6 && !name.trim().is_empty() => {
                some.push((v, name.trim()));
                continue;
            }
            "flare_vector" if v.len() >= 3 => Light::Way(DVec3::new(v[0], v[1], v[2]).normalize_or(DVec3::Y)),
            "flare_point" if v.len() >= 3 => Light::Place(DVec3::new(v[0], v[1], v[2])),
            _ => continue,
        };
        let bits = some.drain(..).map(|(v, name)| {
            let colour = [v[2], v[3], v[4]].map(|c| (c * 255.0).round().clamp(0.0, 255.0) as u8);
            Bit { across: v[0], along: v[1], colour, size: v[5], pic: pic(name) }
        }).collect();
        out.push(Glare { from, bits });
    }
    out
}

/// What shows of the lights in a picture `shape` times as wide as it is tall. `clear` says how much of a light gets
/// from so far that way to the eye.
pub fn laid(all: &[Glare], c: &Camera, shape: f64, mut clear: impl FnMut(DVec3, DVec3, f64) -> f64) -> Vec<(usize, Speck)> {
    let (ahead, right, up) = c.axes();
    let wide = (c.fov / 2.0).to_radians().tan();
    let tall = wide / shape;
    let mut out = Vec::new();
    for g in all {
        let (way, far) = match g.from {
            Light::Way(w) => (w, f64::MAX),
            Light::Place(p) => ((p - c.eye).normalize_or(DVec3::Y), (p - c.eye).length()),
        };
        let deep = way.dot(ahead);
        if deep < 0.02 {
            continue;
        }
        let p = DVec2::new(way.dot(right), way.dot(up)) / deep;
        // it fades while the light leaves the picture
        let edge = (p.x.abs() / wide).max(p.y.abs() / tall);
        let mut much = ((1.25 - edge) / 0.25).clamp(0.0, 1.0);
        if much > 0.0 {
            much *= clear(c.eye, way, far);
        }
        if much > 0.0 {
            out.extend(g.bits.iter().map(|b| {
                let q = p * b.along + DVec2::new(p.y, -p.x) * b.across;
                let [r, g, blue] = b.colour.map(|v| (v as f64 * much).round() as u8);
                let at = c.eye + (ahead + right * q.x + up * q.y) * OFF;
                (b.pic, Speck { at: at.as_vec3().into(), size: (b.size * 2.0 * tall * OFF) as f32, colour: [r, g, blue, 255], turn: 0.0 })
            }));
        }
    }
    out
}

#[cfg(test)]
#[path = "tests/glare.rs"]
mod tests;
