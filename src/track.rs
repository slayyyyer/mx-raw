//! Reads a track, from its folder or its archive.
use std::collections::HashMap;
use std::io::Cursor;

use glam::{DQuat, DVec2, DVec3};
use image::{DynamicImage, ImageFormat, ImageReader};
use rayon::prelude::*;
use regex::Regex;

use crate::dirt::{kinds, Kind};
use crate::files::Files;
use crate::glare::{self, Glare};
use crate::gates::Gates;
use crate::props::Props;

pub const FINEST: f64 = 18.6; // pixels a foot in the finest painting of the ground
pub const BACKDROP: [u8; 4] = [28, 30, 34, 255];
const MOST_PIXELS: u64 = 300_000_000; // of decal pictures on the graphics card at once: 1.2 GB, before smaller copies

pub type Res<T> = Result<T, String>;

/// Premultiplied, 8 bits a channel.
pub struct Pic {
    pub w: u32,
    pub h: u32,
    pub px: Vec<u8>,
}

impl Pic {
    pub fn dot(c: [u8; 4]) -> Pic {
        Pic { w: 1, h: 1, px: c.to_vec() }
    }
}

pub struct Decal {
    pub x: f32,
    pub z: f32,
    pub turn: f32,
    pub high: f32,
    pub wide: f32,
    pub pic: usize,
}

pub struct Track {
    pub name: String,
    pub n: usize,
    pub h: Vec<f32>,
    pub scale: f64,
    pub world: f64,
    pub lowest: f64, // recorded rides count their heights from here
    pub decals: Vec<Decal>, // in the order they are laid
    pub pics: Vec<Pic>,
    pub bare: Pic,         // one pixel for each cell of the tilemap
    pub sun: [[f32; 3]; 3], // which way it is, its colour, the shade's
    pub fog: [f32; 4],         // its colour, and how much of what is seen each foot of it takes
    pub glare: Vec<Glare>,
    pub sky: [Option<Pic>; 5], // north, east, south, west, overhead
    pub lap: Option<Vec<DVec2>>,
    pub about: Vec<DVec2>, // what a view of the whole lap has to hold
    pub gates: Gates,
    pub kinds: Vec<Kind>,
    pub bits: Vec<Pic>, // pictures of the dirt that flies and the marks tyres leave
    pub cells: Vec<u8>,
    pub props: Props,
    pub lost: Vec<(String, usize)>, // missing pictures, and how many decals wanted each
}

fn reader<'a>(data: &'a [u8], name: &str) -> Option<ImageReader<Cursor<&'a [u8]>>> {
    let mut r = ImageReader::new(Cursor::new(data)).with_guessed_format().ok()?;
    if r.format().is_none() {
        r.set_format(ImageFormat::from_path(name).ok()?);
    }
    r.no_limits();
    Some(r)
}

pub fn decode(data: &[u8], name: &str) -> Option<DynamicImage> {
    reader(data, name)?.decode().ok()
}

pub fn picture(f: &Files, name: &str) -> Option<DynamicImage> {
    decode(&f.read(name)?, name)
}

