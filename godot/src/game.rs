//! The game's window. It loads tracks away from it, reads keys and gamepads, lets the ride go on and has it shown, with the
//! menu and the display over it.
//!
//! After `--`: a track to ride at once. For measuring and for pictures, which keep nothing: `auto` has it ridden, `eyes` is
//! the rider's own view, `ghost` keeps the lap to beat a little ahead, `pace=FEET` is how fast `auto` goes a second, `try=KEY:VALUE,...;...` plays with other settings, and with `bench` with each lot of them in turn from the same start, `off=shadow,ssao,msaa,glow,grain,marks,props,soil,grass,round,dust,mud` leaves parts out, `bench=SECONDS`
//! times it, `check=SECONDS` says where a ride at a fixed pace ends, `shots=FOLDER at=SECONDS,...` saves pictures and
//! `page=NAME` opens a page of the menu. `close=DEGREES,FEET,HIGH` or `close=DEGREES,FEET,HIGH,TO` looks at the rider from beside,
//! with `;` between them one after the other for each picture.
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

use godot::classes::display_server::VSyncMode;
use godot::classes::image::Format;
use godot::classes::input::MouseMode;
use godot::classes::rendering_server::RenderingInfo;
use godot::classes::window::Mode;
use godot::classes::{AudioStreamOggVorbis, AudioStreamPlayer, Camera3D, CanvasLayer, DisplayServer, Engine as Machine, FileAccess, INode3D, Input, InputEvent, InputEventKey, Node3D, Os, RenderingServer};
use godot::global::Key;
use godot::prelude::*;
use rayon::prelude::*;
use mx_raw::bike::Controls;
use mx_raw::bind::{Binding, Input as Pressed};
use mx_raw::config::{known, Config, Kind, Page};
use mx_raw::files::{installed, Files};
use mx_raw::hands::{Hands, Pads, Thumb, Wait};
use mx_raw::home::{usual, Home};
use mx_raw::look::{bikes, stem, wearable};
use mx_raw::sound::Sound;
use mx_raw::ui::{self, Ask, Gear, Known, Menu, Row};

use crate::auto;
use crate::keys::name;
use crate::make::image;
use crate::over::Over;
use crate::scene::{all, Loaded, Looks, Scene};

const SETTLE: Duration = Duration::from_millis(400); // after the last change, until it is saved and the bike dressed anew
const START: u32 = 4; // the button of a gamepad that opens the menu

/// What comes back from work done away from the window.
enum Got {
    Home(Home),
    None, // there is no simulator here
    Tracks(Vec<Row>),
    Gear(Vec<String>, Gear),
    Graphics(String, Vec<(String, bool)>), // for a bike
    Ready(Result<Box<Loaded>, String>),
    Looks(u32, Box<Looks>),
    Shot(Result<PathBuf, String>),
    Fell(Result<(), String>),
}

#[derive(Default)]
struct Spent {
    all: Vec<f64>,
    gpu: Vec<f64>,
    ours: Vec<f64>,
    tiles: usize,
}

