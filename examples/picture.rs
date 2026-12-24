//! Pictures of the game without a window, to look at while working on it:
//! `picture OUT.png [menu PAGE | track NAME SECONDS] [toward DEGREES] [gas SHARE] [eyes | beside] [WIDTHxHEIGHT] [key=value ...]`.
//! `toward` turns the bike a compass way first: 0 up the map, 90 right.
use std::sync::Arc;

use rutline::{bike::Controls, config::Page, demo::Demo, files::{installed, Files}, gpu::*, home::Home, look::{bikes, offered, Look}, over::Over, play::Play, ride::Ride, track::Track, ui::{self, Known, Leaf, Menu, Row}};
use wgpu::*;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (own, game) = installed().expect("no simulator here");
    let home = Home::open(std::env::temp_dir().join("rutline-picture"), Arc::new(Files::open(&own, &game)));
    let mut c = home.theirs();
    c.set("name", "Rider");
    c.set("number", "1");
    for k in ["rider_texture", "head_texture", "bike_texture", "wheel_texture"] { c.set(k, ""); }
    for (k, v) in a.iter().filter_map(|k| k.split_once('=')) { c.set(k, v); }
    let (w, h) = a.iter().filter_map(|s| s.split_once('x')).find_map(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?))).unwrap_or((1280u32, 760u32));
    let r = Renderer::new(Gpu::new(&Instance::new(&Default::default()), None).unwrap(), TextureFormat::Rgba8Unorm, 4);
    let ctx = egui::Context::default();
    ui::dress(&ctx);
    let mut over = Over::new(&r);
    let to = r.gpu.device.create_texture(&TextureDescriptor { label: None, size: Extent3d { width: w, height: h, depth_or_array_layers: 1 }, mip_level_count: 1, sample_count: 1, dimension: TextureDimension::D2,
        format: r.format, usage: TextureUsages::RENDER_ATTACHMENT | TextureUsages::COPY_SRC, view_formats: &[] });
    let (view, target) = (to.create_view(&Default::default()), r.target(w, h));
    let big = (h as f32 / 760.0).max(1.0);
    let input = || egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(w as f32, h as f32) / big)), viewports: [(egui::ViewportId::ROOT, egui::ViewportInfo { native_pixels_per_point: Some(big), ..Default::default() })].into_iter().collect(), ..Default::default() };
    let after = |s: &str| a.iter().position(|x| x == s).map(|i| (a[i + 1].clone(), a.get(i + 2).cloned().unwrap_or_default()));
    let gas = after("gas").map_or(0.4, |g| g.0.parse().unwrap());
    let mut ride = after("track").map(|(name, seconds)| {
        let track = Track::load(&home.files, &name).expect("track");
        let mut p = Play::new(Ride::new(&track, &c));
        let lap: Option<Demo> = home.lap(&name);
        p.chase(lap);
        p.eyes = a.iter().any(|s| s == "eyes");
        for _ in 0..(seconds.parse::<f64>().unwrap_or(0.0) * 60.0) as usize { p.go(1.0 / 60.0, &Controls { throttle: gas, ..Default::default() }); }
        if let Some(way) = after("toward").and_then(|w| w.0.parse::<f64>().ok()) {
            let at = p.ride.bike.at;
            p.ride.bike.place(&p.ride.ground, glam::DVec2::new(at.x, at.z), -way.to_radians());
            p.ride.back_on();
            for _ in 0..90 { p.go(1.0 / 60.0, &Controls::default()); }
        }
        let dress = r.dress(Look::load(&home.files, &c));
        let (b, q) = (&p.ride.bike, p.ride.pose(1.0));
        let nose = (b.turn * glam::DVec3::NEG_Z).y.asin().to_degrees();
        println!("time {:.2}, at {:.1}, {:.0} ft/s, nose {nose:.0}, rider {:.2}, eye {:.2} from the bike, fork {:.2}, fallen {}, gear {:?}, {:.0} rpm", p.ride.time, b.at, b.go.length(), b.rider, b.turn.inverse() * (q.eye - b.at), b.fork_share(), p.ride.fall.is_some(), b.gear, b.rpm());
        (r.scene(track).unwrap(), p, dress)
    });
    let page = after("menu").map(|m| m.0);
    let mut menu = Menu::default();
    menu.leaf = match page.as_deref() {
        Some("look") => Leaf::Page(Page::Look), Some("handling") => Leaf::Page(Page::Handling), Some("help") => Leaf::Page(Page::Help), Some("power") => Leaf::Page(Page::Power), Some("suspension") => Leaf::Page(Page::Suspension),
        Some("rider") => Leaf::Page(Page::Rider), Some("controls") => Leaf::Page(Page::Controls), Some("view") => Leaf::Page(Page::View), Some("sound") => Leaf::Page(Page::Sound), Some("setups") => Leaf::Setups, _ => Leaf::Ride,
    };
    let rows: Vec<Row> = if page.as_deref() == Some("tracks") { home.files.tracks().into_iter().map(|name| { let (best, when) = home.best(&name); Row { title: home.files.title(&name), locked: home.files.locked(&name), name, best, when } }).collect() } else { vec![] };
    let gear = [("rider_texture", offered(&home.files, "rider_body"))].into();
    let (bikes, setups, missing) = (bikes(&home.files), home.setups(), Look::load(&home.files, &c).missing);
    for last in [false, false, true] {
        let out = ctx.run(input(), |ctx| {
            if page.is_some() {
                drop(ui::menu(ctx, &mut menu, &mut c, &Known { tracks: &rows, setups: &setups, bikes: &bikes, gear: &gear, missing: &missing, riding: ride.as_ref().map(|r| r.0.track.name.as_str()) }));
            } else if let Some((_, p, _)) = &ride {
                ui::hud(ctx, &p.hud(&c, 60.0));
            } else {
                ui::loading(ctx, "Baker Hills", "Loading the track");
            }
        });
        let mut e = r.gpu.device.create_command_encoder(&Default::default());
        let bare = ride.is_none();
        if let Some((s, p, dress)) = &mut ride {
            let mut cam = p.camera(&c, 0.02);
            if a.iter().any(|s| s == "beside") {
                let b = &p.ride.bike;
                let right = (b.turn * glam::DVec3::X * glam::DVec3::new(1.0, 0.0, 1.0)).normalize();
                cam = rutline::track::Camera { eye: b.at + right * 8.0 + glam::DVec3::Y * 0.4, yaw: f64::atan2(-right.x, right.z).to_degrees(), pitch: 0.0, roll: 0.0, fov: 60.0 };
            }
            for d in std::mem::take(&mut p.ride.dug) { r.dug(s, &p.ride.ground, d); }
            r.stain(s, std::mem::take(&mut p.ride.spray.marks), 1000);
            for (b, f) in p.ride.faces(&s.track.props) { s.shows[b] = f; }
            r.focus(s, Some(ahead_of(&cam)));
            rutline::app::picture(p, &c, cam.eye, [Some(dress), None], |show| r.draw(&mut e, s, Some(&cam), true, show, &view, &target));
        }
        over.draw(&r, e, &view, [w, h], &ctx, out, bare);
        if last {
            r.read(r.gpu.device.create_command_encoder(&Default::default()), &to).unwrap().save(&a[0]).unwrap();
        }
    }
}
