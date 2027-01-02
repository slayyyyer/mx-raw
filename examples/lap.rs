//! Rides recorded laps with nothing but the controls a player has, and tells where it falls. The rider knows how the bars, the
//! gas, the wheels and the body went in the recording, and works stick, gas, brakes and body so that they go like that here
//! too, a little more or less of each to come back to the line. Sixteen times a second it goes through the next second in its
//! head, in a few ways, and takes the best. Where the recording lies on the ground itself, it rides on after that. Only the
//! ground is loaded, not what stands on it.
//!
//! `lap [bike=crf450(2018)] [days=60] [lap=TRACK,...] [riders=all] [trace=FROM-TO] [tries=4] [KEY=VALUE ...]`, with the
//! simulator's config; any other KEY is a setting. `trace` tells more about some seconds of the lap, the recording's figures
//! second; `tries` is how many ways it goes through, none for a rider who only follows.
mod laps;

use std::fmt::Write;

use glam::*;
use laps::*;
use rayon::prelude::*;
use mx_raw::{bike::*, config::Config, dirt::Ground, files, props::Props, ride::{News, Ride}, setup::Setup, track::{Pic, Track}};

fn flat(v: DVec3) -> DVec2 { DVec2::new(v.x, v.z) }
fn lean(q: DQuat) -> f64 { f64::atan2(-(q * DVec3::X).y, (q * DVec3::Y).y) }
fn nose(q: DQuat) -> f64 { (q * -DVec3::Z).y.clamp(-1.0, 1.0).asin() }

/// What the recording did at each record.
struct Was { at: DVec2, go: DVec2, fast: f64, lean: f64, roll: f64, nose: f64, pitch: f64, bars: f64, wheels: [f64; 2], gas: f64, back: f64, gear: Option<usize>, lies: bool }

struct Line(Vec<Was>);

impl Line {
    fn new(l: &Lap) -> Line {
        Line((1..l.s.len() - 1).map(|k| {
            let (s, (go, spin)) = (&l.s[k], motion(&l.s, k));
            let over = (s.turn * DVec3::Y).dot(l.ground.normal(s.at.x, s.at.z));
            Was {
                at: flat(s.at), go: flat(go), fast: go.length(), lean: lean(s.turn), roll: -spin.z, nose: nose(s.turn), pitch: spin.x, bars: s.bars, wheels: [wheel(&l.s, k, 0), wheel(&l.s, k, 1)], gas: s.throttle,
                back: (s.turn.inverse() * s.rider).z, gear: s.gear, lies: over < 0.3 || go.length() < 4.0,
            }
        }).collect())
    }
    /// The records before and after a time, and how far it is between them. The first record is the lap's second one.
    fn part(&self, t: f64) -> (&Was, &Was, f64) {
        let x = (t * RATE - 1.0).clamp(0.0, self.0.len() as f64 - 1.001);
        (&self.0[x as usize], &self.0[x as usize + 1], x.fract())
    }
    fn mix(&self, t: f64, f: impl Fn(&Was) -> f64) -> f64 { let (a, b, u) = self.part(t); f(a) + (f(b) - f(a)) * u }
    fn at(&self, t: f64) -> DVec2 { let (a, b, u) = self.part(t); a.at.lerp(b.at, u) }
    fn way(&self, t: f64) -> DVec2 { let (a, b, u) = self.part(t); a.go.lerp(b.go, u).normalize_or(DVec2::X) }
    /// How far to the right of it a bike is, and how fast it gets further.
    fn off(&self, t: f64, b: &Bike) -> (f64, f64) {
        let way = self.way(t);
        let right = DVec2::new(-way.y, way.x);
        ((flat(b.at) - self.at(t)).dot(right), flat(b.go).dot(right))
    }
}

// how it goes about it, as fell least often
const SOON: f64 = 0.18; // the seconds ahead whose lean it goes for
const BACK: (f64, f64) = (3.5, 1.5); // feet a second each second it wants to the side for every foot it is off the line, and for every foot a second it drifts
const MOST: f64 = 0.2; // and never more lean for that, radians
const TIPS: (f64, f64) = (3.0, 4.0); // radians a second it tips over for each radian of lean it lacks, and at most
const SLOWS: f64 = 2.8; // radians a second less for its wheels, for each foot a second it is too fast
const WAITS: f64 = 0.5; // feet a second it may lose before it gives gas where the recording had none
const TURNS: (f64, f64) = (1.6, 0.3); // the same in the air: for each radian of lean, and against how fast it rolls