#[derive(GodotClass)]
#[class(base = Node3D)]
struct MxRaw {
    base: Base<Node3D>,
    asked: HashMap<String, String>,
    tell: Sender<Got>,
    coming: Receiver<Got>,
    first: Option<String>, // a track to ride at once
    home: Option<Home>,
    gone: bool, // no simulator was found
    config: Config,
    changed: Option<Instant>, // when a setting last was, until it is saved
    undressed: Option<Instant>, // and one that shows on the bike
    looks: u32, // how often they have been asked for
    menu: Menu,
    open: bool, // the menu is
    tracks: Vec<Row>,
    setups: Vec<String>,
    bikes: Vec<String>,
    gear: Gear,
    missing: Vec<String>,
    scene: Option<Scene>,
    loading: Option<String>,
    over: Option<Over>,
    hands: Hands,
    pads: Pads,
    thumb: Thumb,
    keys: HashSet<String>,
    was: Pressed,
    wait: Option<(&'static str, Wait)>,
    sound: Option<Sound>,
    music: Option<Gd<AudioStreamPlayer>>,
    music_started: bool,
    started: Instant,
    last: Instant,
    slow: f64, // seconds a picture takes, lately
    note: (String, f64), // and for how much longer
    front: bool, // the window was, in the last picture
    shot: bool, // the last picture is to be kept
    spent: Spent,
    shots: Vec<f64>,
    fine: f32, // pixels drawn along a side for each of the window's
    tried: usize, // lots of settings
    again: Option<(mx_raw::crash::Crash, f64)>, // a recorded ride for pictures, and the second to begin at
    since: Option<f64>, // the ride's clock when it began with the last of them
}

#[godot_api]
impl INode3D for MxRaw {
    fn init(base: Base<Node3D>) -> Self {
        let asked = Os::singleton().get_cmdline_user_args().as_slice().iter().map(|a| {
            let a = a.to_string();
            a.split_once('=').map_or((a.clone(), String::new()), |(k, v)| (k.into(), v.into()))
        }).collect();
        let (config, (tell, coming)) = (Config::default(), channel());
        MxRaw {
            base, asked, tell, coming, first: None, home: None, gone: false, hands: Hands::new(&config), config, changed: None, undressed: None, looks: 0, menu: Menu::default(), open: true, tracks: vec![], setups: vec![],
            bikes: vec![], gear: Gear::default(), missing: vec![], scene: None, loading: None, over: None, pads: Pads::default(), thumb: Thumb::default(), keys: HashSet::new(), was: Pressed::default(), wait: None, sound: None, music: None, music_started: false,
            started: Instant::now(), last: Instant::now(), slow: 1.0 / 60.0, note: (String::new(), 0.0), front: false, shot: false, spent: Spent::default(), shots: vec![], fine: 1.0, tried: 0, again: None, since: None,
        }
    }

    fn ready(&mut self) {
        if Machine::singleton().is_editor_hint() { return; }
        let own = ["auto", "bench", "check", "shots", "at", "off", "eyes", "ghost", "page", "pace", "close", "try", "again"];
        self.first = self.asked.keys().find(|k| !own.contains(&k.as_str())).cloned();
        self.shots = self.asked.get("at").map_or(vec![], |a| a.split(',').filter_map(|v| v.parse().ok()).collect());
        self.again = self.asked.get("again").and_then(|a| a.rsplit_once(',')).and_then(|(f, t)| Some((mx_raw::crash::Crash::read(&std::fs::read(f).ok()?).ok()?, t.parse().ok()?)));
        if let Some((_, l)) = self.asked.get("page").and_then(|p| ui::LEAVES.iter().find(|l| l.0.eq_ignore_ascii_case(p))) { self.menu.leaf = *l; }
        if self.asks("bench") {
            DisplayServer::singleton().window_set_vsync_mode(VSyncMode::DISABLED);
            let v = self.base().get_viewport().unwrap().get_viewport_rid();
            RenderingServer::singleton().viewport_set_measure_render_time(v, true);
        }
        if !self.measured() { self.sound = Some(Sound::start()); }
        let mut music = self.base().get_node_as::<AudioStreamPlayer>("MenuMusic");
        let bytes = FileAccess::get_file_as_bytes("res://audio/mxraw-menu.ogg");
        if let Some(mut stream) = AudioStreamOggVorbis::load_from_buffer(&bytes) {
            stream.set_loop(true);
            music.set_stream(&stream);
        } else {
            godot_warn!("The menu music could not be loaded");
        }
        self.music = Some(music);
        let mut w = self.base().get_window().unwrap();
        w.set_min_size(Vector2i::new(900, 560));
        // as large as it is meant to be for the eye, however fine the screen is
        let (screen, size) = (DisplayServer::singleton().screen_get_usable_rect(), w.get_size());
        let room = screen.size - Vector2i::new(40, 60);
        let k = if self.measured() { 1.0 } else { crate::over::dots().min(room.x as f32 / size.x as f32).min(room.y as f32 / size.y as f32) };
        if k > 1.0 {
            let large = Vector2i::new((size.x as f32 * k) as i32, (size.y as f32 * k) as i32);
            w.set_size(large);
            w.set_position(screen.position + (screen.size - large) / 2);
        }
        DisplayServer::singleton().set_icon(&image(64, 64, Format::RGBA8, false, &ui::icon(64)));
        self.base().get_viewport().unwrap().set_disable_3d(true);
        self.over = Some(Over::new(self.base().get_node_as::<CanvasLayer>("Over").get_canvas()));
        self.away(|| installed().map_or(Got::None, |(own, game)| Got::Home(Home::open(usual(), Arc::new(Files::open(&own, &game))))));
    }