/// Some pictures are half as high again as they should be, with a half, a quarter and so on of their size laid below.
/// What looks like that and is not, a photo say, has something else there.
pub fn alone(im: image::RgbaImage) -> image::RgbaImage {
    let (w, h) = im.dimensions();
    let own = h / 3 * 2;
    if h % 3 != 0 || w < 8 || own < 8 || !w.is_power_of_two() || !own.is_power_of_two() {
        return im;
    }
    let at = |x: u32, y: u32| { let p = im.get_pixel(x, y).0.map(f64::from); [p[0] * p[3] / 255.0, p[1] * p[3] / 255.0, p[2] * p[3] / 255.0, p[3]] };
    // some places of the copy, and what should be there
    let (wide, high) = (w / 2, own / 2);
    let some: Vec<([f64; 4], [f64; 4])> = (0..high).step_by((high / 64).max(1) as usize).flat_map(|y| (0..wide).step_by((wide / 64).max(1) as usize).map(move |x| (x, y))).map(|(x, y)| {
        let of = [at(2 * x, 2 * y), at(2 * x + 1, 2 * y), at(2 * x, 2 * y + 1), at(2 * x + 1, 2 * y + 1)];
        (at(x, own + y), std::array::from_fn(|k| of.iter().map(|p| p[k]).sum::<f64>() / 4.0))
    }).collect();
    let n = some.len() as f64;
    let mean: [f64; 4] = std::array::from_fn(|k| some.iter().map(|s| s.0[k]).sum::<f64>() / n);
    let differs = |to: &dyn Fn(usize, usize) -> f64| some.iter().enumerate().map(|(i, s)| (0..4).map(|k| (s.0[k] - to(i, k)).abs()).sum::<f64>()).sum::<f64>() / n;
    // far closer to the picture above it than to plain colour
    if differs(&|i, k| some[i].1[k]) < 0.6 * differs(&|_, k| mean[k]) { image::imageops::crop_imm(&im, 0, 0, w, own).to_image() } else { im }
}

/// Colours multiplied by how solid they are, which is how they are averaged and laid.
pub fn premultiplied(im: image::RgbaImage) -> Pic {
    let im = alone(im);
    let (w, h) = im.dimensions();
    let mut px = im.into_raw();
    px.par_chunks_mut(1 << 16).for_each(|c| {
        for p in c.chunks_exact_mut(4) {
            let a = p[3] as u32;
            if a < 255 {
                for v in &mut p[..3] {
                    *v = ((*v as u32 * a + 127) / 255) as u8;
                }
            }
        }
    });
    Pic { w, h, px }
}

/// A picture made `by` times smaller each way, every pixel the average of those it replaces.
pub fn reduce(p: Pic, by: u32) -> Pic {
    if by <= 1 {
        return p;
    }
    let (w, h) = (p.w.div_ceil(by), p.h.div_ceil(by));
    let mut px = vec![0u8; (w * h * 4) as usize];
    px.par_chunks_mut((w * 4) as usize).enumerate().for_each(|(j, row)| {
        let (y0, y1) = (j as u32 * by, ((j as u32 + 1) * by).min(p.h));
        for (i, out) in row.chunks_exact_mut(4).enumerate() {
            let (x0, x1) = (i as u32 * by, ((i as u32 + 1) * by).min(p.w));
            let mut sum = [0u32; 4];
            for y in y0..y1 {
                let a = ((y * p.w + x0) * 4) as usize;
                for q in p.px[a..a + ((x1 - x0) * 4) as usize].chunks_exact(4) {
                    for (s, &v) in sum.iter_mut().zip(q) {
                        *s += v as u32;
                    }
                }
            }
            let n = (x1 - x0) * (y1 - y0);
            for (o, s) in out.iter_mut().zip(sum) {
                *o = ((s + n / 2) / n) as u8;
            }
        }
    });
    Pic { w, h, px }
}

pub fn re(s: &str) -> Regex {
    Regex::new(s).unwrap()
}

