//! A simple rider for measuring: points the stick along the lap and keeps to a speed.
use glam::{DVec2, DVec3};
use rutline::bike::Controls;
use rutline::ride::Ride;

pub fn controls(r: &Ride, speed: f64) -> Controls {
    let (at, v) = (DVec2::new(r.bike.at.x, r.bike.at.z), r.bike.go.length());
    let mut c = Controls { throttle: ((speed - v) * 0.4 + 0.2).clamp(0.0, 1.0), front: 0.0, rear: ((v - speed - 4.0) * 0.1).clamp(0.0, 0.6), clutch: 0.0, steer: 0.0, lean: 0.0, foot: false, up: false, down: false, back: false };
    if r.line.is_empty() { return c; }
    let near = (0..r.line.len()).min_by(|a, b| r.line[*a].distance_squared(at).total_cmp(&r.line[*b].distance_squared(at))).unwrap();
    let to = r.line[(near + (14.0 + v * 0.45) as usize) % r.line.len()] - at;
    let ahead = r.bike.turn * DVec3::NEG_Z;
    c.steer = (DVec2::new(ahead.x, ahead.z).angle_to(to) * 1.6).clamp(-1.0, 1.0);
    c
}

/// Where a ride at sixty pictures a second ends, to every digit there is.
pub fn check(p: &mut rutline::play::Play, seconds: f64) -> String {
    p.still = false;
    let mut dug = 0;
    for _ in 0..(seconds * 60.0) as usize {
        let c = controls(&p.ride, 32.0);
        p.go(1.0 / 60.0, &c);
        dug += std::mem::take(&mut p.ride.dug).len();
    }
    let b = &p.ride.bike;
    format!("after {seconds} s: at {:?} turned {:?} going {:?}, dug {dug} times, laps {:?}", b.at, b.turn, b.go, p.ride.laps.last)
}

/// Has the lap to beat ride so many seconds ahead of where the bike is.
pub fn lead(r: &mut Ride, by: f64) {
    let Some(g) = &r.ghost else { return };
    let near = (0..(g.time * 20.0) as usize).map(|k| k as f64 / 20.0).filter_map(|t| Some((g.at(t)?.at.distance_squared(r.bike.at), t))).min_by(|a, b| a.0.total_cmp(&b.0));
    if let Some((_, t)) = near { r.laps.since = Some(r.time - t - by); }
}
