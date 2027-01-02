//! How near the bike comes to your own recorded laps. It is put where a recording has it, given the throttle, the bars, the
//! foot and the body the recording holds, and left to ride on; the tables say how far it is from the recording a little
//! later, as a typical miss (half of all moments are nearer). Last come bars and lean with nothing but the stick held in
//! one place. Laps ridden on ground that has changed since are left out.
//!
//! `compare [bike=crf450(2018)] [days=60] [every=4] [take=3000] [lap=TRACK,...] [demo=PATH] [riders=all] [fit=off|local] [air=whip] [front=rolling] [drag=0.0] [KEY=VALUE ...]`,
//! with the simulator's config; any other KEY is a setting. `riders=all` takes other riders' laps too. `fit=off` reports
//! fully airborne windows when the saved lap's ground no longer matches the installed track. `fit=local` keeps only
//! windows whose contact points are within 0.15 ft. `air=whip` narrows the airborne comparison to windows with at least
//! 0.9 rad/s combined yaw and roll. `front=rolling` keeps ground windows where the front wheel speed is within 10% or
//! 2 ft/s of bike speed for at least three quarters of the samples.
mod laps;

use std::f64::consts::PI;

use glam::*;
use laps::*;
use rayon::prelude::*;
use mx_raw::{bike::*, config::Config, demo::State, files};

const MASS: f64 = 11.9; // of bike and rider, slugs
const WHIP_HOME: f64 = 0.4; // rider starts bringing the bike back this many seconds before landing
const KINDS: [&str; 9] = ["on the gas, upright", "on the gas, leaning", "gas closed", "front wheel up", "in the air", "foot out", "taking off", "landing", "foot out, slow"];
const OUT: [(&str, f64, usize); 7] = [("along ft", 1.0, 3), ("side ft", 1.0, 3), ("up ft", 1.0, 3), ("nose deg", 180.0 / PI, 2), ("lean deg", 180.0 / PI, 2), ("heading deg", 180.0 / PI, 2), ("speed ft/s", 1.0, 2)];

struct Moment { lap: usize, k: usize, kind: usize }

fn far(shock: f64) -> f64 {
    LONG * ((LOW + shock * (HIGH - LOW)).sin() - LOW.sin())
}

/// A whip turns the bike about its up or forward axis, rather than only pitching it for landing.
fn whipping(l: &Lap, k: usize) -> bool {
    let spin = motion(&l.s, k).1;
    spin.y.hypot(spin.z) > 0.9
}

/// Whether both recorded wheels follow the bike closely enough to avoid a large brake or spin slip.
fn front_rolling(l: &Lap, k: usize, long: usize) -> bool {
    let frames = k - 2..=k + long + 2;
    let total = long + 5;
    let good = frames.filter(|&i| {
        let forward = l.s[i].turn * DVec3::NEG_Z;
        let speed = motion(&l.s, i).0.dot(forward);
        let tolerance = (2.0_f64).max(speed * 0.1);
        (wheel(&l.s, i, 0) * RING[0] - speed).abs() <= tolerance
    }).count();
    good * 4 >= total * 3
}

fn lean(t: DQuat) -> f64 {
    f64::atan2(-(t * DVec3::X).y, (t * DVec3::Y).y)
}