/// A line through the checkpoints of a lap, a point every foot.
fn lap(gates: &Gates) -> Option<Vec<DVec2>> {
    let g: Vec<(DVec2, DVec2)> = gates.lap.iter().map(|&k| (gates.middle(k), gates.way(k))).collect();
    let mut raw = Vec::new();
    for (i, &(a, u)) in g.iter().enumerate() {
        let (b, v) = g[(i + 1) % g.len()];
        let l = (b - a).length();
        let n = ((l / 2.0) as usize).max(4);
        for k in 0..n {
            let q = k as f64 / n as f64;
            let (q2, q3) = (q * q, q * q * q);
            raw.push((2.0 * q3 - 3.0 * q2 + 1.0) * a + (q3 - 2.0 * q2 + q) * u * l + (3.0 * q2 - 2.0 * q3) * b + (q3 - q2) * v * l);
        }
    }
    let mut p = vec![*raw.first()?];
    p.extend(raw.windows(2).filter(|w| (w[1] - w[0]).length() > 0.05).map(|w| w[1]));
    let mut s = vec![0.0];
    for w in p.windows(2) {
        s.push(s[s.len() - 1] + (w[1] - w[0]).length());
    }
    let (end, mut out, mut i) = (s[s.len() - 1], Vec::new(), 0);
    if !end.is_finite() || end > 1e6 {
        return None;
    }
    while (out.len() as f64) < end {
        let x = out.len() as f64;
        while i + 2 < s.len() && s[i + 1] < x {
            i += 1;
        }
        out.push(p[i].lerp(p[i + 1], (x - s[i]) / (s[i + 1] - s[i])));
    }
    (out.len() >= 2).then_some(out)
}

