//! What a bike and its rider look like: the models and pictures the config names, or the stock ones.
use glam::{DAffine3, DVec3};
use image::RgbaImage;

use crate::config::Config;
use crate::files::Files;
use crate::jm::{self, Corner, Mesh};
use crate::pose::{self, BONES};
use crate::track::{decode, premultiplied, reduce, Pic};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Rigid(usize), // moves with one of the pose's parts
    Head,
    Body,
    Arms, // all there is of the body when seen with its own eyes
    Back, // the plate on the rider's back
}

pub struct Piece {
    pub part: Part,
    pub mesh: Mesh,
    pub pic: usize,
}

#[derive(Default)]
pub struct Look {
    pub pieces: Vec<Piece>,
    pub pics: Vec<Pic>,
    pub missing: Vec<String>, // what the config names and cannot be shown
}

const MOST: u32 = 4096; // pixels a side

/// The name the files of a bike begin with: `crf450(2018)` is the newest `crf450v...` that was made by then.
pub fn stem(f: &Files, bike: &str) -> String {
    let (name, year) = bike.trim().split_once('(').map_or((bike.trim(), None), |(n, y)| (n.trim(), y.trim_end_matches(')').trim().parse::<u32>().ok()));
    let there = |s: &str| f.has(&format!("{s}_frame.jm"));
    let start = format!("{name}v");
    let made = year.and_then(|year| {
        f.names(&start).iter().filter_map(|n| n.get(start.len()..)?.strip_suffix("_frame.jm")?.parse::<u32>().ok()).filter(|y| *y <= year).max()
    });
    made.map(|y| format!("{start}{y}")).filter(|s| there(s)).unwrap_or(name.into())
}

/// The bikes there are models of, with the years of those made more than once.
pub fn bikes(f: &Files) -> Vec<String> {
    let mut out: Vec<String> = f.names("").iter().filter_map(|n| n.strip_suffix("_frame.jm")).filter(|n| !n.contains(['-', ' '])).map(|n| match n.rsplit_once('v') {
        Some((name, year)) if year.len() == 4 && year.parse::<u32>().is_ok() => format!("{name}({year})"),
        _ => n.to_string(),
    }).collect();
    out.sort();
    out
}

/// What there is to choose from for a part, `rider_body` or a bike: only what can be read.
pub fn offered(f: &Files, part: &str) -> Vec<String> {
    let start = format!("{part}-");
    let ends = ["_norm", "_spec", "_tnorm"];
    f.gears(&start).iter().filter_map(|n| n.get(start.len()..)?.strip_suffix(".png")).filter(|n| !ends.iter().any(|e| n.ends_with(e))).map(String::from).collect()
}

/// The pictures of the rider, the bike, the wheels and the helmet, as a recorded ride names them.
pub fn worn(f: &Files, c: &Config) -> [String; 4] {
    [("rider_body", "rider_texture"), (&*stem(f, c.text("bike")), "bike_texture"), ("wheels", "wheel_texture"), ("rider_head", "head_texture")].map(|(base, key)| {
        let look = c.text(key).trim();
        let own = if look.is_empty() { None } else { ["", ".scram"].iter().find_map(|e| f.gear(&format!("{base}-{look}.png{e}"))) };
        format!("@{}", own.as_deref().map_or(&*format!("{base}.png"), |n| n.strip_suffix(".scram").unwrap_or(n)))
    })
}

/// The model a look has for a part: the longest beginning of its name that has one, up to a dash.
fn model(f: &Files, part: &str, look: &str) -> Option<Vec<Mesh>> {
    let mut name = look.split('[').next().unwrap_or("").trim();
    loop {
        if let Some(m) = (!name.is_empty()).then(|| f.read(&f.gear(&format!("{part}-{name}.jm"))?)).flatten().and_then(|d| jm::parts(&d)) {
            return Some(m);
        }
        name = name.rsplit_once('-')?.0;
    }
}

/// Where each digit lies in a picture of them. A red dot is at the top left of every one and at the end of a row.
fn cells(im: &RgbaImage) -> Vec<[u32; 4]> {
    let dot = |x: u32, y: u32| im.get_pixel(x, y).0 == [255, 0, 0, 255];
    let rows: Vec<u32> = (0..im.height()).filter(|&y| dot(0, y)).collect();
    let mut out = Vec::new();
    for (i, &y) in rows.iter().enumerate() {
        let high = rows.get(i + 1).unwrap_or(&im.height()) - y;
        let dots: Vec<u32> = (0..im.width()).filter(|&x| dot(x, y)).collect();
        out.extend(dots.windows(2).map(|w| [w[0], y, w[1] - w[0], high]));
    }
    if out.len() < 10 {
        let (w, h) = (im.width() / 8, im.height() / 2);
        return (0..10).map(|d| [d % 8 * w, d / 8 * h, w, h]).collect();
    }
    out
}

/// A number of up to three digits in the middle of a square, as the plates want it.
pub fn number(digits: &RgbaImage, n: u32) -> Pic {
    const SIDE: u32 = 256;
    let cells = cells(digits);
    let some: Vec<[u32; 4]> = n.min(999).to_string().bytes().map(|b| cells[(b - b'0') as usize]).collect();
    let (wide, high) = (some.iter().map(|c| c[2]).sum::<u32>().max(1), some.iter().map(|c| c[3]).max().unwrap_or(1).max(1));
    let mut row = RgbaImage::new(wide, high);
    let mut left = 0;
    for [x, y, w, h] in some {
        for (i, j) in (0..h).flat_map(|j| (0..w).map(move |i| (i, j))).filter(|k| *k != (0, 0)) {
            row.put_pixel(left + i, j, *digits.get_pixel(x + i, y + j));
        }
        left += w;
    }
    let row = premultiplied(row);
    let scale = (0.92 * SIDE as f32 / wide as f32).min(0.72 * SIDE as f32 / high as f32);
    let (w, h) = ((wide as f32 * scale) as u32, (high as f32 * scale) as u32);
    let mut out = RgbaImage::new(SIDE, SIDE);
    if let Some(row) = RgbaImage::from_raw(row.w, row.h, row.px) {
        let row = image::imageops::resize(&row, w.max(1), h.max(1), image::imageops::FilterType::Triangle);
        image::imageops::replace(&mut out, &row, ((SIDE - w) / 2) as i64, ((SIDE - h) / 2) as i64);
    }
    Pic { w: SIDE, h: SIDE, px: out.into_raw() }
}