/// What a rider was doing for the next `long` records, if it is one thing.
fn kind(l: &Lap, k: usize, long: usize, set: &Setup) -> Option<usize> {
    let w = &l.s[k - 2..k + long + 2];
    let speed = motion(&l.s, k).0.length();
    if w.windows(2).any(|p| (p[1].time - p[0].time - 1.0 / RATE).abs() > 1e-6 || p[0].gear != p[1].gear) || w[0].gear.is_none() || !(2.0..130.0).contains(&speed) { return None }
    let gas = |least: f64| w.iter().all(|s| s.throttle > least);
    let lean = w.iter().map(|s| (s.turn * DVec3::X).y.abs()).fold(0.0, f64::max);
    let (flies, sits) = (|s: &State| s.fork < 0.012 && s.shock < 0.012, |s: &State| s.fork > 0.04 && s.shock > 0.04);
    let up = |s: &State| s.fork < 0.012 && { let mut b = Bike::new(&l.bike, set.clone()); b.take(s, DVec3::ZERO, DVec3::ZERO, [0.0; 8]); b.deep(&l.ground)[1] < -0.2 };
    let (start, end) = (&w[..5], &w[w.len() - 4..]);
    let foot = w.iter().any(|s| s.foot);
    // where a foot helps to balance; other than that, crawling about is left out
    if foot && speed < 15.0 && !w.iter().all(flies) { return Some(8) }
    if speed < 12.0 { return None }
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
        let b = l.put(k, set);
        let all = (((p.at + q.at - 2.0 * s.at) * RATE * RATE + DVec3::Y * GRAVITY).dot(l.ground.normal(s.at.x, s.at.z)) * MASS).max(0.0);
        let long = set.fork.long;
        let push = [
            set.fork.force(s.fork * long).0 + set.fork.damping(s.fork * long, (q.fork - p.fork) * long * RATE / 2.0).0,
            set.shock.force(far(s.shock)).0 + set.shock.damping(far(s.shock), (far(q.shock) - far(p.shock)) * RATE / 2.0).0,
        ].map(|f| f.max(0.0));
        let deep = b.deep(&l.ground);
        [0, 1].map(|w| {
            let load = (all * push[w] / (push[0] + push[1]).max(1.0)).min(2000.0);
            (s.fork.max(s.shock) > 0.03 && push[w] > 40.0 && (-0.1..0.3).contains(&deep[w]) && load > 100.0).then(|| b.body.sinks(load) - deep[w])
        })
    };
    let (a, b) = (of(at[0]), of(at[1]));
    let up = [0, 1].map(|w| a[w].zip(b[w]).map(|(a, b)| (a + b) / 2.0).or(a[w]).or(b[w]));
    [up[0].or(up[1]).unwrap_or(0.0), up[1].or(up[0]).unwrap_or(0.0)]
}

/// Rides on from a moment for `long` records, with the recorded bars or with the stick in one place.
fn ride(l: &Lap, m: &Moment, long: usize, set: &Setup, stick: Option<f64>) -> Option<Bike> {
    let s = &l.s;
    let mut b = l.put(m.k, set);
    if b.deep(&l.ground).iter().any(|d| *d > 0.3) { return None }
    b.body.lift = worn(l, [m.k, m.k + long], set);
    let bars = |ticks: usize| { let (k, u) = (m.k + ticks / 4, (ticks % 4) as f64 / 4.0); s[k].bars + (s[k + 1].bars - s[k].bars) * u };
    for k in 0..long {
        let (p, q) = (&s[m.k + k], &s[m.k + k + 1]);
        let body = |s: &State| { let r = s.turn.inverse() * s.rider; dvec2(r.y, r.z) };
        let (from, to) = (body(p), body(q));
        for i in 0..4 {
            let (n, u) = (4 * k + i + 1, (i + 1) as f64 / 4.0);
            b.lead = stick.is_none().then(|| Lead {
                bars: Some((bars(n), (bars(n) - bars(n - 1)) / STEP)),
                // brakes are not recorded: while the gas is closed the wheels turn as they did
                wheels: (p.throttle == 0.0 && q.throttle == 0.0).then(|| [0, 1].map(|w| wheel(s, m.k + k, w) * (1.0 - u) + wheel(s, m.k + k + 1, w) * u)),
                rider: (from + (to - from) * u, (to - from) * RATE),
            });
            b.step(&l.ground, &Solid::default(), &Controls { throttle: p.throttle + (q.throttle - p.throttle) * u, steer: stick.unwrap_or(0.0), foot: p.foot, ..Default::default() });
        }
    }
    Some(b)
}

