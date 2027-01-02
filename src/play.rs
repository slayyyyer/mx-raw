//! A ride as it is played: time that passes in steps between pictures, what is seen, said and heard of it, and the
//! ghost of the lap to beat.
use glam::{DVec2, DVec3};

use crate::bike::{Controls, LOCK, STEP};
use crate::config::Config;
use crate::demo::{Demo, State};
use crate::gates::{costs, Lap, LOST};
use crate::pose::{Limbs, Pose};
use crate::ride::{News, Ride};
use crate::sound::{Heard, Voice};
use crate::track::Camera;
use crate::ui::{Hud, Map};
use crate::view::{eyes, View};

const MOST: f64 = 0.1; // seconds one picture can take; what goes past that is not caught up with
const GHOST: f64 = 0.85; // how solid one is

pub struct Play {
    pub ride: Ride,
    pub eyes: bool, // seen with the rider's own
    pub still: bool,
    pub beat: Option<f64>, // the lap to beat, seconds
    pub clock: f64, // seconds, for what moves by itself
    pub completed: Vec<Lap>, // laps finished since the game last asked
    pub camera: CameraMode,
    late: f64, // seconds that have passed and not been ridden
    shift: (bool, bool), // pressed since the last step
    view: View,
    other: Limbs, // of the ghost
    said: (String, String),
    says: f64, // seconds more that it says so
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum CameraMode {
    #[default]
    Follow,
    Rider,
    Broadcast,
}

fn flat(v: DVec3) -> DVec2 {
    DVec2::new(v.x, v.z)
}

impl Play {
    pub fn new(ride: Ride) -> Play {
        Play { ride, eyes: false, still: false, beat: None, clock: 0.0, completed: vec![], camera: CameraMode::Follow, late: 0.0, shift: (false, false), view: View::default(), other: Limbs::default(), said: Default::default(), says: 0.0 }
    }

    /// Takes on a recorded lap.
    pub fn chase(&mut self, lap: Option<Demo>) {
        self.ride.chase(lap);
        self.beat = self.ride.ghost.as_ref().map(|g| g.time);
    }

    pub fn cycle_camera(&mut self) {
        self.camera = match self.camera { CameraMode::Follow => CameraMode::Rider, CameraMode::Rider => CameraMode::Broadcast, CameraMode::Broadcast => CameraMode::Follow };
        self.eyes = self.camera == CameraMode::Rider;
    }

    /// Lets time pass. Gives a lap that was faster than any before it.
    pub fn go(&mut self, dt: f64, c: &Controls) -> Option<Demo> {
        self.shift = (self.shift.0 | c.up, self.shift.1 | c.down);
        if self.still {
            self.shift = (false, false);
            return None;
        }
        let dt = dt.clamp(0.0, MOST);
        self.late += dt;
        self.clock += dt;
        while self.late >= STEP {
            self.late -= STEP;
            let (up, down) = std::mem::take(&mut self.shift);
            self.ride.step(&Controls { up, down, ..*c });
        }
        let other = self.ghostly();
        let foot = other.and_then(|s| s.foot.then_some(if s.bars > 0.0 { -1.0 } else { 1.0 }));
        self.other.step(other.as_ref(), foot, dt);
        self.says -= dt;
        if self.says <= 0.0 {
            self.said = Default::default();
        }
        self.hear()
    }

    /// One step of a ride that is held still.
    pub fn one(&mut self, c: &Controls) {
        self.ride.step(c);
        self.clock += STEP;
    }

    fn say(&mut self, what: String, more: String, seconds: f64) {
        (self.said, self.says) = ((what, more), seconds);
    }

    fn hear(&mut self) -> Option<Demo> {
        let mut better = None;
        for n in std::mem::take(&mut self.ride.news) {
            match n {
                News::Gate | News::Back => self.says = 0.0,
                News::Down => self.say("Down".into(), String::new(), 2.5),
                News::Missed(1) => {} // the first is let go
                News::Missed(n) => {
                    let more = if n >= LOST { "This lap will not count".into() } else if self.ride.laps.since.is_some() { format!("{:.0} seconds penalty", costs(n)) } else { String::new() };
                    self.say(format!("Missed {n} gates"), more, 4.0);
                }
                News::Split(s) => self.say(format!("{s:+.2}"), String::new(), 2.5),
                News::Lap(l) => {
                    self.completed.push(l);
                    let Some(time) = l.time else {
                        if l.missed >= LOST && l.number > 1 {
                            self.say("Lap missed".into(), format!("{} gates missed", l.missed), 4.0);
                        }
                        continue;
                    };
                    let made = self.ride.made.take();
                    let more = match self.beat {
                        _ if costs(l.missed) > 0.0 => format!("With {:.0} seconds penalty", costs(l.missed)),
                        Some(b) if time >= b => format!("{:+.2}", time - b),
                        Some(b) => format!("Fastest lap, by {:.2}", b - time),
                        None => "The lap to beat".into(),
                    };
                    self.say(crate::ui::clock(time), more, 5.0);
                    if let Some(lap) = made.filter(|_| self.beat.is_none_or(|b| time < b)) {
                        self.ride.chase(Some(lap.clone()));
                        self.beat = Some(time);
                        better = Some(lap);
                    }
                }
            }
        }
        better
    }

    /// How far the next step has come.
    pub fn part(&self) -> f64 {
        if self.still { 1.0 } else { (self.late / STEP).clamp(0.0, 1.0) }
    }

    fn lap_time(&self) -> Option<f64> {
        Some(self.ride.time - (1.0 - self.part()) * STEP - self.ride.laps.since?)
    }

