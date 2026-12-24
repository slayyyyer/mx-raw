//! How near the bike comes to your own recorded laps. It is put where a recording has it, given the throttle, the bars, the
//! foot and the body the recording holds, and left to ride on; the tables say how far it is from the recording a little
//! later, as a typical miss (half of all moments are nearer). Last come bars and lean with nothing but the stick held in
//! one place. Laps ridden on ground that has changed since are left out.
//!
//! `compare [bike=crf450(2018)] [days=60] [every=4] [take=3000] [lap=TRACK,...] [riders=all] [KEY=VALUE ...]`, with the
//! simulator's config; any other KEY is a setting. `riders=all` takes other riders' laps too.
use std::f64::consts::{PI, TAU};
use std::time::{Duration, SystemTime};

use glam::*;
use rayon::prelude::*;
use rutline::{bike::*, config::Config, demo::{Demo, State}, dirt::{kinds, Ground}, engine::Engine, files, gates::Gates, ghost::Ghost};

const RATE: f64 = 32.0; // records a second
const MASS: f64 = 11.9; // of bike and rider, slugs
const KINDS: [&str; 8] = ["on the gas, upright", "on the gas, leaning", "gas closed", "front wheel up", "in the air", "foot out", "taking off", "landing"];
const OUT: [(&str, f64, usize); 7] = [("along ft", 1.0, 3), ("side ft", 1.0, 3), ("up ft", 1.0, 3), ("nose deg", 180.0 / PI, 2), ("lean deg", 180.0 / PI, 2), ("heading deg", 180.0 / PI, 2), ("speed ft/s", 1.0, 2)];

struct Lap { name: String, s: Vec<State>, ground: Ground, bike: String, last: f64 }

struct Moment { lap: usize, k: usize, kind: usize }

/// How fast it goes and turns at a record.
fn motion(s: &[State], k: usize) -> (DVec3, DVec3) {
    let t = s[k + 1].time - s[k - 1].time;
    let q = s[k - 1].turn.inverse() * s[k + 1].turn;
    ((s[k + 1].at - s[k - 1].at) / t, if q.w < 0.0 { -q } else { q }.to_scaled_axis() / t)
}

/// And how fast a wheel does, radians a second.
fn wheel(s: &[State], k: usize, w: usize) -> f64 {
    let turned = |a: &State, b: &State| { let d = if w == 0 { b.front - a.front } else { b.rear - a.rear }.rem_euclid(1.0); if d > 0.92 { d - 1.0 } else { d } };
    (turned(&s[k - 1], &s[k]) + turned(&s[k], &s[k + 1])) * RATE / 2.0 * TAU
}

fn far(shock: f64) -> f64 {
    LONG * ((LOW + shock * (HIGH - LOW)).sin() - LOW.sin())
}

