//! The simulator's `config` and the setups beside it: a line `key=value` for each setting. What is not changed is
//! written back exactly as it was read, so the same file serves both.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Number { low: f64, high: f64, step: f64, whole: bool },
    Choice(&'static [&'static str]),
    Text,
    Control, // what to press
}

/// Where a setting is found in the menu.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page {
    Look,       // bike and gear
    Handling,
    Help,       // what the bike does for the rider
    Power,      // brakes, clutch, sprockets
    Suspension,
    Rider,
    Controls,
    View,
    Graphics,
    Sound,
    Kept,       // read and written, but not in the menu; only the last track is used here
}

pub struct Key {
    pub name: &'static str,
    pub usual: &'static str, // where a file says nothing about it
    pub kind: Kind,
    pub page: Page,
    pub label: &'static str,
    pub tip: &'static str,
}

const YES: Kind = Kind::Choice(&["No", "Yes"]);
const FOUR: Kind = Kind::Choice(&["Off", "Low", "Medium", "High"]);
const BRAKE: Kind = Kind::Choice(&["Antilock", "Normal"]);

const fn key(name: &'static str, usual: &'static str, kind: Kind, page: Page, label: &'static str, tip: &'static str) -> Key {
    Key { name, usual, kind, page, label, tip }
}

const fn num(low: f64, high: f64, step: f64) -> Kind {
    Kind::Number { low, high, step, whole: false }
}

const fn whole(low: f64, high: f64) -> Kind {
    Kind::Number { low, high, step: 1.0, whole: true }
}

const fn kept(name: &'static str, usual: &'static str) -> Key {
    key(name, usual, Kind::Text, Page::Kept, "", "")
}

const CLICKS: Kind = num(0.0, 100.0, 1.0);
use Page::*;

