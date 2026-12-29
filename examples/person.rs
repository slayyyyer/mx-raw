//! A person made of numbers rides by the game's own rules, to see how easily one falls and how loose the bike stays.
//!
//! `person TRACK ... [rides=8] [seconds=40] [pace=1] [late=0] [grabs=0] [calm=0] [KEY=VALUE ...]`: they see 0.19 s late, point the stick where the lap goes,
//! have the gas open or closed, brake late, and throw the bike about in the air. `late` is how many feet a second faster than that they keep the gas open,
//! and `grabs` how hard they pull the front brake as soon as it is shut.
//! With `calm=1` they push the stick only as far as the corner needs, where they otherwise throw it from edge to edge.
//! Any other KEY is one of the settings to change.
//! `falls=20` rides that many kept falls again instead, from `from=2` seconds before each on, with the stick as it was.
//! `last=1` tells how the last ride went round its corners, as the game kept it, and `again=1` rides it again in
//! pieces of 1.6 seconds from where it was each time, with the same controls, to see what a change does to it.
use glam::*;
use rayon::prelude::*;
use rutline::{bike::*, config::Config, crash::Crash, files::{self, Files}, home::{usual, Home}, ride::{News, Ride}, spray::Dice, track::Track};
use std::collections::VecDeque;

fn flat(p: DVec3) -> DVec2 { DVec2::new(p.x, p.z) }

#[derive(Default, Clone, Copy)]
struct Sums { time: f64, falls: f64, back: f64, far: f64, wheels: f64, bars: f64, slip: f64, rolls: f64, lands: f64, turned: f64, why: [f64; 5], slow: f64, wide: f64, held: f64, mild: f64, spun: f64, edge: f64, down: f64, leans: f64, away: f64, inward: f64 }

impl Sums {
    fn add(self, o: Sums) -> Sums {
        Sums { time: self.time + o.time, falls: self.falls + o.falls, back: self.back + o.back, far: self.far + o.far, wheels: self.wheels + o.wheels, bars: self.bars + o.bars, slip: self.slip + o.slip, rolls: self.rolls + o.rolls, lands: self.lands + o.lands, turned: self.turned + o.turned, why: std::array::from_fn(|i| self.why[i] + o.why[i]), slow: self.slow + o.slow, wide: self.wide + o.wide, held: self.held + o.held, mild: self.mild + o.mild, spun: self.spun + o.spun, edge: self.edge + o.edge, down: self.down + o.down, leans: self.leans + o.leans, away: self.away + o.away, inward: self.inward + o.inward }
    }
}

/// How fast the lap can be ridden where it is, from how it bends ahead.
fn bend(line: &[DVec2], k: usize) -> f64 {
    let p = |i: usize| line[(k + i) % line.len()];
    let (a, b) = (p(15) - p(0), p(30) - p(15));
    30.0 / 2.0 / a.angle_to(b).abs().max(0.02)
}