impl Look {
    pub fn load(f: &Files, c: &Config) -> Look {
        let mut out = Look::default();
        let bike = stem(f, c.text("bike"));
        let read = |name: &str| decode(&f.read(name)?, name).map(|im| {
            let by = im.width().max(im.height()).div_ceil(MOST);
            reduce(premultiplied(im.into_rgba8()), by)
        });
        let rigid = |k: usize, name: &str| (Part::Rigid(k), name.to_string());
        let of = |name: &str| format!("{bike}_{name}");
        use pose::*;
        let sets = [
            ("Graphics", "bike_texture", bike.clone(), vec![rigid(FRAME, &of("frame")), rigid(UPPER, &of("fork_upper")), rigid(LOWER, &of("fork_lower")), rigid(ARM, &of("swingarm"))]),
            ("Gear", "rider_texture", "rider_body".into(), vec![(Part::Body, "rider_body".into()), (Part::Arms, "rider_body_fp".into())]),
            ("Helmet", "head_texture", "rider_head".into(), vec![(Part::Head, "rider_head".into())]),
            ("Wheels", "wheel_texture", "wheels".into(), vec![rigid(FRONT, "front_wheel"), rigid(REAR, "rear_wheel")]),
        ];
        for (label, key, base, parts) in sets {
            let look = c.text(key).trim();
            let own = if look.is_empty() { None } else { f.gear(&format!("{base}-{look}.png")).and_then(|n| read(&n)) };
            if own.is_none() && !look.is_empty() {
                let why = if f.gear(&format!("{base}-{look}.png.scram")).is_some() { "is locked by its maker" } else { "was not found" };
                out.missing.push(format!("{label} \"{look}\" {why}"));
            }
            let look = if own.is_some() { look } else { "" };
            let pic = own.or_else(|| read(&format!("{base}.png")));
            out.pics.push(pic.unwrap_or(Pic::dot([200, 200, 200, 255])));
            for (part, name) in parts {
                let stock = || f.read(&format!("{name}.jm")).and_then(|d| jm::parts(&d));
                for mesh in model(f, &name, look).or_else(stock).into_iter().flatten() {
                    let mesh = if part == Part::Arms { forearms(mesh) } else { mesh };
                    out.pieces.push(Piece { part, mesh, pic: out.pics.len() - 1 });
                }
            }
        }
        let digits = f.read("numbers.png").and_then(|d| decode(&d, "numbers.png"));
        out.pics.push(digits.map_or(Pic::dot([0; 4]), |d| number(&d.into_rgba8(), c.num("number").max(0.0) as u32)));
        for (part, name) in [rigid(UPPER, &of("front_plate")), rigid(FRAME, &of("side_plates")), (Part::Back, "rider_plate".into())] {
            for mesh in f.read(&format!("{name}.jm")).and_then(|d| jm::parts(&d)).into_iter().flatten() {
                out.pieces.push(Piece { part, mesh, pic: out.pics.len() - 1 });
            }
        }
        out
    }
}

/// What you see of your own arms: from the elbows on, because the rest is beside your eyes.
fn forearms(mut m: Mesh) -> Mesh {
    let n = m.bones.len();
    let low: Vec<bool> = m.bones.iter().map(|b| b.to_lowercase().starts_with("armlower")).collect();
    let on = |k: u32| low.iter().zip(&m.weights[k as usize * n..]).filter(|l| *l.0).map(|l| l.1).sum::<f32>() >= 0.5;
    if n > 0 {
        m.index = m.index.chunks_exact(3).filter(|t| t.iter().all(|k| on(*k))).flatten().copied().collect();
    }
    m
}

/// Puts the corners of a figure where its bones are now.
pub fn skin(m: &Mesh, bones: &[DAffine3; 9], out: &mut Vec<Corner>) {
    let torso = BONES.len() - 1;
    let which: Vec<usize> = m.bones.iter().map(|n| BONES.iter().position(|b| b.eq_ignore_ascii_case(n)).unwrap_or(torso)).collect();
    let bones: Vec<_> = which.iter().map(|&k| bones[k]).collect();
    let still = [DAffine3::IDENTITY];
    for (i, c) in m.corners.iter().enumerate() {
        let (at, to) = (DVec3::from(c.at.map(f64::from)), DVec3::from(c.out.map(f64::from)));
        let shares = if bones.is_empty() { &[1.0][..] } else { &m.weights[i * bones.len()..][..bones.len()] };
        let (mut p, mut n) = (DVec3::ZERO, DVec3::ZERO);
        for (b, &w) in if bones.is_empty() { &still[..] } else { &bones[..] }.iter().zip(shares).filter(|(_, w)| **w > 0.0) {
            p += b.transform_point3(at) * w as f64;
            n += b.transform_vector3(to) * w as f64;
        }
        out.push(Corner { at: p.as_vec3().into(), out: n.as_vec3().into(), uv: c.uv });
    }
}

#[cfg(test)]
#[path = "tests/look.rs"]
mod tests;
