//! What is pressed, and the lines of the config that say what it does: `(k)XInputGamepad0 button 8`,
//! `(0.062500,0.937500)XInputGamepad0 axis 5` or `(k)pause`.
use std::collections::HashSet;
use std::fmt;

/// A gamepad's axes from -1 to 1 (left stick across and up, right stick across and up, left and right trigger) and its
/// buttons, a bit each in the order Windows has them.
#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub struct Pad {
    pub axes: [f64; 6],
    pub buttons: u32,
}

#[derive(Default, Clone)]
pub struct Input {
    pub pads: [Pad; 4],
    pub keys: HashSet<String>,
}

#[derive(Clone, PartialEq, Debug)]
enum By {
    Key(String),
    Button(usize, u32),
    Axis(usize, usize, f64, f64), // where it begins, and where it is all the way
    Unknown,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Binding {
    by: By,
    line: String, // as it was written
}

impl fmt::Display for Binding {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.line)
    }
}

impl Binding {
    pub fn parse(line: &str) -> Binding {
        Binding { by: Self::by(line).unwrap_or(By::Unknown), line: line.into() }
    }

    fn by(line: &str) -> Option<By> {
        let (how, what) = line.strip_prefix('(')?.split_once(')')?;
        let pad = |s: &str| s.strip_prefix("XInputGamepad")?.parse::<usize>().ok().filter(|&p| p < 4);
        if how == "k" {
            if let Some((p, b)) = what.split_once(" button ") {
                return Some(By::Button(pad(p)?, b.trim().parse().ok().filter(|&b| b < 32)?));
            }
            return (!what.is_empty()).then(|| By::Key(what.to_lowercase()));
        }
        let (from, to) = how.split_once(',')?;
        let (from, to): (f64, f64) = (from.trim().parse().ok()?, to.trim().parse().ok()?);
        let (p, a) = what.split_once(" axis ")?;
        (from != to).then_some(By::Axis(pad(p)?, a.trim().parse().ok().filter(|&a| a < 6)?, from, to))
    }

    /// From 0, not pressed, to 1.
    pub fn read(&self, i: &Input) -> f64 {
        match &self.by {
            By::Key(k) => i.keys.contains(k) as u8 as f64,
            By::Button(p, b) => (i.pads[*p].buttons >> b & 1) as f64,
            By::Axis(p, a, from, to) => ((i.pads[*p].axes[*a] - from) / (to - from)).clamp(0.0, 1.0),
            By::Unknown => 0.0,
        }
    }

    /// What has been pressed since: an axis moved well away from where it rested, a button or a key.
    pub fn pressed(before: &Input, now: &Input) -> Option<Binding> {
        for (p, (was, is)) in before.pads.iter().zip(&now.pads).enumerate() {
            let new = is.buttons & !was.buttons;
            if new != 0 {
                return Some(Self::parse(&format!("(k)XInputGamepad{p} button {}", new.trailing_zeros())));
            }
            if let Some(a) = (0..6).find(|&a| (is.axes[a] - was.axes[a]).abs() > 0.6 && is.axes[a].abs() > 0.6) {
                let s = is.axes[a].signum();
                return Some(Self::parse(&format!("({:.6},{:.6})XInputGamepad{p} axis {a}", s * 0.0625, s * 0.9375)));
            }
        }
        now.keys.difference(&before.keys).min().map(|k| Self::parse(&format!("(k){k}")))
    }

    /// What to call it in a menu.
    pub fn plain(&self) -> String {
        const BUTTONS: [&str; 16] = ["D-pad up", "D-pad down", "D-pad left", "D-pad right", "Start", "Back", "Left stick press", "Right stick press", "LB", "RB", "", "", "A", "B", "X", "Y"];
        const AXES: [[&str; 2]; 6] = [["Left stick left", "Left stick right"], ["Left stick down", "Left stick up"], ["Right stick left", "Right stick right"],
            ["Right stick down", "Right stick up"], ["", "Left trigger"], ["", "Right trigger"]];
        let other = |p: usize| if p > 0 { format!(" (pad {})", p + 1) } else { String::new() };
        match &self.by {
            By::Key(k) => format!("{} key", k.chars().next().into_iter().flat_map(char::to_uppercase).chain(k.chars().skip(1)).collect::<String>()),
            By::Button(p, b) => match BUTTONS.get(*b as usize).filter(|n| !n.is_empty()) {
                Some(n) => format!("{n}{}", other(*p)),
                None => format!("Button {b}{}", other(*p)),
            },
            By::Axis(p, a, from, to) => format!("{}{}", AXES[*a][(to > from) as usize], other(*p)),
            By::Unknown if self.line.is_empty() => "Not set".into(),
            By::Unknown => self.line.clone(),
        }
    }
}

#[cfg(test)]
#[path = "tests/bind.rs"]
mod tests;