/// The numbers behind a word that begins a line.
fn numbers(text: &str, key: &str) -> Vec<f32> {
    let num = re(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?");
    re(&format!(r"(?m)^\s*{key}\b(.*)")).captures(text).map(|c| num.find_iter(&c[1]).filter_map(|n| n.as_str().parse().ok()).collect()).unwrap_or_default()
}

fn sun(text: &str) -> [[f32; 3]; 3] {
    [("sun_vector", [-1.0, 1.2, 1.0]), ("sun_color", [0.8, 0.78, 0.74]), ("ambient", [0.4, 0.4, 0.42])].map(|(key, usual)| {
        let v = numbers(text, key);
        if v.len() >= 3 { [v[0], v[1], v[2]] } else { usual }
    })
}

fn fog(text: &str) -> [f32; 4] {
    let v = numbers(text, "fog");
    if v.len() >= 4 { [v[0], v[1], v[2], v[3].max(0.0)] } else { [0.0; 4] }
}

fn heights(im: DynamicImage, lo: f64, hi: f64) -> (usize, usize, Vec<f32>) {
    let (w, h, k) = (im.width() as usize, im.height() as usize, im.color().channel_count() as usize);
    let of = |v: f64| (v * (hi - lo) + lo) as f32;
    let data = match im.color().bytes_per_pixel() as usize / k {
        1 => im.as_bytes().par_chunks_exact(k).map(|p| of(p[0] as f64 / 255.0)).collect(),
        2 => im.as_bytes().par_chunks_exact(2 * k).map(|p| of(u16::from_ne_bytes([p[0], p[1]]) as f64 / 65535.0)).collect(),
        _ => Vec::new(),
    };
    (w, h, data)
}

/// One pixel for each cell of the tilemap: the average of the picture its kind of ground has.
fn surfaces(f: &Files, kinds: &[Kind], cells: &[u8]) -> Pic {
    let n = cells.len().isqrt();
    let mut used = [false; 256];
    cells.iter().for_each(|&c| used[c as usize] = true);
    let colours: Vec<[u8; 4]> = (0..256usize).into_par_iter().map(|k| {
        if !used[k] {
            return [0; 4];
        }
        let name = kinds.get(k).map_or("dirt.ppm", |k| k.texture.as_str());
        if let Some(im) = picture(f, name) {
            let im = im.into_rgb8();
            let mut sum = [0u64; 3];
            for p in im.pixels() {
                (0..3).for_each(|i| sum[i] += p[i] as u64);
            }
            let m = (im.width() as u64 * im.height() as u64).max(1);
            let c = sum.map(|s| ((s + m / 2) / m) as u8);
            return [c[0], c[1], c[2], 255];
        }
        [0x7c, 0x63, 0x51, 255]
    }).collect();
    Pic { w: n as u32, h: n as u32, px: cells[..n * n].iter().flat_map(|&c| colours[c as usize]).collect() }
}

/// Pictures by name, each made smaller by at least what `less` says for its size, and all of them no more than `most`
/// pixels together.
pub fn pictures(f: &Files, names: &[String], less: impl Fn(usize, u32, u32) -> u32, most: u64) -> Vec<Option<Pic>> {
    let sizes: Vec<Option<(u32, u32)>> = names.par_iter().map(|n| {
        // the first part of a file says how large its picture is, but some keep other things there
        let data = f.read(n)?;
        reader(&data, n)?.into_dimensions().ok()
    }).collect();
    let mut by: Vec<u32> = sizes.iter().enumerate().map(|(i, s)| s.map_or(1, |(w, h)| less(i, w, h))).collect();
    let cost = |i: usize, by: u32| sizes[i].map_or(0, |(w, h)| w.div_ceil(by) as u64 * h.div_ceil(by) as u64);
    while (0..names.len()).map(|i| cost(i, by[i])).sum::<u64>() > most {
        let big = (0..names.len()).max_by_key(|&i| cost(i, by[i])).unwrap();
        by[big] *= 2;
    }
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build().unwrap(); // some are hundreds of megabytes
    pool.install(|| names.par_iter().zip(&by).with_max_len(1).map(|(n, &by)| Some(reduce(premultiplied(picture(f, n)?.into_rgba8()), by))).collect())
}

/// The decals and their pictures, each picture no finer than the closest view can show.
fn decals(f: &Files, text: &str) -> (Vec<Decal>, Vec<Pic>, Vec<(String, usize)>) {
    let row = re(r"(?m)^[^\S\n]*\[[^\S\n]*(\S+)[^\S\n]+(\S+)[^\S\n]*\][^\S\n]+(\S+)[^\S\n]+(\S+)[^\S\n]+(\S+)[^\S\n]+@(\S+)");
    let (mut names, mut index, mut rows) = (Vec::<String>::new(), HashMap::<String, usize>::new(), Vec::new());
    for c in row.captures_iter(text) {
        let v: Vec<f32> = (1..6).filter_map(|i| c[i].parse().ok()).filter(|v: &f32| v.is_finite()).collect();
        let [x, z, turn, high, wider] = v[..] else { continue };
        let pic = *index.entry(c[6].to_string()).or_insert_with(|| {
            names.push(c[6].to_string());
            names.len() - 1
        });
        rows.push(Decal { x, z, turn, high, wide: high * wider, pic });
    }
    let mut area = vec![0f64; names.len()]; // of the largest decal with each picture, in the finest painting's pixels
    for d in rows.iter().filter(|d| d.high > 0.0 && d.wide > 0.0) {
        area[d.pic] = area[d.pic].max(d.high as f64 * d.wide as f64 * FINEST * FINEST);
    }
    let less = |i: usize, w: u32, h: u32| {
        let half = ((w as f64 * h as f64 / area[i].max(1.0)).log2() / 2.0).floor().clamp(0.0, 7.0) as u32;
        (1 << half).max(w.max(h).div_ceil(8192).next_power_of_two())
    };
    let pics = pictures(f, &names, less, MOST_PIXELS);
    let mut lost: Vec<(String, usize)> = names.iter().enumerate().filter(|(i, _)| pics[*i].is_none())
        .map(|(i, n)| (n.clone(), rows.iter().filter(|d| d.pic == i).count())).collect();
    lost.sort_by_key(|l| std::cmp::Reverse(l.1));
    rows.retain(|d| pics[d.pic].is_some() && d.high > 0.0 && d.wide > 0.0);
    (rows, pics.into_iter().map(|p| p.unwrap_or(Pic::dot([0; 4]))).collect(), lost)
}

impl Track {
    pub fn load(f: &Files, name: &str) -> Res<Track> {
        let own = |n: &str| format!("{name}/{n}");
        let text = |n: &str| f.text(&own(n));
        let hf = f.read(&own("terrain.hf")).unwrap_or_default();
        let size = hf.iter().take(200).position(|&b| b == b':');
        let words = String::from_utf8_lossy(&hf[..size.unwrap_or(hf.len().min(200))]);
        let words: Vec<f64> = words.split_whitespace().skip(1).take(3).filter_map(|v| v.parse().ok()).collect();
        let [scale, lo, hi] = words[..] else { return Err(format!("{name} has no terrain.hf that can be read")) };
        let light = text("lighting");
        let ground = || -> Res<(usize, Vec<f32>)> {
            if f.locked(name) {
                return Err(format!("the ground of {} is locked by its maker, and only the simulator can open it", f.title(name)));
            }
            let Some(data) = f.read(&own("terrain.png")) else {
                // older tracks have their heights behind their size
                let data = size.map_or(&[][..], |k| &hf[k + 1..]);
                let n = (data.len() / 2).isqrt();
                return if n < 2 || n * n * 2 != data.len() { Err(format!("{name} has no terrain.png")) }
                    else { Ok((n, data.chunks_exact(2).map(|b| (lo + (hi - lo) * u16::from_le_bytes([b[0], b[1]]) as f64 / 65535.0) as f32).collect())) };
            };
            let (w, h, data) = heights(decode(&data, "terrain.png").ok_or("terrain.png cannot be read")?, lo, hi);
            if w != h || w < 2 || data.len() != w * h {
                return Err(format!("terrain.png is {w} by {h}, not a square height map"));
            }
            Ok((w, data))
        };
        let (mut kinds, cells) = (kinds(&text("tileinfo")), f.read(&own("tilemap")).filter(|t| !t.is_empty()).unwrap_or(vec![0]));
        let skies = || {
            let row = re(r"(?m)^\s*sky_([neswu])\s+@(\S+)");
            let mut sky = [const { None }; 5];
            for c in row.captures_iter(&light) {
                let i = "neswu".find(&c[1]).unwrap();
                if sky[i].is_none() {
                    sky[i] = picture(f, &c[2]).map(|im| {
                        let im = DynamicImage::ImageRgb8(im.into_rgb8()); // solid, whatever its fourth channel says
                        let by = im.width().max(im.height()).div_ceil(4096);
                        reduce(premultiplied(im.into_rgba8()), by)
                    });
                }
            }
            sky
        };
        let mut names = Vec::<String>::new();
        let mut of = |n: &str| names.iter().position(|m| m == n).unwrap_or_else(|| {
            names.push(n.into());
            names.len() - 1
        });
        for k in &mut kinds {
            k.roost.iter_mut().for_each(|r| r.pic = of(&r.texture));
            k.marks.iter_mut().for_each(|m| m.pic = of(&m.texture));
        }
        let glare = glare::read(&light, &mut of);
        let bits = || pictures(f, &names, |_, w, h| w.max(h).div_ceil(1024).next_power_of_two(), 40_000_000).into_iter().map(|p| p.unwrap_or(Pic::dot([0; 4]))).collect();
        let gates_text = text("timing_gates");
        let (((ground, bits), (decals, pics, lost)), ((sky, bare), mut stands)): (((_, Vec<Pic>), _), _) = rayon::join(
            || rayon::join(|| rayon::join(ground, bits), || decals(f, &text("decals"))),
            || rayon::join(|| rayon::join(skies, || surfaces(f, &kinds, &cells)),
                || Props::load(f, &text("statues"), &text("billboards"), &gates_text, &text("flaggers"))));
        let (n, h) = ground?;
        let world = (n - 1) as f64 * scale;
        let gates = Gates::read(&gates_text);
        let whole = vec![DVec2::ZERO, DVec2::new(world, 0.0), DVec2::splat(world), DVec2::new(0.0, world)];
        let inside = |p: &DVec2| p.x >= 0.0 && p.y >= 0.0 && p.x <= world && p.y <= world;
        let lap = lap(&gates).filter(|l| l.iter().all(inside)); // some gates are left over from another track
        let about = lap.as_ref().map_or(whole, |l| {
            l.iter().chain(gates.start.iter().map(|s| &s.0)).flat_map(|&p| [DVec2::X, -DVec2::X, DVec2::Y, -DVec2::Y]
                .map(|q| (p + 25.0 * q).clamp(DVec2::ZERO, DVec2::splat(world)))).collect()
        });
        let lowest = h.iter().copied().fold(f32::MAX, f32::min) as f64;
        let mut t = Track { name: name.into(), n, h, scale, world, lowest, decals, pics, bare, sun: sun(&light), fog: fog(&light), glare, sky, lap, about, gates, kinds, bits, cells, props: Props::default(), lost };
        let ground = |at: glam::Vec3| t.height(DVec2::new(at.x as f64, at.z as f64)) as f32;
        stands.props.iter_mut().for_each(|p| p.at.y += ground(p.at)); // heights are given from the ground
        stands.boards.iter_mut().for_each(|b| b.at.y += ground(b.at));
        t.props = stands;
        Ok(t)
    }

    /// How squarely the ground faces the sun at one height: 1 straight on, 0 side on or turned away.
    pub fn facing(&self, i: usize, j: usize) -> f32 {
        let (n, s, [x, y, z]) = (self.n, self.scale as f32, self.sun[0]);
        let ((a, b), (c, d)) = ((i.saturating_sub(1), (i + 1).min(n - 1)), (j.saturating_sub(1), (j + 1).min(n - 1)));
        let gz = (self.h[b * n + j] - self.h[a * n + j]) / ((b - a) as f32 * s);
        let gx = (self.h[i * n + d] - self.h[i * n + c]) / ((d - c) as f32 * s);
        ((-gx * x + y - gz * z) / (gx * gx + gz * gz + 1.0).sqrt() / (x * x + y * y + z * z).sqrt().max(1e-6)).clamp(0.0, 1.0)
    }

    /// How much of a light gets to the eye over the ground, from so far that way: 0 to 1.
    pub fn clear(&self, eye: DVec3, way: DVec3, far: f64) -> f64 {
        const RAYS: i32 = 9;
        let map = DVec2::splat(self.world);
        let hidden = |k: &i32| {
            // the light is a little taller than a point, so that it sets behind a hill and does not go out
            let way = (way + DVec3::Y * (k - RAYS / 2) as f64 * 0.002).normalize();
            let mut d = 1.0;
            while d < far {
                let p = eye + way * d;
                let on = DVec2::new(p.x, p.z);
                if on.cmplt(DVec2::ZERO).any() || on.cmpgt(map).any() {
                    return false;
                }
                if p.y < self.height(on) {
                    return true;
                }
                d += (d * 0.02).max(self.scale / 2.0);
            }
            false
        };
        1.0 - (0..RAYS).filter(hidden).count() as f64 / RAYS as f64
    }

    pub fn height(&self, p: DVec2) -> f64 {
        let q = (p / self.scale).clamp(DVec2::ZERO, DVec2::splat(self.n as f64 - 1.01));
        let (i, j) = (q.y as usize, q.x as usize);
        let (v, u) = (q.y - i as f64, q.x - j as f64);
        let at = |i: usize, j: usize| self.h[i * self.n + j] as f64;
        (at(i, j) * (1.0 - u) + at(i, j + 1) * u) * (1.0 - v) + (at(i + 1, j) * (1.0 - u) + at(i + 1, j + 1) * u) * v
    }
}

/// Where a picture is taken from. `yaw` is a compass way, 0 up the map and 90 right; `pitch` is down; all in degrees.
#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub eye: DVec3,
    pub yaw: f64,
    pub pitch: f64,
    pub roll: f64, // to the right
    pub fov: f64, // across
}

