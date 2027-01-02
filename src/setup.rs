//! What the settings of a bike and its rider come to, in feet, pounds and seconds.
use crate::config::Config;

/// A fork or a shock, as felt at its wheel.
#[derive(Clone, Debug)]
pub struct Leg {
    pub long: f64,     // feet the wheel can move
    pub rate: f64,     // pounds a foot
    pub preload: f64,  // pounds before it begins to move
    pub end: (f64, f64), // feet in past which it gets stiffer, and how much, for each cubic foot
    pub press: (f64, f64, f64), // as it goes in, pounds for each foot a second slowly and fast, and where fast begins
    pub back: (f64, f64, f64), // the same as it comes out
    pub linked: f64, // how much more a linkage moves it for the same at the wheel, for each square foot of travel
}

pub const MPH: f64 = 22.0 / 15.0; // feet a second
pub const TRAVEL: f64 = 1.141; // of the front wheel, feet
const FREE: f64 = 0.033; // feet before a hanging wheel is all the way out, its spring begins to let go
/// Before the end of the shock, as rubber and oil do on a real one: from so many feet in, up to so many pounds, and for each
/// foot a second it goes in. The simulator has none: more than half of the harder landings recorded there press it all the way in.
const CUSHION: (f64, f64, f64) = (0.5, 1200.0, 100.0);
const STOP: (f64, f64) = (100000.0, 300.0); // pounds a foot past either end, and for each foot a second

/// A damper goes from half to one and a half times its standard over the clicks it has.
fn clicks(c: &Config, key: &str) -> f64 {
    0.5 + c.num(key).clamp(0.0, 100.0) / 100.0
}

impl Leg {
    // What recorded laps show, at one rider's clicks and by how those differ from ten other setups the rider has used. Only
    // what the oil does and where slow damping ends are guesses after real forks.
    fn fork(c: &Config) -> Leg {
        let n = |k: &str| c.num(&format!("fork_{k}_adjustment")).clamp(0.0, 100.0);
        let k = |k: &str| clicks(c, &format!("fork_{k}_adjustment"));
        let rate = 713.0 * (1.0 + 0.24 * (n("spring_rate") - 50.0) / 100.0);
        Leg {
            long: TRAVEL, rate, preload: rate * 0.0557 * (n("preload") / 50.0).powf(1.5), end: (0.75 + 0.003 * (85.0 - n("oil_level")), 18500.0),
            press: (118.0 * k("slow_compression"), 104.0 * k("compression"), 1.0), back: (62.0 * k("slow_rebound"), 48.5 * k("rebound"), 1.0), linked: 0.0,
        }
    }

    fn shock(c: &Config) -> Leg {
        let n = |k: &str| c.num(&format!("shock_{k}_adjustment")).clamp(0.0, 100.0);
        let k = |k: &str| clicks(c, &format!("shock_{k}_adjustment"));
        // its rebound clicks hardly change anything
        let out = |k: &str| 0.9 + 0.2 * n(k) / 100.0;
        let rate = 188.0 * (1.0 + 0.4 * (n("spring_rate") - 50.0) / 100.0);
        Leg {
            long: 1.138, rate, preload: rate * (0.22 + 0.65 * n("preload") / 100.0), end: (1.138, 0.0),
            press: (45.0 * k("slow_compression"), 31.7 * k("compression"), 3.0), back: (58.7 * out("slow_rebound"), 39.5 * out("rebound"), 1.75), linked: 0.56,
        }
    }

    /// Pounds that push the wheel out, so many feet in, and how fast that grows.
    pub fn force(&self, x: f64) -> (f64, f64) {
        // so much leverage the wheel has on it there, and so far it has gone in itself
        let (by, gone) = (1.0 + self.linked * x * x, x + self.linked * x * x * x / 3.0);
        let (spring, hold) = (self.preload + self.rate * gone, (x / FREE).clamp(0.0, 1.0));
        let past = (x - self.end.0).max(0.0);
        let over = x.min(0.0) + (x - self.long).max(0.0);
        let mut stiff = hold * (2.0 * self.linked * x * spring + by * by * self.rate) + 3.0 * self.end.1 * past * past;
        if hold > 0.0 && hold < 1.0 { stiff += by * spring / FREE; }
        if over != 0.0 { stiff += STOP.0; }
        (hold * by * spring + self.end.1 * past.powi(3) + STOP.0 * over, stiff)
    }

    /// Pounds against moving in at so many feet a second, below nothing on the way out, so many feet in, and how fast
    /// that grows.
    pub fn damping(&self, x: f64, v: f64) -> (f64, f64) {
        let (slow, fast, from) = if v > 0.0 { self.press } else { self.back };
        let by = 1.0 + self.linked * x * x;
        let own = v * by;
        let stop = if x < 0.0 || x > self.long { STOP.1 } else { 0.0 };
        let (f, grows) = if own.abs() < from { (slow * own, slow) } else { ((slow * from + fast * (own.abs() - from)) * own.signum(), fast) };
        (f * by + stop * v, grows * by * by + stop)
    }
}

#[derive(Clone, Debug)]
pub struct Setup {
    pub air_drag: f64, // how hard the air slows the bike and rider, pounds per (foot/second)^2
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
    pub help: f64, // how much the rider does by themselves, 0 to 1. The simulator has none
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
    /// How much a helping rider does against falling, 0 to 1: soon much more than they steer, so that the bike is the
    /// player's until it goes wrong. Three times as much took three of four falls away and left it as loose.
    pub fn catches(&self) -> f64 {
        self.help.max((self.help * 3.0).min(0.8))
    }

    /// What cushions the last of the shock with a helping rider, as its force and its damping are given, so many seconds after
    /// a landing. Only then: on the face of a jump it would keep the front from coming up.
    pub fn cushion(&self, x: f64, v: f64, since: f64) -> ((f64, f64), (f64, f64)) {
        let (long, helps) = (self.shock.long - CUSHION.0, (self.help * 8.0).min(1.0) * ((0.6 - since) / 0.3).clamp(0.0, 1.0));
        let d = ((x - CUSHION.0) / long).clamp(0.0, 1.0);
        let oil = if v > 0.0 { CUSHION.2 * helps * d } else { 0.0 };
        ((CUSHION.1 * helps * d * d, if d < 1.0 { 2.0 * CUSHION.1 * helps * d / long } else { 0.0 }), (oil * v, oil))
    }

    pub fn of(c: &Config) -> Setup {
        let n = |k: &str| c.num(k);
        let turn = |k: &str| c.num(k).to_radians();
        Setup {
            air_drag: 0.0, // calibrated against recorded MX Simulator flights
            leveling: n("leveling"), roll_damping: n("roll_damping"), roll_limit: (turn("roll_limit_angle"), n("roll_limit_factor")),
            bar_damping: n("steering_damping").max(0.1), strength: n("steering_strength"), most: n("max_steering_force").max(0.0), direct: n("direct_steering").clamp(0.0, 1.0),
            slow: (n("slow_damping_speed"), n("slow_damping_factor")), land: (n("land_damping_rampup"), n("land_damping_falloff"), n("land_damping_factor")),
            lock: (n("full_lock_speed"), n("restricted_lock_speed"), turn("restricted_lock")),
            help: n("rider_help").clamp(0.0, 100.0) / 100.0, arcade: c.on("arcade"), antilock: [c.text("front_brake") != "Normal", c.text("rear_brake") != "Normal"],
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
