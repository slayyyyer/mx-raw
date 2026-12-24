//! Rides recorded laps with nothing but the controls a player has, in the whole game with its falls and gates, and tells
//! how near it stays to them. `lap BIKE DAYS [lap=TRACK,...] [trace=FROM-TO] [KEY=VALUE ...]`, with the simulator's config;
//! a KEY is a setting. `OWN=1` leaves out the laps of other riders.
use std::fmt::Write;
use std::time::{Duration, SystemTime};

use glam::*;
use rayon::prelude::*;
use rutline::{bike::*, config::Config, demo::{Demo, State}, dirt::Ground, files, ghost::Ghost, ride::{News, Ride}, track::Track};

const RATE: f64 = 32.0;

/// A recorded lap as something to follow: where it was every 1/32 s, and how it moved.
struct Line { s: Vec<State>, go: Vec<DVec3>, spin: Vec<DVec3>, lean: Vec<f64>, nose: Vec<f64>, low: f64 }

fn flat(v: DVec3) -> DVec2 { DVec2::new(v.x, v.z) }
fn lean(q: DQuat) -> f64 { f64::atan2(-(q * DVec3::X).y, (q * DVec3::Y).y) }
fn nose(q: DQuat) -> f64 { (q * -DVec3::Z).y.clamp(-1.0, 1.0).asin() }

impl Line {
    fn new(g: &Ghost) -> Line {
        let s: Vec<State> = (0..(g.time * RATE) as usize).map_while(|k| g.at(k as f64 / RATE)).collect();
        let n = s.len();
        let (mut go, mut spin) = (vec![DVec3::ZERO; n], vec![DVec3::ZERO; n]);
        for k in 0..n {
            let (a, b) = (k.saturating_sub(1), (k + 1).min(n - 1));
            let (t, q) = ((b - a) as f64 / RATE, s[a].turn.inverse() * s[b].turn);
            (go[k], spin[k]) = ((s[b].at - s[a].at) / t, if q.w < 0.0 { -q } else { q }.to_scaled_axis() / t);
        }
        Line { lean: s.iter().map(|s| lean(s.turn)).collect(), nose: s.iter().map(|s| nose(s.turn)).collect(), s, go, spin, low: 0.0 }
    }
    fn part(&self, t: f64) -> (usize, usize, f64) {
        let (n, x) = (self.s.len(), (t * RATE).max(0.0));
        let k = (x as usize).min(n - 1);
        (k, (k + 1).min(n - 1), (x - k as f64).min(1.0))
    }
    fn mix(&self, t: f64, f: impl Fn(usize) -> f64) -> f64 { let (a, b, u) = self.part(t); f(a) + (f(b) - f(a)) * u }
    fn at(&self, t: f64) -> DVec2 { DVec2::new(self.mix(t, |k| self.s[k].at.x), self.mix(t, |k| self.s[k].at.z)) }
    fn fast(&self, t: f64) -> f64 { self.mix(t, |k| flat(self.go[k]).length()) }
    fn way(&self, t: f64) -> DVec2 { let (a, b, u) = self.part(t); flat(self.go[a].lerp(self.go[b], u)).normalize_or(DVec2::X) }
}

/// Puts the bike where the record was, moving as it did.
fn put(b: &mut Bike, l: &Line, k: usize) {
    let (s, v) = (&l.s[k], flat(l.go[k]).length());
    let mut rates = [0.0; 8];
    (rates[3], rates[4], rates[7]) = (v / 1.1667, v / 1.0833, s.rpm * std::f64::consts::PI / 30.0);
    b.empty = false;
    b.take(s, l.go[k], l.spin[k], rates);
    if b.gear.is_none() { b.gear = l.s[k..].iter().find_map(|s| s.gear); }
}

/// What to add to what the hands would do anyway, at a few moments ahead: to the stick, to the gas and to the body.
type Plan = [[f64; 3]; KNOTS];
const KNOTS: usize = 5;
const AHEAD: usize = 72; // ticks a plan lasts
const EACH: usize = 8; // ticks until the next one