fn rides(t: &Track, r: &mut Ride, seed: u32, seconds: f64, (pace, late, grabs, calm): (f64, f64, f64, f64)) -> Sums {
    let mut dice = Dice::new(seed.wrapping_mul(7919) + 13);
    (0..20).for_each(|_| { dice.roll(); });
    let n = r.line.len();
    let k = (dice.roll() * n as f64) as usize;
    let to = r.line[(k + 6) % n] - r.line[k];
    r.gate = 0.0;
    r.wait = 0.0;
    r.bike.place(&r.ground, r.line[k], f64::atan2(-to.x, -to.y));
    r.bike.push(25.0);
    r.back_on();
    let (mut s, mut near, mut seen, mut off, mut whip, mut light) = (Sums::default(), k, VecDeque::new(), 0.0, 0.0, 0);
    // the last landing: when, how crooked, and the speed it cost
    let (mut since, mut crooked, mut lost, mut before, mut fast) = (9.0, false, 0.0, [0.0f64; 16], [0.0f64; 128]);
    for tick in 0..(seconds / STEP) as usize {
        let (at, v) = (flat(r.bike.at), r.bike.go.length());
        let was = near;
        near = (0..80).map(|i| (near + n + i - 30) % n).min_by(|a, b| r.line[*a].distance_squared(at).total_cmp(&r.line[*b].distance_squared(at))).unwrap();
        if r.line[near].distance(at) > 60.0 { near = (0..n).min_by(|a, b| r.line[*a].distance_squared(at).total_cmp(&r.line[*b].distance_squared(at))).unwrap(); }
        let went = (near + n - was) % n;
        if went < 60 { s.far += went as f64; }
        off += (dice.roll() - 0.5) * 0.02 - off * 0.01; // nobody aims exactly
        let aim = r.line[(near + (12.0 + v * 0.5) as usize) % n] - at;
        let go = if v > 5.0 { flat(r.bike.go) } else { flat(r.bike.turn * DVec3::NEG_Z) };
        let most = (0..6).map(|i| (32.0 * 1.1 * bend(&r.line, near + (i as f64 * v * 0.2) as usize)).sqrt() + i as f64 * 5.0).fold(68.0, f64::min) * pace;
        let flies = r.bike.load[0] + r.bike.load[1] == 0.0;
        if flies && light == 0 { whip = if dice.roll() < 0.5 { (dice.roll() - 0.5) * 2.0 } else { 0.0 }; }
        light = if flies { light + 1 } else { 0 };
        let steer = go.angle_to(aim) * 3.0 + off * 3.0 + if light > 12 { whip } else { 0.0 };
        let steer = if calm > 0.0 && light == 0 {
            // as much push to the side as brings it there, of the most there is
            let side = 2.0 * go.angle_to(aim).sin() / aim.length().max(5.0) * v * v / 32.2;
            (side / 1.1 + off).clamp(-1.0, 1.0) / 1.3
        } else { steer };
        // a thumb goes to the edge sooner than to the middle
        let steer = if steer.abs() < 0.08 { 0.0 } else { (steer * 1.3).clamp(-1.0, 1.0) };
        seen.push_back(Controls { throttle: if v < most + late { 1.0 } else { 0.0 }, front: if v > most + 6.0 + late && !flies { 0.8f64.max(grabs) } else if v >= most + late && !flies { grabs } else { 0.0 }, rear: if v > most + 6.0 + late { 0.6 } else { 0.0 }, steer, ..Controls::default() });
        let c = if seen.len() > 24 { seen.pop_front().unwrap() } else { Controls { throttle: 1.0, ..Controls::default() } };
        // how loose it is while all is well, and not in the middle of a fall
        let lean = f64::atan2(-(r.bike.turn * DVec3::X).y, (r.bike.turn * DVec3::Y).y);
        if light == 0 && !flies && r.fall.is_none() && v > 15.0 && lean.abs() < 0.9 {
            let way = r.bike.turn.inverse() * r.bike.go;
            s.wheels += STEP;
            s.bars += r.bike.bars.powi(2) * STEP;
            let off = f64::atan2(-way.x, -way.z.min(-1.0)).abs();
            s.slip += off.powi(2) * STEP;
            // a slide to play with, and one that has gone round
            if off < 0.6 { s.held += STEP; s.mild += off.powi(2) * STEP; } else { s.spun += STEP; }
            s.rolls += r.bike.spin.z.powi(2) * STEP;
        }
        if !flies && r.fall.is_none() { s.down += STEP; if c.steer.abs() > 0.95 { s.edge += STEP; } }
        // which way the nose points in a corner: a slow, tight one has it outside of the way it goes by itself
        if !flies && r.fall.is_none() && v > 15.0 && lean.abs() > 0.45 {
            let way = r.bike.turn.inverse() * r.bike.go;
            let nose = f64::atan2(-way.x, -way.z.min(-1.0)) * lean.signum();
            s.leans += STEP;
            if nose < -0.2 - (77.0 * lean.abs().min(1.2).tan() / (v * v)).atan() { s.away += STEP; }
            if nose > 0.2 { s.inward += STEP; }
        }
        // how far the bars point off the way it flies
        let way = r.bike.turn.inverse() * r.bike.go;
        let (flew, bars) = (light, r.bike.bars - f64::atan2(-way.x, -way.z.min(-1.0)));
        r.step(&c);
        if flew > 40 && r.bike.load[0] + r.bike.load[1] > 0.0 {
            s.lands += 1.0;
            if bars.abs() > 0.3 { s.turned += 1.0; }
            (since, lost, crooked) = (0.0, 0.0, bars.abs() > 0.3 || lean.abs() > 0.5 || f64::atan2(-way.x, -way.z.min(-1.0)).abs() > 0.35);
        }
        if since < 0.25 { lost = before.iter().fold(0.0f64, |a, b| a.max(b - r.bike.go.length())).max(lost); }
        before[tick % 16] = v;
        fast[tick % 128] = v;
        since += STEP;
        if r.fall.is_none() && v < 12.0 { s.slow += STEP; }
        if r.line[near].distance(at) > 14.0 { s.wide += STEP; }
        r.dug.clear();
        for e in r.news.drain(..) {
            if e == News::Down {
                s.falls += 1.0;
                s.why[if since > 1.6 { if fast[(tick + 1) % 128] < 20.0 { 0 } else { 1 } } else if lost > 14.0 { 2 } else if crooked { 3 } else { 4 }] += 1.0;
            }
            if e == News::Back { s.back += 1.0; }
        }
        s.time += STEP;
    }
    let _ = t;
    s
}

