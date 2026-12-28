//! A track's `timing_gates`: the starting gate, the checkpoints and the order they are ridden in.
use glam::DVec2;

#[derive(Clone, Default)]
pub struct Gates {
    pub start: Vec<(DVec2, f64)>, // where a rider starts, and which way
    pub posts: Vec<(DVec2, DVec2)>, // the left post of a checkpoint, and the way from it to the right one
    pub first: Vec<usize>,
    pub lap: Vec<usize>, // the last is the finish
}

fn numbers(l: &str) -> Vec<f64> {
    l.split(|c: char| c.is_whitespace() || c == '[' || c == ']').filter(|w| !w.is_empty()).map_while(|w| w.parse().ok()).filter(|v: &f64| v.is_finite()).collect()
}

impl Gates {
    pub fn read(text: &str) -> Gates {
        let (mut g, mut part) = (Gates::default(), "");
        for line in text.lines() {
            let l = line.trim();
            if let Some(name) = ["startinggate", "checkpoints", "firstlap", "normallap"].into_iter().find(|n| l.starts_with(n)) {
                part = name;
                continue;
            }
            let n = numbers(l);
            match part {
                "startinggate" if n.len() >= 4 => g.start.push((DVec2::new(n[0], n[2]), n[3])),
                // how far it reaches to either side, its middle, and the way to ride through it
                "checkpoints" if n.len() >= 7 => {
                    let right = DVec2::new(n[4], n[6]).normalize_or_zero().perp() * n[0];
                    g.posts.push((DVec2::new(n[1], n[3]) - right, right * 2.0));
                }
                // some have a hundred thousand added, a mark for something else
                "firstlap" => g.first.extend(n.iter().map(|&v| v as usize % 100_000)),
                "normallap" => g.lap.extend(n.iter().map(|&v| v as usize % 100_000)),
                _ => {}
            }
        }
        let all = g.posts.len();
        if g.first.iter().chain(&g.lap).any(|&k| k >= all) {
            (g.first, g.lap) = (vec![], vec![]);
        }
        if g.first.is_empty() {
            g.first = g.lap.clone();
        }
        g
    }

    /// How far through a step from one place to another a checkpoint was ridden through, the way it is meant to be.
    pub fn passed(&self, k: usize, from: DVec2, to: DVec2) -> Option<f64> {
        let ((p, d), v) = (self.posts[k], to - from);
        let deep = v.perp_dot(d);
        if deep < 1e-12 {
            return None;
        }
        let (t, u) = ((p - from).perp_dot(d) / deep, (p - from).perp_dot(v) / deep);
        ((0.0..1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
    }

    /// The way to ride through it.
    pub fn way(&self, k: usize) -> DVec2 {
        -self.posts[k].1.perp().normalize_or_zero()
    }

    /// The middle of a checkpoint.
    pub fn middle(&self, k: usize) -> DVec2 {
        self.posts[k].0 + self.posts[k].1 / 2.0
    }
}

/// Missing one checkpoint in a lap is let go. From the second on each costs time, and with the fifth the lap is lost.
pub const LOST: usize = 5;
const COSTS: f64 = 5.0; // seconds for each after the first: nothing says how many it is in the simulator

/// A finished lap. The first, from the starting gate, has no time, and neither has one that was lost.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lap {
    pub number: usize,
    pub time: Option<f64>, // with what the missed checkpoints cost
    pub missed: usize,
}

/// Seconds that so many missed checkpoints cost.
pub fn costs(missed: usize) -> f64 {
    COSTS * missed.saturating_sub(1) as f64
}

#[derive(Clone, Debug)]
pub struct Laps {
    pub next: usize, // checkpoint of the order it is waiting for
    pub done: usize, // laps
    pub missed: usize, // checkpoints in this one
    pub stray: Option<usize>, // one far ahead that it rode through
    pub since: Option<f64>, // when this lap began
    pub best: Option<f64>,
    pub last: Option<f64>,
}

impl Laps {
    pub fn new(_: &Gates) -> Laps {
        Laps { next: 0, done: 0, missed: 0, stray: None, since: None, best: None, last: None }
    }

    fn order<'a>(&self, g: &'a Gates) -> &'a [usize] {
        if self.done == 0 { &g.first } else { &g.lap }
    }

    /// Where to ride next.
    pub fn toward(&self, g: &Gates) -> Option<usize> {
        self.order(g).get(self.next).copied()
    }

    /// The checkpoint last ridden through.
    pub fn behind(&self, g: &Gates) -> Option<usize> {
        if self.next > 0 { self.order(g).get(self.next - 1).copied() } else if self.done > 0 { g.lap.last().copied() } else { None }
    }

    /// A step of `long` seconds that began at `time`. Says when it finished a lap. One that rides through a later checkpoint
    /// than the next has missed those between.
    pub fn step(&mut self, g: &Gates, from: DVec2, to: DVec2, time: f64, long: f64) -> Option<Lap> {
        let o = self.order(g);
        let (at, part) = (self.next..o.len()).find_map(|k| Some((k, g.passed(o[k], from, to)?)))?;
        // the finish is just behind when a lap begins, and other parts of it are close by: one further on counts with the one after it
        let near = at - self.next <= LOST.min((o.len() - 1) / 2);
        let before = std::mem::replace(&mut self.stray, (!near).then_some(at));
        let follows = !near && before.is_some_and(|b| b + 1 == at);
        if !near && !follows {
            return None;
        }
        self.missed += at - self.next - follows as usize;
        (self.next, self.stray) = (at + 1, None);
        if self.next < o.len() {
            return None;
        }
        let now = time + part * long;
        let missed = std::mem::take(&mut self.missed);
        let took = self.since.filter(|_| missed < LOST).map(|s| now - s + costs(missed));
        self.done += 1;
        (self.next, self.since) = (0, Some(now));
        if let Some(t) = took {
            self.last = Some(t);
            self.best = Some(self.best.map_or(t, |b| b.min(t)));
        }
        Some(Lap { number: self.done, time: took, missed })
    }
}

#[cfg(test)]
#[path = "tests/gates.rs"]
mod tests;