/// Every setting, in the simulator's own order.
pub const KEYS: &[Key] = &[
    kept("xres", "640"), kept("yres", "480"),
    key("draw_fps", "0", whole(0.0, 1.0), View, "Show frames a second", ""),
    key("draw_time", "1", whole(0.0, 1.0), View, "Show lap time", ""),
    kept("draw_ping", "0"),
    key("draw_speed", "0", whole(0.0, 1.0), View, "Show speed", ""),
    kept("spy", "0"), kept("track", ""), kept("record", "No"), kept("skill", "Novice"), kept("minutes", "0.000000"), kept("laps", "5.000000"),
    kept("slot00", "Human"), kept("slot01", "Empty"), kept("slot02", "Empty"), kept("slot03", "Empty"), kept("slot04", "Empty"),
    kept("slot05", "Empty"), kept("slot06", "Empty"), kept("slot07", "Empty"), kept("slot08", "Empty"), kept("slot09", "Empty"),
    kept("slot10", "Empty"), kept("slot11", "Empty"), kept("slot12", "Empty"), kept("slot13", "Empty"), kept("slot14", "Empty"),
    kept("slot15", "Empty"), kept("slot16", "Empty"), kept("slot17", "Empty"), kept("slot18", "Empty"), kept("slot19", "Empty"),
    kept("slot20", "Empty"), kept("slot21", "Empty"), kept("slot22", "Empty"), kept("slot23", "Empty"), kept("slot24", "Empty"),
    kept("slot25", "Empty"), kept("slot26", "Empty"), kept("slot27", "Empty"), kept("slot28", "Empty"), kept("slot29", "Empty"),
    kept("slot30", "Empty"), kept("slot31", "Empty"), kept("slot32", "Empty"), kept("slot33", "Empty"), kept("slot34", "Empty"),
    kept("slot35", "Empty"), kept("slot36", "Empty"), kept("slot37", "Empty"), kept("slot38", "Empty"), kept("slot39", "Empty"),
    key("ghost_fade_distance", "10.000000", num(0.0, 100.0, 1.0), View, "Ghost fades within", "Feet from you at which the ghost of your lap begins to fade."),
    kept("time_trial_abort", "Yes"),
    // these are not the simulator's; setups begin after them
    key("graphics", "High", Kind::Choice(&["Low", "Medium", "High", "Custom"]), Graphics, "Graphics", "Low is the fastest and High looks best. Change anything it stands for below and it becomes Custom."),
    key("render_scale", "100", num(50.0, 100.0, 5.0), Graphics, "Resolution", "Percent of the window's own. Lower is faster and softer. Text stays sharp."),
    key("antialiasing", "High", FOUR, Graphics, "Smooth edges", "Takes the steps out of slanted lines."),
    key("shadows", "High", FOUR, Graphics, "Shadows", "How sharp they are and how far away they still fall."),
    key("soft_shade", "Yes", YES, Graphics, "Shade in corners", "Darkens where things meet, as under the bike and between bales."),
    key("glow", "Yes", YES, Graphics, "Glow", "Very bright light spills over what is beside it."),
    key("grass_amount", "100", num(0.0, 100.0, 10.0), Graphics, "Grass", "How much of it stands on green ground, and how far away. 0 is none."),
    key("dirt_detail", "Yes", YES, Graphics, "Clods and pebbles", "The fine grain of the ground close to you."),
    key("dust", "Yes", YES, Graphics, "Dust", "What the wheels leave hanging in the air."),
    key("full_screen", "No", YES, Graphics, "Full screen", "F11 does the same."),
    key("vsync", "Yes", YES, Graphics, "V-Sync", "Keeps the picture from tearing. Without it the bike answers a little sooner."),
    key("fps_limit", "0", num(0.0, 300.0, 10.0), Graphics, "Most frames a second", "Keeps the computer cooler and quieter. 0 is no limit."),
    key("motion_blur", "0", num(0.0, 100.0, 10.0), Graphics, "Motion blur", "How much the ground smears as it rushes past. You and your bike stay sharp. 0 is none."),
    key("rider_help", "20", num(0.0, 100.0, 5.0), Help, "Rider help", "At 20 the bike is yours, and the rider catches it before most falls. Higher, they also steer, balance and straighten it for you. 0 is the simulator's way: all of that is up to you."),
    key("rider_model", "Man", Kind::Choice(&["Man", "Woman", "Simulator"]), Look, "Rider", "Simulator is the simulator's rider in the gear and helmet picked below."),
    key("kit", "Pink", Kind::Choice(&["Pink", "Red", "Blue", "Orange", "Lime", "White"]), Look, "Colours", "Of the game's own gear."),
    key("bike_model", "MX Raw", Kind::Choice(&["MX Raw", "Simulator"]), Look, "Bike model", "Only how it looks. Simulator is the bike picked below, with its graphics and wheels."),
    key("bike_colours", "As the gear", Kind::Choice(&["As the gear", "Pink", "Red", "Blue", "Orange", "Lime", "White"]), Look, "Bike colours", "Of the game's own bike."),
    key("hair", "Usual", Kind::Choice(&["Usual", "None", "Ponytail", "Loose", "Braid", "Two braids"]), Look, "Hair", "What shows below the helmet. Usual is a ponytail for the woman and none for the man."),
    key("hair_length", "60", num(0.0, 100.0, 5.0), Look, "Hair length", "From the shoulders to the waist."),
    key("hair_colour", "Brown", Kind::Choice(&["Black", "Dark brown", "Brown", "Red", "Blonde", "Platinum", "Pink", "Purple", "Blue", "As the gear"]), Look, "Hair colour", ""),
    key("bike", "yz125", Kind::Text, Look, "Bike", ""),
    key("name", "", Kind::Text, Look, "Name", ""),
    key("number", "1", whole(0.0, 999.0), Look, "Number", ""),
    key("rider_texture", "", Kind::Text, Look, "Gear", ""),
    key("head_texture", "", Kind::Text, Look, "Helmet", ""),
    key("bike_texture", "", Kind::Text, Look, "Graphics", ""),
    key("wheel_texture", "", Kind::Text, Look, "Wheels", ""),
    key("stability", "50.000000", num(0.0, 100.0, 1.0), Handling, "Stability", "Moves leveling, roll damping, the roll limit, steering damping and landing damping all at once."),
    key("leveling", "28.000000", num(0.0, 200.0, 1.0), Handling, "Leveling", "How much the bike wants to roll upright."),
    key("roll_damping", "50.000000", num(0.0, 300.0, 0.5), Handling, "Roll damping", "Slows how quickly the bike leans over."),
    key("roll_limit_angle", "45.000000", num(0.0, 90.0, 0.5), Handling, "Roll limit angle", "Past this lean, extra roll damping begins. 0 is upright, 90 on its side."),
    key("roll_limit_factor", "4.000000", num(0.0, 50.0, 0.25), Handling, "Roll limit factor", "How much roll damping is multiplied past that angle."),
    key("steering_damping", "30.000000", num(0.0, 200.0, 1.0), Handling, "Steering damping", "Slows how quickly the bars turn."),
    key("steering_strength", "100.000000", num(0.0, 500.0, 1.0), Handling, "Steering strength", "How hard the rider turns the bars, in pound-feet."),
    key("max_steering_force", "1000.000000", num(0.0, 5000.0, 5.0), Handling, "Max steering force", "The most the rider and the help above can put on the bars, in pound-feet."),
    key("direct_steering", "1.000000", num(0.0, 1.0, 0.05), Handling, "Direct steering", "At 1 the stick pushes the bars. At 0 it says how far to lean."),
    key("slow_damping_speed", "20.000000", num(0.0, 150.0, 1.0), Handling, "Slow damping speed", "Below this speed, in feet a second, roll damping changes."),
    key("slow_damping_factor", "1.000000", num(0.0, 10.0, 0.05), Handling, "Slow damping factor", "How much it is multiplied when slow."),
    key("land_damping_rampup", "0.062500", num(0.0, 2.0, 0.0078125), Handling, "Landing damping ramp-up", "Seconds with the front wheel in the air until roll damping is all the way up."),
    key("land_damping_falloff", "0.125000", num(0.0, 2.0, 0.0078125), Handling, "Landing damping falloff", "Seconds after it lands until roll damping is as before."),
    key("land_damping_factor", "1.500000", num(0.0, 10.0, 0.05), Handling, "Landing damping factor", "How much roll damping is multiplied on landing."),
    key("full_lock_speed", "10.000000", num(0.0, 150.0, 1.0), Handling, "Full lock speed", "Above this speed, in feet a second, the bars turn less far."),
    key("restricted_lock_speed", "50.000000", num(0.0, 200.0, 1.0), Handling, "Restricted lock speed", "The speed at which they turn least."),
    key("restricted_lock", "10.000000", num(0.0, 40.0, 0.5), Handling, "Restricted lock", "How far they turn then, in degrees."),
    key("arcade", "No", YES, Help, "Arcade", "The bike balances itself and leans where you point the stick."),
    key("front_brake", "Antilock", BRAKE, Help, "Front brake", "Antilock keeps the wheel from locking."),
    key("rear_brake", "Antilock", BRAKE, Help, "Rear brake", "Antilock keeps the wheel from locking."),
    key("stop_wheelies", "Yes", Kind::Choice(&["No", "Yes", "Front Only"]), Help, "Stop wheelies", "Cuts the engine while the front wheel rises, and lets go of the front brake while the rear wheel does. Front Only does only the second."),
    key("auto_shift", "No", YES, Help, "Automatic shifting", ""),
    key("auto_dab", "Yes", YES, Help, "Automatic foot", "Puts a foot down by itself when the bike is slow and leaning."),
    key("auto_align", "No", YES, Help, "Automatic alignment", "Turns the bike along its flight before it lands."),
    key("sticky_dab", "Yes", YES, Help, "Foot stays out", "A foot put down stays out while the bike leans."),
    key("reverse_steering", "Yes", YES, Help, "Reverse steering", "Yes leans the bike the way you push the stick. No turns the bars that way."),
    key("lean_indicator", "No", YES, View, "Show lean", "Marks where the rider's weight is and how far the bars are turned."),
    key("auto_clutch_rpms", "5000.000000", num(0.0, 12000.0, 100.0), Power, "Automatic clutch rpm", "Below this engine speed the clutch slips by itself."),
    key("brake_torque", "500.000000", num(0.0, 2000.0, 10.0), Power, "Front brake torque", "Pound-feet with the brake all the way on."),
    key("rear_brake_torque", "300.000000", num(0.0, 2000.0, 10.0), Power, "Rear brake torque", "Pound-feet with the brake all the way on."),
    key("max_dab_speed", "30.000000", num(0.0, 150.0, 1.0), Help, "Fastest foot", "Above this speed, in miles an hour, no foot goes down by itself."),
    key("front_sprocket_adjustment", "0.000000", num(-5.0, 5.0, 1.0), Power, "Front sprocket", "Teeth more or fewer. Fewer pulls harder and is slower at the top."),
    key("rear_sprocket_adjustment", "0.000000", num(-10.0, 10.0, 1.0), Power, "Rear sprocket", "Teeth more or fewer. More pulls harder and is slower at the top."),
    key("fork_compression_adjustment", "50.000000", CLICKS, Suspension, "Fork compression", "How hard the fork resists being pushed in fast."),
    key("fork_slow_compression_adjustment", "50.000000", CLICKS, Suspension, "Fork slow compression", "The same when it moves slowly, as under braking."),
    key("fork_rebound_adjustment", "50.000000", CLICKS, Suspension, "Fork rebound", "How hard it resists coming back out fast."),
    key("fork_slow_rebound_adjustment", "50.000000", CLICKS, Suspension, "Fork slow rebound", "The same when it moves slowly."),
    key("fork_spring_rate_adjustment", "50.000000", CLICKS, Suspension, "Fork spring rate", "Stiffer springs."),
    key("fork_preload_adjustment", "50.000000", CLICKS, Suspension, "Fork preload", "How far the springs are pressed in before they carry anything."),
    key("fork_oil_level_adjustment", "50.000000", CLICKS, Suspension, "Fork oil level", "More oil makes the last part of the travel stiffer."),
    key("shock_compression_adjustment", "50.000000", CLICKS, Suspension, "Shock compression", "How hard the shock resists being pushed in fast."),
    key("shock_slow_compression_adjustment", "50.000000", CLICKS, Suspension, "Shock slow compression", "The same when it moves slowly."),
    key("shock_rebound_adjustment", "50.000000", CLICKS, Suspension, "Shock rebound", "How hard it resists coming back out fast."),
    key("shock_slow_rebound_adjustment", "50.000000", CLICKS, Suspension, "Shock slow rebound", "The same when it moves slowly."),
    key("shock_spring_rate_adjustment", "50.000000", CLICKS, Suspension, "Shock spring rate", "A stiffer spring."),
    key("shock_preload_adjustment", "50.000000", CLICKS, Suspension, "Shock preload", "How far the spring is pressed in before it carries anything."),
    key("rider_yspring", "85.000000", num(0.0, 200.0, 1.0), Rider, "Vertical spring", "How firmly the rider holds the body up over the bike."),
    key("rider_ydamping", "40.000000", num(0.0, 200.0, 1.0), Rider, "Vertical damping", "Slows how the body moves up and down."),
    key("rider_zspring", "90.000000", num(0.0, 200.0, 1.0), Rider, "Fore and aft spring", "How firmly the body follows the stick forward and back."),
    key("rider_zdamping", "40.000000", num(0.0, 200.0, 1.0), Rider, "Fore and aft damping", "Slows how the body moves forward and back."),
    key("rider_mass_distribution", "0.500000", num(0.0, 1.0, 0.01), Rider, "Moving share of weight", "How much of the rider moves over the bike. The rest is held by the pegs and bars. Less turns faster in the air."),
    kept("video_mode", "Default Fullscreen"), kept("ground_detail", "100.000000"), kept("ground_texture_detail", "9.000000"), kept("ground_mesh_dim", "16x16"),
    kept("ground_texture_levels", "High"), kept("ground_texture_dim", "128x128"), kept("ground_texture_dim_new", "4096x4096"), kept("ground_texture_update_rate", "16.000000"),
    kept("ground_mipmaps", "Yes"), kept("texture_compress", "No"), kept("render_texture", "Shaders/Direct"), kept("use_shader", "Yes"),
    key("roost_density", "100.000000", num(0.0, 1000.0, 10.0), Graphics, "Thrown dirt", "Of every hundred pieces the track asks for, how many fly."),
    key("treadmark_limit", "1000.000000", whole(0.0, 20000.0), Graphics, "Tyre marks", "How many marks of tyres stay on the ground."), kept("reshade_delay", "0.000000"), kept("terrain_resync_rate", "10.000000"), key("lens_flare", "Yes", YES, Graphics, "Glare of the sun", "Lights leave their glare on the lens, where a track asks for it."), kept("reflections", "Yes"),
    key("hide_rider", "No", YES, View, "Hide the rider", ""),
    key("rigid_camera", "No", YES, View, "Camera fixed to the bike", "The view from behind stays straight behind the bike."),
    kept("model_detail", "100.000000"), kept("model_texture_detail", "10.000000"),
    key("fov", "90.000000", num(30.0, 150.0, 1.0), View, "Field of view", "Degrees seen from side to side."),
    key("first_person_height", "0.000000", num(-3.0, 3.0, 0.05), View, "Eye height", "Feet above the rider's own eyes."),
    key("first_person_angle", "0.000000", num(-45.0, 45.0, 1.0), View, "Eye angle", "Degrees down."),
    key("first_person_gimbal", "0.000000", num(0.0, 1.0, 0.05), View, "Steady eyes", "At 1 your view stays level however the bike leans."),
    key("third_person_height", "5.000000", num(0.0, 30.0, 0.5), View, "Camera height", "Feet above the bike, from behind."),
    key("third_person_distance", "10.000000", num(3.0, 60.0, 0.5), View, "Camera distance", "Feet behind the bike."),
    key("volume", "10.000000", num(0.0, 10.0, 0.5), Sound, "Your engine", ""),
    key("comp_volume", "8.000000", num(0.0, 10.0, 0.5), Sound, "The ghost's engine", ""),
    key("music_volume", "4.000000", num(0.0, 10.0, 0.5), Sound, "Menu music", "Only plays while the menu is open."),
    kept("playback_mode", "Playback Only"), kept("billboard_optimize_lookahead", "8"), kept("message_lines", "5"), kept("demo_backups", "0"),
    key("map_scale", "1.000000", num(0.0, 4.0, 0.1), View, "Map size", "0 hides it."),
    control("throttle_key", "(k)up", "Throttle"), control("front_brake_key", "(k)down", "Front brake"), control("rear_brake_key", "(k)space", "Rear brake"),
    control("left_key", "(k)left", "Left"), control("right_key", "(k)right", "Right"), control("clutch_key", "(k)left shift", "Clutch"),
    control("upshift_key", "(k)x", "Shift up"), control("downshift_key", "(k)z", "Shift down"), control("dab_key", "(k)c", "Foot down"),
    control("back_up_key", "(k)b", "Back up"), control("lean_forward_key", "(k)w", "Lean forward"), control("lean_backward_key", "(k)s", "Lean back"),
    control("pause_key", "(k)pause", "Pause"), control("step_key", "(k).", "One step while paused"), control("rewind_key", "(k)\\", "Back on the track"),
    control("skip_key", "(k)/", "Back to the start"), control("prev_key", "(k)[", "Setup before"), control("next_key", "(k)]", "Next setup"),
    control("console_key", "(k)t", "Menu"), control("screenshot_key", "(k)f12", "Screenshot"),
];