fn middle(mut v: Vec<f64>) -> f64 {
    v.sort_by(f64::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(f64::NAN)
}

fn lap(f: &files::Files, name: &str, d: Demo) -> Option<Lap> {
    let hf: Vec<f64> = f.text(&format!("{name}/terrain.hf")).split_whitespace().skip(1).take(3).filter_map(|v| v.parse().ok()).collect();
    let [scale, lo, hi] = hf[..] else { return None };
    let im = image::load_from_memory(&f.read(&format!("{name}/terrain.png"))?).ok()?;
    let n = im.width() as usize;
    let h: Vec<f32> = im.into_luma16().iter().map(|&v| (lo + (hi - lo) * v as f64 / 65535.0) as f32).collect();
    let low = h.iter().copied().fold(f32::MAX, f32::min) as f64;
    let ground = Ground::new(h, n, scale, f.read(&format!("{name}/tilemap")).unwrap_or(vec![0]), kinds(&f.text(&format!("{name}/tileinfo"))));
    let bike = d.bike().to_string();
    let s = Ghost::new(d, &ground, &Gates::read(&f.text(&format!("{name}/timing_gates"))), low, (n - 1) as f64 * scale)?.all();
    // the sprockets it was ridden with, from how fast the engine and the wheel turn together
    let e = Engine::of(&bike);
    let ratios: Vec<f64> = (1..s.len() - 1).filter(|&k| s[k].rpm > 6500.0 && s[k].throttle > 0.5 && s[k - 1].gear == s[k + 1].gear && (s[k + 1].rpm - s[k - 1].rpm).abs() < 500.0).filter_map(|k| {
        let (g, w) = (e.gears.get(s[k].gear?)?, wheel(&s, k, 1));
        (w > 10.0).then(|| s[k].rpm * PI / 30.0 / w / g)
    }).collect();
    (ratios.len() > 30).then(|| Lap { name: name.into(), last: middle(ratios), s, ground, bike })
}

/// A bike standing at a record, going as it did.
fn put(l: &Lap, k: usize, set: &Setup) -> Bike {
    let (s, (go, spin)) = (&l.s, motion(&l.s, k));
    let rate = |f: &dyn Fn(&State) -> f64| (f(&s[k + 1]) - f(&s[k - 1])) * RATE / 2.0;
    let body = |s: &State| s.turn.inverse() * s.rider;
    let rates = [rate(&|s| s.bars), rate(&|s| s.fork) * set.fork.long, rate(&|s| s.shock) * (HIGH - LOW), wheel(s, k, 0), wheel(s, k, 1), rate(&|s| body(s).y), rate(&|s| body(s).z), s[k].rpm * PI / 30.0];
    let mut b = Bike::new(&l.bike, set.clone());
    b.body.last = l.last;
    b.take(&s[k], go, spin, rates);
    b
}

/// What a rider was doing for the next `long` records, if it is one thing.
fn kind(l: &Lap, k: usize, long: usize, set: &Setup) -> Option<usize> {
    let w = &l.s[k - 2..k + long + 2];
    let speed = motion(&l.s, k).0.length();
    if w.windows(2).any(|p| (p[1].time - p[0].time - 1.0 / RATE).abs() > 1e-6 || p[0].gear != p[1].gear) || w[0].gear.is_none() || !(12.0..130.0).contains(&speed) { return None }
    let gas = |least: f64| w.iter().all(|s| s.throttle > least);
    let lean = w.iter().map(|s| (s.turn * DVec3::X).y.abs()).fold(0.0, f64::max);
    let (flies, sits) = (|s: &State| s.fork < 0.012 && s.shock < 0.012, |s: &State| s.fork > 0.04 && s.shock > 0.04);
    let up = |s: &State| s.fork < 0.012 && { let mut b = Bike::new(&l.bike, set.clone()); b.take(s, DVec3::ZERO, DVec3::ZERO, [0.0; 8]); b.deep(&l.ground)[1] < -0.3 };
    let (start, end) = (&w[..5], &w[w.len() - 4..]);
    let foot = w.iter().any(|s| s.foot);
    Some(match () {
        _ if start.iter().all(sits) && lean < 0.3 && !foot && start.iter().all(|s| s.throttle > 0.1) && end.iter().all(up) => 6,
        _ if start.iter().all(flies) && end[1..].iter().all(sits) && w.iter().filter(|s| flies(s)).count() < w.len() - 3 && lean < 0.3 && gas(0.1) => 7,
        _ if w.iter().all(flies) => 4,
        _ if foot => 5,
        _ if w.iter().all(|s| s.throttle == 0.0) => 2,
        _ if !gas(0.25) || w.iter().any(|s| s.shock < 0.03) => return None,
        _ if w.iter().all(|s| s.fork < 0.012) => 3,
        _ if w.iter().any(|s| s.fork < 0.03) => return None,
        _ if lean > 0.35 => 1,
        _ => 0,
    })
}

/// How much higher the ground was under each wheel, by how hard the recording presses on it: laps wear it.
fn worn(l: &Lap, at: [usize; 2], set: &Setup) -> [f64; 2] {
    let of = |k: usize| -> [Option<f64>; 2] {
        let (p, s, q) = (&l.s[k - 1], &l.s[k], &l.s[k + 1]);
        let b = put(l, k, set);
        let all = (((p.at + q.at - 2.0 * s.at) * RATE * RATE + DVec3::Y * GRAVITY).dot(l.ground.normal(s.at.x, s.at.z)) * MASS).max(0.0);
        let long = set.fork.long;
        let push = [
            set.fork.force(s.fork * long).0 + set.fork.damping((q.fork - p.fork) * long * RATE / 2.0).0,
            set.shock.force(far(s.shock)).0 + set.shock.damping((far(q.shock) - far(p.shock)) * RATE / 2.0).0,
        ].map(|f| f.max(0.0));
        let deep = b.deep(&l.ground);
        [0, 1].map(|w| {
            let load = (all * push[w] / (push[0] + push[1]).max(1.0)).min(2000.0);
            (s.fork.max(s.shock) > 0.03 && push[w] > 40.0 && deep[w].abs() < 0.2 && load > 100.0).then(|| load / b.body.soft - deep[w])
        })
    };
    let (a, b) = (of(at[0]), of(at[1]));
    let up = [0, 1].map(|w| a[w].zip(b[w]).map(|(a, b)| (a + b) / 2.0).or(a[w]).or(b[w]));
    [up[0].or(up[1]).unwrap_or(0.0), up[1].or(up[0]).unwrap_or(0.0)]
}

/// Rides on from a moment for `long` records, with the recorded bars or with the stick in one place.
fn ride(l: &Lap, m: &Moment, long: usize, set: &Setup, stick: Option<f64>) -> Option<Bike> {
    let s = &l.s;
    let mut b = put(l, m.k, set);
    if b.deep(&l.ground).iter().any(|d| *d > 0.2) { return None }
    b.body.lift = worn(l, [m.k, m.k + long], set);
    let bars = |ticks: usize| { let (k, u) = (m.k + ticks / 4, (ticks % 4) as f64 / 4.0); s[k].bars + (s[k + 1].bars - s[k].bars) * u };
    for k in 0..long {
        let (p, q) = (&s[m.k + k], &s[m.k + k + 1]);
        let body = |s: &State| { let r = s.turn.inverse() * s.rider; dvec2(r.y, r.z) };
        let (from, to) = (body(p), body(q));
        for i in 0..4 {
            let (n, u) = (4 * k + i + 1, (i + 1) as f64 / 4.0);
            b.lead = Some(Lead {
                bars: stick.is_none().then(|| (bars(n), (bars(n) - bars(n - 1)) / STEP)),
                // brakes are not recorded: with the gas closed the wheels turn as they did
                wheels: (m.kind == 2).then(|| [0, 1].map(|w| wheel(s, m.k + k, w) * (1.0 - u) + wheel(s, m.k + k + 1, w) * u)),
                rider: (from + (to - from) * u, (to - from) * RATE),
            });
            b.step(&l.ground, &Solid::default(), &Controls { throttle: p.throttle + (q.throttle - p.throttle) * u, steer: stick.unwrap_or(0.0), foot: p.foot, ..Default::default() });
        }
    }
    Some(b)
}

/// How far that is from the recording: along, side, up, nose, lean, heading and speed.
fn miss(l: &Lap, m: &Moment, long: usize, set: &Setup) -> Option<[f64; 7]> {
    let (b, e) = (ride(l, m, long, set, None)?, &l.s[m.k + long]);
    let d = e.turn.inverse() * (b.at - e.at);
    let q = e.turn.inverse() * b.turn;
    let a = if q.w < 0.0 { -q } else { q }.to_scaled_axis();
    let go = motion(&l.s, m.k + long).0;
    Some([-d.z, d.x, d.y, a.x, -a.z, a.y, (b.go - go).dot(go.normalize())])
}

/// How far bars and lean are off with the one place of the stick that does best.
fn steered(l: &Lap, m: &Moment, set: &Setup) -> Option<(f64, f64)> {
    let e = &l.s[m.k + 4];
    let off = |stick: f64| {
        let b = ride(l, m, 4, set, Some(stick))?;
        let lean = |t: DQuat| f64::atan2(-(t * DVec3::X).y, (t * DVec3::Y).y);
        Some((b.bars - e.bars, lean(b.turn) - lean(e.turn)))
    };
    let cost = |o: (f64, f64)| (o.0 / 0.02).powi(2) + 0.3 * (o.1 / 0.03).powi(2);
    let mut best: (f64, (f64, f64)) = (0.0, off(0.0)?);
    let mut wide = 0.5;
    while wide > 0.01 {
        for s in [best.0 - wide, best.0 + wide].map(|s: f64| s.clamp(-1.0, 1.0)) {
            let o = off(s)?;
            if cost(o) < cost(best.1) { best = (s, o); }
        }
        wide *= 0.6;
    }
    Some(best.1)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('='));
    let number = |k: &str, usual: usize| get(k).and_then(|v| v.parse().ok()).unwrap_or(usual);
    let (own, game) = files::installed().expect("the simulator is not on this computer");
    let f = files::Files::open(&own, &game);
    let mut c = Config::parse(&std::fs::read(own.join("config")).expect("it has no config yet"));
    args.iter().filter_map(|a| a.split_once('=')).filter(|(k, _)| !["bike", "days", "every", "take", "lap", "riders"].contains(k)).for_each(|(k, v)| { c.set(k, v); });
    // feet and hands do what the recording says
    let set = Setup { auto_foot: false, sticky_foot: false, no_endo: false, sprockets: (0.0, 0.0), ..Setup::of(&c) };

    // the names the rider at this computer has ridden under
    let names: Vec<String> = std::fs::read_dir(own.join("setups")).into_iter().flatten().flatten().map(|e| e.path()).chain([own.join("config")]).filter_map(|p| Some(Config::parse(&std::fs::read(p).ok()?).text("name").trim().to_string())).collect();
    let (bike, all) = (get("bike").unwrap_or("crf450(2018)"), get("riders") == Some("all"));
    let tracks: Vec<String> = f.tracks().into_iter().filter(|t| get("lap").is_none_or(|l| l.split(',').any(|l| l == t))).collect();
    let mut laps: Vec<Lap> = tracks.par_iter().flat_map_iter(|t| ["fastlap", "lastlap"].map(|n| (t, own.join(t).join(format!("{n}.mxdemo"))))).filter_map(|(t, p)| {
        let old = SystemTime::now().duration_since(p.metadata().ok()?.modified().ok()?).unwrap_or(Duration::ZERO);
        if old > Duration::from_secs(number("days", 60) as u64 * 86400) { return None }
        let data = std::fs::read(&p).ok()?;
        let rider = String::from_utf8_lossy(data.split(|&b| b == b'\n').nth(4)?).trim().to_string();
        let d = Demo::read(&data).filter(|d| d.bike() == bike && d.records.len() > 200)?;
        if all || names.contains(&rider) { lap(&f, t, d) } else { None }
    }).collect();
    // the ground has changed since where the wheels do not lie on it
    laps.retain(|l| {
        let on: Vec<bool> = (1..l.s.len() - 1).step_by(9).filter(|&k| l.s[k].fork > 0.1 && l.s[k].shock > 0.1).map(|k| put(l, k, &set).deep(&l.ground).iter().all(|d| d.abs() < 0.1)).collect();
        on.len() > 5 && on.iter().filter(|o| **o).count() * 10 > on.len() * 6
    });
    println!("{} laps on {bike}, on {} tracks", laps.len(), laps.iter().map(|l| &l.name).collect::<std::collections::BTreeSet<_>>().len());

    for long in [4, 8, 16] {
        let some: Vec<Moment> = laps.par_iter().enumerate().flat_map_iter(|(lap, l)| (3..l.s.len().saturating_sub(long + 3)).step_by(number("every", 4)).map(move |k| (lap, k)))
            .filter_map(|(lap, k)| Some(Moment { lap, k, kind: kind(&laps[lap], k, long, &set)? })).collect();
        let some: Vec<&Moment> = (0..KINDS.len()).flat_map(|n| { let of: Vec<&Moment> = some.iter().filter(|m| m.kind == n).collect(); let by = of.len().div_ceil(number("take", 3000) / 4).max(1); of.into_iter().step_by(by).collect::<Vec<_>>() }).collect();
        let got: Vec<(usize, [f64; 7])> = some.par_iter().filter_map(|m| Some((m.kind, miss(&laps[m.lap], m, long, &set)?))).collect();
        println!("\nafter 1/{} s {:>14} moments {}", 32 / long, "", OUT.map(|o| format!("{:>12}", o.0)).join(""));
        for (n, name) in KINDS.iter().enumerate() {
            let of: Vec<&[f64; 7]> = got.iter().filter(|g| g.0 == n).map(|g| &g.1).collect();
            if of.len() < 10 { continue }
            println!("{name:24} {:>7} {}", of.len(), (0..7).map(|i| format!("{:>12.*}", OUT[i].2, middle(of.iter().map(|e| e[i].abs()).collect()) * OUT[i].1)).collect::<String>());
        }
        if long == 4 {
            let of: Vec<(usize, (f64, f64))> = some.par_iter().filter(|m| [0, 1, 4].contains(&m.kind)).filter_map(|m| Some((m.kind, steered(&laps[m.lap], m, &set)?))).collect();
            println!("\nwith the stick in one place, after 1/8 s: {:>12}{:>12}", "bars deg", "lean deg");
            for n in [0, 1, 4] {
                let v: Vec<_> = of.iter().filter(|o| o.0 == n).collect();
                if v.len() > 9 { println!("{:24} {:>7} {:>20.2}{:>12.2}", KINDS[n], v.len(), middle(v.iter().map(|o| o.1.0.abs()).collect()).to_degrees(), middle(v.iter().map(|o| o.1.1.abs()).collect()).to_degrees()); }
            }
        }
    }
}
