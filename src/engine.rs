//! Engines and gearboxes. The 450s and the 250 four-strokes pull as measured in recorded laps; the others have the
//! usual figures of their class.

#[derive(Clone)]
pub struct Engine {
    curve: &'static [(f64, f64)], // turns a minute, pound-feet with the throttle open
    drag: f64,                    // pound-feet with it closed, for each thousand turns a minute above 1,300
    pub limit: f64,               // turns a minute at which it no longer pulls
    pub idle: f64,
    pub inertia: f64, // of the crank, slug feet squared
    pub gears: &'static [f64], // engine turns for a turn of the wheel, on the sprockets it is sold with
    teeth: (f64, f64), // of those, front and rear
    pub weight: f64,  // of the bike, pounds
    pub sound: &'static str,
}

const FADES: f64 = 0.0215; // pound-feet an engine has left for each turn a minute it is short of its limit

const FOUR_450: &[(f64, f64)] = &[
    (1500.0, 4.0), (2000.0, 5.0), (2500.0, 7.7), (3000.0, 10.9), (3500.0, 13.9), (4000.0, 16.6), (4500.0, 19.6), (5000.0, 22.8), (5500.0, 25.9), (6000.0, 28.4), (6500.0, 30.3),
    (7000.0, 32.0), (7500.0, 32.2), (8000.0, 31.9), (8500.0, 31.2), (9000.0, 29.6), (9500.0, 27.7), (10000.0, 25.5), (10500.0, 23.3), (11000.0, 21.0), (12000.0, 16.0),
];
const FOUR_350: &[(f64, f64)] = &[
    (1500.0, 3.1), (2000.0, 3.9), (3000.0, 8.2), (4000.0, 12.4), (5000.0, 16.2), (6000.0, 19.5), (7000.0, 22.3), (8000.0, 23.7), (9000.0, 24.0), (11000.0, 23.0), (12500.0, 21.0), (13400.0, 17.0),
];
const FOUR_250: &[(f64, f64)] = &[
    (1500.0, 2.1), (2000.0, 2.7), (2500.0, 4.2), (3000.0, 6.0), (3500.0, 7.7), (4000.0, 8.9), (4500.0, 10.3), (5000.0, 11.9), (6000.0, 15.0), (7000.0, 17.5), (8000.0, 17.9), (9000.0, 18.0),
    (10000.0, 18.1), (11000.0, 17.7), (12000.0, 17.1), (13000.0, 15.8), (13500.0, 14.2), (14000.0, 12.1),
];
const TWO_250: &[(f64, f64)] = &[(1500.0, 4.0), (3000.0, 9.5), (5000.0, 17.0), (6000.0, 21.0), (7000.0, 28.0), (8000.0, 31.0), (8500.0, 31.0), (9000.0, 28.0), (9500.0, 23.0), (10500.0, 13.0)];
const TWO_125: &[(f64, f64)] = &[(1500.0, 2.0), (3000.0, 3.7), (6000.0, 6.5), (8000.0, 10.0), (9000.0, 13.5), (10000.0, 15.3), (11000.0, 15.6), (11500.0, 15.0), (12000.0, 13.0), (13000.0, 8.0)];

impl Engine {
    /// The engine of a bike by its name in the config, such as `crf450(2018)`.
    pub fn of(bike: &str) -> Engine {
        let plain = bike.split(['(', ' ', '-']).next().unwrap_or("").to_lowercase();
        let plain = plain.rsplit_once('v').filter(|(_, y)| y.len() == 4 && y.bytes().all(|b| b.is_ascii_digit())).map_or(plain.as_str(), |p| p.0);
        let two = ["125sx", "250sx", "cr125", "cr250", "kx125", "kx250", "rm125", "rm250", "yz125", "yz250"].contains(&plain);
        let gears: &'static [f64] = match plain {
            "crf450" => &[18.67, 14.87, 12.41, 10.55, 9.13],
            "rmz450" => &[19.6, 16.05, 13.5, 11.5, 9.96],
            "yz450f" | "kx450f" => &[19.2, 15.5, 12.9, 10.9, 9.5],
            "crf250" => &[26.4, 21.3, 17.3, 14.5, 12.35],
            "yz250f" => &[26.6, 21.75, 18.0, 15.3, 13.1],
            "rmz250" | "kx250f" => &[26.5, 21.6, 17.8, 15.0, 12.9],
            _ if plain.contains("350") => &[22.8, 18.6, 15.4, 12.9, 11.2],
            _ if two && plain.contains("125") => &[29.2, 23.8, 20.4, 16.95, 14.9, 13.2],
            _ if two => &[19.3, 15.65, 12.9, 10.6, 9.27],
            _ if plain.contains("250") => &[26.62, 21.48, 17.69, 14.74, 12.85],
            _ => &[18.48, 15.4, 12.94, 11.17, 9.98],
        };
        let e = |curve, drag, limit, inertia, weight, sound| Engine { curve, drag, limit, idle: 1500.0, inertia, gears, teeth: (13.0, if plain == "crf450" { 48.0 } else { 49.0 }), weight, sound };
        match plain {
            _ if two && plain.contains("125") => e(TWO_125, 0.3, 12800.0, 0.0026, 200.0, "default125"),
            _ if two => e(TWO_250, 0.4, 10200.0, 0.0058, 225.0, "default250"),
            _ if plain.contains("250") => e(FOUR_250, 0.88, 14000.0, 0.0045, 215.0, "default250f"),
            _ if plain.contains("350") => e(FOUR_350, 0.9, 13400.0, 0.0065, 222.0, "default450f"),
            _ => e(FOUR_450, 0.89, 12000.0, 0.0078, 231.0, "default450f"),
        }
    }

    /// Pound-feet at the crank.
    pub fn torque(&self, rpm: f64, throttle: f64) -> f64 {
        let k = self.curve.partition_point(|p| p.0 <= rpm).clamp(1, self.curve.len() - 1);
        let (a, b) = (self.curve[k - 1], self.curve[k]);
        let full = a.1 + (b.1 - a.1) * ((rpm - a.0) / (b.0 - a.0)).clamp(0.0, 1.0);
        let closed = -self.drag * (rpm - 1300.0).max(0.0) / 1000.0;
        let full = full.min((self.limit - rpm) * FADES).max(closed);
        let idling = ((self.idle + 30.0 - rpm) * 0.02).clamp(0.0, 12.0);
        closed + (full - closed) * throttle.clamp(0.0, 1.0) + idling
    }

    /// Engine turns for each turn of the wheel, with so many teeth more on the front and rear sprockets.
    pub fn ratio(&self, gear: usize, front: f64, rear: f64) -> f64 {
        let (f, r) = self.teeth;
        self.gears[gear.min(self.gears.len() - 1)] * (r + rear) / r * f / (f + front).max(1.0)
    }
}

#[cfg(test)]
#[path = "tests/engine.rs"]
mod tests;
