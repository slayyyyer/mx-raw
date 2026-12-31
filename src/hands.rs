//! What the rider's hands do: keys and gamepads by the names the config has for them, and what each is for.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::XboxController::*;

use crate::bike::Controls;
use crate::bind::{Binding, Input, Pad};
use crate::config::{Config, Kind, KEYS};

pub fn pad(g: &XINPUT_GAMEPAD) -> Pad {
    let stick = |v: i16| (v as f64 / 32767.0).max(-1.0);
    Pad { axes: [stick(g.sThumbLX), stick(g.sThumbLY), stick(g.sThumbRX), stick(g.sThumbRY), g.bLeftTrigger as f64 / 255.0, g.bRightTrigger as f64 / 255.0], buttons: g.wButtons.0 as u32 }
}

/// The gamepads Windows knows of.
#[derive(Default)]
pub struct Pads {
    gone: [Option<Instant>; 4], // when a place was last found empty
}

impl Pads {
    pub fn read(&mut self) -> [Pad; 4] {
        std::array::from_fn(|k| {
            // asking after one that is not there takes a while
            if self.gone[k].is_some_and(|t| t.elapsed() < Duration::from_secs(2)) {
                return Pad::default();
            }
            let mut s = XINPUT_STATE::default();
            let there = unsafe { XInputGetState(k as u32, &mut s) } == 0;
            self.gone[k] = (!there).then(Instant::now);
            if there { pad(&s.Gamepad) } else { Pad::default() }
        })
    }
}

const STILL: f64 = 0.02; // how little a trigger moves that nobody holds, of all it can
const STUCK: (f64, f64) = (0.3, 0.2); // seconds after which one that is partly pulled on the gas is stuck, and one that has been before. No finger held one still for longer than 0.16
const PULLS: f64 = 0.06; // and how much further it is pulled before it brakes again

/// A brake on a trigger, which may be worn and not spring all the way back: then it would brake for as long as you ride.
#[derive(Default)]
struct Trigger {
    at: f64,    // where it has been
    still: f64, // for so many seconds
    gassed: f64, // and with the gas open
    worn: bool, // it has been stuck before
    rest: f64,  // where it is when nobody pulls it
}

impl Trigger {
    /// How hard it brakes, `dt` seconds after it was last asked.
    fn read(&mut self, raw: f64, gas: f64, dt: f64) -> f64 {
        // stuck means partly pulled: one that is all the way in, as at the gate, is held
        let (waits, open) = (raw > STILL && raw < 0.95 && (raw - self.at).abs() < STILL, gas > 0.5);
        (self.at, self.still) = if waits { (self.at, self.still + dt) } else { (raw, 0.0) };
        self.gassed = if waits && open { self.gassed + dt } else { 0.0 };
        // one that is known to stick may have come to rest before the gas opened
        if self.gassed > STUCK.0 || self.worn && open && self.still > STUCK.1 { (self.rest, self.worn) = (raw, true); }
        self.rest = self.rest.min(raw);
        if self.rest < STILL { return raw; }
        let from = self.rest + PULLS;
        ((raw - from) / (1.0 - from).max(0.03)).clamp(0.0, 1.0)
    }
}

pub struct Hands {
    does: HashMap<&'static str, Binding>,
    down: HashMap<&'static str, bool>, // what was pressed when last asked
    brakes: [Trigger; 2],
    told: bool, // that one is stuck
}

impl Hands {
    pub fn new(c: &Config) -> Hands {
        Hands { does: KEYS.iter().filter(|k| k.kind == Kind::Control).map(|k| (k.name, Binding::parse(c.text(k.name)))).collect(), down: HashMap::new(), brakes: Default::default(), told: false }
    }

    fn level(&self, what: &str, i: &Input) -> f64 {
        self.does.get(what).map_or(0.0, |b| b.read(i))
    }

    /// Whether it has been pressed since last asked.
    pub fn pressed(&mut self, what: &'static str, i: &Input) -> bool {
        let now = self.level(what, i) >= 0.5;
        let was = self.down.insert(what, now).unwrap_or(false);
        now && !was
    }

    /// Which brake does not spring back, once, as soon as it is found.
    pub fn stuck(&mut self) -> Option<&'static str> {
        let one = self.brakes.iter().position(|b| b.worn).filter(|_| !self.told)?;
        self.told = true;
        Some(["front", "rear"][one])
    }

    /// What the rider does, `dt` seconds after it was last asked.
    pub fn controls(&mut self, i: &Input, dt: f64) -> Controls {
        let l = |k: &str| self.level(k, i);
        let (steer, lean) = (l("right_key") - l("left_key"), l("lean_backward_key") - l("lean_forward_key"));
        let (throttle, front, rear) = (l("throttle_key"), l("front_brake_key"), l("rear_brake_key"));
        let (front, rear) = (self.brakes[0].read(front, throttle, dt), self.brakes[1].read(rear, throttle, dt));
        let l = |k: &str| self.level(k, i);
        Controls {
            throttle, front, rear, clutch: l("clutch_key"), steer, lean, foot: l("dab_key") >= 0.5, back: l("back_up_key") >= 0.5,
            up: self.pressed("upshift_key", i), down: self.pressed("downshift_key", i),
        }
    }
}

/// Makes arrow keys, Enter and Escape of a gamepad's cross or left stick, A and B.
#[derive(Default)]
pub struct Thumb {
    held: Option<egui::Key>,
    again: f64, // seconds until an arrow held down counts again
    free: bool, // nothing was held since the menu opened
}

impl Thumb {
    /// What is held now has to be let go first: a gamepad that lies on its stick would walk through the whole menu.
    pub fn waits(&mut self) {
        self.free = false;
    }

    /// What was pressed in the last so many seconds.
    pub fn keys(&mut self, i: &Input, dt: f64) -> Option<egui::Key> {
        use egui::Key::*;
        let now = i.pads.iter().find_map(|p| {
            let on = |b: u32| p.buttons >> b & 1 == 1;
            let (x, y) = (p.axes[0], p.axes[1]);
            Some(match () {
                _ if on(12) => Enter,
                _ if on(13) => Escape,
                _ if on(0) || y > 0.6 && y > x.abs() => ArrowUp,
                _ if on(1) || y < -0.6 && -y > x.abs() => ArrowDown,
                _ if on(2) || x < -0.6 => ArrowLeft,
                _ if on(3) || x > 0.6 => ArrowRight,
                _ => return None,
            })
        });
        self.free |= now.is_none();
        if !self.free { return None; }
        self.again -= dt;
        let new = now != self.held;
        if new || self.again <= 0.0 && !matches!(now, Some(Enter | Escape)) {
            (self.held, self.again) = (now, if new { 0.4 } else { 0.08 });
            return now;
        }
        None
    }
}

/// Waits for something to be pressed that was not before.
pub struct Wait {
    before: Input,
}

impl Wait {
    pub fn new(now: &Input) -> Wait {
        Wait { before: now.clone() }
    }

    pub fn heard(&mut self, now: &Input) -> Option<Binding> {
        let got = Binding::pressed(&self.before, now);
        self.before.keys.retain(|k| now.keys.contains(k));
        for (was, is) in self.before.pads.iter_mut().zip(&now.pads) {
            was.buttons &= is.buttons;
            for (w, i) in was.axes.iter_mut().zip(is.axes) {
                if i.abs() < w.abs() {
                    *w = i;
                }
            }
        }
        got
    }
}

#[cfg(test)]
#[path = "tests/hands.rs"]
mod tests;
