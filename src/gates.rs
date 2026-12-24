//! A track's `timing_gates`: the starting gate, the checkpoints and the order they are ridden in.
use glam::DVec2;

#[derive(Clone, Default)]
pub struct Gates {
    pub start: Vec<(DVec2, f64)>, // where a rider starts, and which way
    pub posts: Vec<(DVec2, DVec2)>, // from one post of a checkpoint to the other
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
                "checkpoints" if n.len() >= 7 => g.posts.push((DVec2::new(n[1], n[3]), DVec2::new(n[4], n[6]))),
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

    /// How far through a step from one place to another a checkpoint was ridden through.
    pub fn passed(&self, k: usize, from: DVec2, to: DVec2) -> Option<f64> {
        let ((p, d), v) = (self.posts[k], to - from);
        let deep = v.perp_dot(d);
        if deep.abs() < 1e-12 {
            return None;
        }
        let (t, u) = ((p - from).perp_dot(d) / deep, (p - from).perp_dot(v) / deep);
        ((0.0..1.0).contains(&t) && (0.0..=1.0).contains(&u)).then_some(t)
    }

    /// The middle of a checkpoint.
    pub fn middle(&self, k: usize) -> DVec2 {
        self.posts[k].0 + self.posts[k].1 / 2.0
    }
}

/// A finished lap. The first, from the starting gate, has no time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lap {
    pub number: usize,
    pub time: Option<f64>,
}

#[derive(Clone, Debug)]
pub struct Laps {
    pub next: usize, // checkpoint of the order it is waiting for
    pub done: usize, // laps
    pub since: Option<f64>, // when this lap began
    pub best: Option<f64>,
    pub last: Option<f64>,
}

impl Laps {
    pub fn new(_: &Gates) -> Laps {
        Laps { next: 0, done: 0, since: None, best: None, last: None }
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

    /// A step of `long` seconds that began at `time`. Says when it finished a lap.
    pub fn step(&mut self, g: &Gates, from: DVec2, to: DVec2, time: f64, long: f64) -> Option<Lap> {
        let part = g.passed(self.toward(g)?, from, to)?;
        self.next += 1;
        if self.next < self.order(g).len() {
            return None;
        }
        let now = time + part * long;
        let took = self.since.map(|s| now - s);
        self.done += 1;
        (self.next, self.since) = (0, Some(now));
        if let Some(t) = took {
            self.last = Some(t);
            self.best = Some(self.best.map_or(t, |b| b.min(t)));
        }
        Some(Lap { number: self.done, time: took })
    }

    /// Whether it rode through one of the next checkpoints without the one before it.
    pub fn missed(&self, g: &Gates, from: DVec2, to: DVec2) -> bool {
        let o = self.order(g);
        o.iter().skip(self.next + 1).take(3).any(|&k| g.passed(k, from, to).is_some())
    }
}

#[cfg(test)]
#[path = "tests/gates.rs"]
mod tests;