/// How far that is from the recording: along, side, up, nose, lean, heading and speed.
fn miss(l: &Lap, m: &Moment, long: usize, set: &Setup) -> Option<[f64; 8]> {
    let (b, e) = (ride(l, m, long, set, None)?, &l.s[m.k + long]);
    let d = e.turn.inverse() * (b.at - e.at);
    let q = e.turn.inverse() * b.turn;
    let a = if q.w < 0.0 { -q } else { q }.to_scaled_axis();
    let go = motion(&l.s, m.k + long).0;
    let want = lean(e.turn);
    let lean_bias = (lean(b.turn) - want) * want.signum();
    Some([-d.z, d.x, d.y, a.x, -a.z, a.y, (b.go - go).dot(go.normalize()), lean_bias])
}

/// How far bars and lean are off with the one place of the stick that does best.
fn steered(l: &Lap, m: &Moment, set: &Setup) -> Option<(f64, f64)> {
    let e = &l.s[m.k + 4];
    let off = |stick: f64| {
        let b = ride(l, m, 4, set, Some(stick))?;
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

/// Heading and lean added by holding the stick for an eighth of a second, relative to neutral input.
fn whip_with(l: &Lap, m: &Moment, long: usize, set: &Setup, stick: f64) -> Option<(f64, f64)> {
    let neutral = ride(l, m, long, set, Some(0.0))?;
    let b = ride(l, m, long, set, Some(stick))?;
    let nose = (neutral.turn.inverse() * b.turn) * DVec3::NEG_Z;
    Some((f64::atan2(-nose.x, -nose.z), lean(b.turn) - lean(neutral.turn)))
}

/// How much of the flight remains when this recorded state is reached.
fn time_left(l: &Lap, m: &Moment, set: &Setup) -> f64 {
    l.put(m.k, set).flight(&l.ground, l.s[m.k].throttle).secs()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('=').map(String::from));
    let number = |k: &str, usual: usize| get(k).and_then(|v| v.parse().ok()).unwrap_or(usual);
    let (own, game) = files::installed().expect("the simulator is not on this computer");
    let f = files::Files::open(&own, &game);
    let mut c = Config::parse(&std::fs::read(own.join("config")).expect("it has no config yet"));
    args.iter().filter_map(|a| a.split_once('=')).filter(|(k, _)| !["bike", "days", "every", "take", "lap", "demo", "riders", "fit", "air", "front", "drag"].contains(k)).for_each(|(k, v)| { c.set(k, v); });
    // feet and hands do what the recording says
    let mut set = Setup { auto_foot: false, sticky_foot: false, no_endo: false, sprockets: (0.0, 0.0), ..Setup::of(&c) };
    if let Some(drag) = get("drag").and_then(|v| v.parse::<f64>().ok()) { set.air_drag = drag.clamp(0.0, 0.03); }

    let laps = laps(&f, &own, &get, &set);
    println!("{} laps on {}, on {} tracks", laps.len(), laps.first().map_or("", |l| &l.bike), laps.iter().map(|l| &l.name).collect::<std::collections::BTreeSet<_>>().len());
    let whip = get("air").as_deref() == Some("whip");
    let local = get("fit").as_deref() == Some("local");
    let airborne = get("fit").as_deref() == Some("off");
    let rolling = get("front").as_deref() == Some("rolling");
    if airborne { println!("Ground-fit check off; showing only fully airborne windows."); }
    if local { println!("Using only windows whose recorded contact points match this track within 0.15 ft."); }
    if whip { println!("Whip windows use recorded roll/yaw above 0.9 rad/s."); }
    if rolling { println!("Keeping ground windows with front wheel speed within 10% or 2 ft/s of bike speed for at least 3/4 of samples."); }

    for long in [4, 8, 16, 24, 32] {
        let elapsed = if 32 % long == 0 { format!("1/{} s", 32 / long) } else { format!("{:.2} s", long as f64 / RATE) };
        let some: Vec<Moment> = laps.par_iter().enumerate().flat_map_iter(|(lap, l)| (3..l.s.len().saturating_sub(long + 3)).step_by(number("every", 4)).map(move |k| (lap, k)))
            .filter_map(|(lap, k)| {
                let kind = kind(&laps[lap], k, long, &set)?;
                if local && kind != 4 && !laps[lap].fits_window(k, long, &set) { return None }
                if rolling && (kind == 4 || !front_rolling(&laps[lap], k, long)) { return None }
                (kind == 4 && (!whip || whipping(&laps[lap], k))).then_some(Moment { lap, k, kind })
                    .or_else(|| (!airborne && !whip).then_some(Moment { lap, k, kind }))
            }).collect();
        let wanted: Vec<usize> = if airborne || whip { vec![4] } else { (0..KINDS.len()).collect() };
        let some: Vec<&Moment> = wanted.iter().flat_map(|&n| { let of: Vec<&Moment> = some.iter().filter(|m| m.kind == n).collect(); let by = of.len().div_ceil(number("take", 3000) / 4).max(1); of.into_iter().step_by(by).collect::<Vec<_>>() }).collect();
        let got: Vec<(usize, [f64; 8])> = some.par_iter().filter_map(|m| Some((m.kind, miss(&laps[m.lap], m, long, &set)?))).collect();
        println!("\nafter {elapsed:>8} {:>14} moments {}", "", OUT.map(|o| format!("{:>12}", o.0)).join(""));
        for (n, name) in KINDS.iter().enumerate() {
            let of: Vec<&[f64; 8]> = got.iter().filter(|g| g.0 == n).map(|g| &g.1).collect();
            if of.is_empty() || (!airborne && !whip && !local && of.len() < 10) { continue }
            println!("{name:24} {:>7} {}", of.len(), (0..7).map(|i| format!("{:>12.*}", OUT[i].2, middle(of.iter().map(|e| e[i].abs()).collect()) * OUT[i].1)).collect::<String>());
            if local || rolling { println!("  lean bias (positive means sim over-leans): {:+.2} deg", middle(of.iter().map(|e| e[7]).collect()).to_degrees()); }
        }
        if airborne {
            let speed: Vec<f64> = got.iter().filter(|g| g.0 == 4).map(|g| g.1[6]).collect();
            if !speed.is_empty() { println!("signed air-speed bias (sim minus recording): {:+.3} ft/s", middle(speed)); }
        }
        if long == 4 {
            let of: Vec<(usize, (f64, f64))> = some.par_iter().filter(|m| [0, 1, 4].contains(&m.kind)).filter_map(|m| Some((m.kind, steered(&laps[m.lap], m, &set)?))).collect();
            println!("\nwith the stick in one place, after 1/8 s: {:>12}{:>12}", "bars deg", "lean deg");
            for n in if airborne || whip { vec![4] } else { vec![0, 1, 4] } {
                let v: Vec<_> = of.iter().filter(|o| o.0 == n).collect();
                if v.len() > 9 { println!("{:24} {:>7} {:>20.2}{:>12.2}", KINDS[n], v.len(), middle(v.iter().map(|o| o.1.0.abs()).collect()).to_degrees(), middle(v.iter().map(|o| o.1.1.abs()).collect()).to_degrees()); }
            }
        }
        if whip {
            let active: Vec<&Moment> = some.iter().filter_map(|m| (m.kind == 4 && time_left(&laps[m.lap], m, &set) > long as f64 / RATE + WHIP_HOME + 0.05).then_some(*m)).collect();
            println!("  full-stick response with time to whip: {} windows", active.len());
            for stick in [-1.0, -0.5, 0.5, 1.0] {
                let v: Vec<(f64, f64)> = active.par_iter().filter_map(|m| whip_with(&laps[m.lap], m, long, &set, stick)).collect();
                if !v.is_empty() { println!("  stick {stick:+.1}: median heading/lean change {:+.2}/{:+.2} deg", middle(v.iter().map(|o| o.0).collect()).to_degrees(), middle(v.iter().map(|o| o.1).collect()).to_degrees()); }
            }
        }
    }
}
