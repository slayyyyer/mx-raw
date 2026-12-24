//! What the settings of a bike and its rider come to, in feet, pounds and seconds.
use crate::config::Config;

/// A fork or a shock, as felt at its wheel.
#[derive(Clone, Debug)]
pub struct Leg {
    pub long: f64,     // feet the wheel can move
    pub rate: f64,     // pounds a foot
    pub preload: f64,  // pounds before it begins to move
    pub end: (f64, f64), // share of the travel past which it gets stiffer, and how much
    pub press: (f64, f64), // pounds for each foot a second as it goes in, slowly and fast
    pub back: (f64, f64),
}

pub const MPH: f64 = 22.0 / 15.0; // feet a second
pub const TRAVEL: f64 = 1.141; // of the front wheel, feet
const KNEE: f64 = 1.0; // feet a second between slowly and fast
const STOP: f64 = 20000.0; // pounds a foot past either end

/// Every damper goes from half to one and a half times its standard over the clicks it has.
fn clicks(c: &Config, key: &str) -> f64 {
    0.5 + c.num(key).clamp(0.0, 100.0) / 100.0
}

impl Leg {
    // Rates and damping are what recorded laps show at one rider's clicks. How far a click goes from there is a guess
    // after real forks and shocks.
    fn fork(c: &Config) -> Leg {
        let n = |k: &str| c.num(&format!("fork_{k}_adjustment")).clamp(0.0, 100.0);
        let k = |k: &str| clicks(c, &format!("fork_{k}_adjustment"));
        let rate = 715.0 * (1.0 + 0.24 * (n("spring_rate") - 50.0) / 100.0);
        Leg {
            long: TRAVEL, rate, preload: rate * 0.09 * n("preload") / 100.0, end: (0.72 + 0.003 * (85.0 - n("oil_level")), 12000.0),
            press: (138.0 * k("slow_compression"), 95.0 * k("compression")), back: (46.0 * k("slow_rebound"), 54.0 * k("rebound")),
        }
    }

    fn shock(c: &Config) -> Leg {
        let n = |k: &str| c.num(&format!("shock_{k}_adjustment")).clamp(0.0, 100.0);
        let k = |k: &str| clicks(c, &format!("shock_{k}_adjustment"));
        let rate = 308.0 * (1.0 + 0.25 * (n("spring_rate") - 50.0) / 100.0);
        Leg {
            long: 1.1637, rate, preload: rate * (0.05 + 0.33 * n("preload") / 100.0), end: (0.88, 59000.0),
            press: (72.0 * k("slow_compression"), 71.0 * k("compression")), back: (48.0 * k("slow_rebound"), 60.0 * k("rebound")),
        }
    }

    /// Pounds that push the wheel out, so many feet in, and how fast that grows.
    pub fn force(&self, x: f64) -> (f64, f64) {
        let past = (x / self.long - self.end.0).max(0.0);
        let over = x.min(0.0) + (x - self.long).max(0.0);
        let stiff = self.rate + 2.0 * self.end.1 * past / self.long + if over != 0.0 { STOP } else { 0.0 };
        (self.preload + self.rate * x + self.end.1 * past * past + STOP * over, stiff)
    }

    /// Pounds against moving in at so many feet a second, below nothing on the way out, and how fast that grows.
    pub fn damping(&self, v: f64) -> (f64, f64) {
        let (slow, fast) = if v > 0.0 { self.press } else { self.back };
        if v.abs() < KNEE { (slow * v, slow) } else { ((slow * KNEE + fast * (v.abs() - KNEE)) * v.signum(), fast) }
    }
}

#[derive(Clone, Debug)]
pub struct Setup {
    pub leveling: f64,
    pub roll_damping: f64,
    pub roll_limit: (f64, f64), // from this lean on, so many times as much
    pub bar_damping: f64,
    pub strength: f64,
    pub most: f64, // on the bars
    pub direct: f64,
    pub slow: (f64, f64),       // below this speed, so many times as much
    pub land: (f64, f64, f64),  // seconds up, seconds down, so many times as much
    pub lock: (f64, f64, f64),  // from this speed on less, least at this one, and that much
    pub arcade: bool,
    pub antilock: [bool; 2],
    pub no_loop: bool,  // cuts the engine while the front wheel rises
    pub no_endo: bool,  // lets go of the front brake while the rear wheel rises
    pub auto_shift: bool,
    pub auto_foot: bool,
    pub auto_align: bool,
    pub sticky_foot: bool,
    pub reverse: bool,
    pub clutch: f64, // rpm
    pub brakes: [f64; 2],
    pub foot_speed: f64, // feet a second
    pub sprockets: (f64, f64),
    pub fork: Leg,
    pub shock: Leg,
    pub rider_up: (f64, f64),   // pounds a foot, pounds for each foot a second
    pub rider_back: (f64, f64),
    pub share: f64, // of the rider's weight that moves
}

impl Setup {
    pub fn of(c: &Config) -> Setup {
        let n = |k: &str| c.num(k);
        let turn = |k: &str| c.num(k).to_radians();
        Setup {
            leveling: n("leveling"), roll_damping: n("roll_damping"), roll_limit: (turn("roll_limit_angle"), n("roll_limit_factor")),
            bar_damping: n("steering_damping").max(0.1), strength: n("steering_strength"), most: n("max_steering_force").max(0.0), direct: n("direct_steering").clamp(0.0, 1.0),
            slow: (n("slow_damping_speed"), n("slow_damping_factor")), land: (n("land_damping_rampup"), n("land_damping_falloff"), n("land_damping_factor")),
            lock: (n("full_lock_speed"), n("restricted_lock_speed"), turn("restricted_lock")),
            arcade: c.on("arcade"), antilock: [c.text("front_brake") != "Normal", c.text("rear_brake") != "Normal"],
            no_loop: c.on("stop_wheelies"), no_endo: c.text("stop_wheelies") != "No",
            auto_shift: c.on("auto_shift"), auto_foot: c.on("auto_dab"), auto_align: c.on("auto_align"), sticky_foot: c.on("sticky_dab"), reverse: c.on("reverse_steering"),
            clutch: n("auto_clutch_rpms"), brakes: [n("brake_torque").max(0.0), n("rear_brake_torque").max(0.0)], foot_speed: n("max_dab_speed") * MPH,
            sprockets: (n("front_sprocket_adjustment").round().clamp(-10.0, 20.0), n("rear_sprocket_adjustment").round().clamp(-30.0, 40.0)),
            fork: Leg::fork(c), shock: Leg::shock(c),
            // each step of these settings is worth 3 pounds a foot, or a pound for each foot a second
            rider_up: (3.0 * n("rider_yspring").max(1.0), n("rider_ydamping").max(0.0)), rider_back: (3.0 * n("rider_zspring").max(1.0), n("rider_zdamping").max(0.0)),
            share: n("rider_mass_distribution").clamp(0.02, 1.0),
        }
    }
}