/// How somebody went round the corners of a ride that was kept.
fn corners(ride: &Crash) {
    let all: Vec<(Controls, Bike)> = ride.steps.iter().map(|s| { let mut b = Bike::new("crf450", Setup::of(&Default::default())); s.put(&mut b); (s.controls(), b) }).collect();
    let dt = STEP * 4.0;
    println!("{}: {:.0} seconds with {}", ride.track, all.len() as f64 * dt, ride.settings.iter().filter(|s| s.0 == "rider_help").map(|s| format!("{} rider help", s.1)).collect::<String>());
    let names = ["all of it", "under 25 ft/s", "25 to 40", "40 to 55", "over 55", "stick under half", "to nine tenths", "at the edge", "gas open", "gas shut", "front brake", "a wheel light", "in the air"];
    let mut sums = vec![[0.0f64; 8]; names.len()];
    for w in all.windows(9) {
        let ((c, b), (was, is)) = (&w[4], (&w[0].1, &w[8].1));
        let (v, lean) = (b.go.length(), b.lean());
        // leaning, and not where it was put back on its wheels
        if v < 8.0 || lean.abs() < 0.3 || lean.abs() > 1.3 || (is.at - was.at).length() > v * dt * 12.0 + 3.0 { continue; }
        let g = flat(was.go).angle_to(flat(is.go)) / (8.0 * dt) * v / 32.2 * lean.signum();
        let way = b.turn.inverse() * b.go;
        let nose = f64::atan2(-way.x, -way.z.min(-1.0)) * lean.signum();
        let (stick, wheels) = (c.steer.abs(), b.load.iter().filter(|l| **l > 0.0).count());
        let is = [true, v < 25.0, (25.0..40.0).contains(&v), (40.0..55.0).contains(&v), v >= 55.0, stick < 0.5, (0.5..0.9).contains(&stick), stick >= 0.9, c.throttle > 0.5, c.throttle < 0.1, c.front > 0.1, wheels == 1, wheels == 0];
        let out = nose < -0.2 - (77.0 * lean.abs().min(1.2).tan() / (v * v)).atan();
        for (s, _) in sums.iter_mut().zip(is).filter(|s| s.1) {
            for (s, x) in s.iter_mut().zip([1.0, v, lean.abs(), g, lean.abs().tan(), stick, c.throttle, out as u8 as f64]) { *s += x; }
        }
    }
    let n = sums[0][0].max(1.0);
    for (name, s) in names.iter().zip(&sums).filter(|s| s.1[0] > 0.0) {
        let m = s.map(|x| x / s[0]);
        println!("{name:18} {:3.0}% of it: {:2.0} mph, {:2.0} degrees over, {:.2} g to the side, {:3.0}% of what the lean carries, stick {:.2}, gas {:.2}, nose out {:2.0}%", 100.0 * s[0] / n, m[1] * 0.682, m[2].to_degrees(), m[3], 100.0 * m[3] / m[4], m[5], m[6], 100.0 * m[7]);
    }
}

