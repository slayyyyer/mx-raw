//! A recorded lap ridden along with you.
use glam::{DVec2, DVec3};

use crate::bike::Bike;
use crate::config::Config;
use crate::demo::{Demo, State};
use crate::dirt::Ground;
use crate::gates::Gates;
use crate::setup::Setup;
use crate::solve::N;

pub struct Ghost {
    demo: Demo,
    world: f64,
    up: f64,   // what its heights lack to those of the ground
    lead: f64, // seconds from the finish to its first record
    pub time: f64, // of the whole lap
    pub splits: Vec<Option<f64>>, // seconds from the finish to each checkpoint but the last, which is the finish again; none for one it missed
}

fn flat(p: DVec3) -> DVec2 {
    DVec2::new(p.x, p.z)
}

impl Ghost {
    /// `lowest` is the height its own are counted from.
    pub fn new(demo: Demo, g: &Ground, gates: &Gates, lowest: f64, world: f64) -> Option<Ghost> {
        let all: Vec<State> = demo.records.iter().map(|r| r.state(world)).collect();
        let [first, second, ..] = all[..] else { return None };
        let [.., before, last] = all[..] else { return None };
        // it is kept from just past the finish to just before it: carry it on to there at the speed it had
        let go = |a: &State, b: &State| flat(b.at - a.at) / (b.time - a.time).max(1e-3);
        let finish = gates.lap.last();
        let lead = finish.and_then(|&k| { let v = go(&first, &second); gates.passed(k, flat(first.at) - v * 0.5, flat(first.at)) }).map_or(0.0, |u| (1.0 - u) * 0.5);
        let tail = finish.and_then(|&k| { let v = go(&before, &last); gates.passed(k, flat(last.at), flat(last.at) + v * 0.5) }).map_or(0.0, |u| u * 0.5);

        // where both wheels carry weight they are on the ground, whatever that was called when the lap was ridden
        let mut b = Bike::new("crf450", Setup::of(&Config::default()));
        let usual = b.body.sinks(300.0); // pounds, as each of them carries on the average
        let mut off: Vec<f64> = all.iter().step_by((all.len() / 400).max(1)).filter(|s| s.fork > 0.1 && s.shock > 0.1).filter_map(|s| {
            b.take(&State { at: s.at + DVec3::Y * lowest, ..*s }, DVec3::ZERO, DVec3::ZERO, [0.0; N - 6]);
            let [f, r] = b.deep(g);
            ((f - r).abs() < 0.5).then_some((f + r) / 2.0 - usual)
        }).filter(|o| o.abs() < 4.0).collect();
        off.sort_by(f64::total_cmp);
        let up = lowest + if off.len() < 5 { 0.0 } else { off[off.len() / 2] };

        let (mut splits, mut from) = (Vec::new(), 0);
        for &k in gates.lap.split_last().map_or(&[][..], |l| l.1) {
            let Some((i, u)) = (from..all.len() - 1).find_map(|i| Some((i, gates.passed(k, flat(all[i].at), flat(all[i + 1].at))?))) else { splits.push(None); continue };
            splits.push(Some(lead + all[i].time + (all[i + 1].time - all[i].time) * u - first.time));
            from = i;
        }
        Some(Ghost { time: lead + demo.length() + tail, demo, world, up, lead, splits })
    }

    /// Where it was so many seconds past the finish, if it was still riding.
    pub fn at(&self, time: f64) -> Option<State> {
        let mut s = self.demo.at((time - self.lead).max(0.0), self.world)?;
        s.at.y += self.up;
        Some(s)
    }

    /// Every recorded moment, on this ground.
    pub fn all(&self) -> Vec<State> {
        self.demo.records.iter().map(|r| { let s = r.state(self.world); State { at: s.at + DVec3::Y * self.up, ..s } }).collect()
    }

    pub fn bike(&self) -> &str {
        self.demo.bike()
    }

    /// Feet a second.
    pub fn speed(&self, time: f64) -> f64 {
        let (a, b) = (self.at(time - 0.05), self.at(time + 0.05));
        a.zip(b).map_or(0.0, |(a, b)| a.at.distance(b.at) / (b.time - a.time).max(0.02))
    }
}

#[cfg(test)]
#[path = "tests/ghost.rs"]
mod tests;
