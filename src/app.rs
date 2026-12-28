//! The game's window. It loads tracks away from it, reads keys and gamepads, lets the ride go on and draws it.
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::ViewportId;
use glam::DVec3;
use rayon::prelude::*;
use wgpu::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use winit::application::ApplicationHandler;
use winit::event::{ElementState, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::keyboard::{KeyCode, PhysicalKey};
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
use winit::platform::windows::{Color as Shade, WindowAttributesExtWindows};
use winit::window::{Fullscreen, Icon, Theme, Window, WindowAttributes, WindowId};

use crate::bind::{Binding, Input};
use crate::config::{known, Config, Kind};
use crate::engine::Engine;
use crate::files::{installed, Files};
use crate::gpu::{ahead_of, Actor, Dress, Gpu, Renderer, Scene, Show, Target};
use crate::hands::{name, Hands, Pads, Thumb, Wait};
use crate::home::{usual, Home};
use crate::look::{bikes, offered, stem, Look};
use crate::noise::{engine, Table};
use crate::over::Over;
use crate::play::Play;
use crate::ride::Ride;
use crate::sound::Sound;
use crate::track::{Res, Track};
use crate::ui::{self, Ask, Gear, Known, Menu, Row};

const SETTLE: Duration = Duration::from_millis(400); // after the last change, until it is saved and the bike dressed anew
const START: u32 = 4; // the button of a gamepad that opens the menu

/// How you and the lap to beat look and sound.
struct Looks {
    yours: Look,
    other: Option<Look>, // if its bike is not yours
    sounds: [Option<Table>; 2],
}

impl Looks {
    fn load(f: &Files, c: &Config, other: Option<&str>) -> Looks {
        let sound = |bike: &str| engine(f, Engine::of(bike).sound);
        let bike = c.text("bike");
        let theirs = other.filter(|b| *b != bike).map(|b| {
            let mut c = c.clone();
            c.set("bike", b);
            c.set("bike_texture", "");
            c
        });
        let (yours, other_look) = rayon::join(|| Look::load(f, c), || theirs.map(|c| Look::load(f, &c)));
        Looks { yours, other: other_look, sounds: [sound(bike), other.and_then(sound)] }
    }
}

struct Ready {
    name: String,
    track: Track,
    play: Play,
    looks: Looks,
}

/// What comes back from work done away from the window.
enum Got {
    Home(Home),
    None, // there is no simulator here
    Tracks(Vec<Row>),
    Gear(Vec<String>, Gear),
    Graphics(String, Vec<String>), // for a bike
    Ready(Res<Box<Ready>>),
    Looks(u32, Box<Looks>),
    Shot(Res<PathBuf>),
    Fell(Res<()>),
}

struct Shown {
    window: Arc<Window>,
    surface: Surface<'static>,
    config: SurfaceConfiguration,
    target: Target,
    r: Renderer,
    ui: egui_winit::State,
    over: Over,
}

struct App {
    tell: EventLoopProxy<Got>,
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
    shown: Option<Shown>,
    scene: Option<Scene>,
    play: Option<Play>,
    dress: Option<Dress>,
    other: Option<Dress>,
    loading: Option<String>,
    hands: Hands,
    pads: Pads,
    thumb: Thumb,
    keys: HashSet<String>,
    was: Input,
    wait: Option<(&'static str, Wait)>,
    sound: Sound,
    last: Instant,
    slow: f64, // seconds a picture takes, lately
    note: (String, f64), // and for how much longer
    failed: Option<String>,
}

pub fn run(first: Option<String>) -> Res<()> {
    let events = EventLoop::<Got>::with_user_event().build().map_err(|e| e.to_string())?;
    let config = Config::default();
    let mut app = App {
        tell: events.create_proxy(), first, home: None, gone: false, hands: Hands::new(&config), config, changed: None, undressed: None, looks: 0, menu: Menu::default(), open: true,
        tracks: vec![], setups: vec![], bikes: vec![], gear: Gear::default(), missing: vec![], shown: None, scene: None, play: None, dress: None, other: None, loading: None,
        pads: Pads::default(), thumb: Thumb::default(), keys: HashSet::new(), was: Input::default(), wait: None, sound: Sound::start(), last: Instant::now(), slow: 1.0 / 60.0,
        note: (String::new(), 0.0), failed: None,
    };
    app.away(|| installed().map_or(Got::None, |(own, game)| Got::Home(Home::open(usual(), Arc::new(Files::open(&own, &game))))));
    events.run_app(&mut app).map_err(|e| e.to_string())?;
    app.save();
    app.failed.map_or(Ok(()), Err)
}

impl Shown {
    fn new(el: &ActiveEventLoop) -> Res<Shown> {
        let want = WindowAttributes::default().with_title("Rutline").with_inner_size(winit::dpi::LogicalSize::new(1280, 760))
            .with_min_inner_size(winit::dpi::LogicalSize::new(900, 560)).with_theme(Some(Theme::Dark))
            .with_window_icon(Icon::from_rgba(ui::icon(64), 64, 64).ok())
            .with_title_background_color(Some(Shade::from_rgb(ui::NIGHT.r(), ui::NIGHT.g(), ui::NIGHT.b())));
        let window = Arc::new(el.create_window(want).map_err(|e| e.to_string())?);
        let instance = Instance::new(&Default::default());
        let surface = instance.create_surface(window.clone()).map_err(|e| e.to_string())?;
        let gpu = Gpu::new(&instance, Some(&surface))?;
        let size = window.inner_size();
        let mut config = surface.get_default_config(&gpu.adapter, size.width.max(1), size.height.max(1)).ok_or("this graphics card cannot draw in a window")?;
        // colours are mixed as they are stored in the pictures, as the simulator does
        config.format = surface.get_capabilities(&gpu.adapter).formats.iter().copied()
            .find(|f| matches!(f, TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm)).unwrap_or(config.format);
        config.present_mode = PresentMode::AutoVsync;
        config.desired_maximum_frame_latency = 1; // what you do should show at once
        surface.configure(&gpu.device, &config);
        let r = Renderer::new(gpu, config.format, 4);
        let ctx = egui::Context::default();
        ui::dress(&ctx);
        let most = r.gpu.device.limits().max_texture_dimension_2d as usize;
        let ui = egui_winit::State::new(ctx, ViewportId::ROOT, &window, Some(window.scale_factor() as f32), None, Some(most));
        let (over, target) = (Over::new(&r), r.target(config.width, config.height));
        Ok(Shown { window, surface, config, target, r, ui, over })
    }

    fn resize(&mut self, w: u32, h: u32) {
        if w > 0 && h > 0 {
            (self.config.width, self.config.height) = (w, h);
            self.surface.configure(&self.r.gpu.device, &self.config);
            self.target = self.r.target(w, h);
        }
    }

    fn fill(&self, on: bool) {
        self.window.set_fullscreen(on.then_some(Fullscreen::Borderless(None)));
    }
}

impl App {
    /// Does something without holding up the window.
    fn away(&self, f: impl FnOnce() -> Got + Send + 'static) {
        let tell = self.tell.clone();
        std::thread::spawn(move || drop(tell.send_event(f())));
    }

    fn say(&mut self, note: String) {
        self.note = (note, 6.0);
    }

    fn load(&mut self, name: String) {
        let Some(home) = self.home.clone() else { return };
        let c = self.config.clone();
        (self.scene, self.play) = (None, None); // before the new one, so that the graphics card never has to hold both
        (self.loading, self.open) = (Some(name.clone()), false);
        self.away(move || {
            let read = || -> Res<Box<Ready>> {
                let f = &home.files;
                let (track, lap) = rayon::join(|| Track::load(f, &name), || home.lap(&name));
                let (track, bike) = (track?, lap.as_ref().map(|l| l.bike().to_string()));
                let (play, looks) = rayon::join(|| {
                    let mut p = Play::new(Ride::new(&track, &c));
                    p.chase(lap);
                    p
                }, || Looks::load(f, &c, bike.as_deref()));
                Ok(Box::new(Ready { name, track, play, looks }))
            };
            let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read));
            Got::Ready(got.unwrap_or(Err("its files could not be understood".into())))
        });
    }

    /// Dresses the bike and the ghost's as the settings say now.
    fn redress(&mut self) {
        let Some(home) = self.home.clone() else { return };
        self.looks += 1;
        let (n, c, other) = (self.looks, self.config.clone(), self.play.as_ref().and_then(|p| p.ride.ghost.as_ref()).map(|g| g.bike().to_string()));
        self.away(move || Got::Looks(n, Box::new(Looks::load(&home.files, &c, other.as_deref()))));
    }

    fn wear(&mut self, l: Looks) {
        let Some(w) = &self.shown else { return };
        self.missing = l.yours.missing.clone();
        (self.dress, self.other) = (Some(w.r.dress(l.yours)), l.other.map(|o| w.r.dress(o)));
        self.sound.load(l.sounds);
    }

    /// The setting was changed; none stands for many of them.
    fn apply(&mut self, key: Option<&str>) {
        let now = Some(Instant::now());
        self.changed = now;
        if let Some(p) = &mut self.play {
            p.ride.tune(&self.config);
        }
        if key.is_none_or(|k| known(k).is_some_and(|k| k.kind == Kind::Control)) {
            self.hands = Hands::new(&self.config);
        }
        if key.is_none_or(|k| ["bike", "number"].contains(&k) || k.ends_with("_texture")) {
            self.undressed = now;
        }
        if let (true, Some(home)) = (key.is_none_or(|k| k == "bike"), self.home.clone()) {
            let bike = self.config.text("bike").to_string();
            self.away(move || {
                let g = offered(&home.files, &stem(&home.files, &bike));
                Got::Graphics(bike, g)
            });
        }
    }

    fn save(&mut self) {
        if self.changed.take().is_some() {
            if let Some(Err(e)) = self.home.as_ref().map(|h| h.keep(&self.config)) {
                self.menu.note = format!("Your settings could not be saved: {e}");
            }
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
                self.config = home.config();
                self.setups = home.setups();
                if let Some(w) = &self.shown {
                    w.fill(home.full());
                }
                self.home = Some(home.clone());
                self.apply(None);
                (self.changed, self.undressed) = (None, None);
                self.list();
                self.away(move || {
                    let f = &home.files;
                    let mut gear = Gear::new();
                    for (key, part) in [("rider_texture", "rider_body"), ("head_texture", "rider_head"), ("wheel_texture", "wheels")] {
                        gear.insert(key, offered(f, part));
                    }
                    Got::Gear(bikes(f), gear)
                });
                if let Some(name) = self.first.take() {
                    self.load(name);
                }
            }
            Got::Tracks(t) => self.tracks = t,
            Got::Gear(b, g) => {
                self.bikes = b;
                self.gear.extend(g);
            }
            Got::Graphics(bike, g) => if bike == self.config.text("bike") {
                self.gear.insert("bike_texture", g);
            },
            Got::Looks(n, l) => if n == self.looks { self.wear(*l) },
            Got::Shot(Ok(p)) => self.say(format!("Saved {}", p.display())),
            Got::Shot(Err(e)) => self.say(format!("No screenshot: {e}")),
            Got::Fell(Ok(())) => {}
            Got::Fell(Err(e)) => self.say(format!("The fall could not be saved: {e}")),
            Got::Ready(got) => {
                let name = self.loading.take().unwrap_or_default();
                let scene = got.and_then(|g| {
                    let s = self.shown.as_ref().ok_or("there is no window")?.r.scene(g.track)?;
                    Ok((s, g.play, g.looks, g.name))
                });
                match scene {
                    Ok((s, p, l, name)) => {
                        let lost = s.track.lost.len() + s.track.props.lost.len();
                        if lost > 0 {
                            self.say(format!("{lost} of the track's files {} missing or damaged", if lost == 1 { "is" } else { "are" }));
                        }
                        self.config.set("track", &name);
                        self.changed = Some(Instant::now());
                        (self.scene, self.play) = (Some(s), Some(p));
                        self.wear(l);
                        self.last = Instant::now();
                    }
                    Err(e) => {
                        self.menu.note = format!("{name} could not be loaded: {e}");
                        self.open = true;
                    }
                }
            }
        }
    }

    fn show_menu(&mut self, on: bool) {
        if on || self.play.is_some() {
            self.open = on;
            self.menu.note.clear();
            if let Some(p) = &mut self.play {
                p.still = on;
            }
        }
        if let Some(w) = &self.shown {
            w.window.set_cursor_visible(on);
        }
    }

    fn shoot(&mut self) {
        let (Some(home), Some(w), Some(s), Some(p)) = (&self.home, &self.shown, &self.scene, &mut self.play) else { return };
        let camera = p.camera(&self.config, 0.0);
        let mut got = None;
        picture(p, &self.config, camera.eye, [self.dress.as_ref(), self.other.as_ref()], |show| got = Some(w.r.snap(s, Some(&camera), show, w.config.width, w.config.height)));
        let Some((im, home)) = got.and_then(Result::ok).zip(Some(home.clone())) else { return };
        // packing it takes a moment, and the ride goes on
        self.away(move || Got::Shot(home.shot().and_then(|to| im.save(&to).map(|_| to).map_err(|e| e.to_string()))));
    }

    /// What the keys and buttons do while the menu is shut.
    fn ride(&mut self, i: &Input, dt: f64) {
        let mut hit = |k| self.hands.pressed(k, i);
        let (pause, step, again, start, before, after, menu, shot) = (hit("pause_key"), hit("step_key"), hit("rewind_key"), hit("skip_key"), hit("prev_key"), hit("next_key"), hit("console_key"), hit("screenshot_key"));
        let c = self.hands.controls(i);
        let Some(p) = &mut self.play else { return };
        if pause {
            p.still = !p.still;
        }
        if step && p.still {
            p.one(&c);
        }
        if again {
            p.ride.back();
        }
        if start {
            p.ride.start();
        }
        let better = p.go(dt, &c);
        let fell = p.ride.crash.take();
        if let (Some(lap), Some(home), Some(s)) = (better, &self.home, &self.scene) {
            let kept = home.keep_lap(&s.track.name, lap, &self.config);
            if let Err(e) = kept {
                self.say(format!("The lap could not be saved: {e}"));
            }
            self.list();
            self.redress(); // the ghost rides your bike now
        }
        if let (Some(crash), Some(home), Some(s)) = (fell, self.home.clone(), &self.scene) {
            let track = s.track.name.clone();
            self.away(move || Got::Fell(home.keep_crash(&track, crash)));
        }
        if before || after {
            self.turn_over(if before { -1 } else { 1 });
        }
        if shot {
            self.shoot();
        }
        if menu {
            self.show_menu(true);
        }
    }

    /// Changes with the ride what the graphics card holds of the track.
    fn follow(&mut self) {
        let (Some(w), Some(s), Some(p)) = (&self.shown, &mut self.scene, &mut self.play) else { return };
        for a in std::mem::take(&mut p.ride.dug) {
            w.r.dug(s, &p.ride.ground, a);
        }
        w.r.stain(s, std::mem::take(&mut p.ride.spray.marks), self.config.num("treadmark_limit").max(0.0) as usize);
        for (board, face) in p.ride.faces(&s.track.props) {
            s.shows[board] = face;
        }
    }

    fn draw(&mut self, el: &ActiveEventLoop) {
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        self.slow += (dt.min(1.0) - self.slow) * 0.05;
        self.note.1 -= dt;
        let input = Input { pads: self.pads.read(), keys: self.keys.clone() };
        let thumb = self.thumb.keys(&input, dt);
        let started = |i: &Input| i.pads.iter().any(|p| p.buttons >> START & 1 == 1);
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
        }
        if !self.open && self.loading.is_none() {
            self.ride(&input, dt);
            self.follow();
        }
        if self.undressed.is_some_and(|t| t.elapsed() > SETTLE) {
            self.undressed = None;
            self.redress();
        }
        if self.changed.is_some_and(|t| t.elapsed() > SETTLE) {
            self.save();
        }
        self.sound.hear(self.play.as_ref().filter(|_| !self.open).map(|p| p.heard(&self.config)).unwrap_or_default());

        let Some(mut w) = self.shown.take() else { return };
        let frame = match w.surface.get_current_texture() {
            Ok(f) => f,
            Err(_) => {
                // the window was resized or hidden, or the graphics card was busy: try again shortly
                w.surface.configure(&w.r.gpu.device, &w.config);
                std::thread::sleep(Duration::from_millis(20));
                self.shown = Some(w);
                return;
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let mut events = w.ui.take_egui_input(&w.window);
        if self.open && self.wait.is_none() {
            let press = |key, pressed| egui::Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Default::default() };
            events.events.extend(thumb.into_iter().flat_map(|k| [press(k, true), press(k, false)]));
        }
        let ctx = w.ui.egui_ctx().clone();
        let fps = 1.0 / self.slow.max(1e-4);
        let mut asks = vec![];
        let out = ctx.run(events, |ctx| {
            if let Some(name) = &self.loading {
                ui::loading(ctx, self.tracks.iter().find(|t| t.name == *name).map_or(name, |t| &t.title), "Loading the track");
            } else if self.gone {
                ui::loading(ctx, "Rutline", "MX Simulator was not found. Rutline rides its tracks and bikes, so install it first.");
            } else if self.home.is_none() {
                ui::loading(ctx, "Rutline", "Looking through your tracks and gear");
            } else if self.open {
                let riding = self.play.as_ref().and(self.scene.as_ref()).map(|s| s.track.name.as_str());
                let known = Known { tracks: &self.tracks, setups: &self.setups, bikes: &self.bikes, gear: &self.gear, missing: &self.missing, riding };
                asks = ui::menu(ctx, &mut self.menu, &mut self.config, &known);
            } else if let Some(p) = &self.play {
                let note = if p.still { "Paused" } else if self.note.1 > 0.0 { &self.note.0 } else { "" };
                ui::hud(ctx, &ui::Hud { note, ..p.hud(&self.config, fps) });
            }
        });
        w.ui.handle_platform_output(&w.window, out.platform_output.clone());
        let mut e = w.r.gpu.device.create_command_encoder(&Default::default());
        let scene = self.scene.as_mut().zip(self.play.as_mut());
        let bare = scene.is_none();
        if let Some((s, p)) = scene {
            let camera = p.camera(&self.config, dt);
            w.r.focus(s, Some(ahead_of(&camera)));
            picture(p, &self.config, camera.eye, [self.dress.as_ref(), self.other.as_ref()], |show| w.r.draw(&mut e, s, Some(&camera), true, show, &view, &w.target));
        }
        w.over.draw(&w.r, e, &view, [w.config.width, w.config.height], &ctx, out, bare);
        w.window.pre_present_notify();
        frame.present();
        // Wait for the screen. Some drivers are set not to, so Windows itself is asked, and with the screen off it has nothing to wait for.
        let _ = unsafe { DwmFlush() };
        std::thread::sleep(Duration::from_millis(2).saturating_sub(self.last.elapsed()));
        self.shown = Some(w);
        for a in asks {
            self.does(a, el);
        }
    }

    fn does(&mut self, a: Ask, el: &ActiveEventLoop) {
        match a {
            Ask::Ride(name) => self.load(name),
            Ask::GoOn => self.show_menu(false),
            Ask::Start => {
                if let Some(p) = &mut self.play {
                    p.ride.start();
                }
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
                self.config = home.theirs();
                self.apply(None);
                self.menu.note = "These are the simulator's settings again".into();
            }
            Ask::Quit => el.exit(),
        }
    }
}

