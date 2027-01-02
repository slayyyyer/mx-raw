//! Recorded rides, `.mxdemo`: a few lines about the rider, then 32 times a second where the bike was and what it did.
use glam::{DQuat, DVec3};
#[cfg(test)]
use rayon::prelude::*;

pub const TICKS: f64 = 128.0; // a second
const SIZE: usize = 43; // bytes in a record
pub const LOCK: f64 = std::f64::consts::FRAC_PI_4; // how far the bars turn: at low speed the front wheel points this way

#[derive(Clone, Copy)]
pub struct Record([u8; SIZE]);

/// The bike at one moment. Lengths are in feet, angles in radians, and wheels turn forwards from 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub time: f64,
    pub at: DVec3,       // up from the lowest place of the track
    pub turn: DQuat,
    pub bars: f64,       // to the left
    pub fork: f64,       // how far pressed in, 0 to 1
    pub shock: f64,
    pub rider: DVec3,    // from the bike, along the axes of the track
    pub front: f64,
    pub rear: f64,
    pub throttle: f64,
    pub foot: bool,
    pub gear: Option<usize>, // from 0; none between two
    pub rpm: f64,
}

/// Some records in a row, and the few bytes around them that say nothing about the ride.
#[derive(Clone)]
struct Block {
    count: usize,
    before: [u8; 2],
    between: Vec<u8>, // one after each record but the last
    after: Vec<u8>,   // four, or none at the end of the file
}

#[derive(Clone)]
pub struct Demo {
    head: Vec<u8>,
    blocks: Vec<Block>,
    tail: Vec<u8>,
    pub records: Vec<Record>,
}

/// Feet for each step of a recorded place, on ground `world` feet across.
fn part(world: f64) -> f64 {
    world / 1638.4 / 10240.0
}

impl Record {
    fn u16(&self, i: usize) -> f64 {
        u16::from_le_bytes([self.0[i], self.0[i + 1]]) as f64
    }

    pub fn tick(&self) -> u32 {
        u32::from_le_bytes(self.0[..4].try_into().unwrap())
    }

    pub fn state(&self, world: f64) -> State {
        let r = &self.0;
        let place = |i: usize| (r[i] as f64 + 256.0 * r[i + 1] as f64 + 65536.0 * r[i + 2] as f64) * part(world);
        let share = |i: usize| self.u16(i) - 32768.0;
        State {
            time: self.tick() as f64 / TICKS,
            at: DVec3::new(place(4), place(7), place(10)),
            turn: DQuat::from_xyzw(share(15), share(17), share(19), share(13)).normalize(),
            bars: (r[21] as f64 - 127.5) / 127.5 * LOCK,
            // seven bits each; the lowest one is always set for the shock, and marks something else for the fork
            fork: 1.0 - (r[23] >> 1) as f64 / 127.0,
            shock: 1.0 - (r[22] >> 1) as f64 / 127.0,
            rider: DVec3::new(share(24), share(26), share(28)) / 2048.0,
            front: r[38] as f64 / 256.0,
            rear: r[39] as f64 / 256.0,
            throttle: (r[40] >> 4) as f64 / 15.0,
            foot: r[40] & 8 != 0,
            gear: Some((r[40] & 7) as usize).filter(|&g| g < 7),
            rpm: self.u16(41) / 2.0,
        }
    }

    pub fn of(s: &State, world: f64) -> Record {
        let mut r = [0u8; SIZE];
        r[..4].copy_from_slice(&((s.time * TICKS).round() as u32).to_le_bytes());
        let out = |v: f64| (((1.0 - v) * 127.0).round().clamp(0.0, 127.0) as u8) << 1;
        for (i, v) in s.at.to_array().into_iter().enumerate() {
            let k = (v / part(world)).round().clamp(0.0, 16777215.0) as u32;
            r[4 + 3 * i..7 + 3 * i].copy_from_slice(&k.to_le_bytes()[..3]);
        }
        let q = s.turn.normalize();
        for (i, v) in [q.w, q.x, q.y, q.z].into_iter().enumerate() {
            let b = ((v * 32767.0).round() + 32768.0).clamp(0.0, 65535.0) as u16;
            r[13 + 2 * i..15 + 2 * i].copy_from_slice(&b.to_le_bytes());
            r[30 + 2 * i..32 + 2 * i].copy_from_slice(&b.to_le_bytes());
        }
        r[21] = (s.bars / LOCK * 127.5 + 127.5).round().clamp(0.0, 255.0) as u8;
        (r[22], r[23]) = (out(s.shock) | 1, out(s.fork));
        for (i, v) in s.rider.to_array().into_iter().enumerate() {
            r[24 + 2 * i..26 + 2 * i].copy_from_slice(&(((v * 2048.0).round() + 32768.0).clamp(0.0, 65535.0) as u16).to_le_bytes());
        }
        let round = |v: f64| ((v.rem_euclid(1.0) * 256.0).round() as u32 % 256) as u8;
        (r[38], r[39]) = (round(s.front), round(s.rear));
        r[40] = ((s.throttle * 15.0).round().clamp(0.0, 15.0) as u8) << 4 | (s.foot as u8) << 3 | s.gear.unwrap_or(7).min(7) as u8;
        r[41..43].copy_from_slice(&((s.rpm * 2.0).round().clamp(0.0, 65535.0) as u16).to_le_bytes());
        Record(r)
    }
}

