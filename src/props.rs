//! The models and flat pictures that stand on a track: its `statues`, `billboards` and `flaggers`, and the gates in
//! `timing_gates`.
use std::collections::HashMap;

use glam::{DAffine3, Vec3};
use rayon::prelude::*;

use crate::files::Files;
use crate::jm::{self, Ball, Corner};
use crate::seq::{self, Seq};
use crate::track::{pictures, re, reduce, Pic};

const PIXELS: u64 = 180_000_000; // of their pictures on the graphics card at once
const SIDE: u32 = 2048; // the most a picture is drawn with
pub const BIG: f32 = 150.0; // feet across: a building you can be inside

pub struct Model {
    pub levels: Vec<(f32, std::ops::Range<u32>)>, // from how many feet away, and which corners: finest first
    pub middle: Vec3,
    pub reach: f32,
    pub top: f32,
    pub big: bool,
}

pub struct Prop {
    pub at: Vec3,
    pub turn: f32,
    pub model: usize,
    pub pic: usize, // of the faces
    pub shape: Option<usize>, // what it is to ride into
}

/// What a prop shows: one picture, or several in turn.
pub enum Face {
    Still(usize),
    Moving { pics: Vec<usize>, order: Vec<usize>, ticks: u32 },
}

/// A board that says how a race is going, or someone with a flag.
pub struct Flagger {
    pub kind: usize,        // 0 counts down to the start, 1 is at the finish, 2 waves a flag
    pub board: usize,       // of the boards
    pub faces: Vec<usize>,  // what it can show
    pub gates: Vec<usize>,  // the checkpoints it watches
}

/// A flat picture that always turns to you.
pub struct Board {
    pub at: Vec3, // the middle of its foot
    pub wide: f32,
    pub high: f32,
    pub tint: [u8; 4],
    pub pic: usize, // of the faces
}

#[derive(Default)]
pub struct Props {
    pub corners: Vec<Corner>,
    pub index: Vec<u32>,
    pub models: Vec<Model>, // the first is a billboard's flat square
    pub props: Vec<Prop>,
    pub boards: Vec<Board>,
    pub pics: Vec<Pic>,
    pub repeat: Vec<bool>, // which pictures go on past their edges
    pub faces: Vec<Face>,
    pub flaggers: Vec<Flagger>, // the thirty-second board, the finish, then the others
    pub shapes: Vec<Vec<Ball>>,
    pub gate: std::ops::Range<usize>, // which props are the starting gate
    pub lost: Vec<(String, usize)>,
}

type Mesh = (Vec<Corner>, Vec<u32>);

fn model(data: &[u8]) -> Option<Mesh> {
    jm::read(data).map(|m| (m.corners, m.index))
}

/// The simpler models beside `name.jm`, `name_lodN.jm`, and from how far away each is drawn: 2 to the N feet.
fn levels(f: &Files, name: &str) -> Vec<(f32, Vec<u8>)> {
    let Some(stem) = name.strip_suffix(".jm") else { return vec![] };
    let start = format!("{stem}_lod");
    let mut out: Vec<(f32, Vec<u8>)> = f.names(&start).iter()
        .filter_map(|n| Some((2f32.powf(n.get(start.len()..)?.strip_suffix(".jm")?.parse().ok()?), f.read(n)?))).collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by_key(|l| l.0);
    out
}

/// The picture that stands for a slow change: its last.
fn last(f: &Files, name: &str) -> String {
    let text = f.text(name);
    let all = re(r"(?m)^\s*\w+\s+@(\S+)").captures_iter(&text).last().map(|c| c[1].to_string());
    all.unwrap_or(name.into())
}

fn kind(name: &str) -> String {
    name.rsplit('.').next().unwrap_or("").to_lowercase()
}

struct Names(Vec<String>, HashMap<String, usize>);

impl Names {
    fn of(&mut self, n: &str) -> usize {
        if let Some(&k) = self.1.get(n) {
            return k;
        }
        self.1.insert(n.into(), self.0.len());
        self.0.push(n.into());
        self.0.len() - 1
    }
}