/// What to want other than the recording, now and at the end of a plan: more lean to the right, more speed, the nose higher, the body further back.
type Plan = [[f64; 4]; 2];
const AHEAD: usize = 128; // ticks a plan lasts
const EACH: usize = 8; // ticks until the next one

#[derive(Clone)]
struct Rider { t: f64, shifted: f64, ticks: usize, plan: Plan, since: usize, dice: u64 }

impl Rider {
    fn new(t: f64) -> Rider { Rider { t, shifted: 0.0, ticks: 0, plan: Default::default(), since: 0, dice: 88172645463325252 } }

    /// From -1 to 1, most often near 0.
    fn throw(&mut self) -> f64 {
        (0..3).map(|_| { self.dice ^= self.dice << 13; self.dice ^= self.dice >> 7; self.dice ^= self.dice << 17; (self.dice >> 11) as f64 / (1u64 << 53) as f64 * 2.0 - 1.0 }).sum::<f64>() / 1.7
    }

    fn at(plan: &Plan, n: usize) -> [f64; 4] {
        let u = (n as f64 / AHEAD as f64).min(1.0);
        std::array::from_fn(|i| plan[0][i] + (plan[1][i] - plan[0][i]) * u)
    }

    /// How far from the recording a plan would take the bike.
    fn miss(&self, plan: &Plan, b: &Bike, g: &Ground, l: &Line) -> f64 {
        let (mut b, mut me, none) = (b.clone(), Rider { plan: *plan, since: 0, ..self.clone() }, Solid::default());
        let mut miss = 0.0;
        for n in 0..AHEAD {
            let does = me.does(&b, l);
            b.step(g, &none, &does);
            if n % 4 == 3 {
                let (off, slide) = l.off(me.t, &b);
                let was = |f: &dyn Fn(&Was) -> f64| l.mix(me.t, f);
                let (over, nose, fast) = (b.lean() - was(&|w| w.lean), nose(b.turn) - was(&|w| w.nose), b.go.length() - was(&|w| w.fast));
                miss += (off / 2.0).powi(2) + (slide / 6.0).powi(2) + (over / 0.25).powi(2) + (nose / 0.3).powi(2) + (fast / 4.0).powi(2) + (b.hit[0].max(b.hit[1] * 2.0) / 300.0).min(30.0);
            }
            if b.lean().abs() > 1.4 { return miss + 1000.0 + 10.0 * (AHEAD - n) as f64 }
        }
        miss
    }

    /// Tries some plans in its head, and settles on the one that stays nearest to the recording.
    fn thinks(&mut self, b: &Bike, g: &Ground, l: &Line, tries: usize) {
        let old = [Self::at(&self.plan, self.since), self.plan[1]];
        self.since = 0;
        let mut best = (f64::MAX, old);
        for wide in [1.0, 0.4] {
            let mut plans = if wide == 1.0 { vec![old, Default::default()] } else { vec![] };
            for _ in 0..tries {
                let mut p = best.1;
                for k in &mut p { for (i, much) in [0.25, 4.0, 0.25, 0.5].into_iter().enumerate() { k[i] += wide * much * self.throw(); } }
                plans.push(p);
            }
            let me = &*self;
            best = plans.into_par_iter().map(|p| (me.miss(&p, b, g, l), p)).chain([best]).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
        }
        self.plan = best.1;
    }