impl State {
    /// Part of the way to another moment.
    pub fn toward(&self, to: &State, part: f64) -> State {
        let mix = |a: f64, b: f64| a + (b - a) * part;
        let on = |a: f64, b: f64| a + ((b - a + 0.5).rem_euclid(1.0) - 0.5) * part;
        State {
            time: mix(self.time, to.time), at: self.at.lerp(to.at, part), turn: self.turn.slerp(to.turn, part), rider: self.rider.lerp(to.rider, part),
            bars: mix(self.bars, to.bars), fork: mix(self.fork, to.fork), shock: mix(self.shock, to.shock),
            front: on(self.front, to.front), rear: on(self.rear, to.rear), throttle: mix(self.throttle, to.throttle), rpm: mix(self.rpm, to.rpm),
            foot: self.foot, gear: self.gear,
        }
    }
}

impl Demo {
    /// Reads the newer race format, returning one ordinary lap demo per rider.
    pub fn read_riders(data: &[u8]) -> Option<Vec<Demo>> {
        fn line<'a>(data: &'a [u8], at: &mut usize) -> Option<&'a str> {
            let rest = data.get(*at..)?;
            let end = rest.iter().position(|&b| b == b'\n')?;
            let raw = &rest[..end];
            *at += end + 1;
            std::str::from_utf8(raw.strip_suffix(b"\r").unwrap_or(raw)).ok()
        }

        let mut at = 0;
        let mut header = line(data, &mut at)?.split_whitespace();
        if header.next()? != "MX06" { return None }
        let count = header.next()?.parse::<usize>().ok()?;
        if count == 0 || count > 255 { return None }
        for _ in 0..3 { header.next()?.parse::<u32>().ok()?; }
        let track = line(data, &mut at)?.to_string();
        let mut riders = Vec::with_capacity(count);
        for _ in 0..count {
            let (bike, number, name) = (line(data, &mut at)?.to_string(), line(data, &mut at)?.to_string(), line(data, &mut at)?.to_string());
            line(data, &mut at)?; // blank line after each rider
            riders.push((bike, number, name));
        }

        const STATE_SIZE: usize = SIZE + 1; // rider slot, then one ordinary record
        let mut records = vec![Vec::<(u32, Record)>::new(); count];
        let mut prev_size = 0u32;
        while at + 9 <= data.len() {
            let size = u32::from_le_bytes(data[at..at + 4].try_into().ok()?) ^ prev_size;
            let end = at.checked_add(9)?.checked_add(size as usize)?;
            if end > data.len() { break }
            let kind = data[at + 8];
            let payload = &data[at + 9..end];
            if kind == 1 {
                for state in payload.chunks_exact(STATE_SIZE) {
                    let slot = state[0] as usize;
                    if slot < count {
                        let record = Record(state[1..].try_into().ok()?);
                        records[slot].push((record.tick(), record));
                    }
                }
                if payload.len() % STATE_SIZE != 0 { return None }
            }
            prev_size = size;
            at = end;
        }

        let mut demos = Vec::new();
        for ((skin, number, name), mut states) in riders.into_iter().zip(records) {
            if states.is_empty() { continue }
            states.sort_by_key(|(tick, _)| *tick);
            states.dedup_by_key(|(tick, _)| *tick);
            let mut parts = skin.split('|');
            let bike = parts.next()?.trim();
            let worn: [String; 4] = std::array::from_fn(|_| parts.next().unwrap_or("").trim().to_string());
            let records = states.into_iter().map(|(_, record)| record).collect();
            let mut demo = Demo::new(bike, records);
            demo.sign(&track, &worn, number.parse().unwrap_or_default(), &name);
            demos.push(demo);
        }
        (!demos.is_empty()).then_some(demos)
    }

    pub fn read(data: &[u8]) -> Option<Demo> {
        if !data.starts_with(b"MX0") {
            return None;
        }
        let mut at = 0;
        for _ in 0..5 {
            at += data[at..].iter().position(|&b| b == b'\n')? + 1;
        }
        if *data.get(at)? != b'\n' {
            return None;
        }
        at += 5; // and a number that goes with the first block
        let (head, mut blocks, mut records) = (data[..at].to_vec(), Vec::new(), Vec::<Record>::new());
        while at + 6 + SIZE <= data.len() {
            let (end, mut to) = (u32::from_le_bytes(data[at..at + 4].try_into().unwrap()), at + 6);
            let (mut some, mut between) = (Vec::new(), Vec::new());
            while let Some(b) = data.get(to..to + SIZE) {
                let r = Record(b.try_into().unwrap());
                if r.tick() > end || end - r.tick() > 4096 {
                    break;
                }
                some.push(r);
                to += SIZE;
                if r.tick() == end {
                    break;
                }
                between.extend(data.get(to));
                to += 1;
            }
            if some.last().is_none_or(|r| r.tick() != end) {
                break; // cut off here; what came before is whole
            }
            let after = data[to..(to + 4).min(data.len())].to_vec();
            blocks.push(Block { count: some.len(), before: [data[at + 4], data[at + 5]], between, after });
            at = (to + 4).min(data.len());
            records.append(&mut some);
        }
        (!records.is_empty()).then(|| Demo { head, blocks, tail: data[at..].to_vec(), records })
    }

    pub fn write(&self) -> Vec<u8> {
        let (mut out, mut at) = (self.head.clone(), 0);
        for b in &self.blocks {
            let some = &self.records[at..at + b.count];
            at += b.count;
            out.extend(some[b.count - 1].tick().to_le_bytes());
            out.extend(b.before);
            for (i, r) in some.iter().enumerate() {
                out.extend(r.0);
                out.extend(b.between.get(i));
            }
            out.extend(&b.after);
        }
        out.extend(&self.tail);
        out
    }

    /// A ride made here, in blocks as long as the simulator's.
    pub fn new(bike: &str, records: Vec<Record>) -> Demo {
        let last = records.len().div_ceil(4);
        let blocks = records.chunks(4).enumerate().map(|(i, c)| Block { count: c.len(), before: [1, 0], between: vec![0; c.len() - 1], after: vec![0; if i + 1 < last { 4 } else { 0 }] }).collect();
        let mut d = Demo { head: vec![], blocks, tail: vec![], records };
        d.head = d.first(&["", bike, "0", ""]);
        d
    }

    /// The lines it begins with, and the bytes of the first block.
    fn first(&self, lines: &[&str; 4]) -> Vec<u8> {
        let plain = |s: &str| s.chars().filter(|c| (' '..='~').contains(c)).collect::<String>();
        let mut head = format!("MX06 1 0 1000 1666\n{}\n\n", lines.map(plain).join("\n")).into_bytes();
        head.extend(((SIZE as u32 + 1) * self.records.len().min(4) as u32).to_le_bytes());
        head
    }

    /// Writes down where it was ridden and by whom: what the rider, bike, wheels and helmet looked like, and the number.
    pub fn sign(&mut self, track: &str, worn: &[String; 4], number: u32, name: &str) {
        let bike = format!("{}|{}", self.bike(), worn.join("|"));
        self.head = self.first(&[track, &bike, &number.to_string(), name]);
    }

    /// The bike it was ridden on, without the names of its pictures.
    pub fn bike(&self) -> &str {
        let line = self.head.split(|&b| b == b'\n').nth(2).unwrap_or_default();
        std::str::from_utf8(line).unwrap_or("").split('|').next().unwrap_or("").trim()
    }

    /// The track it was ridden on.
    pub fn track(&self) -> &str {
        let line = self.head.split(|&b| b == b'\n').nth(1).unwrap_or_default();
        std::str::from_utf8(line).unwrap_or("").trim()
    }

    /// Where it was at a time from its own start, if it was still going.
    pub fn at(&self, time: f64, world: f64) -> Option<State> {
        let from = self.records.first()?.tick() as f64;
        let tick = from + time * TICKS;
        let k = self.records.partition_point(|r| r.tick() as f64 <= tick);
        let (a, b) = (self.records.get(k.checked_sub(1)?)?, self.records.get(k)?);
        let (ta, tb) = (a.tick() as f64, b.tick() as f64);
        Some(a.state(world).toward(&b.state(world), (tick - ta) / (tb - ta).max(1.0)))
    }

    pub fn length(&self) -> f64 {
        let t = |r: Option<&Record>| r.map_or(0.0, |r| r.tick() as f64);
        (t(self.records.last()) - t(self.records.first())) / TICKS
    }
}

#[cfg(test)]
#[path = "tests/demo.rs"]
mod tests;