fn at_tick(p: &Plan, n: usize) -> [f64; 3] {
    let x = (n as f64 / AHEAD as f64).min(1.0) * (KNOTS - 1) as f64;
    let k = (x as usize).min(KNOTS - 2);
    std::array::from_fn(|i| p[k][i] + (p[k + 1][i] - p[k][i]) * (x - k as f64))
}

#[derive(Clone)]
struct Rider { t: f64, shifted: f64, plan: Plan, since: usize, dice: u64 }

impl Rider {
    fn new(t: f64) -> Rider { Rider { t, shifted: 0.0, plan: Default::default(), since: 0, dice: 88172645463325252 } }

    /// From -1 to 1, most often near 0.
    fn throw(&mut self) -> f64 {
        (0..3).map(|_| { self.dice ^= self.dice << 13; self.dice ^= self.dice >> 7; self.dice ^= self.dice << 17; (self.dice >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }).sum::<f64>() / 1.7
    }

    /// How far from the record a plan would take the bike.
    fn miss(&self, plan: &Plan, b: &Bike, g: &Ground, l: &Line, c: &Config) -> f64 {
        let (mut b, mut me, none) = (b.clone(), Rider { plan: *plan, since: 0, ..self.clone() }, Solid::default());
        let mut miss: f64 = 0.03 * plan.iter().flatten().map(|v| v * v).sum::<f64>() + 0.05 * plan.windows(2).map(|w| (0..3).map(|i| (w[1][i] - w[0][i]).powi(2)).sum::<f64>()).sum::<f64>();
        for n in 0..AHEAD {
            let does = me.does(&b, l, c);
            b.step(g, &none, &does);
            if n % 4 == 3 {
                let (t, at) = (me.t, flat(b.at));
                let w = l.way(t);
                let right = DVec2::new(-w.y, w.x);
                let (off, slide, over) = ((at - l.at(t)).dot(right), flat(b.go).dot(right), b.lean() - l.mix(t, |k| l.lean[k]));
                let (nose, fast, high) = (nose(b.turn) - l.mix(t, |k| l.nose[k]), flat(b.go).length() - l.fast(t), b.at.y - l.mix(t, |k| l.s[k].at.y) + l.low);
                let last = if n + 12 > AHEAD { 3.0 } else { 1.0 };
                miss += last * ((off / 2.0).powi(2) + (slide / 6.0).powi(2) + (over / 0.25).powi(2) + (nose / 0.3).powi(2) + (fast / 4.0).powi(2) + (high / 2.0).powi(2).min(9.0));
                miss += (b.hit[0].max(b.hit[1] * 2.0) / 300.0).min(30.0);
            }
            if b.lean().abs() > 1.4 { return miss + 1000.0 + 10.0 * (AHEAD - n) as f64 }
        }
        miss
    }

    /// Tries many plans in its head, and settles on the one that stays nearest to the record.
    fn thinks(&mut self, b: &Bike, g: &Ground, l: &Line, c: &Config, tries: usize) {
        let old: Plan = std::array::from_fn(|k| at_tick(&self.plan, self.since + k * AHEAD / (KNOTS - 1)));
        self.since = 0;
        let mut best = (f64::MAX, old);
        for wide in [1.0, 0.4, 0.15] {
            let mut plans = vec![best.1];
            if wide == 1.0 { plans.push(Default::default()); }
            for _ in 0..tries {
                let mut p = best.1;
                for k in &mut p { for (i, much) in [0.6, 0.5, 0.5].into_iter().enumerate() { k[i] = (k[i] + wide * much * self.throw()).clamp(-1.5, 1.5); } }
                plans.push(p);
            }
            let me = &*self;
            best = plans.into_par_iter().map(|p| (me.miss(&p, b, g, l, c), p)).chain([best]).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        }
        self.plan = best.1;
    }

    /// What a player would do now to stay on the line.
    fn does(&mut self, b: &Bike, l: &Line, c: &Config) -> Controls {
        let at = flat(b.at);
        let more = at_tick(&self.plan, self.since);
        self.since += 1;
        while self.t < l.s.len() as f64 / RATE && (at - l.at(self.t)).dot(l.way(self.t)) > 0.0 { self.t += 1.0 / 256.0; }
        let (t, v, down) = (self.t, flat(b.go).length(), b.load[0] + b.load[1] > 0.0);
        let on = b.load[0] > 0.0; // the front wheel, which is what steers
        let way = l.way(t);
        let right = DVec2::new(-way.y, way.x);
        let (off, slide) = ((at - l.at(t)).dot(right), flat(b.go).dot(right));

        // how far over to be: as the record, and more or less of it to come back to the line
        let (soon, fast) = (t + 0.12, l.fast(t).max(8.0));
        let want = l.mix(soon, |k| l.lean[k]) * (v / fast).clamp(0.85, 1.15).powi(2) + ((-2.2 * off - 2.4 * slide) / 32.0).clamp(-0.35, 0.35);
        let (now, rate) = (b.lean(), -b.spin.z);
        let ahead = l.mix(soon, |k| -l.spin[k].z);
        let steer = more[0] + if on {
            let turn = (ahead + 6.0 * (want - now)).clamp(-4.0, 4.0);
            (c.num("roll_damping") * turn + c.num("leveling") * now) / c.num("steering_strength")
        } else {
            let held = 0.29 * v / 1.1667; // what the front wheel's spinning does
            let bars = (5.1 / held.max(3.0) * (ahead + 3.0 * (want - now) - 0.2 * rate)).clamp(-0.4, 0.4);
            (c.num("steering_damping") * 9.0 * (bars - b.bars) + held * rate) / c.num("steering_strength")
        };

        // the speed of the record
        let hand = l.mix(t, |k| l.s[k].throttle);
        let slow = (l.fast(t + 0.1) - l.fast(t - 0.05)) / 0.15;
        let lack = l.fast(t + 0.05) - v;
        let (mut throttle, mut front, mut rear) = (hand + 0.25 * lack, 0.0, 0.0);
        if down {
            let brake = ((-slow - 12.0) / 28.0).max(0.0) * (hand < 0.1) as i32 as f64 + (-lack - 0.5).max(0.0) * 0.2;
            if brake > 0.05 && hand < 0.5 { (throttle, front, rear) = (0.0, brake, brake); }
        } else {
            // the nose, with the rear wheel
            let up = 4.0 * (l.mix(t + 0.05, |k| l.nose[k]) - nose(b.turn)) + 0.8 * (l.mix(t, |k| l.spin[k].x) - b.spin.x);
            throttle = hand + up;
            if up < -0.25 { (throttle, rear) = (0.0, -up); }
        }
        let back = l.mix(t, |k| (l.s[k].turn.inverse() * l.s[k].rider).z);
        let body = more[2] + if b.foot.is_some() { 0.0 } else { (back - 0.52) / 0.76 };
        // more gas means less brake first, and less gas in the end some brake
        let hand = throttle - front.max(rear) + more[1];
        (throttle, front, rear) = (hand.max(0.0), (-hand).max(0.0) * if down { 1.0 } else { 0.0 }, (-hand).max(0.0));

        let k = l.part(t).0;
        self.shifted += STEP;
        let (mut up, mut less) = (false, false);
        if let (Some(g), Some(own), true) = (l.s[k].gear, b.gear, self.shifted > 0.12) {
            (up, less) = (own < g, own > g);
            if up || less { self.shifted = 0.0; }
        }
        Controls { throttle: throttle.clamp(0.0, 1.0), front: front.clamp(0.0, 1.0), rear: rear.clamp(0.0, 1.0), steer: steer.clamp(-1.0, 1.0), lean: body.clamp(-1.0, 1.0), up, down: less, ..Default::default() }
    }
}

struct Got { text: String, falls: usize, took: f64, theirs: f64, offs: Vec<f64> }

fn ride(f: &files::Files, c: &Config, name: &str, demo: Demo, trace: Option<(f64, f64)>) -> Option<Got> {
    let mut c = c.clone();
    c.set("bike", demo.bike());
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(()); // loading takes a lot of memory for a moment
    let mut r = { let _one = ONE.lock(); Ride::new(&Track::load(f, name).ok()?, &c) };
    r.chase(Some(demo));
    let g = r.ghost.take()?;
    let (l, theirs) = (Line::new(&g), g.time);
    if l.s.len() < 200 { return None }
    let from = (std::env::var("FROM").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.125) * RATE) as usize;
    put(&mut r.bike, &l, from);
    r.back_on();
    (r.wait, r.gate) = (0.0, 0.0);
    r.news.clear();
    r.laps.done = 1;
    r.laps.since = Some(r.time - from as f64 / RATE);
    let mut me = Rider::new(from as f64 / RATE);
    let tries = std::env::var("TRIES").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    let (mut text, mut falls, mut took, mut offs, mut idle, mut was) = (String::new(), 0, f64::NAN, vec![], 0.0, 0.0);
    let (began, end) = (r.time - me.t, std::env::var("TO").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(l.s.len() as f64 / RATE + 0.95));
    for n in 0..(theirs * 2.0 / STEP) as usize {
        if n % EACH == 0 { me.thinks(&r.bike, &r.ground, &l, &c, tries); }
        let does = me.does(&r.bike, &l, &c);
        r.step(&does);
        let (b, t) = (&r.bike, me.t);
        let off = { let w = l.way(t); (flat(b.at) - l.at(t)).dot(DVec2::new(-w.y, w.x)) };
        if n % 4 == 0 { offs.push(off); }
        if trace.is_some_and(|(a, z)| t >= a && t <= z) && n % 8 == 0 {
            let k = l.part(t).0;
            let s = &l.s[k];
            let (d, e) = (b.deep(&r.ground), { let mut o = b.clone(); o.take(s, DVec3::ZERO, DVec3::ZERO, [0.0; 8]); o.deep(&r.ground) });
            writeln!(text, "{:6.2} {:6.2} | off {:5.1} | {:5.1} {:5.1} ft/s | up {:5.2} {:5.2} | lean {:4.0} {:4.0} | nose {:4.0} {:4.0} | bars {:5.2} {:5.2} | gas {:.2} {:.2} brake {:.2} {:.2} | stick {:5.2} back {:5.2} | gear {:?} {:?} {:5.0} {:5.0} | load {:4.0} {:4.0} | foot {} {} | fork {:.2} {:.2} shock {:.2} {:.2} | deep {:6.3} {:6.3}  {:6.3} {:6.3}",
                r.time - began, t, off, b.go.length(), l.go[k].length(), b.at.y - r.ground.height(b.at.x, b.at.z), s.at.y - r.ground.height(s.at.x, s.at.z), b.lean().to_degrees(), l.lean[k].to_degrees(),
                nose(b.turn).to_degrees(), l.nose[k].to_degrees(), b.bars, s.bars, does.throttle, s.throttle, does.front, does.rear, does.steer, does.lean, b.gear.map(|g| g + 1).unwrap_or(0), s.gear.map(|g| g + 1).unwrap_or(0), b.rpm(), s.rpm, b.load[0], b.load[1], b.foot.map_or(0, |f| f as i32), s.foot as i32, b.fork_share(), s.fork, b.shock_share(), s.shock, d[0], e[0], d[1], e[1]).unwrap();
        }
        idle = if t > was { 0.0 } else { idle + STEP };
        was = t;
        let news = std::mem::take(&mut r.news);
        let fell = news.contains(&News::Down);
        if news.iter().any(|n| matches!(n, News::Lap(_))) { took = r.laps.last.unwrap_or(f64::NAN); break }
        if fell || idle > 2.0 || news.contains(&News::Back) {
            falls += 1;
            let k = l.part(t).0;
            writeln!(text, "    {} at {:.1} s of the record, {:.1} ft off it, {:.0} ft/s (record {:.0}), lean {:.0} (record {:.0}), nose {:.0} (record {:.0})", if fell { "fell" } else { "stuck" }, t, off, b.go.length(), l.go[k].length(),
                b.lean().to_degrees(), l.lean[k].to_degrees(), nose(b.turn).to_degrees(), l.nose[k].to_degrees()).unwrap();
            // on again a little further, once the record has both wheels on the ground
            let Some(k) = (k + 40..l.s.len() - 8).find(|&k| l.s[k - 3..k + 3].iter().all(|s| s.fork > 0.05 && s.shock > 0.05) && l.go[k].length() > 15.0) else { break };
            r.fall = None;
            put(&mut r.bike, &l, k);
            r.back_on();
            (me, was, idle) = (Rider::new(k as f64 / RATE), 0.0, 0.0);
        }
        if me.t > end { break }
    }
    Some(Got { text, falls, took, theirs, offs })
}

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (own, game) = files::installed().expect("no simulator here");
    let f = files::Files::open(&own, &game);
    let mut c = Config::parse(&std::fs::read(own.join("config")).unwrap());
    let (bike, days) = (a[0].clone(), a[1].parse::<f64>().unwrap());
    let get = |k: &str| a.iter().find_map(|s| s.strip_prefix(k));
    a[2..].iter().filter(|s| !s.starts_with("lap=") && !s.starts_with("trace=")).filter_map(|s| s.split_once('=')).for_each(|(k, v)| { c.set(k, v); });
    let trace = get("trace=").and_then(|t| t.split_once('-')).map(|(a, b)| (a.parse().unwrap(), b.parse().unwrap()));
    let of: Option<Vec<String>> = get("lap=").map(|l| l.split(',').map(Into::into).collect());
    let mine: Vec<String> = std::fs::read_dir(own.join("setups")).into_iter().flatten().flatten().map(|e| e.path()).chain([own.join("config")]).filter_map(|p| std::fs::read(p).ok()).map(|d| Config::parse(&d).text("name").trim().to_string()).collect();
    let mut laps: Vec<(f64, String, Demo)> = f.tracks().into_iter().filter(|t| of.as_ref().is_none_or(|o| o.contains(t)) && !t.starts_with("!!WARE")).filter_map(|t| {
        let p = own.join(&t).join("fastlap.mxdemo");
        let old = SystemTime::now().duration_since(p.metadata().ok()?.modified().ok()?).unwrap_or(Duration::ZERO).as_secs_f64() / 86400.0;
        if old > days { return None }
        let data = std::fs::read(&p).ok()?;
        let me = data.split(|&b| b == b'\n').nth(4).is_some_and(|l| mine.contains(&String::from_utf8_lossy(l).trim().to_string()));
        if std::env::var("OWN").is_ok() && !me { return None }
        Demo::read(&data).filter(|d| d.bike().starts_with(&bike) && d.length() > 20.0).map(|d| (old, t, d))
    }).collect();
    laps.sort_by(|a, b| a.0.total_cmp(&b.0));
    laps.truncate(get("most=").and_then(|v| v.parse().ok()).unwrap_or(16));
    let got: Vec<(String, f64, Option<Got>)> = laps.into_par_iter().with_max_len(1).map(|(old, t, d)| { let g = ride(&f, &c, &t, d, trace); (t, old, g) }).collect();
    let (mut whole, mut all) = (vec![], 0);
    for (t, old, g) in &got {
        let Some(g) = g else { println!("{t}: could not be loaded"); continue };
        let mut o: Vec<f64> = g.offs.iter().map(|o| o.abs()).collect();
        o.sort_by(f64::total_cmp);
        let of = |p: usize| o.get((o.len() * p / 100).min(o.len().saturating_sub(1))).copied().unwrap_or(0.0);
        println!("{t:28} {old:4.0} days, record {:7.2} s, ridden {:7.2} ({:+.2}), {} falls, off the line 50% {:.1} 95% {:.1} most {:.1} ft", g.theirs, g.took, g.took - g.theirs, g.falls, of(50), of(95), of(100));
        print!("{}", g.text);
        if g.falls == 0 && g.took.is_finite() { whole.push(g.took / g.theirs - 1.0); }
        all += g.falls;
    }
    println!("{} of {} laps without a fall, {all} falls in all; those laps took {:+.2}% of the record's time", whole.len(), got.len(), 100.0 * whole.iter().sum::<f64>() / whole.len().max(1) as f64);
}