const fn control(name: &'static str, usual: &'static str, label: &'static str) -> Key {
    key(name, usual, Kind::Control, Controls, label, "")
}

/// What each preset stands for: low, medium and high. High is what is usual.
pub const PRESETS: &[(&str, [&str; 3])] = &[
    ("render_scale", ["75", "100", "100"]),
    ("antialiasing", ["Low", "Medium", "High"]),
    ("shadows", ["Low", "Medium", "High"]),
    ("soft_shade", ["No", "Yes", "Yes"]),
    ("glow", ["No", "Yes", "Yes"]),
    ("grass_amount", ["0", "50", "100"]),
    ("dirt_detail", ["No", "Yes", "Yes"]),
    ("dust", ["No", "Yes", "Yes"]),
];

pub fn known(name: &str) -> Option<&'static Key> {
    KEYS.iter().find(|k| k.name == name)
}

/// The settings a setup holds: from the bike to the rider's weight.
fn setup_keys() -> &'static [Key] {
    let at = |n: &str| KEYS.iter().position(|k| k.name == n).unwrap();
    &KEYS[at("bike")..=at("rider_mass_distribution")]
}

#[derive(Clone, Default)]
struct Line {
    key: Option<String>, // none if it is not a setting
    value: String,
    end: String,
}

#[derive(Clone, Default)]
pub struct Config {
    lines: Vec<Line>,
}

