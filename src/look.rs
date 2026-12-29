//! What a bike and its rider look like: the models and pictures the config names, or the stock ones.
use std::collections::BTreeMap;

use glam::{DAffine3, DVec3};
use image::RgbaImage;

use crate::config::Config;
use crate::figure::Stuff;
use crate::files::Files;
use crate::jm::{self, Corner, Mesh};
use crate::hair::Style;
use crate::kit::{hair, kit, prints, Kit};
use crate::rig::Who;
use crate::pose::{self, bone};
use crate::track::{decode, premultiplied, reduce, Pic};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Rigid(usize), // moves with one of the pose's parts
    Bike(usize),  // the same of the game's own bike
    Head,
    Body,
    Arms, // all there is of the body when seen with its own eyes
    Back, // the plate on the rider's back
    Own(Stuff), // the game's own gear
    OwnArms,    // and all there is of its jersey when seen with the rider's own eyes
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
    pub own: Option<Own>, // the game's own rider, instead of the simulator's
    pub bike: Option<&'static Kit>, // and its own bike, in these colours
    pub prints: Option<Pic>, // the name and the number on both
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

/// The same for the menu, with what is locked by its maker as long as its model can be shown. Those are marked.
pub fn wearable(f: &Files, part: &str) -> Vec<(String, bool)> {
    let shape = if part == "wheels" { "front_wheel".into() } else if f.has(&format!("{part}_frame.jm")) { format!("{part}_frame") } else { part.to_string() };
    let start = format!("{part}-");
    let mut out: BTreeMap<String, (String, bool)> = f.gears(&start).iter().filter_map(|n| n.get(start.len()..)?.strip_suffix(".png.scram"))
        .filter(|n| own(f, &shape, n).is_some()).map(|n| (n.to_lowercase(), (n.to_string(), true))).collect();
    out.extend(offered(f, part).into_iter().map(|n| (n.to_lowercase(), (n, false))));
    out.into_values().collect()
}

/// The pictures of the rider, the bike, the wheels and the helmet, as a recorded ride names them.
pub fn worn(f: &Files, c: &Config) -> [String; 4] {
    [("rider_body", "rider_texture"), (&*stem(f, c.text("bike")), "bike_texture"), ("wheels", "wheel_texture"), ("rider_head", "head_texture")].map(|(base, key)| {
        let look = c.text(key).trim();
        let own = if look.is_empty() { None } else { ["", ".scram"].iter().find_map(|e| f.gear(&format!("{base}-{look}.png{e}"))) };
        format!("@{}", own.as_deref().map_or(&*format!("{base}.png"), |n| n.strip_suffix(".scram").unwrap_or(n)))
    })
}

/// The model a look has for a part, and what it is called: the longest beginning of its name that has one, up to a dash.
fn model(f: &Files, part: &str, look: &str) -> Option<(String, Vec<Mesh>)> {
    let mut name = look;
    loop {
        let (called, file) = own(f, part, name)?;
        if let Some(m) = f.read(&file).and_then(|d| jm::parts(&d)) { return Some((called.to_lowercase(), m)); }
        name = called.rsplit_once('-')?.0;
    }
}

/// That name and its file, without reading it.
fn own<'a>(f: &Files, part: &str, look: &'a str) -> Option<(&'a str, String)> {
    let mut name = look.split('[').next().unwrap_or("").trim();
    loop {
        if let Some(file) = (!name.is_empty()).then(|| f.gear(&format!("{part}-{name}.jm"))).flatten() { return Some((name, file)); }
        name = name.rsplit_once('-')?.0;
    }
}

/// The colour there is most of in a picture, apart from all that is about gray.
fn paint(p: &Pic) -> Option<[u8; 3]> {
    let mut all = [([0u64; 3], 0u64); 12];
    for c in p.px.chunks_exact(4).filter(|c| c[3] > 200) {
        let [r, g, b] = [c[0] as f32, c[1] as f32, c[2] as f32];
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        if most < 90.0 || most - least < 0.5 * most { continue; }
        let turn = if most == r { (g - b) / (most - least) } else if most == g { 2.0 + (b - r) / (most - least) } else { 4.0 + (r - g) / (most - least) };
        let one = &mut all[(turn * 2.0).round().rem_euclid(12.0) as usize];
        (0..3).for_each(|k| one.0[k] += c[k] as u64);
        one.1 += 1;
    }
    let most = all.iter().max_by_key(|a| a.1).filter(|a| a.1 * 50 > p.px.len() as u64 / 4)?;
    Some(most.0.map(|v| (v / most.1) as u8))
}

