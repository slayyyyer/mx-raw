//! The fine dust that hangs in the air behind the wheels. It is only seen.
use glam::{DVec2, DVec3, Vec2};
use mx_raw::pose::{FRONT, REAR};
use mx_raw::ride::Ride;
use mx_raw::spray::{Dice, Speck};

use crate::soil::noise;

const SIDE: usize = 128;
const MOST: usize = 420;
const WIND: DVec3 = DVec3::new(1.9, 0.25, 1.1); // the same way as the leaves lean, feet a second

struct Puff {
    at: DVec3,
    go: DVec3,
    age: f64,
    lasts: f64,
    size: f64, // when it is gone; it begins at about a fifth of that
    thick: f64,
    turn: f64,
    tone: f64,
}

pub struct Dust {
    all: Vec<Puff>,
    owed: [f64; 2], // puffs a wheel has yet to raise
    aloft: f64,     // seconds since both wheels left the ground
    dice: Dice,
    colour: [f32; 3],
}

/// How thick a cloud is, seen from any side: white, times how solid it is.
pub fn cloud() -> (usize, Vec<u8>) {
    let px = (0..SIDE * SIDE).flat_map(|k| {
        let p = Vec2::new((k % SIDE) as f32 + 0.5, (k / SIDE) as f32 + 0.5) / SIDE as f32;
        let lumps = noise(p, 4, 5) * 0.5 + noise(p, 9, 6) * 0.3 + noise(p, 19, 7) * 0.15;
        let off = (p - 0.5).length() * 2.0 + lumps * 0.35;
        let edge = ((1.0 - (p - 0.5).length() * 2.0) * 5.0).clamp(0.0, 1.0);
        let a = (1.0 - off).clamp(0.0, 1.0).powf(1.2) * edge * (0.85 + 0.5 * lumps);
        [(a.clamp(0.0, 1.0) * 255.0) as u8; 4]
    }).collect();
    (SIDE, px)
}

/// How much dust ground of this colour gives: dark dirt is damp, and grass has next to none.
fn dry([r, g, b]: [f32; 3]) -> f64 {
    let light = (0.3 * r + 0.55 * g + 0.15 * b) as f64;
    let green = ((g - r) / g.max(0.01) + 0.03).clamp(0.0, 0.1) as f64 * 10.0;
    ((light - 0.12) / 0.3).clamp(0.12, 1.0) * (1.0 - 0.9 * green)
}

/// The colour of the dirt where the ground is painted so: under grass it is brown as well.
pub fn earth(c: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = c;
    if r > g * 1.08 { return c; }
    let light = 0.3 * r + 0.55 * g + 0.15 * b;
    [light * 1.12, light * 0.94, light * 0.72]
}

impl Dust {
    pub fn new() -> Dust {
        Dust { all: vec![], owed: [0.0; 2], aloft: 0.0, dice: Dice::new(77), colour: [0.5; 3] }
    }

    /// Time goes by while a bike rides on ground of this stored colour, from 0 to 1.
    pub fn go(&mut self, r: &Ride, part: f64, ground: [f32; 3], dt: f64) {
        for p in &mut self.all {
            p.age += dt;
            p.at += p.go * dt;
            p.go += (WIND - p.go) * (1.0 - (-dt * 2.2).exp());
        }
        self.all.retain(|p| p.age < p.lasts);
        let share = (dt * 2.0).min(1.0) as f32;
        let from = earth(ground);
        for k in 0..3 { self.colour[k] += (from[k] - self.colour[k]) * share; }
        let (b, much) = (&r.bike, dry(ground));
        let lands = b.load[0] + b.load[1] > 0.0 && self.aloft > 0.35;
        self.aloft = if b.load[0] + b.load[1] > 0.0 { 0.0 } else { self.aloft + dt };
        if r.fall.is_some() || dt <= 0.0 { return; }
        let pose = r.pose(part);
        let speed = b.go.length();
        for (w, wheel) in [FRONT, REAR].into_iter().enumerate() {
            if b.load[w] <= 0.0 { continue; }
            // the driven wheel digs, the front one only rolls
            let digs = if w == 1 { 0.7 + 0.8 * b.gas } else { 0.35 };
            self.owed[w] += dt * 60.0 * ((speed - 8.0) / 45.0).clamp(0.0, 1.2) * digs + if lands { 5.0 } else { 0.0 };
            let hub = pose.parts[wheel].translation;
            let foot = DVec3::new(hub.x, r.ground.height(hub.x, hub.z) + 0.6, hub.z);
            while self.owed[w] >= 1.0 {
                self.owed[w] -= 1.0;
                let mut any = || self.dice.roll();
                let (back, side, up, when) = (any(), any() * 2.0 - 1.0, any(), any());
                let burst = if lands { 5.0 } else { 0.0 };
                let across = DVec3::new(-b.go.z, 0.0, b.go.x).normalize_or_zero();
                self.all.push(Puff {
                    at: foot - b.go * dt * when + across * side * 0.3, go: b.go * (0.08 + 0.25 * back) + across * side * (1.6 + burst) + DVec3::Y * (0.8 + 2.4 * up),
                    age: 0.0, lasts: 1.6 + 2.8 * any(), size: 4.4 + 6.6 * any() + 0.04 * speed, thick: much * (0.3 + 0.22 * any()) * (0.7 + 0.008 * speed).min(1.2), turn: any() * 6.3, tone: 0.92 + 0.16 * any(),
                });
            }
        }
        let over = self.all.len().saturating_sub(MOST);
        self.all.drain(..over);
    }