impl Config {
    pub fn parse(data: &[u8]) -> Config {
        let text: String = data.iter().map(|&b| b as char).collect();
        let lines = text.split_inclusive('\n').map(|l| {
            let body = l.trim_end_matches(['\r', '\n']);
            let end = l[body.len()..].to_string();
            match body.split_once('=') {
                Some((k, v)) => Line { key: Some(k.into()), value: v.into(), end },
                None => Line { key: None, value: body.into(), end },
            }
        }).collect();
        Config { lines }
    }

    pub fn bytes(&self) -> Vec<u8> {
        let text = self.lines.iter().flat_map(|l| [l.key.as_deref().unwrap_or(""), if l.key.is_some() { "=" } else { "" }, &l.value, &l.end]);
        text.flat_map(str::chars).map(|c| if (c as u32) < 256 { c as u8 } else { b'?' }).collect()
    }

    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().filter_map(|l| l.key.as_deref())
    }

    fn own(&self, key: &str) -> Option<&str> {
        self.lines.iter().find(|l| l.key.as_deref() == Some(key)).map(|l| l.value.as_str())
    }

    /// Its value, or the usual one where the file says nothing.
    pub fn text(&self, key: &str) -> &str {
        self.own(key).or_else(|| known(key).map(|k| k.usual)).unwrap_or("")
    }

    pub fn num(&self, key: &str) -> f64 {
        self.text(key).trim().parse().ok().filter(|v: &f64| v.is_finite()).unwrap_or(0.0)
    }

    pub fn on(&self, key: &str) -> bool {
        self.text(key) == "Yes"
    }

    pub fn set(&mut self, key: &str, value: &str) {
        let value: String = value.chars().filter(|c| !matches!(c, '\r' | '\n')).collect();
        if let Some(l) = self.lines.iter_mut().find(|l| l.key.as_deref() == Some(key)) {
            l.value = value;
            return;
        }
        let end = self.lines.iter().map(|l| l.end.clone()).find(|e| !e.is_empty()).unwrap_or("\n".into());
        if let Some(l) = self.lines.last_mut().filter(|l| l.end.is_empty()) {
            l.end = end.clone();
        }
        self.lines.push(Line { key: Some(key.into()), value, end });
    }

    pub fn set_num(&mut self, key: &str, v: f64) {
        let whole = matches!(known(key).map(|k| k.kind), Some(Kind::Number { whole: true, .. })) || !self.text(key).contains('.');
        self.set(key, &if whole { format!("{}", v.round() as i64) } else { format!("{v:.6}") });
    }

    /// Moves everything that makes the bike steadier at once. The simulator's own rule is not known: this one gives what
    /// the setups at hand have that were made with it, at 15 and 24.
    pub fn steady(&mut self, s: f64) {
        for (key, v) in [("stability", s), ("leveling", 25.0 + 0.2 * s), ("roll_damping", 2.5 * s), ("roll_limit_angle", 52.5 - 0.15 * s), ("roll_limit_factor", s / 4.0),
                         ("steering_damping", 19.0 + 0.2 * s), ("land_damping_factor", 1.0 + s / 40.0)] {
            self.set_num(key, v);
        }
    }

    /// The same with what its preset stands for, which is what is shown.
    pub fn drawn(&self) -> Config {
        let mut c = self.clone();
        if let Some(k) = ["Low", "Medium", "High"].iter().position(|p| *p == self.text("graphics")) {
            PRESETS.iter().for_each(|(key, of)| c.set(key, of[k]));
        }
        c
    }

    /// Changes one of the graphics settings. What the rider once chose by hand waits under Custom.
    pub fn pick(&mut self, key: &str, value: &str) {
        let of = |k: &str| PRESETS.iter().any(|p| p.0 == k);
        let own = self.text("graphics") == "Custom" || value == "Custom" && self.keys().any(of);
        if (of(key) || value == "Custom") && !own { *self = self.drawn(); }
        if of(key) { self.set("graphics", "Custom"); }
        self.set(key, value);
    }

    /// Takes over how another one has the game drawn, as far as the simulator has no such setting.
    pub fn draw_as(&mut self, other: &Config) {
        for key in PRESETS.iter().map(|p| p.0).chain(["graphics", "full_screen", "vsync", "fps_limit"]) {
            if let Some(v) = other.own(key) { self.set(key, v); }
        }
    }

    /// Takes over what a setup says about the bike and the rider.
    pub fn lay(&mut self, setup: &Config) {
        for k in setup_keys() {
            if let Some(v) = setup.own(k.name) {
                self.set(k.name, v);
            }
        }
    }

    pub fn setup(&self) -> Config {
        Config { lines: setup_keys().iter().map(|k| Line { key: Some(k.name.into()), value: self.text(k.name).into(), end: "\n".into() }).collect() }
    }
}

#[cfg(test)]
#[path = "tests/config.rs"]
mod tests;