    /// What a player would do now to stay on the line.
    fn does(&mut self, b: &Bike, l: &Line) -> Controls {
        let [tilt, hurry, lift, body] = Self::at(&self.plan, self.since);
        self.since += 1;
        while self.t < l.0.len() as f64 / RATE && (flat(b.at) - l.at(self.t)).dot(l.way(self.t)) > 0.0 { self.t += 1.0 / 256.0; }
        let (t, v, flies) = (self.t, b.go.length(), b.load[0] + b.load[1] == 0.0);
        let (off, slide) = l.off(t, b);
        let was = |f: &dyn Fn(&Was) -> f64| l.mix(t + 1.0 / RATE, f);
        let more = v - was(&|w| w.fast) - hurry;
        let mut c = Controls { lean: (body + if b.foot.is_some() { 0.0 } else { (was(&|w| w.back) - 0.52) / 0.76 }).clamp(-1.0, 1.0), ..Default::default() };

        // each wheel turns as it did, for the speed the bike has here, and slower for a bike that is too fast; in the air the rear one turns the nose
        let share = (v / was(&|w| w.fast).max(5.0)).clamp(0.5, 2.0);
        let mut want = [0, 1].map(|w| was(&|s| s.wheels[w]) * share - if flies { 0.0 } else { SLOWS * more });
        if flies { want[1] += (84.0 * (was(&|w| w.nose) + lift - nose(b.turn)) + 28.0 * (was(&|w| w.pitch) - b.spin.x)).clamp(-90.0, 90.0); }
        let lacks = |w: usize| want[w] - b.rates[3 + w];
        let gas = l.mix(t, |w| w.gas);
        if flies {
            (c.throttle, c.rear) = ((lacks(1) / 8.0).clamp(0.0, 1.0), (-lacks(1) / 8.0).clamp(0.0, 1.0));
        } else if gas > 0.3 {
            c.throttle = (gas - (more - 0.5).max(0.0) / 3.0).clamp(0.0, 1.0);
            c.rear = ((more - 4.0) / 6.0).clamp(0.0, 1.0);
        } else {
            (c.front, c.rear) = ((-lacks(0) / 6.0).clamp(0.0, 1.0), (-lacks(1) / 6.0).clamp(0.0, 1.0));
            c.throttle = ((-more - WAITS) / 3.0).clamp(0.0, 1.0);
        }

        // the push on the bars that turns the bike over as fast as it did, and faster or slower to come back to its lean and to the line
        let back = tilt + ((-BACK.0 * off - BACK.1 * slide) / 32.0).clamp(-MOST, MOST);
        let set = &b.setup;
        let soon = |f: &dyn Fn(&Was) -> f64| l.mix(t + SOON, f);
        let steer = if flies {
            let held = 0.29 * v / 1.1667;
            let bars = (5.1 / held.max(3.0) * (soon(&|w| w.roll) + TURNS.0 * (soon(&|w| w.lean) - b.lean()) + TURNS.1 * b.spin.z)).clamp(-0.4, 0.4);
            (set.bar_damping * 9.0 * (bars - b.bars) - held * b.spin.z) / set.strength
        } else {
            let far = if v < set.slow.0 { set.slow.1 } else { 1.0 };
            (set.roll_damping * far * (soon(&|w| w.roll) + TIPS.0 * (soon(&|w| w.lean) + back - b.lean())).clamp(-TIPS.1, TIPS.1) + set.leveling * b.lean()) / set.strength
        }.clamp(-1.0, 1.0);
        (self.ticks, self.shifted, c.steer) = (self.ticks + 1, self.shifted + STEP, steer);
        if let (Some(g), Some(own), true) = (l.part(t).0.gear, Some(b.gear), self.shifted > 0.12) {
            (c.up, c.down) = (own < g, own > g);
            if own != g { self.shifted = 0.0; }
        }
        c
    }
}

struct Got { text: String, falls: usize, rode: f64, offs: Vec<f64> }