/// Rides a ride that was kept again, a piece at a time, as the bike goes now.
fn again(ride: &Crash, home: &Home, c: &mut Config, set: &[(&str, &str)]) {
    let t = Track::load(&home.files, &ride.track).unwrap();
    c.set("bike", &ride.bike);
    ride.settings.iter().for_each(|(k, v)| c.set(k, &v.to_string()));
    set.iter().for_each(|(k, v)| c.set(k, v));
    let n = ride.steps.len().saturating_sub(70) / 16;
    let all = (0..n).into_par_iter().map(|piece| {
        let mut r = Ride::new(&t, c);
        (r.wait, r.gate) = (0.0, 0.0);
        ride.steps[piece * 16].put(&mut r.bike);
        r.back_on();
        let mut s = [0.0f64; 9];
        for i in 0..(1.6 / STEP) as usize {
            let was = flat(r.bike.go);
            // only every fourth step is kept, so a press on the shifter shows in the gear and not always in the controls
            let (k, mut c) = (piece * 16 + i / 4, ride.steps[piece * 16 + i / 4].controls());
            let (was_in, is_in) = (ride.steps[k.saturating_sub(1)].gear(), ride.steps[k].gear());
            (c.up, c.down) = (i % 4 == 0 && i > 0 && is_in > was_in, i % 4 == 0 && i > 0 && is_in < was_in);
            r.step(&c);
            if r.news.contains(&News::Down) {
                s[2] = 1.0;
                println!("  thrown off {:.1} s into it: {}", (piece * 16) as f64 / 32.0 + i as f64 * STEP, r.crash.as_ref().map_or("", |c| &c.why.what));
                break;
            }
            let (b, v) = (&r.bike, r.bike.go.length());
            s[7] += v;
            let (side, tan) = (b.lean().signum(), b.lean().abs().min(1.2).tan());
            if b.lean().abs() < 0.5 || v < 13.0 || i < 24 { continue; }
            let way = b.turn.inverse() * b.go;
            if -b.bars * side > 0.52 { s[0] = 1.0; }
            if v > 25.0 && f64::atan2(-way.x, -way.z.min(-1.0)) * side > 0.4 { s[8] = 1.0; }
            if f64::atan2(-way.x, -way.z.min(-1.0)) * side < -0.4 - (77.0 * tan / (v * v)).atan() { s[1] = 1.0; }
            for (s, x) in s[3..7].iter_mut().zip([was.angle_to(flat(b.go)) / STEP * v / 32.2 * side, tan, v, 1.0]) { *s += x; }
        }
        s
    }).reduce(|| [0.0; 9], |a, b| std::array::from_fn(|i| a[i] + b[i]));
    println!("{}, {n} pieces: the bars go round to the stop in {:.0}, the nose far out in {:.0}, the rear in {:.0}, down in {:.0}; leaning {:.0}% of what the lean carries, {:.2} g to the side at {:.1} mph; {:.1} mph all in all",
        ride.track, all[0], all[1], all[8], all[2], 100.0 * all[3] / all[4], all[3] / all[6], all[5] / all[6] * 0.682, all[7] * STEP / 1.6 / n as f64 * 0.682);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let get = |k: &str, usual: f64| args.iter().find_map(|a| a.strip_prefix(k)?.strip_prefix('=')?.parse().ok()).unwrap_or(usual);
    let (own, game) = files::installed().expect("MX Simulator is not here");
    let home = Home::open(usual(), Files::open(&own, &game).into());
    let mut c = home.config();
    let mine = ["rides", "seconds", "pace", "late", "grabs", "calm", "last", "again", "falls", "from"];
    let set: Vec<(&str, &str)> = args.iter().filter_map(|a| a.split_once('=')).filter(|a| !mine.contains(&a.0)).collect();
    if get("again", 0.0) > 0.0 {
        match home.last_ride() { Some(l) => again(&l, &home, &mut c, &set), None => println!("no ride is kept yet") }
        return;
    }
    if get("last", 0.0) > 0.0 {
        match home.last_ride() { Some(l) => corners(&l), None => println!("no ride is kept yet") }
        return;
    }
    if get("falls", 0.0) > 0.0 {
        let (mut same, mut up, mut n) = (vec![], 0, 0);
        let mut track: Option<Track> = None;
        for path in home.crashes().iter().rev().take(get("falls", 0.0) as usize) {
            let Some(f) = std::fs::read(path).ok().and_then(|d| Crash::read(&d).ok()) else { continue };
            if track.as_ref().is_none_or(|t| t.name != f.track) { track = Track::load(&home.files, &f.track).ok(); }
            let Some(t) = &track else { continue };
            c.set("bike", &f.bike);
            f.settings.iter().for_each(|(k, v)| c.set(k, &v.to_string()));
            set.iter().for_each(|(k, v)| c.set(k, v));
            let mut r = Ride::new(t, &c);
            (r.wait, r.gate) = (0.0, 0.0);
            f.ruts(&mut r.ground);
            let from = f.steps.len().saturating_sub((get("from", 2.0) / STEP) as usize);
            f.steps[from].put(&mut r.bike);
            r.back_on();
            let mut down = false;
            // and a second longer with the last of it, as a fall put off is not one ridden out
            for k in from..f.steps.len() + 128 {
                r.step(&f.steps[k.min(f.steps.len() - 1)].controls());
                if r.news.contains(&News::Down) { down = true; break; }
            }
            n += 1;
            if down { same.push(path.file_stem().unwrap().to_string_lossy()[8..].to_string()); } else { up += 1; }
        }
        println!("{up} of {n} falls stay up; down: {}", same.join(" "));
        return;
    }
    set.iter().for_each(|(k, v)| c.set(k, v));
    let mut all = Sums::default();
    let tell = |n: &str, s: Sums| println!("{n:14} falls {:5.2} a minute, back {:4.2}, {:4.1} ft/s | bars {:4.1} slide {:4.1} degrees, rolls {:4.2}/s | {:3.0} landings, bars off the flight in {:2.0}%",
        s.falls * 60.0 / s.time, s.back * 60.0 / s.time, s.far / s.time, (s.bars / s.wheels).sqrt().to_degrees(), (s.slip / s.wheels).sqrt().to_degrees(), (s.rolls / s.wheels).sqrt(), s.lands, 100.0 * s.turned / s.lands.max(1.0));
    for name in args.iter().filter(|a| !a.contains('=')) {
        let t = Track::load(&home.files, name).unwrap();
        let s = (0..get("rides", 8.0) as u32).into_par_iter().map(|k| rides(&t, &mut Ride::new(&t, &c), k, get("seconds", 40.0), (get("pace", 1.0), get("late", 0.0), get("grabs", 0.0), get("calm", 0.0)))).reduce(Sums::default, Sums::add);
        tell(name, s);
        all = all.add(s);
    }
    tell("all", all);
    let share = |v: f64| 100.0 * v / all.falls.max(1.0);
    println!("falls: slowly {:.0}%, at speed {:.0}%, after a landing that cost over 14 ft/s {:.0}%, after a crooked one {:.0}%, after a good one {:.0}%; slower than 12 ft/s {:.1}% of the time, over 14 ft off the line {:.1}%; slides under 35 degrees {:.1}, over that {:.1}% of the time; leaning, the nose points out of the corner {:.1}%, well into it {:.1}%; the stick at the edge {:.0}%",
        share(all.why[0]), share(all.why[1]), share(all.why[2]), share(all.why[3]), share(all.why[4]), 100.0 * all.slow / all.time, 100.0 * all.wide / all.time, (all.mild / all.held).sqrt().to_degrees(), 100.0 * all.spun / all.wheels, 100.0 * all.away / all.leans, 100.0 * all.inward / all.leans, 100.0 * all.edge / all.down);
}