    /// The puffs from the farthest to the closest. One about the camera is not seen, and one in front of the bike less than others.
    pub fn specks(&self, eye: DVec3, bike: DVec3) -> Vec<Speck> {

        let mut out: Vec<(f64, Speck)> = self.all.iter().map(|p| {
            let k = p.age / p.lasts;
            let off = p.at.distance(eye);
            // how squarely it is in the way
            let way = bike - eye;
            let along = ((p.at - eye).dot(way) / way.length_squared().max(1.0)).clamp(0.0, 1.0);
            let beside = (p.at - eye - way * along).length();
            let hides = (1.0 - (beside - 2.0) / 5.0).clamp(0.0, 1.0) * ((1.1 - along) / 0.2).clamp(0.0, 1.0);
            let there = (1.0 - 0.7 * hides) * p.thick * (0.3 + p.age * 16.0).min(1.0) * (1.0 - k).powf(1.6) * ((off - 2.0) / 7.0).clamp(0.0, 1.0);
            // in the air it is paler than where it came from
            let c = self.colour.map(|v| ((v as f64 * 0.72 + 0.28) * p.tone * 255.0).clamp(0.0, 255.0) as u8);
            (off, Speck { at: p.at.as_vec3().into(), size: (p.size * (0.22 + 0.78 * k.sqrt())) as f32, colour: [c[0], c[1], c[2], (there * 255.0) as u8], turn: (p.turn + p.age * 0.25) as f32 })
        }).filter(|s| s.1.colour[3] > 0).collect();
        out.sort_by(|a, b| b.0.total_cmp(&a.0));
        out.into_iter().map(|s| s.1).collect()
    }
}

/// How dirty bike and rider are after so many feet of such ground, from 0 to 1: soon half, and the rest bit by bit over a whole race.
pub fn soiled(was: f64, feet: f64) -> f64 {
    let steps = (feet / 50.0).ceil().max(1.0);
    (0..steps as usize).fold(was, |d, _| d + feet / steps * ((0.52 - d).max(0.0) / 2400.0 + (0.95 - d).max(0.0) / 17000.0))
}

/// The stored colour of a map's picture, four bytes a pixel, at a place.
pub fn colour(map: &[u8], side: usize, world: f64, at: DVec2) -> Option<[f32; 3]> {
    let p = (at / world * side as f64).floor().as_ivec2();
    if p.min_element() < 0 || p.max_element() >= side as i32 { return None; }
    let k = (p.y as usize * side + p.x as usize) * 4;
    map.get(k..k + 3).map(|c| [c[0], c[1], c[2]].map(|v| v as f32 / 255.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_dirt_gives_more_dust_than_damp_dirt_or_grass() {
        let (sand, loam, grass) = (dry([0.75, 0.62, 0.48]), dry([0.25, 0.18, 0.12]), dry([0.45, 0.55, 0.2]));
        assert!(sand > 0.9 && loam < 0.5 && grass < 0.2, "{sand} {loam} {grass}");
    }

    #[test]
    fn dust_does_not_hide_the_bike() {
        let puff = |x: f64| Puff { at: DVec3::new(x, 4.0, 8.0), go: DVec3::ZERO, age: 0.5, lasts: 3.0, size: 6.0, thick: 0.4, turn: 0.0, tone: 1.0 };
        let thick = |x: f64| Dust { all: vec![puff(x)], ..Dust::new() }.specks(DVec3::new(0.0, 5.0, 16.0), DVec3::new(0.0, 3.0, 0.0)).first().map_or(0, |s| s.colour[3]);
        assert!(thick(0.0) * 2 < thick(9.0), "in the way it is thinner: {} and {}", thick(0.0), thick(9.0));
    }

    #[test]
    fn dirt_from_under_grass_is_brown() {
        for grass in [[0.45, 0.55, 0.2], [0.2, 0.3, 0.1], [0.5, 0.52, 0.3]] {
            let [r, g, b] = earth(grass);
            assert!(r > g * 1.1 && g > b, "{grass:?} gives {r} {g} {b}");
        }
        assert_eq!(earth([0.6, 0.45, 0.3]), [0.6, 0.45, 0.3], "dirt stays what it is");
        assert_eq!(earth([0.7, 0.62, 0.5]), [0.7, 0.62, 0.5], "and so does sand");
    }

    #[test]
    fn dirt_builds_up_over_a_lap_and_stays_below_all() {
        let lap = soiled(0.0, 3500.0);
        assert!((0.4..0.6).contains(&lap), "{lap}");
        assert!((0..100).fold(0.0, |d, _| soiled(d, 3500.0)) <= 0.95);
        // the longer you ride the dirtier it gets, and how often it is added up makes no difference
        let moto = (0..8).fold(0.0, |d, _| soiled(d, 3500.0));
        assert!(moto > lap + 0.25, "{lap} after a lap, {moto} after eight");
        let bits = (0..3500).fold(0.0, |d, _| soiled(d, 1.0));
        assert!((bits - lap).abs() < 0.01, "{bits} and {lap}");
    }

    #[test]
    fn a_cloud_ends_before_its_edge() {
        let (n, px) = cloud();
        assert!((0..n).all(|k| [k, k * n, k * n + n - 1, (n - 1) * n + k].iter().all(|i| px[i * 4 + 3] == 0)));
        assert!(px.iter().any(|v| *v > 150));
    }

    #[test]
    fn a_place_has_the_colour_painted_there() {
        let map: Vec<u8> = (0..4).flat_map(|k| [k * 51, 0, 0, 255]).collect();
        assert_eq!(colour(&map, 2, 100.0, DVec2::new(75.0, 75.0)), Some([0.6, 0.0, 0.0]));
        assert_eq!(colour(&map, 2, 100.0, DVec2::new(-1.0, 5.0)), None);
        assert_eq!(colour(&map, 2, 100.0, DVec2::new(5.0, 100.0)), None);
    }
}