/// A picture `shape` times as wide as it is tall, and how much of its height is covered at the top and the bottom.
#[derive(Clone, Copy)]
pub struct Room {
    pub shape: f64,
    pub top: f64,
    pub bottom: f64,
}

pub const PICTURE: Room = Room { shape: 16.0 / 9.0, top: 0.0, bottom: 0.0 };

impl Room {
    fn tall(&self) -> f64 {
        (1.0 - self.top - self.bottom).max(0.2)
    }

    /// How far the middle of what is left lies above the picture's own, in halves of its width.
    fn middle(&self) -> f64 {
        (self.bottom - self.top) / self.shape
    }
}

impl Camera {
    /// Straight above the middle of the map, all of it in what room there is.
    pub fn above(t: &Track, room: Room) -> Camera {
        let (mid, fov) = (t.world / 2.0, 62f64);
        let k = (fov / 2.0).to_radians().tan();
        let up = (mid * room.shape / room.tall()).max(mid) / k * 1.04;
        let eye = DVec3::new(mid, up + t.height(DVec2::splat(mid)), mid + room.middle() * k * up);
        Camera { eye, yaw: 0.0, pitch: 90.0, roll: 0.0, fov }
    }

    /// Looks the way something is turned, and leans with it.
    pub fn along(eye: DVec3, turn: DQuat, fov: f64) -> Camera {
        let (ahead, right, up) = (turn * DVec3::NEG_Z, turn * DVec3::X, turn * DVec3::Y);
        let yaw = ahead.x.atan2(-ahead.z);
        let flat = DVec3::new(yaw.cos(), 0.0, yaw.sin());
        Camera { eye, yaw: yaw.to_degrees(), pitch: (-ahead.y).clamp(-1.0, 1.0).asin().to_degrees(), roll: up.dot(flat).atan2(right.dot(flat)).to_degrees(), fov }
    }