/// What a part of a model is made of, by how sharp it shines and how much of the sky shows in it: a guess from many bikes.
fn plain(m: &Mesh, plastic: [u8; 3]) -> [u8; 3] {
    match (m.shine[0], m.mirror) {
        (_, k) if k >= 0.3 => [190, 190, 194], // chrome
        (_, k) if k >= 0.12 => [160, 160, 164], // aluminium
        (s, k) if s >= 40.0 && k >= 0.08 => plastic,
        (_, k) if k >= 0.06 => [128, 126, 123], // bare metal
        (_, k) if k >= 0.03 => [54, 54, 57], // engine and small parts
        _ => [30, 30, 32], // rubber and cables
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

/// One of the game's own riders.
pub struct Own {
    pub who: Who,
    pub kit: &'static Kit,
    pub hair: Option<(Style, f64, [u8; 3])>, // how long, feet, and its colour
}

impl Own {
    fn of(c: &Config) -> Option<Own> {
        let who = match c.text("rider_model") { "Simulator" => return None, "Woman" => Who::Woman, _ => Who::Man };
        let kit = kit(c.text("kit"));
        let style = match c.text("hair") { "Usual" if who == Who::Woman => Some(Style::Ponytail), name => Style::named(name) };
        let hair = style.map(|s| (s, 0.7 + 0.015 * c.num("hair_length").clamp(0.0, 100.0), hair(c.text("hair_colour"), kit)));
        Some(Own { who, kit, hair })
    }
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
        out.own = Own::of(c);
        let own = out.own.is_some();
        out.bike = (c.text("bike_model") != "Simulator").then(|| kit(match c.text("bike_colours") { "As the gear" => c.text("kit"), name => name }));
        let raced = out.bike.is_some();
        let n = c.num("number").max(0.0) as u32;
        out.prints = (own || raced).then(|| prints(n));
        for (label, key, base, parts) in sets {
            if own && matches!(parts[0].0, Part::Body | Part::Head) || raced && matches!(parts[0].0, Part::Rigid(_)) { continue; }
            let look = c.text(key).trim();
            let own = if look.is_empty() { None } else { f.gear(&format!("{base}-{look}.png")).and_then(|n| read(&n)) };
            let locked = own.is_none() && !look.is_empty() && f.gear(&format!("{base}-{look}.png.scram")).is_some();
            // a locked picture stays locked, but the model it was painted for need not be
            let made = |look: &str| model(f, &parts[0].1, look).map(|m| m.0);
            let whose = if locked { made(look) } else { None };
            let kin = whose.as_ref().and_then(|w| {
                let mut some: Vec<_> = offered(f, &base).into_iter().filter(|o| o.to_lowercase().starts_with(w.as_str())).collect();
                some.sort_by_key(|o| o.len());
                some.iter().filter(|o| made(o).as_ref() == Some(w)).find_map(|o| read(&f.gear(&format!("{base}-{o}.png"))?))
            });
            if own.is_none() && !look.is_empty() {
                let why = match (locked, &whose, &kin) {
                    (false, ..) => "was not found, so the stock look stands in for it",
                    (_, None, _) => "is locked by its maker, so the stock look stands in for it",
                    (_, _, Some(_)) => "is locked by its maker, so its model is shown with another picture",
                    _ => "is locked by its maker, so its model is shown in plain colours",
                };
                out.missing.push(format!("{label} \"{look}\" {why}"));
            }
            let bare = whose.is_some() && kin.is_none();
            let look = if own.is_some() || whose.is_some() { look } else { "" };
            let pic = own.or(kin).or_else(|| read(&format!("{base}.png")));
            out.pics.push(pic.unwrap_or(Pic::dot([200, 200, 200, 255])));
            let first = out.pics.len() - 1;
            let plastic = bare.then(|| paint(&out.pics[first])).flatten().unwrap_or([215, 215, 215]);
            for (part, name) in parts {
                let stock = || f.read(&format!("{name}.jm")).and_then(|d| jm::parts(&d));
                let theirs = model(f, &name, look).map(|m| m.1);
                let unpainted = bare && theirs.is_some();
                for mesh in theirs.or_else(stock).into_iter().flatten() {
                    let mesh = if part == Part::Arms { forearms(mesh) } else { mesh };
                    let pic = if unpainted {
                        let [r, g, b] = plain(&mesh, plastic);
                        out.pics.push(Pic::dot([r, g, b, 255]));
                        out.pics.len() - 1
                    } else { first };
                    if !mesh.index.is_empty() { out.pieces.push(Piece { part, mesh, pic }); }
                }
            }
        }
        let digits = f.read("numbers.png").and_then(|d| decode(&d, "numbers.png"));
        out.pics.push(digits.map_or(Pic::dot([0; 4]), |d| number(&d.into_rgba8(), n)));
        for (part, name) in [rigid(UPPER, &of("front_plate")), rigid(FRAME, &of("side_plates")), (Part::Back, "rider_plate".into())] {
            if own && part == Part::Back || raced && part != Part::Back { continue; }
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
    let low: Vec<bool> = m.bones.iter().map(|b| bone(b) < 2).collect();
    let on = |k: u32| low.iter().zip(&m.weights[k as usize * n..]).filter(|l| *l.0).map(|l| l.1).sum::<f32>() >= 0.5;
    if n > 0 {
        m.index = m.index.chunks_exact(3).filter(|t| t.iter().all(|k| on(*k))).flatten().copied().collect();
    }
    m
}

/// Puts the corners of a figure where its bones are now.
pub fn skin(m: &Mesh, bones: &[DAffine3; 9], out: &mut Vec<Corner>) {
    let which: Vec<usize> = m.bones.iter().map(|n| bone(n)).collect();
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