fn ride(l: &Lap, c: &Config, set: &Setup, trace: Option<(f64, f64)>, tries: usize) -> Got {
    let mut c = c.clone();
    c.set("bike", &l.bike);
    let g = &l.ground;
    let track = Track {
        name: l.name.clone(), n: g.n, h: g.h.clone(), scale: g.scale, world: (g.n - 1) as f64 * g.scale, lowest: g.h.iter().copied().fold(f32::MAX, f32::min) as f64, decals: vec![], pics: vec![], bare: Pic::dot([0; 4]),
        sun: Default::default(), fog: [0.0; 4], glare: vec![], sky: [const { None }; 5], lap: None, about: vec![], gates: Default::default(), kinds: l.kinds.clone(), bits: vec![], cells: l.cells.clone(), props: Props::default(), lost: vec![],
    };
    let mut r = Ride::new(&track, &c);
    drop(track);
    (r.wait, r.gate) = (0.0, 0.0);
    let line = Line::new(l);
    let n = line.0.len();
    // where it can be put on the recording: both wheels on the ground, and not about to lie there
    let on = |from: usize| (from.max(4)..n - 8).find(|&k| l.s[k - 3..k + 3].iter().all(|s| s.fork > 0.05 && s.shock > 0.05) && line.0[k].fast > 15.0 && !line.0[k..(k + 40).min(n)].iter().any(|w| w.lies));
    let mut got = Got { text: String::new(), falls: 0, rode: 0.0, offs: vec![] };
    let Some(mut k) = on(trace.map_or(0, |t| ((t.0 - 1.5) * RATE).max(0.0) as usize)) else { return got };
    loop {
        r.fall = None;
        r.bike = l.put(k, set);
        r.back_on();
        r.news.clear();
        let (mut me, mut idle) = (Rider::new(k as f64 / RATE), 0.0);
        let next = loop {
            let was = me.t;
            if me.ticks % EACH == 0 && tries > 0 { me.thinks(&r.bike, &r.ground, &line, tries); }
            let does = me.does(&r.bike, &line);
            r.step(&does);
            got.rode += STEP;
            let (b, at) = (&r.bike, ((me.t * RATE) as usize).clamp(1, n - 1));
            idle = if me.t > was { 0.0 } else { idle + STEP };
            if me.ticks % 4 == 0 { got.offs.push(line.off(me.t, b).0.abs()); }
            let w = &line.0[at - 1];
            if trace.is_some_and(|(a, z)| me.t >= a && me.t <= z) && me.ticks % 8 == 0 {
                let (s, own, high) = (&l.s[at], b.state(), |p: DVec3| p.y - r.ground.height(p.x, p.z));
                writeln!(got.text, "    {:6.2} | off {:5.1} | {:5.1} {:5.1} ft/s | up {:5.2} {:5.2} | lean {:4.0} {:4.0} | nose {:4.0} {:4.0} | bars {:5.2} {:5.2} | gas {:.1} {:.1} brakes {:.1} {:.1} | stick {:5.2} | rear {:4.0} {:4.0} | rpm {:5.0} {:5.0} | load {:5.0} {:5.0} | foot {} {} | fork {:.2} {:.2} shock {:.2} {:.2}",
                    me.t, line.off(me.t, b).0, b.go.length(), w.fast, high(b.at), high(s.at), b.lean().to_degrees(), w.lean.to_degrees(), nose(b.turn).to_degrees(), w.nose.to_degrees(), b.bars, w.bars,
                    does.throttle, w.gas, does.front, does.rear, does.steer, b.rates[4], w.wheels[1], b.rpm(), s.rpm, b.load[0], b.load[1], b.foot.is_some() as u8, s.foot as u8, own.fork, s.fork, own.shock, s.shock).unwrap();
            }
            if at + 8 >= n || trace.is_some_and(|t| me.t > t.1) { break None }
            let ahead = &line.0[at..(at + 38).min(n)];
            if let Some(down) = ahead.iter().position(|w| w.lies) { break Some(at + down + 16) }
            let fell = r.news.drain(..).any(|n| matches!(n, News::Down | News::Back));
            if fell || idle > 2.0 {
                got.falls += 1;
                writeln!(got.text, "    {} at {:.1} s, {:.1} ft off the line, {:.0} ft/s (recorded {:.0}), lean {:.0} ({:.0}), nose {:.0} ({:.0}), foot {} ({})", if fell { "fell" } else { "stuck" }, me.t, line.off(me.t, b).0, b.go.length(), w.fast,
                    b.lean().to_degrees(), w.lean.to_degrees(), nose(b.turn).to_degrees(), w.nose.to_degrees(), b.foot.is_some() as u8, l.s[at].foot as u8).unwrap();
                break Some(at + 40)
            }
        };
        match next.and_then(on) { Some(n) => k = n, None => break }
    }
    got
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str| args.iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('=').map(String::from));
    let (own, game) = files::installed().expect("the simulator is not on this computer");
    let f = files::Files::open(&own, &game);
    let mut c = Config::parse(&std::fs::read(own.join("config")).expect("it has no config yet"));
    args.iter().filter_map(|a| a.split_once('=')).filter(|(k, _)| !["bike", "days", "lap", "riders", "trace", "tries", "fit", "air", "front", "drag"].contains(k)).for_each(|(k, v)| { c.set(k, v); });
    let set = Setup::of(&c);
    let trace = get("trace").and_then(|t| { let (a, b) = t.split_once('-')?; Some((a.parse().ok()?, b.parse().ok()?)) });

    let tries = get("tries").and_then(|t| t.parse().ok()).unwrap_or(4);
    let mut laps = laps(&f, &own, &get, &set);
    laps.sort_by_key(|l| l.old);
    let got: Vec<Got> = laps.par_iter().with_max_len(1).map(|l| ride(l, &c, &set, trace, tries)).collect();
    for (l, g) in laps.iter().zip(&got) {
        let mut o = g.offs.clone();
        o.sort_by(f64::total_cmp);
        let of = |p: usize| o.get(o.len() * p / 100).copied().unwrap_or(0.0);
        println!("{:28} {:4} days old, {:5.0} s ridden, {} falls, off the line: half under {:.1} ft, 95% under {:.1}", l.name, l.old.as_secs() / 86400, g.rode, g.falls, of(50), of(95));
        print!("{}", g.text);
    }
    let (falls, rode) = (got.iter().map(|g| g.falls).sum::<usize>(), got.iter().map(|g| g.rode).sum::<f64>());
    println!("{} of {} laps without a fall; {falls} falls in {rode:.0} s, one every {:.0} s", got.iter().filter(|g| g.falls == 0).count(), got.len(), rode / falls.max(1) as f64);
}