    pub fn axes(&self) -> (DVec3, DVec3, DVec3) {
        let (y, p) = (self.yaw.to_radians(), self.pitch.to_radians());
        let ahead = DVec3::new(y.sin() * p.cos(), -p.sin(), -y.cos() * p.cos());
        let flat = DVec3::new(y.cos(), 0.0, y.sin());
        let (up, (s, c)) = (flat.cross(ahead), self.roll.to_radians().sin_cos());
        (ahead, flat * c - up * s, up * c + flat * s)
    }

    /// Out over one side of the map, with the whole lap and the start in what room its picture has.
    pub fn side(t: &Track, yaw: f64, room: Room) -> Camera {
        let mut c = Camera { eye: DVec3::ZERO, yaw, pitch: 38.0, roll: 0.0, fov: 38.0 };
        let (ahead, right, up) = c.axes();
        let k = (c.fov.to_radians() / 2.0).tan();
        let pts: Vec<DVec3> = t.about.iter().map(|p| DVec3::new(p.x, t.height(*p), p.y)).collect();
        let lo = pts.iter().copied().reduce(DVec3::min).unwrap();
        let hi = pts.iter().copied().reduce(DVec3::max).unwrap();
        let (mut mid, mut back) = ((lo + hi) / 2.0, 2.0 * t.world);
        for _ in 0..40 {
            let (mut a, mut b) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
            for &q in &pts {
                let v = q - mid + ahead * back;
                let s = DVec2::new(v.dot(right), v.dot(up)) / v.dot(ahead) / k;
                (a, b) = (a.min(s), b.max(s));
            }
            mid += (right * (a.x + b.x) + up * (a.y + b.y - 2.0 * room.middle())) / 2.0 * back * k;
            back *= ((b.x - a.x) / 2.0 / 0.93).max((b.y - a.y) / 2.0 * room.shape / room.tall() / 0.88);
        }
        c.eye = mid - ahead * back;
        c
    }
}

#[cfg(test)]
#[path = "tests/track.rs"]
mod tests;