    fn exit_tree(&mut self) {
        self.save();
        self.keep();
        self.sound = None;
        self.music = None;
        self.music_started = false;
        self.over = None;
        if let Some(s) = self.scene.take() { s.clear(); }
    }

    fn input(&mut self, e: Gd<InputEvent>) {
        let key = e.clone().try_cast::<InputEventKey>().ok();
        // before the menu hears it, where Enter presses the button that is chosen
        if let Some(k) = key.as_ref().filter(|k| k.get_physical_keycode() == Key::F11 || k.get_physical_keycode() == Key::ENTER && k.is_alt_pressed()) {
            if k.is_pressed() && !k.is_echo() {
                // not from how the window is: Godot has already switched it by itself for Alt+Enter
                let on = !self.config.on("full_screen");
                self.config.set("full_screen", if on { "Yes" } else { "No" });
                self.fill(on);
            }
            return;
        }
        if key.is_none() || self.open && self.wait.is_none() {
            if let Some(o) = &mut self.over { o.hear(&e); }
        }
        let Some(e) = key else { return };
        let Some(k) = name(&e) else { return };
        if !e.is_pressed() {
            self.keys.remove(&k);
            return;
        }
        self.keys.insert(k);
        if e.is_echo() { return; }
        if !self.open {
            match (e.get_physical_keycode(), &mut self.scene) {
                (Key::ESCAPE, _) => self.show_menu(true),
                (Key::TAB, Some(s)) => s.play.eyes = !s.play.eyes,
                _ => {}
            }
        }
    }

    fn process(&mut self, _: f64) {
        for got in all(&self.coming) { self.take(got); }
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        self.slow += (dt.min(1.0) - self.slow) * 0.05;
        self.note.1 -= dt;
        if std::mem::take(&mut self.shot) { self.keep_shot(); }
        self.act(dt);
        let tiles = self.show(dt);
        self.lay_over();
        let ours = self.last.elapsed().as_secs_f64();
        self.measure(dt, ours, tiles);
    }
}

impl MxRaw {
    fn asks(&self, what: &str) -> bool {
        self.asked.contains_key(what)
    }

    /// Nobody plays, so nothing is heard or kept, and the window need not be in front.
    fn measured(&self) -> bool {
        ["bench", "check", "shots"].iter().any(|k| self.asks(k))
    }

    /// Does something without holding up the window.
    fn away(&self, f: impl FnOnce() -> Got + Send + 'static) {
        let tell = self.tell.clone();
        std::thread::spawn(move || drop(tell.send(f())));
    }

    /// Keeps the ride so far at once, as it may stop here.
    fn keep(&mut self) {
        if self.measured() { return }
        let (Some(s), Some(home)) = (&self.scene, &self.home) else { return };
        let Some(ride) = s.play.ride.so_far() else { return };
        if let Err(e) = home.keep_ride(&s.track.name, ride) { self.say(format!("The ride could not be saved: {e}")); }
    }

    fn say(&mut self, note: String) {
        self.note = (note, 6.0);
    }

    fn fill(&mut self, on: bool) {
        self.base().get_window().unwrap().set_mode(if on { Mode::FULLSCREEN } else { Mode::WINDOWED });
        if let Some(Err(e)) = self.home.as_ref().filter(|h| h.full() != on).map(|h| h.keep_full(on)) { self.say(e); }
    }

    fn without(&self) -> String {
        self.asked.get("off").cloned().unwrap_or_default()
    }

    /// From where the rider is looked at for the picture after so many.
    fn close(&self, n: usize) -> Option<[f64; 4]> {
        let all: Vec<_> = self.asked.get("close")?.split(';').collect();
        let of: Vec<f64> = all[n % all.len()].split(',').filter_map(|v| v.parse().ok()).collect();
        let [turn, far, high, ref more @ ..] = of[..] else { return None };
        Some([turn, far, high, more.first().copied().unwrap_or(1.9)])
    }

