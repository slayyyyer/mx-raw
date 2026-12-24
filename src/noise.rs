//! What an engine sounds like: a `.braap` names a `.soundtable`, which has a loop of recorded sound, `.sw`, for some
//! engine speeds and throttles. Each loop holds whole cycles of two turns, so all of them can be played in step.
use crate::files::Files;

type Find<'a> = &'a dyn Fn(&str) -> Option<Vec<u8>>;

pub struct Cell {
    pub order: Vec<usize>, // its cycles, if not one after another
    pub cycles: usize,
    wave: Vec<i16>,
}

pub struct Table {
    pub rpms: Vec<f64>,
    pub throttles: Vec<f64>,
    pub cells: Vec<Cell>, // for each speed, one for each throttle
}

/// Between which two of some numbers a value lies, and how far on.
fn between(all: &[f64], v: f64) -> (usize, usize, f64) {
    let k = all.partition_point(|&a| a <= v);
    if k == 0 || k == all.len() {
        let k = k.min(all.len() - 1);
        return (k, k, 0.0);
    }
    (k - 1, k, (v - all[k - 1]) / (all[k] - all[k - 1]))
}

impl Table {
    pub fn read(data: &[u8], find: Find) -> Option<Table> {
        let text = String::from_utf8_lossy(data);
        let mut words = text.split_whitespace();
        if words.next()? != "SOUNDTABLE" {
            return None;
        }
        let (a, b): (usize, usize) = (words.next()?.parse().ok()?, words.next()?.parse().ok()?);
        if a == 0 || b == 0 || a.checked_mul(b)? > data.len() {
            return None;
        }
        let mut some = |n: usize| (0..n).map(|_| words.next()?.parse::<f64>().ok()).collect::<Option<Vec<f64>>>();
        let (rpms, throttles) = (some(a)?, some(b)?);
        let mut cells = Vec::new();
        for _ in 0..a * b {
            let mut order = Vec::new();
            loop {
                match words.next()?.parse::<i64>().ok()? {
                    -1 => break,
                    k => order.push(usize::try_from(k).ok()?),
                }
            }
            let cycles: usize = words.next()?.parse().ok().filter(|&n| n > 0)?;
            let wave: Vec<i16> = find(words.next()?.trim_start_matches('@'))?.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
            if wave.len() < cycles || order.iter().any(|&k| k >= cycles) {
                return None;
            }
            cells.push(Cell { order, cycles, wave });
        }
        Some(Table { rpms, throttles, cells })
    }

    /// What is heard so many cycles into the ride, from -1 to 1.
    pub fn sample(&self, rpm: f64, throttle: f64, cycle: f64) -> f32 {
        let ((a, b, u), (c, d, v)) = (between(&self.rpms, rpm), between(&self.throttles, throttle));
        let hear = |i: usize, j: usize| {
            let l = &self.cells[i * self.throttles.len() + j];
            let whole = cycle.floor();
            let k = if l.order.is_empty() { (whole as i64).rem_euclid(l.cycles as i64) as usize } else { l.order[(whole as i64).rem_euclid(l.order.len() as i64) as usize] };
            let at = (k as f64 + (cycle - whole)) / l.cycles as f64 * l.wave.len() as f64;
            let i = (at as usize).min(l.wave.len() - 1);
            let (p, q) = (l.wave[i] as f64, l.wave[(i + 1) % l.wave.len()] as f64);
            (p + (q - p) * (at - i as f64)) / 32768.0
        };
        let mix = |x: f64, y: &dyn Fn() -> f64, k: f64| if k > 0.0 { x + (y() - x) * k } else { x };
        let row = |i: usize| mix(hear(i, c), &|| hear(i, d), v);
        mix(row(a), &|| row(b), u) as f32
    }
}

/// An engine that is running.
pub struct Engine {
    table: Table,
    cycle: f64,
}

impl Engine {
    pub fn new(table: Table) -> Engine {
        Engine { table, cycle: 0.0 }
    }

    pub fn next(&mut self, rpm: f64, throttle: f64, rate: f64) -> f32 {
        self.cycle += rpm.max(0.0) / 120.0 / rate;
        if self.cycle > 1e6 {
            self.cycle -= 1e6; // whole cycles; the order may start anew once in hours
        }
        self.table.sample(rpm, throttle, self.cycle)
    }
}

/// The sound of an engine by the name of its `.braap`.
pub fn engine(f: &Files, name: &str) -> Option<Table> {
    let text = f.text(&format!("{name}.braap"));
    let table = text.lines().filter_map(|l| l.trim().strip_prefix("soundtable")).next()?.trim().trim_start_matches('@').to_string();
    Table::read(&f.read(&table)?, &|n| f.read(n))
}

#[cfg(test)]
#[path = "tests/noise.rs"]
mod tests;
