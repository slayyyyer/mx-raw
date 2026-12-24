//! What the rider's hands do: keys and gamepads by the names the config has for them, and what each is for.
use std::collections::HashMap;
use std::time::{Duration, Instant};

use windows::Win32::UI::Input::XboxController::*;
use winit::keyboard::{Key, KeyCode};

use crate::bike::Controls;
use crate::bind::{Binding, Input, Pad};
use crate::config::{Config, Kind, KEYS};

/// A key's name in the config.
pub fn name(code: KeyCode, key: &Key) -> Option<String> {
    use KeyCode::*;
    let digit = |n: usize| ["[0]", "[1]", "[2]", "[3]", "[4]", "[5]", "[6]", "[7]", "[8]", "[9]"][n];
    Some(match code {
        Numpad0 => digit(0), Numpad1 => digit(1), Numpad2 => digit(2), Numpad3 => digit(3), Numpad4 => digit(4),
        Numpad5 => digit(5), Numpad6 => digit(6), Numpad7 => digit(7), Numpad8 => digit(8), Numpad9 => digit(9),
        NumpadDecimal => "[.]", NumpadDivide => "[/]", NumpadMultiply => "[*]", NumpadSubtract => "[-]", NumpadAdd => "[+]", NumpadEnter => "enter",
        ShiftLeft => "left shift", ShiftRight => "right shift", ControlLeft => "left ctrl", ControlRight => "right ctrl", AltLeft => "left alt", AltRight => "right alt",
        SuperLeft => "left super", SuperRight => "right super", ContextMenu => "menu",
        ArrowUp => "up", ArrowDown => "down", ArrowLeft => "left", ArrowRight => "right", Space => "space", Enter => "return", Escape => "escape", Tab => "tab", Backspace => "backspace",
        Insert => "insert", Delete => "delete", Home => "home", End => "end", PageUp => "page up", PageDown => "page down", Pause => "pause", CapsLock => "caps lock",
        NumLock => "numlock", ScrollLock => "scroll lock", PrintScreen => "print screen",
        F1 => "f1", F2 => "f2", F3 => "f3", F4 => "f4", F5 => "f5", F6 => "f6", F7 => "f7", F8 => "f8", F9 => "f9", F10 => "f10", F11 => "f11", F12 => "f12", F13 => "f13", F14 => "f14", F15 => "f15",
        _ => match key {
            Key::Character(c) => return Some(c.to_lowercase()),
            _ => return None,
        },
    }.into())
}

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

pub struct Hands {
    does: HashMap<&'static str, Binding>,
    down: HashMap<&'static str, bool>, // what was pressed when last asked
}

impl Hands {
    pub fn new(c: &Config) -> Hands {
        Hands { does: KEYS.iter().filter(|k| k.kind == Kind::Control).map(|k| (k.name, Binding::parse(c.text(k.name)))).collect(), down: HashMap::new() }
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

    pub fn controls(&mut self, i: &Input) -> Controls {
        let l = |k: &str| self.level(k, i);
        let (steer, lean) = (l("right_key") - l("left_key"), l("lean_backward_key") - l("lean_forward_key"));
        Controls {
            throttle: l("throttle_key"), front: l("front_brake_key"), rear: l("rear_brake_key"), clutch: l("clutch_key"), steer, lean, foot: l("dab_key") >= 0.5, back: l("back_up_key") >= 0.5,
            up: self.pressed("upshift_key", i), down: self.pressed("downshift_key", i),
        }
    }
}

/// Makes arrow keys, Enter and Escape of a gamepad's cross or left stick, A and B.
#[derive(Default)]
pub struct Thumb {
    held: Option<egui::Key>,
    again: f64, // seconds until an arrow held down counts again
}

impl Thumb {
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