/// Everything that moves on the track in one picture.
pub fn picture(p: &Play, c: &Config, eye: DVec3, dress: [Option<&Dress>; 2], then: impl FnOnce(&Show)) {
    let (pose, rival, specks) = (p.ride.pose(p.part()), p.rival(c), p.ride.spray.specks(p.part(), eye));
    let you = dress[0].map(|d| Actor { dress: d, pose: &pose, own_eyes: p.inside(), hidden: c.on("hide_rider"), solid: 1.0 });
    let other = dress[1].or(dress[0]).zip(rival.as_ref()).map(|(d, r)| Actor { dress: d, pose: &r.1, own_eyes: false, hidden: false, solid: r.2 as f32 });
    then(&Show { time: p.clock, gate: p.ride.gate, actors: you.into_iter().chain(other).collect(), specks: specks.iter().map(|(pic, s)| (*pic, &s[..])).collect(), glare: c.on("lens_flare") });
}

impl ApplicationHandler<Got> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.shown.is_none() {
            match Shown::new(el) {
                Ok(s) => {
                    s.fill(self.home.as_ref().is_some_and(Home::full));
                    self.shown = Some(s);
                }
                Err(e) => {
                    self.failed = Some(e);
                    el.exit();
                }
            }
        }
    }

    fn user_event(&mut self, _: &ActiveEventLoop, got: Got) {
        self.take(got);
    }

    fn window_event(&mut self, el: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        let Some(w) = &mut self.shown else { return };
        let key = matches!(event, WindowEvent::KeyboardInput { .. });
        if !key || self.open && self.wait.is_none() {
            let _ = w.ui.on_window_event(&w.window, &event);
        }
        match event {
            WindowEvent::CloseRequested => el.exit(),
            WindowEvent::Resized(s) => w.resize(s.width, s.height),
            WindowEvent::Focused(false) => {
                self.keys.clear();
                if !self.open && self.play.is_some() {
                    self.show_menu(true);
                }
            }
            WindowEvent::RedrawRequested => self.draw(el),
            WindowEvent::KeyboardInput { event, .. } => {
                let PhysicalKey::Code(code) = event.physical_key else { return };
                let Some(k) = name(code, &event.key_without_modifiers()) else { return };
                if event.state == ElementState::Released {
                    self.keys.remove(&k);
                    return;
                }
                self.keys.insert(k);
                if event.repeat {
                    return;
                }
                let alt = self.keys.contains("left alt") || self.keys.contains("right alt");
                if code == KeyCode::F11 || code == KeyCode::Enter && alt {
                    let on = w.window.fullscreen().is_none();
                    w.fill(on);
                    if let Some(Err(e)) = self.home.as_ref().map(|h| h.keep_full(on)) {
                        self.say(e);
                    }
                } else if !self.open {
                    match (code, &mut self.play) {
                        (KeyCode::Escape, _) => self.show_menu(true),
                        (KeyCode::Tab, Some(p)) => p.eyes = !p.eyes,
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if self.failed.is_some() {
            return el.exit();
        }
        if let Some(w) = &self.shown {
            // the screen sets the pace, unless nothing of the window can be seen
            let hidden = w.window.is_minimized() == Some(true);
            if !hidden {
                w.window.request_redraw();
            }
            el.set_control_flow(if hidden { ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(200)) } else { ControlFlow::Poll });
        }
    }
}