    fn load(&mut self, name: String) {
        let Some(home) = self.home.clone() else { return };
        let (c, without) = (self.config.clone(), self.without());
        self.keep();
        // before the new one, so that the graphics card never has to hold both
        if let Some(s) = self.scene.take() { s.clear(); }
        self.base().get_viewport().unwrap().set_disable_3d(true);
        (self.loading, self.open) = (Some(name.clone()), false);
        self.away(move || {
            let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| Loaded::read(&home, &c, &name, &without)));
            Got::Ready(got.unwrap_or(Err("its files could not be understood".into())))
        });
    }

    fn build(&mut self, l: Loaded) {
        let t0 = Instant::now();
        let lost = l.track.lost.len() + l.track.props.lost.len();
        if lost > 0 { self.say(format!("{lost} of the track's files {} missing or damaged", if lost == 1 { "is" } else { "are" })); }
        let (mut node, without): (Gd<Node3D>, _) = (self.to_gd().upcast(), self.without());
        self.base().get_viewport().unwrap().set_disable_3d(false);
        let (mut s, looks) = Scene::new(&mut node, l, &without);
        s.play.still = true;
        s.play.eyes = self.asks("eyes");
        s.close = self.close(0);
        self.config.set("track", &s.track.name);
        self.changed = Some(Instant::now());
        self.scene = Some(s);
        self.draw();
        self.wear(looks);
        let memory = RenderingServer::singleton().get_rendering_info(RenderingInfo::VIDEO_MEM_USED) / 1_000_000;
        godot_print!("handed to Godot in {:.1} s, {memory} MB on the card", t0.elapsed().as_secs_f64());
    }

    /// Dresses the bike and the ghost's as the settings say now.
    fn redress(&mut self) {
        let Some(home) = self.home.clone() else { return };
        self.looks += 1;
        let (n, c, other) = (self.looks, self.config.clone(), self.scene.as_ref().and_then(|s| s.play.ride.ghost.as_ref()).map(|g| g.bike().to_string()));
        let round = !crate::scene::left_out(&self.without(), "round");
        self.away(move || Got::Looks(n, Box::new(Looks::load(&home.files, &c, other.as_deref(), round))));
    }

    fn wear(&mut self, mut l: Looks) {
        self.missing = std::mem::take(&mut l.missing);
        if let Some(s) = &self.sound { s.load(std::mem::take(&mut l.sounds)); }
        if let Some(s) = &mut self.scene { s.wear(l); }
    }

    /// Has all drawn as the settings say now.
    fn draw(&mut self) {
        let (c, without) = (self.config.drawn(), self.without());
        self.fine = crate::quality::scale(&c);
        crate::quality::draw(&self.to_gd().upcast(), &c, &without);
        if let Some(s) = &mut self.scene { s.draw(&c); }
        if self.measured() { return; }
        let mode = if c.on("vsync") { VSyncMode::ENABLED } else { VSyncMode::DISABLED };
        if DisplayServer::singleton().window_get_vsync_mode() != mode { DisplayServer::singleton().window_set_vsync_mode(mode); }
        Machine::singleton().set_max_fps(c.num("fps_limit").clamp(0.0, 1000.0).round() as i32);
    }

    /// Takes on the settings to try next. False when there are none left.
    fn attempt(&mut self) -> bool {
        let Some(lot) = self.asked.get("try").and_then(|t| t.split(';').nth(self.tried).map(String::from)) else { return false };
        self.tried += 1;
        for (k, v) in lot.split(',').filter_map(|s| s.split_once(':')) {
            self.config.pick(k, v);
            if let Some(k) = known(k) { self.apply(Some(k.name)); }
        }
        true
    }

    /// The setting was changed; none stands for many of them.
    fn apply(&mut self, key: Option<&str>) {
        let now = Some(Instant::now());
        self.changed = now;
        if let Some(s) = &mut self.scene { s.play.ride.tune(&self.config); }
        if key.is_none_or(|k| known(k).is_some_and(|k| k.page == Page::Graphics)) { self.draw(); }
        if key == Some("full_screen") { self.fill(self.config.on("full_screen")); }
        if key.is_none_or(|k| known(k).is_some_and(|k| k.kind == Kind::Control)) { self.hands = Hands::new(&self.config); }
        if key.is_none_or(|k| ["bike", "number", "rider_model", "kit", "bike_model", "bike_colours", "hair", "hair_length", "hair_colour"].contains(&k) || k.ends_with("_texture")) { self.undressed = now; }
        if let (true, Some(home)) = (key.is_none_or(|k| k == "bike"), self.home.clone()) {
            let bike = self.config.text("bike").to_string();
            self.away(move || {
                let g = wearable(&home.files, &stem(&home.files, &bike));
                Got::Graphics(bike, g)
            });
        }
    }

    fn save(&mut self) {
        if self.changed.take().is_none() || self.measured() { return; }
        if let Some(Err(e)) = self.home.as_ref().map(|h| h.keep(&self.config)) {
            self.menu.note = format!("Your settings could not be saved: {e}");
        }
    }

    fn setup(&mut self, name: &str) {
        match self.home.as_ref().and_then(|h| h.setup(name)) {
            Some(s) => {
                self.config.lay(&s);
                self.menu.setup = name.into();
                self.apply(None);
                self.say(format!("Setup {name}"));
            }
            None => self.menu.note = format!("{name} could not be read"),
        }
    }

    /// The setup before or after the last one.
    fn turn_over(&mut self, by: i32) {
        let n = self.setups.len() as i32;
        if n > 0 {
            let k = self.setups.iter().position(|s| *s == self.menu.setup).map_or(if by > 0 { 0 } else { n - 1 }, |k| (k as i32 + by).rem_euclid(n));
            self.setup(&self.setups[k as usize].clone());
        }
    }

    fn list(&self) {
        let Some(home) = self.home.clone() else { return };
        self.away(move || Got::Tracks(home.files.tracks().into_par_iter().map(|name| {
            let (best, when) = home.best(&name);
            Row { title: home.files.title(&name), locked: home.files.locked(&name), name, best, when }
        }).collect()));
    }

    fn take(&mut self, got: Got) {
        match got {
            Got::None => self.gone = true,
            Got::Home(home) => {
                // by now Godot has given the window its own title, which says that this is its program for building games
                DisplayServer::singleton().window_set_title("MX Raw");
                self.config = home.config();
                self.setups = home.setups();
                let full = !self.measured() && home.full();
                self.config.set("full_screen", if full { "Yes" } else { "No" });
                if full { self.fill(true); }
                self.home = Some(home.clone());
                self.attempt();
                self.apply(None);
                (self.changed, self.undressed) = (None, None);
                self.list();
                self.away(move || {
                    let f = &home.files;
                    let mut gear = Gear::new();
                    for (key, part) in [("rider_texture", "rider_body"), ("head_texture", "rider_head"), ("wheel_texture", "wheels")] { gear.insert(key, wearable(f, part)); }
                    Got::Gear(bikes(f), gear)
                });
                if let Some(name) = self.first.take() { self.load(name); }
            }
            Got::Tracks(t) => self.tracks = t,
            Got::Gear(b, g) => {
                self.bikes = b;
                self.gear.extend(g);
            }
            Got::Graphics(bike, g) => if bike == self.config.text("bike") { self.gear.insert("bike_texture", g); },
            Got::Looks(n, l) => if n == self.looks { self.wear(*l) },
            Got::Shot(Ok(p)) => self.say(format!("Saved {}", p.display())),
            Got::Shot(Err(e)) => self.say(format!("No screenshot: {e}")),
            Got::Fell(Ok(())) => {}
            Got::Fell(Err(e)) => self.say(format!("The recording could not be saved: {e}")),
            Got::Ready(Ok(l)) => self.build(*l),
            Got::Ready(Err(e)) => {
                let name = self.loading.take().unwrap_or_default();
                self.show_menu(true);
                self.menu.note = format!("{name} could not be loaded: {e}");
            }
        }
    }

    fn show_menu(&mut self, on: bool) {
        if on && !self.open { self.keep(); }
        if on || self.scene.is_some() {
            self.open = on;
            self.menu.opened();
            self.thumb.waits();
            if let Some(s) = &mut self.scene { s.play.still = on; }
            if let Some(o) = &mut self.over { o.deaf(); }
        }
    }

    /// What keys and gamepads do, and what is due by now.
    fn act(&mut self, dt: f64) {
        let front = DisplayServer::singleton().window_is_focused();
        if self.front && !front {
            self.keys.clear(); // it will not hear them let go
            if !self.open && self.scene.is_some() && self.loading.is_none() && !self.measured() { self.show_menu(true); }
        }
        self.front = front;
        // a gamepad is heard behind other windows too, but there it is meant for them
        let input = Pressed { pads: if front { self.pads.read() } else { Default::default() }, keys: self.keys.clone() };
        let thumb = self.thumb.keys(&input, dt);
        let started = |i: &Pressed| i.pads.iter().any(|p| p.buttons >> START & 1 == 1);
        let start = started(&input) && !started(&self.was);
        self.was = input.clone();
        if let Some((key, w)) = &mut self.wait {
            let key = *key;
            if let Some(b) = w.heard(&input) {
                if b != Binding::parse("(k)escape") {
                    self.config.set(key, &b.to_string());
                    self.apply(Some(key));
                }
                (self.wait, self.menu.wait) = (None, None);
            }
        } else if start && self.loading.is_none() {
            self.show_menu(!self.open);
        } else if let (true, Some(o), Some(k)) = (self.open, &mut self.over, thumb) {
            o.press(k);
        }
        if !self.open && self.loading.is_none() { self.ride(&input, dt); }
        if self.undressed.is_some_and(|t| t.elapsed() > SETTLE) {
            self.undressed = None;
            self.redress();
        }
        if self.changed.is_some_and(|t| t.elapsed() > SETTLE) { self.save(); }
        if let Some(sound) = &self.sound {
            sound.hear(self.scene.as_ref().filter(|_| !self.open && self.loading.is_none()).map(|s| s.play.heard(&self.config)).unwrap_or_default());
        }
        let music_on = self.open && !self.measured();
        let music_gain = (self.config.num("music_volume") / 10.0).clamp(0.0, 1.0);
        if let Some(music) = &mut self.music {
            music.set_volume_db(if music_gain == 0.0 { -80.0 } else { (20.0 * music_gain.log10()) as f32 });
            if music_on {
                if !self.music_started { music.play(); self.music_started = true; }
                music.set_stream_paused(false);
            } else if self.music_started {
                music.set_stream_paused(true);
            }
        }
        let mut mouse = Input::singleton();
        let want = if self.open || self.scene.is_none() { MouseMode::VISIBLE } else { MouseMode::HIDDEN };
        if mouse.get_mouse_mode() != want { mouse.set_mouse_mode(want); }
    }

    /// What the keys and buttons do while the menu is shut.
    fn ride(&mut self, i: &Pressed, dt: f64) {
        let mut hit = |k| self.hands.pressed(k, i);
        let (pause, step, again, start, before, after, menu, shot) = (hit("pause_key"), hit("step_key"), hit("rewind_key"), hit("skip_key"), hit("prev_key"), hit("next_key"), hit("console_key"), hit("screenshot_key"));
        let own = self.hands.controls(i, dt);
        if let Some(b) = self.hands.stuck() { self.say(format!("Your {b} brake does not spring all the way back. The game lets go of it for you.")); }
        let (ghost, auto, fixed, keeps) = (self.asks("ghost") && self.measured(), self.asks("auto") || self.asks("bench"), self.asks("shots"), !self.measured());
        let pace = self.asked.get("pace").and_then(|v| v.parse().ok()).unwrap_or(32.0);
        let Some(s) = &mut self.scene else { return };
        let p = &mut s.play;
        let c = match &self.again {
            // a recorded ride, from a moment of it on
            Some((ride, from)) if fixed => {
                let k = |clock: f64| ((from + clock) * 32.0) as usize;
                if p.clock == 0.0 {
                    if let Some(s) = ride.steps.get(k(0.0)) { s.put(&mut p.ride.bike); }
                    p.ride.back_on();
                    (p.ride.wait, p.ride.gate) = (0.0, 0.0);
                }
                ride.steps.get(k(p.clock)).map_or(Controls::default(), |s| Controls { up: false, down: false, ..s.controls() })
            }
            _ if auto => auto::controls(&p.ride, pace),
            _ => own,
        };
        if pause { p.still = !p.still; }
        if step && p.still { p.one(&c); }
        if again { p.ride.back(); }
        if start { p.ride.start(); }
        // pictures are taken at the same places however long they take
        let better = p.go(if fixed { 1.0 / 60.0 } else { dt }, &c);
        if ghost { auto::lead(&mut p.ride, 0.7); }
        let (fell, whole, track) = (p.ride.crash.take(), p.ride.whole.take(), s.track.name.clone());
        if let (Some(lap), Some(home), true) = (better, &self.home, keeps) {
            if let Err(e) = home.keep_lap(&track, lap, &self.config) { self.say(format!("The lap could not be saved: {e}")); }
            self.list();
            self.redress(); // the ghost rides your bike now
        }
        if let (Some(ride), Some(home), true) = (whole, self.home.clone(), keeps) {
            let track = track.clone();
            self.away(move || Got::Fell(home.keep_ride(&track, ride)));
        }
        if let (Some(crash), Some(home), true) = (fell, self.home.clone(), keeps) {
            self.away(move || Got::Fell(home.keep_crash(&track, crash)));
        }
        if before || after { self.turn_over(if before { -1 } else { 1 }); }
        if shot {
            self.shot = true; // of the next picture, without the display over it
        }
        if menu { self.show_menu(true); }
    }

    /// Has the ride drawn. Says how many tiles of the ground were sent anew.
    fn show(&mut self, dt: f64) -> usize {
        let Some(mut s) = self.scene.take() else { return 0 };
        if s.settles() {
            self.loading = None;
            s.play.still = false;
            self.last = Instant::now();
            if self.asks("page") { self.show_menu(true); s.play.still = true; }
            if let Some(t) = self.asked.get("check").and_then(|v| v.parse::<f64>().ok()) {
                godot_print!("{}", auto::check(&mut s.play, t));
                self.base().get_tree().quit();
            }
        }
        let (mut eye, size) = (self.base().get_node_as::<Camera3D>("Eye"), self.base().get_window().unwrap().get_size());
        let size = Vector2i::new((size.x as f32 * self.fine) as i32, (size.y as f32 * self.fine) as i32);
        let tiles = s.follow(&mut eye, &self.config, dt, size);
        self.scene = Some(s);
        tiles
    }

    /// The menu or the display.
    fn lay_over(&mut self) {
        let Some(mut over) = self.over.take() else { return };
        let size = self.base().get_viewport().unwrap().get_visible_rect().size;
        let fps = 1.0 / self.slow.max(1e-4);
        let mut asks = vec![];
        over.draw(size, |ctx| {
            if let Some(name) = &self.loading {
                ui::loading(ctx, self.tracks.iter().find(|t| t.name == *name).map_or(name, |t| &t.title), "Loading the track");
            } else if self.gone {
                ui::loading(ctx, "MX Raw", "MX Simulator was not found. MX Raw rides its tracks and bikes, so install it first.");
            } else if self.home.is_none() {
                ui::loading(ctx, "MX Raw", "Looking through your tracks and gear");
            } else if self.open {
                let riding = self.scene.as_ref().map(|s| s.track.name.as_str());
                let known = Known { tracks: &self.tracks, setups: &self.setups, bikes: &self.bikes, gear: &self.gear, missing: &self.missing, riding };
                asks = ui::menu(ctx, &mut self.menu, &mut self.config, &known);
            } else if let Some(s) = &self.scene {
                let note = if s.play.still { "Paused" } else if self.note.1 > 0.0 { &self.note.0 } else { "" };
                ui::hud(ctx, &ui::Hud { note, ..s.play.hud(&self.config, fps) });
            }
        });
        over.show(!self.shot);
        self.over = Some(over);
        for a in asks { self.does(a); }
    }

    fn does(&mut self, a: Ask) {
        match a {
            Ask::Ride(name) => self.load(name),
            Ask::GoOn => self.show_menu(false),
            Ask::Start => {
                if let Some(s) = &mut self.scene { s.play.ride.start(); }
                self.show_menu(false);
            }
            Ask::Changed(key) => self.apply(Some(key)),
            Ask::Bind(key) => {
                self.menu.wait = Some(key);
                self.wait = Some((key, Wait::new(&self.was)));
            }
            Ask::Setup(name) => self.setup(&name),
            Ask::KeepSetup(name) => {
                let Some(home) = &self.home else { return };
                self.menu.note = match home.keep_setup(&name, &self.config) {
                    Ok(()) => format!("Saved the setup {name}"),
                    Err(e) => format!("It could not be saved: {e}"),
                };
                self.setups = home.setups();
            }
            Ask::TakeTheirs => {
                let Some(home) = &self.home else { return };
                let mut c = home.theirs();
                c.draw_as(&self.config);
                self.config = c;
                self.apply(None);
                self.menu.note = "These are the simulator's settings again".into();
            }
            Ask::Quit => self.base().get_tree().quit(),
        }
    }

    fn seen(&self) -> Option<(u32, u32, Vec<u8>)> {
        let mut i = self.base().get_viewport()?.get_texture()?.get_image()?;
        i.convert(Format::RGB8);
        Some((i.get_width() as u32, i.get_height() as u32, i.get_data().to_vec()))
    }

    fn keep_shot(&mut self) {
        let (Some(home), Some((w, h, px))) = (self.home.clone(), self.seen()) else { return };
        // packing it takes a moment, and the ride goes on
        self.away(move || Got::Shot(home.shot().and_then(|to| ::image::save_buffer(&to, &px, w, h, ::image::ExtendedColorType::Rgb8).map(|_| to).map_err(|e| e.to_string()))));
    }

    fn measure(&mut self, dt: f64, ours: f64, tiles: usize) {
        if self.loading.is_some() || self.home.is_none() { return; }
        let time = self.scene.as_ref().filter(|s| !s.play.still).map_or(self.started.elapsed().as_secs_f64(), |s| s.play.clock);
        if let Some(to) = self.asked.get("shots") {
            if self.shots.first().is_some_and(|t| time >= *t) {
                let t = self.shots[0];
                if let Some((w, h, px)) = self.seen() {
                    if let Err(e) = ::image::save_buffer(format!("{to}/godot_{t}.png"), &px, w, h, ::image::ExtendedColorType::Rgb8) { godot_print!("{e}"); }
                }
                self.shots.remove(0);
                let taken = self.asked.get("at").map_or(0, |a| a.split(',').count()) - self.shots.len();
                let close = self.close(taken);
                if let Some(s) = &mut self.scene { s.close = close; }
                if self.shots.is_empty() { self.base().get_tree().quit(); }
            }
        }
        let Some(all) = self.asked.get("bench").and_then(|v| v.parse::<f64>().ok()) else { return };
        let Some(s) = self.scene.as_mut().filter(|s| !s.play.still) else { return };
        if self.asked.contains_key("try") && self.since.is_none() {
            s.play.ride.start();
            s.play.ride.wait = 0.0;
            self.since = Some(time);
        }
        let time = time - self.since.unwrap_or(0.0);
        if time < 3.0 { return; }
        let v = self.base().get_viewport().unwrap().get_viewport_rid();
        self.spent.gpu.push(RenderingServer::singleton().viewport_get_measured_render_time_gpu(v));
        self.spent.all.push(dt * 1000.0);
        self.spent.ours.push(ours * 1000.0);
        self.spent.tiles += tiles;
        if time > all + 3.0 {
            let lot = self.asked.get("try").and_then(|t| t.split(';').nth(self.tried.max(1) - 1)).map_or(String::new(), |t| format!("{t}: "));
            let s = &mut self.spent;
            let at = |v: &mut Vec<f64>| { v.sort_by(f64::total_cmp); let n = v.len(); (v[n / 2], v[n * 99 / 100], v[n - 1]) };
            let (n, a, g, o) = (s.all.len(), at(&mut s.all), at(&mut s.gpu), at(&mut s.ours));
            let memory = RenderingServer::singleton().get_rendering_info(RenderingInfo::VIDEO_MEM_USED) / 1_000_000;
            godot_print!("{lot}{n} pictures, ms (half, 99 of 100, worst): all {:.2} {:.2} {:.2}, graphics card {:.2} {:.2} {:.2}, ours {:.2} {:.2} {:.2}; {} tiles sent; {memory} MB on the card", a.0, a.1, a.2, g.0, g.1, g.2, o.0, o.1, o.2, s.tiles);
            (self.spent, self.since) = (Spent::default(), None);
            if !self.attempt() { self.base().get_tree().quit(); }
        }
    }
}