    fn ghostly(&self) -> Option<State> {
        self.ride.ghost.as_ref()?.at(self.lap_time()?)
    }

    /// Where the ghost is and how solid. It gets out of the way when it is close.
    pub fn rival(&self, c: &Config) -> Option<(State, Pose, f64)> {
        let s = self.ghostly()?;
        let speed = self.ride.ghost.as_ref()?.speed(self.lap_time()?);
        let near = c.num("ghost_fade_distance").max(0.0);
        let far = (s.at - self.ride.bike.at).length();
        let solid = GHOST * if self.ride.collide_rival || near <= 0.0 { 1.0 } else { (far / near).min(1.0) };
        let pose = Pose::of(&s, &self.other, speed, &|x, z| self.ride.ground.height(x, z));
        Some((s, pose, solid))
    }

    /// Whether it is seen with the rider's own eyes just now.
    pub fn inside(&self) -> bool {
        self.eyes && self.ride.fall.is_none()
    }

    pub fn camera(&mut self, c: &Config, dt: f64) -> Camera {
        let (part, s) = (self.part(), self.ride.seen(self.part()));
        if self.camera == CameraMode::Broadcast {
            return self.broadcast(s.at, s.turn, self.ride.bike.go, dt);
        }
        if (self.camera == CameraMode::Rider || self.eyes) && self.inside() {
            return eyes(self.ride.pose(part).eye, s.turn, c);
        }
        let (at, go) = match &self.ride.fall {
            Some(f) => (f.middle(), DVec3::ZERO),
            None => (s.at, self.ride.bike.go),
        };
        self.view.behind(at, s.turn, go, c, &self.ride.ground, dt)
    }

    fn broadcast(&self, at: DVec3, turn: glam::DQuat, go: DVec3, _dt: f64) -> Camera {
        let nose = turn * DVec3::NEG_Z;
        let ahead = DVec3::new(go.x, 0.0, go.z).normalize_or_zero();
        let ahead = if ahead.length_squared() > 0.1 { ahead } else { DVec3::new(nose.x, 0.0, nose.z).normalize_or_zero() };
        let heading = ahead.x.atan2(-ahead.z);
        let shots = [(0.0, 11.0, 4.5, 62.0), (72.0, 16.0, 6.5, 55.0), (-68.0, 12.0, 3.5, 58.0), (155.0, 18.0, 7.0, 52.0)];
        let segment = (self.clock / 6.0).floor() as usize;
        let local = self.clock.rem_euclid(6.0);
        let a = shots[segment % shots.len()];
        let b = shots[(segment + 1) % shots.len()];
        let blend = ((local - 4.8) / 1.2).clamp(0.0, 1.0);
        let blend = blend * blend * (3.0 - 2.0 * blend);
        let angle = |degrees: f64| heading + degrees.to_radians();
        let from = angle(a.0);
        let to = angle(b.0);
        let turn = (to - from + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
        let yaw = from + turn * blend;
        let distance = a.1 + (b.1 - a.1) * blend;
        let high = a.2 + (b.2 - a.2) * blend;
        let fov = a.3 + (b.3 - a.3) * blend;
        let target = at + DVec3::Y * 2.0;
        let mut eye = target + DVec3::new(-yaw.sin() * distance, high, yaw.cos() * distance);
        eye.y = eye.y.max(self.ride.ground.height(eye.x, eye.z) + 1.5);
        let look = target - eye;
        let horizontal = DVec2::new(look.x, look.z).length();
        Camera { eye, yaw: look.x.atan2(-look.z).to_degrees(), pitch: (eye.y - target.y).atan2(horizontal).to_degrees(), roll: 0.0, fov }
    }

    pub fn hud(&self, c: &Config, fps: f64) -> Hud<'_> {
        let (r, b) = (&self.ride, &self.ride.bike);
        let wants = |k: &str| c.num(k) > 0.0;
        let time = r.laps.since.map_or(r.time, |s| r.time - s + costs(r.laps.missed));
        let best = [r.laps.best, self.beat].into_iter().flatten().min_by(f64::total_cmp);
        Hud {
            gear: b.gear as u8 + 1, rpm: b.rpm(), limit: b.engine.limit,
            time: wants("draw_time").then_some(time), last: r.laps.last, best,
            mph: wants("draw_speed").then_some(b.go.length() * 3600.0 / 5280.0), fps: wants("draw_fps").then_some(fps),
            lean: c.on("lean_indicator").then_some(((b.rider.y + 0.24) / 1.52, -b.bars / LOCK)),
            map: Some(Map { line: &r.line, scale: c.num("map_scale"), you: flat(b.at), other: self.ghostly().map(|s| flat(s.at)) }).filter(|m| m.scale > 0.0),
            said: (&self.said.0, &self.said.1), note: "", replay: None,
            event: None,
            camera: (self.camera == CameraMode::Broadcast).then_some("BROADCAST"),
        }
    }

    pub fn heard(&self, c: &Config) -> Heard {
        if self.still {
            return Heard::default();
        }
        let (b, loud) = (&self.ride.bike, |k: &str| (c.num(k) / 10.0).clamp(0.0, 1.0));
        let other = self.ghostly().map_or(Voice::default(), |s| {
            let far = (s.at - b.at).length();
            Voice { rpm: s.rpm, gas: s.throttle, loud: loud("comp_volume") * 0.8 / (1.0 + (far / 25.0).powi(2)) }
        });
        Heard { voices: [Voice { rpm: b.rpm(), gas: b.gas, loud: loud("volume") }, other] }
    }
}

#[cfg(test)]
#[path = "tests/play.rs"]
mod tests;