impl Props {
    pub fn load(f: &Files, statues: &str, boards: &str, gates: &str, flaggers: &str) -> Props {
        let spot = r"(?m)^[^\S\n]*\[[^\S\n]*(\S+)[^\S\n]+(\S+)[^\S\n]+(\S+?)[^\S\n]*\][^\S\n]+(\S+)[^\S\n]+";
        let gates = gates.split("checkpoints").next().unwrap_or("");
        let numbers = |c: &regex::Captures| -> Option<[f32; 4]> {
            let v: Vec<f32> = (1..5).filter_map(|i| c[i].parse().ok()).filter(|v: &f32| v.is_finite()).collect();
            v.try_into().ok()
        };
        let (mut models, mut pics) = (Names(vec![], HashMap::new()), Names(vec!["null".into()], HashMap::from([("null".into(), 0)])));
        let mut out = Props::default();
        let mut shapes = Names(vec![], HashMap::new());
        let row = re(&format!(r"{spot}@(\S+)[^\S\n]+(?:@(\S+)|null)(?:[^\S\n]+@(\S+))?"));
        // a gate that is only a place looks as the simulator's own does
        let gates = re(r"(?m)^([^\S\n]*\[[^\]\n]*\][^\S\n]+[^\s@]+)[^\S\n]*\r?$").replace_all(gates, "$1 @startgate.jm @startgate.ppm @startgate.shp");
        for (k, text) in [statues, &gates].into_iter().enumerate() {
            let first = out.props.len();
            for c in row.captures_iter(text) {
                let Some([x, y, z, turn]) = numbers(&c) else { continue };
                out.props.push(Prop { at: Vec3::new(x, y, z), turn, model: models.of(&c[5]) + 1, pic: pics.of(c.get(6).map_or("null", |m| m.as_str())),
                    shape: c.get(7).map(|m| shapes.of(m.as_str())) });
            }
            if k == 1 {
                out.gate = first..out.props.len();
            }
        }
        for c in re(&format!(r"{spot}(\S+)[^\S\n]+(?:#([0-9a-fA-F]{{6}})\w*#)?@(\S+)")).captures_iter(boards) {
            let (Some([x, y, z, high]), Ok(wider)) = (numbers(&c), c[5].parse::<f32>()) else { continue };
            let tint = c.get(6).and_then(|t| u32::from_str_radix(t.as_str(), 16).ok()).unwrap_or(0xffffff);
            out.boards.push(Board { at: Vec3::new(x, y, z), wide: high * wider, high, tint: [(tint >> 16) as u8, (tint >> 8) as u8, tint as u8, 255], pic: pics.of(&c[7]) });
        }
        // places, a size, the checkpoints it watches, then what it can show; the first two have a number of their own
        let mut sort = 0;
        for block in re(r"\n\s*\n").split(&flaggers.replace('\r', "")) {
            let lines: Vec<&str> = block.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
            let of = |l: &str| l.split(|c: char| c.is_whitespace() || "[]".contains(c)).filter_map(|w| w.parse::<f32>().ok()).collect::<Vec<f32>>();
            let places: Vec<Vec<f32>> = lines.iter().take_while(|l| l.starts_with('[')).map(|l| of(l)).filter(|p| p.len() == 3).collect();
            let rest: Vec<Vec<f32>> = lines.iter().filter(|l| !l.starts_with(['[', '@'])).map(|l| of(l)).collect();
            let shown: Vec<usize> = lines.iter().filter_map(|l| l.strip_prefix('@')).map(|n| pics.of(n.trim())).collect();
            let (Some(size), false) = (rest.first().and_then(|r| r.first()), shown.is_empty()) else { continue };
            let wider = rest[0].get(1).copied().filter(|w| *w > 0.0).unwrap_or(1.0);
            for p in places.iter().filter(|p| p[0] != 0.0 || p[2] != 0.0) {
                let gates = rest.get(1).into_iter().flatten().filter(|g| **g >= 0.0).map(|g| *g as usize).collect();
                out.flaggers.push(Flagger { kind: sort, board: out.boards.len(), faces: shown.clone(), gates });
                out.boards.push(Board { at: Vec3::new(p[0], p[1], p[2]), wide: size * wider, high: *size, tint: [255; 4], pic: shown[0] });
            }
            sort = (sort + 1).min(2);
        }

        let (read, seen) = rayon::join(
            || models.0.par_iter().map(|n| {
                let mut all = vec![(0.0, model(&f.read(n)?)?)];
                for (from, data) in levels(f, n) {
                    all.extend(model(&data).map(|m| (from, m)));
                }
                Some(all)
            }).collect::<Vec<Option<Vec<(f32, Mesh)>>>>(),
            || {
                let files: Vec<String> = pics.0.iter().map(|n| if kind(n) == "sec" { last(f, n) } else { n.clone() }).collect();
                let moving: Vec<Option<Seq>> = files.par_iter().map(|n| if kind(n) == "seq" { seq::read(&f.read(n)?, &|n| f.read(n)) } else { None }).collect();
                (pictures(f, &files, |_, w, h| w.max(h).div_ceil(SIDE).next_power_of_two(), PIXELS), files, moving)
            });
        let (mut seen, files, moving) = seen;
        seen[0] = Some(Pic::dot([255; 4]));
        out.repeat = files.iter().map(|n| n.to_lowercase().contains("repeat")).collect();
        for (k, m) in moving.into_iter().enumerate() {
            let Some(m) = m else {
                out.faces.push(Face::Still(k));
                continue;
            };
            let first = seen.len();
            seen.extend(m.pics.into_iter().map(|p| { let by = p.w.max(p.h).div_ceil(1024).next_power_of_two(); Some(reduce(p, by)) }));
            out.repeat.resize(seen.len(), false);
            seen[k] = Some(Pic::dot([0; 4])); // the file itself is no picture
            out.faces.push(Face::Moving { pics: (first..seen.len()).collect(), order: m.order, ticks: m.ticks });
        }
        out.shapes = shapes.0.iter().map(|n| jm::shape(&f.text(n))).collect();

        // a flat square, one foot each way, standing on the ground
        let flat = [([-0.5, 0.0], [0.0, 1.0]), ([0.5, 0.0], [1.0, 1.0]), ([0.5, 1.0], [1.0, 0.0]), ([-0.5, 1.0], [0.0, 0.0])]
            .map(|([x, y], uv)| Corner { at: [x, y, 0.0], out: [0.0, 1.0, 0.0], uv }).to_vec();
        let mut lost: HashMap<&str, usize> = HashMap::new();
        for m in std::iter::once(Some(vec![(0.0, (flat, vec![0, 1, 2, 0, 2, 3]))])).chain(read.iter().cloned()) {
            let (mut lo, mut hi, mut levels) = (Vec3::MAX, Vec3::MIN, Vec::new());
            for (from, (corners, index)) in m.into_iter().flatten() {
                if from == 0.0 {
                    for c in &corners {
                        (lo, hi) = (lo.min(c.at.into()), hi.max(c.at.into()));
                    }
                }
                let (base, first) = (out.corners.len() as u32, out.index.len() as u32);
                out.corners.extend(corners);
                out.index.extend(index.iter().map(|k| k + base));
                levels.push((from, first..out.index.len() as u32));
            }
            if lo.x > hi.x {
                (lo, hi) = (Vec3::ZERO, Vec3::ZERO);
            }
            out.models.push(Model { levels, middle: (lo + hi) / 2.0, reach: (hi - lo).length() / 2.0, top: hi.y, big: (hi - lo).x.max((hi - lo).z) > BIG });
        }
        for p in &out.props {
            if read[p.model - 1].is_none() {
                *lost.entry(&models.0[p.model - 1]).or_default() += 1;
            } else if seen[p.pic].is_none() {
                *lost.entry(&pics.0[p.pic]).or_default() += 1;
            }
        }
        for b in out.boards.iter().filter(|b| seen[b.pic].is_none()) {
            *lost.entry(&pics.0[b.pic]).or_default() += 1;
        }
        out.lost = lost.into_iter().map(|(n, k)| (n.to_string(), k)).collect();
        out.lost.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        // what cannot be seen is kept all the same: it can still be ridden into, and others are counted from it
        out.pics = seen.into_iter().map(|p| p.unwrap_or(Pic::dot([0; 4]))).collect();
        out
    }

    /// The picture a face shows after so many seconds.
    pub fn shown(&self, face: usize, time: f64) -> usize {
        match &self.faces[face] {
            Face::Still(k) => *k,
            Face::Moving { pics, order, ticks } => pics[order[(time * crate::demo::TICKS / (*ticks).max(1) as f64) as usize % order.len()]],
        }
    }

    /// The balls of everything that can be ridden into, where they stand.
    pub fn solid(&self) -> Vec<Ball> {
        self.balls(&self.props, 0.0)
    }

    /// Those of the starting gate, turned up so far about the line it hinges on.
    pub fn standing(&self, up: f64) -> Vec<Ball> {
        self.balls(&self.props[self.gate.clone()], up)
    }

    fn balls(&self, props: &[Prop], up: f64) -> Vec<Ball> {
        props.iter().filter_map(|p| Some((p, self.shapes.get(p.shape?)?))).flat_map(|(p, balls)| {
            let place = DAffine3::from_translation(p.at.as_dvec3()) * DAffine3::from_rotation_y(p.turn as f64) * DAffine3::from_rotation_x(-up);
            balls.iter().map(move |b| Ball { at: place.transform_point3(b.at), ..*b })
        }).collect()
    }
}
