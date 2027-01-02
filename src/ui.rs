//! The menu, and what is shown over a ride. Colours and lettering are those of the track viewer.
use std::collections::HashMap;
use std::sync::Arc;
use std::time::SystemTime;

use egui::epaint::Mesh;
use egui::{pos2, vec2, Align2, CentralPanel, Color32, Context, CursorIcon, EventFilter, FontData, FontDefinitions, FontFamily, FontId, Frame, Id, Key, LayerId, Order, Painter, Pos2, Rect, Response, ScrollArea, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui};
use glam::DVec2;
use std::path::PathBuf;

use crate::bind::Binding;
use crate::config::{Config, Kind, Page, KEYS};
use crate::home::SavedRecording;

pub const NIGHT: Color32 = Color32::from_rgb(17, 17, 19);
const NIGHT_2: Color32 = Color32::from_rgb(38, 36, 38);
const INK: Color32 = Color32::from_rgb(249, 243, 246);
const INK_2: Color32 = Color32::from_rgb(215, 206, 211);
const RED: Color32 = Color32::from_rgb(237, 28, 46);
const RED_2: Color32 = Color32::from_rgb(255, 95, 104);
const ON_RED: Color32 = Color32::from_rgb(25, 6, 7);
const SAND: Color32 = Color32::from_rgb(189, 158, 126);
const RADIUS: f32 = 6.0;
const EDGE: f32 = 24.0;
const SIDE: f32 = 220.0; // the column of pages
const WIDE: f32 = 860.0; // and the most a page takes
const ROW: f32 = 42.0; // a row of a list
const BAR: f32 = 14.0; // room for a scroll bar beside it

/// The icon, a jump in racing red, `n` pixels a side, with four channels.
pub fn icon(n: u32) -> Vec<u8> {
    let top = |x: f32| {
        let ease = |q: f32| { let q = q.clamp(0.0, 1.0); q * q * (3.0 - 2.0 * q) };
        25.0 - 14.0 * ease((x - 1.0) / 14.0) * ease((31.0 - x) / 12.0)
    };
    (0..n * n).flat_map(|k| {
        let (x, y) = (((k % n) as f32 + 0.5) * 32.0 / n as f32, ((k / n) as f32 + 0.5) * 32.0 / n as f32);
        let solid = if (1.0..31.0).contains(&x) && y < 25.0 { (y - top(x) + 0.5).clamp(0.0, 1.0) } else { 0.0 };
        [237, 28, 46, (solid * 255.0) as u8]
    }).collect()
}

pub fn dress(ctx: &Context) {
    let mut f = FontDefinitions::default();
    for (name, data) in [("regular", &include_bytes!("../fonts/Archivo-Regular.ttf")[..]), ("bold", include_bytes!("../fonts/Archivo-Bold.ttf")),
                         ("wide", include_bytes!("../fonts/Archivo-ExtraBoldWide.ttf"))] {
        f.font_data.insert(name.into(), Arc::new(FontData::from_static(data)));
        let mut order = vec![name.to_string()];
        order.extend(f.families[&FontFamily::Proportional].clone()); // for letters Archivo lacks
        f.families.insert(FontFamily::Name(name.into()), order);
    }
    ctx.set_fonts(f);
    let mut v = egui::Visuals::dark();
    v.override_text_color = Some(INK);
    (v.selection.bg_fill, v.selection.stroke.color) = (RED.gamma_multiply(0.45), INK);
    v.text_cursor.stroke.color = RED;
    ctx.set_visuals(v);
}

fn font(name: &str, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(name.into()))
}

/// Minutes, seconds and thousandths.
pub fn clock(seconds: f64) -> String {
    let ms = (seconds.max(0.0) * 1000.0).round() as u64;
    format!("{}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Leaf {
    #[default]
    Ride,
    Setups,
    Replays,
    Challenges,
    Race,
    Page(Page),
}

pub const LEAVES: [(&str, Leaf); 15] = [
    ("Tracks", Leaf::Ride), ("Setups", Leaf::Setups), ("Replay Lab", Leaf::Replays), ("Challenges", Leaf::Challenges), ("Race", Leaf::Race), ("Bike and gear", Leaf::Page(Page::Look)), ("Handling", Leaf::Page(Page::Handling)), ("Rider aids", Leaf::Page(Page::Help)),
    ("Power and brakes", Leaf::Page(Page::Power)), ("Suspension", Leaf::Page(Page::Suspension)), ("Rider", Leaf::Page(Page::Rider)), ("Controls", Leaf::Page(Page::Controls)),
    ("View", Leaf::Page(Page::View)), ("Graphics", Leaf::Page(Page::Graphics)), ("Sound", Leaf::Page(Page::Sound)),
];

/// A track to choose.
pub struct Row {
    pub name: String, // of its folder
    pub title: String,
    pub locked: bool, // by its maker, so that nothing but the simulator can read it
    pub best: Option<f64>, // the fastest lap kept of it
    pub when: Option<SystemTime>, // it was kept
}

/// What there is of each part of the gear.
pub type Gear = HashMap<&'static str, Vec<(String, bool)>>;

pub struct Known<'a> {
    pub tracks: &'a [Row],
    pub setups: &'a [String],
    pub bikes: &'a [String],
    pub gear: &'a Gear,
    pub missing: &'a [String], // what the settings name and cannot be shown
    pub riding: Option<&'a str>,
    pub recordings: &'a [SavedRecording],
    pub replay: Option<ReplayStatus<'a>>,
    pub challenge: Option<&'a str>,
    pub race: Option<&'a str>,
    pub best: Option<f64>,
    pub challenge_bests: [Option<f64>; 3],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Challenge {
    CleanLap,
    BeatLap,
    Consistency,
}

impl Challenge {
    pub fn key(self) -> &'static str {
        match self { Challenge::CleanLap => "clean", Challenge::BeatLap => "beat", Challenge::Consistency => "consistency" }
    }
}

#[derive(Clone, Copy)]
pub struct ReplayStatus<'a> {
    pub name: &'a str,
    pub track: &'a str,
    pub at: f64,
    pub duration: f64,
    pub playing: bool,
}

#[derive(Default)]
pub struct Menu {
    pub leaf: Leaf,
    pub search: String,
    pub setup: String, // the name to save one under
    pub note: String,
    pub wait: Option<&'static str>, // for something to be pressed for it
    pick: Option<&'static str>, // choosing one of a list for it
    typing: Option<(&'static str, String)>,
    seen: bool, // the page has been shown before
    inside: bool, // a row of the page is chosen, not something in the column beside it
}

impl Menu {
    /// It is opened anew: on the same page, but with nothing searched for or half typed.
    pub fn opened(&mut self) {
        self.note.clear();
        self.search.clear();
        (self.pick, self.typing, self.seen) = (None, None, false);
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Ask {
    Ride(String),
    Replay(PathBuf),
    ReplaySeek(f64),
    ReplayRestart,
    ReplayStop,
    Challenge(Challenge),
    Race,
    StopEvent,
    GoOn,
    Start,
    Changed(&'static str),
    Bind(&'static str),
    Setup(String),
    KeepSetup(String),
    TakeTheirs,
    Quit,
}

fn fade(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.colored_vertex(r.left_top(), top);
    m.colored_vertex(r.right_top(), top);
    m.colored_vertex(r.left_bottom(), bottom);
    m.colored_vertex(r.right_bottom(), bottom);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 3, 2);
    p.add(m);
}

/// Only for the mouse: the arrow keys pass it by.
const MOUSE: Sense = Sense::CLICK;

/// Something to press at a place, and whether it was.
fn press(ui: &Ui, id: Id, r: Rect, by: Sense) -> (Response, bool) {
    let got = ui.interact(r, id, by).on_hover_cursor(CursorIcon::PointingHand);
    if got.gained_focus() {
        ui.scroll_to_rect(r.expand(ROW), None);
    }
    if got.has_focus() {
        ui.painter().rect_stroke(r.expand(2.0), RADIUS, Stroke::new(2.0_f32, INK), StrokeKind::Middle);
    }
    let hit = got.clicked();
    (got, hit)
}

fn button(ui: &Ui, id: Id, r: Rect, text: &str, on: bool, by: Sense) -> bool {
    let (got, hit) = press(ui, id, r, by);
    let (back, ink) = match (on, got.hovered()) {
        (true, true) => (RED_2, ON_RED),
        (true, false) | (false, true) => (RED, ON_RED),
        _ => (NIGHT_2, INK),
    };
    let r = if got.is_pointer_button_down_on() { r.translate(vec2(0.0, 1.0)) } else { r };
    ui.painter().rect_filled(r, RADIUS, back);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, text, font("bold", 14.0), ink);
    hit
}

/// How wide a button with that on it is.
fn width(ui: &Ui, text: &str) -> f32 {
    ui.painter().layout_no_wrap(text.into(), font("bold", 14.0), INK).size().x + 28.0
}

fn field(ui: &mut Ui, id: Id, r: Rect, text: &mut String, hint: &str) -> Response {
    ui.painter().rect_filled(r, RADIUS, NIGHT_2);
    let hint = egui::RichText::new(hint).font(font("regular", 15.0)).color(INK_2.gamma_multiply(0.7));
    let edit = TextEdit::singleline(text).id(id).font(font("regular", 15.0)).frame(false).hint_text(hint).vertical_align(egui::Align::Center);
    let room = r.shrink2(vec2(12.0, 6.0));
    let got = ui.new_child(egui::UiBuilder::new().max_rect(room)).add_sized(room.size(), edit); // what comes after it stays where it is
    if got.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, ..Default::default() })); // up and down lead out of it
        ui.painter().rect_stroke(r, RADIUS, Stroke::new(2.0_f32, INK), StrokeKind::Middle);
    }
    got
}

/// The next value there is a step for.
fn near(v: f64, (low, high, step): (f64, f64, f64)) -> f64 {
    ((v / step).round() * step).clamp(low, high)
}

/// Where a value lies between two others, to be dragged.
fn slider(ui: &Ui, id: Id, r: Rect, v: f64, (low, high, step): (f64, f64, f64)) -> Option<f64> {
    let got = ui.interact(r, id, Sense::CLICK | Sense::DRAG).on_hover_cursor(CursorIcon::ResizeHorizontal);
    let line = Rect::from_center_size(r.center(), vec2(r.width() - 18.0, 6.0));
    let to = got.interact_pointer_pos().filter(|_| got.is_pointer_button_down_on()).map(|p| low + ((p.x - line.left()) / line.width()).clamp(0.0, 1.0) as f64 * (high - low));
    let p = ui.painter();
    let knob = pos2(line.left() + ((v - low) / (high - low)).clamp(0.0, 1.0) as f32 * line.width(), line.center().y);
    p.rect_filled(line, 3.0, NIGHT_2);
    p.rect_filled(Rect::from_min_max(line.min, pos2(knob.x, line.bottom())), 3.0, SAND);
    p.circle_filled(knob, 8.0, if got.hovered() || got.dragged() { RED_2 } else { RED });
    to.map(|t| near(t, (low, high, step)))
}

/// What the keys want of a row that is chosen: steps to the right, and whether Enter was pressed.
type Keys = (i32, bool);

/// A row of settings: what it is called, with a word about it, and room for its control on the right.
fn row(ui: &mut Ui, m: &mut Menu, key: &crate::config::Key) -> (Rect, Keys) {
    let (label, tip) = (key.label, key.tip);
    let wide = ui.available_width();
    let left = wide * 0.52;
    let tip = (!tip.is_empty()).then(|| ui.painter().layout(tip.into(), font("regular", 13.0), INK_2, left - 20.0));
    let high = tip.as_ref().map_or(ROW, |t| t.size().y + 42.0);
    let (r, _) = ui.allocate_exact_size(vec2(wide, high), Sense::hover());
    let mut keys = (0, false);
    if !["name", "number"].contains(&key.name) { // those are for typing in
        let id = Id::new(("row", key.name));
        let got = ui.interact(r, id, Sense::focusable_noninteractive());
        if got.gained_focus() {
            ui.scroll_to_rect(r.expand(ROW), None);
        }
        if got.has_focus() {
            m.inside = true;
            ui.memory_mut(|m| m.set_focus_lock_filter(id, EventFilter { horizontal_arrows: true, ..Default::default() }));
            keys = ui.input(|i| (i.num_presses(Key::ArrowRight) as i32 - i.num_presses(Key::ArrowLeft) as i32, i.key_pressed(Key::Enter)));
            ui.painter().rect_filled(r.expand2(vec2(10.0, -2.0)), RADIUS, NIGHT_2.gamma_multiply(0.8));
        }
    }
    let p = ui.painter();
    match tip {
        Some(t) => {
            p.text(r.min + vec2(0.0, 10.0), Align2::LEFT_TOP, label, font("bold", 15.0), INK);
            p.galley(r.min + vec2(0.0, 30.0), t, INK_2);
        }
        None => drop(p.text(r.left_center(), Align2::LEFT_CENTER, label, font("bold", 15.0), INK)),
    }
    p.hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, NIGHT_2));
    (Rect::from_center_size(pos2((r.left() + left + r.right()) / 2.0, r.center().y), vec2(wide - left, 32.0)), keys)
}

/// One of more than fit beside each other: what is chosen, and to the ones before and after it, round and round.
fn turn(ui: &Ui, name: &'static str, r: Rect, of: &[&str], now: Option<usize>, keys: Keys) -> Option<usize> {
    let r = Rect::from_min_max(pos2(r.left().max(r.right() - 230.0), r.top()), r.max);
    let w = r.height();
    let last = button(ui, Id::new(("last", name)), Rect::from_min_size(r.min, vec2(w, w)), "<", false, MOUSE);
    let next = button(ui, Id::new(("next", name)), Rect::from_min_size(pos2(r.right() - w, r.top()), vec2(w, w)), ">", false, MOUSE);
    let k = now.unwrap_or(0);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, of[k], font("bold", 15.0), INK);
    let by = keys.0 + (next || keys.1) as i32 - last as i32;
    (by != 0).then(|| (k as i32 + by).rem_euclid(of.len() as i32) as usize)
}

/// Buttons beside each other, one of them on. Gives another that was asked for.
fn choose(ui: &Ui, name: &'static str, r: Rect, of: &[&str], now: Option<usize>, keys: Keys) -> Option<usize> {
    let mut x = r.right() - of.iter().map(|o| width(ui, o)).sum::<f32>() - 4.0 * (of.len() - 1) as f32;
    let k = now.unwrap_or(0) as i32;
    let to = if keys.1 { (k + 1) % of.len() as i32 } else { (k + keys.0).clamp(0, of.len() as i32 - 1) };
    let mut got = (to != k).then_some(to as usize);
    for (i, o) in of.iter().enumerate() {
        let w = width(ui, o);
        if button(ui, Id::new(("set", name, i)), Rect::from_min_size(pos2(x, r.top()), vec2(w, r.height())), o, now == Some(i), MOUSE) && now != Some(i) {
            got = Some(i);
        }
        x += w + 4.0;
    }
    got
}

/// A value as short as it can be written.
fn short(v: f64) -> String {
    let s = format!("{v:.4}");
    s.trim_end_matches('0').trim_end_matches('.').into()
}

/// One of a list, to be chosen. Says whether it was, and whether the keys are on it.
fn entry(ui: &Ui, id: Id, r: Rect, text: &str, aside: &str, first: bool) -> (bool, bool) {
    let (got, hit) = press(ui, id, r, Sense::click());
    let on = got.hovered() || got.has_focus();
    let p = ui.painter();
    p.rect_filled(r, RADIUS, if on { RED } else { NIGHT_2.gamma_multiply(0.6) });
    if first && !on {
        p.rect_stroke(r, RADIUS, Stroke::new(1.5_f32, RED), StrokeKind::Inside);
    }
    let aside = p.text(r.right_center() - vec2(14.0, 0.0), Align2::RIGHT_CENTER, aside, font("regular", 14.0), if on { ON_RED } else { INK_2 });
    let room = p.clip_rect().intersect(Rect::from_min_max(r.min, pos2(aside.left() - 12.0, r.bottom())));
    p.with_clip_rect(room).text(r.left_center() + vec2(14.0, 0.0), Align2::LEFT_CENTER, text, font("bold", 15.0), if on { ON_RED } else { INK });
    (hit, got.has_focus())
}

struct Entry<'a> {
    text: &'a str,
    name: &'a str, // what else it is found by, and no other has
    aside: String,
    head: bool, // not to be chosen
}

/// A list with a field to search it, however long. Enter chooses the first that is left. Gives which was chosen.
fn list(ui: &mut Ui, name: &str, (search, inside, seen): (&mut String, &mut bool, bool), hint: &str, all: &[Entry]) -> Option<usize> {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - BAR, 38.0), Sense::hover());
    let got = field(ui, Id::new((name, "search")), r, search, hint);
    if !seen {
        got.request_focus(); // ready to type in
    }
    let want = search.trim().to_lowercase();
    let left: Vec<usize> = (0..all.len()).filter(|&i| if want.is_empty() { true } else { !all[i].head && [all[i].text, all[i].name].iter().any(|t| t.to_lowercase().contains(&want)) }).collect();
    let mut left: Vec<(usize, &Entry)> = left.into_iter().map(|i| (i, &all[i])).collect();
    if !want.is_empty() {
        let mut had = std::collections::HashSet::new();
        left.retain(|e| had.insert(e.1.name)); // one may be in two parts of the list
        left.sort_by_key(|e| !e.1.text.to_lowercase().starts_with(&want));
    }
    let first = left.iter().position(|e| !e.1.head);
    let mut chosen = first.filter(|_| got.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))).map(|k| left[k].0);
    ui.add_space(8.0);
    ScrollArea::vertical().id_salt(name).auto_shrink(false).show_viewport(ui, |ui, view| {
        ui.set_height(left.len() as f32 * ROW);
        let (top, wide) = (ui.min_rect().left_top(), ui.available_width() - BAR);
        // one more each way, for the arrow keys to go to
        let from = ((view.min.y / ROW).floor().max(0.0) as usize).saturating_sub(1).min(left.len());
        let to = ((view.max.y / ROW).ceil().max(0.0) as usize + 1).clamp(from, left.len());
        for k in from..to {
            let (i, e) = left[k];
            let r = Rect::from_min_size(top + vec2(0.0, k as f32 * ROW), vec2(wide, ROW));
            if e.head {
                ui.painter().text(r.left_bottom() - vec2(0.0, 8.0), Align2::LEFT_BOTTOM, e.text, font("regular", 14.0), INK_2);
                continue;
            }
            // Enter in the search chooses the first
            let (hit, keys) = entry(ui, Id::new((name, i)), r.shrink2(vec2(0.0, 1.0)), e.text, &e.aside, got.has_focus() && first == Some(k));
            *inside |= keys;
            if hit {
                chosen = Some(i);
            }
        }
    });
    chosen
}

fn ago(when: SystemTime) -> String {
    let days = when.elapsed().unwrap_or_default().as_secs() / 86400;
    match days {
        0 => "today".into(),
        1 => "yesterday".into(),
        2..=59 => format!("{days} days ago"),
        60..=729 => format!("{} months ago", days / 30),
        _ => format!("{} years ago", days / 365),
    }
}

/// All tracks, after those ridden last: the one in the config, then those with a lap.
fn tracks(ui: &mut Ui, m: &mut Menu, last: &str, k: &Known, ask: &mut Vec<Ask>) {
    let mut ridden: Vec<&Row> = k.tracks.iter().filter(|t| t.when.is_some() || t.name == last).collect();
    ridden.sort_by_key(|t| std::cmp::Reverse((t.name == last, t.when)));
    let mut all: Vec<&Row> = k.tracks.iter().collect();
    all.sort_by_key(|t| (t.title.to_lowercase(), t.name.to_lowercase()));
    let head = |text| Entry { text, name: "", aside: String::new(), head: true };
    fn some(t: &Row, ago: String) -> Entry<'_> {
        Entry { text: &t.title, name: &t.name, aside: if t.locked { "locked by its maker".into() } else { t.best.map_or(String::new(), |b| format!("{}{ago}", clock(b))) }, head: false }
    }
    let mut rows: Vec<Entry> = vec![];
    if !ridden.is_empty() {
        rows.push(head("Ridden last"));
        rows.extend(ridden.iter().take(8).map(|t| some(t, t.when.map_or(String::new(), |w| format!("   {}", ago(w))))));
        rows.push(head("All tracks"));
    }
    rows.extend(all.iter().map(|t| some(t, String::new())));
    if rows.is_empty() {
        ui.label(egui::RichText::new("No tracks were found. Install MX Simulator and put tracks in its folder.").font(font("regular", 15.0)).color(INK_2));
        return;
    }
    let hint = format!("Search {} tracks", k.tracks.len());
    if let Some(i) = list(ui, "tracks", (&mut m.search, &mut m.inside, m.seen), &hint, &rows) {
        ask.push(Ask::Ride(rows[i].name.into()));
    }
}

fn setups(ui: &mut Ui, m: &mut Menu, k: &Known, ask: &mut Vec<Ask>) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - BAR, 38.0), Sense::hover());
    let (save, theirs) = ("Save this setup", "Take the simulator's settings again");
    let (a, b) = (width(ui, save), width(ui, theirs));
    let name = Rect::from_min_max(r.min, pos2(r.right() - a - b - 16.0, r.bottom()));
    field(ui, Id::new("setup name"), name, &mut m.setup, "Name");
    if button(ui, Id::new("keep setup"), Rect::from_min_size(pos2(name.right() + 8.0, r.top()), vec2(a, 38.0)), save, false, Sense::click()) && !m.setup.trim().is_empty() {
        ask.push(Ask::KeepSetup(m.setup.trim().into()));
    }
    if button(ui, Id::new("theirs"), Rect::from_min_size(pos2(name.right() + a + 16.0, r.top()), vec2(b, 38.0)), theirs, false, Sense::click()) {
        ask.push(Ask::TakeTheirs);
    }
    ui.add_space(8.0);
    ScrollArea::vertical().id_salt("setups").auto_shrink(false).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for s in k.setups {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - BAR, ROW), Sense::hover());
            let (hit, keys) = entry(ui, Id::new(("setup", s.as_str())), r.shrink2(vec2(0.0, 1.0)), s, if *s == m.setup { "last loaded or saved" } else { "" }, false);
            m.inside |= keys;
            if hit {
                m.setup = s.clone();
                ask.push(Ask::Setup(s.clone()));
            }
        }
    });
}

fn replays(ui: &mut Ui, m: &mut Menu, k: &Known, ask: &mut Vec<Ask>) {
    if let Some(replay) = k.replay {
        ui.label(egui::RichText::new(format!("{} · {} · {}", replay.track, replay.name, clock(replay.duration))).font(font("bold", 16.0)));
        ui.label(egui::RichText::new(if replay.playing { "Playing" } else { "Paused" }).font(font("regular", 13.0)).color(INK_2));
        ui.label(egui::RichText::new("Pause, step and rewind use your configured ride keys. Tab cycles follow, rider and broadcast cameras.").font(font("regular", 13.0)).color(INK_2));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - BAR, 32.0), Sense::hover());
        if let Some(at) = slider(ui, Id::new("replay position"), r, replay.at, (0.0, replay.duration.max(0.1), 0.05)) {
            ask.push(Ask::ReplaySeek(at));
        }
        ui.label(egui::RichText::new(format!("{} / {}", clock(replay.at), clock(replay.duration))).font(font("regular", 13.0)).color(INK_2));
        let stop_width = width(ui, "Stop replay");
        let restart_width = width(ui, "Restart");
        let top = ui.cursor().min.y + 8.0;
        let left = ui.min_rect().left();
        if button(ui, Id::new("replay restart"), Rect::from_min_size(pos2(left, top), vec2(restart_width, 34.0)), "Restart", false, Sense::click()) {
            ask.push(Ask::ReplayRestart);
        }
        if button(ui, Id::new("replay stop"), Rect::from_min_size(pos2(left + restart_width + 10.0, top), vec2(stop_width, 34.0)), "Stop replay", false, Sense::click()) {
            ask.push(Ask::ReplayStop);
        }
        ui.add_space(44.0);
        ui.add_space(8.0);
    } else {
        ui.label(egui::RichText::new("Ride recordings and falls, newest first.").font(font("regular", 15.0)).color(INK_2));
        ui.label(egui::RichText::new("Pause, step and rewind use your configured ride keys. Tab cycles follow, rider and broadcast cameras.").font(font("regular", 13.0)).color(INK_2));
        ui.add_space(8.0);
    }
    if k.recordings.is_empty() {
        ui.label(egui::RichText::new("Ride for at least ten seconds to save a replay. Falls are kept here too.").font(font("regular", 15.0)).color(INK_2));
        return;
    }
    let rows: Vec<Entry> = k.recordings.iter().map(|recording| {
        let kind = if recording.reason == "a whole ride" { "ride" } else { recording.reason.as_str() };
        Entry { text: &recording.track, name: &recording.name, aside: format!("{} · {kind}", clock(recording.duration)), head: false }
    }).collect();
    let hint = format!("Search {} recordings", rows.len());
    if let Some(index) = list(ui, "replays", (&mut m.search, &mut m.inside, m.seen), &hint, &rows) {
        if let Some(recording) = k.recordings.get(index) {
            ask.push(Ask::Replay(recording.path.clone()));
        }
    }
}

fn challenges(ui: &mut Ui, k: &Known, ask: &mut Vec<Ask>) {
    ui.label(egui::RichText::new("Practice goals for this track").font(font("bold", 19.0)));
    ui.label(egui::RichText::new("Results stay on this PC and are kept separately for each track.").font(font("regular", 14.0)).color(INK_2));
    if k.riding.is_none() {
        ui.add_space(8.0);
        ui.label(egui::RichText::new("Choose a track first to start a challenge.").font(font("regular", 15.0)).color(INK_2));
        return;
    }
    if let Some(status) = k.challenge {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(status).font(font("bold", 16.0)).color(RED_2));
        let w = width(ui, "Stop challenge");
        let r = Rect::from_min_size(ui.cursor().min + vec2(0.0, 8.0), vec2(w, 34.0));
        if button(ui, Id::new("stop challenge"), r, "Stop challenge", false, Sense::click()) { ask.push(Ask::StopEvent); }
        ui.add_space(46.0);
    }
    let items = [
        (Challenge::CleanLap, "Clean lap", "Finish one lap with no missed gates or falls."),
        (Challenge::BeatLap, "Beat the lap", "Race the recorded lap and set a faster clean time."),
        (Challenge::Consistency, "Three-lap consistency", "Complete three clean laps within 5% of each other."),
    ];
    for (i, (challenge, title, detail)) in items.into_iter().enumerate() {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(title).font(font("bold", 16.0)));
        ui.label(egui::RichText::new(detail).font(font("regular", 13.0)).color(INK_2));
        let record = k.challenge_bests[i].map_or("No record yet".to_string(), |time| format!("Best {}", clock(time)));
        ui.label(egui::RichText::new(record).font(font("regular", 13.0)).color(INK_2));
        let w = width(ui, "Start challenge");
        let r = Rect::from_min_size(ui.cursor().min + vec2(0.0, 4.0), vec2(w, 34.0));
        if button(ui, Id::new(("start challenge", challenge)), r, "Start challenge", true, Sense::click()) { ask.push(Ask::Challenge(challenge)); }
        ui.add_space(42.0);
    }
}

fn race(ui: &mut Ui, k: &Known, ask: &mut Vec<Ask>) {
    ui.label(egui::RichText::new("Three-lap head-to-head").font(font("bold", 19.0)));
    ui.label(egui::RichText::new("Race the saved fastest lap ghost over three laps. The gate countdown starts the event.").font(font("regular", 14.0)).color(INK_2));
    ui.add_space(12.0);
    if let Some(best) = k.best {
        ui.label(egui::RichText::new(format!("Opponent lap: {}", clock(best))).font(font("bold", 16.0)));
        let w = width(ui, "Start 3-lap race");
        let r = Rect::from_min_size(ui.cursor().min + vec2(0.0, 10.0), vec2(w, 36.0));
        if button(ui, Id::new("start race"), r, "Start 3-lap race", true, Sense::click()) { ask.push(Ask::Race); }
        ui.add_space(46.0);
    } else {
        ui.label(egui::RichText::new("There is no recorded lap to race on this track yet. Ride a clean lap first to create one.").font(font("regular", 15.0)).color(INK_2));
    }
    if let Some(status) = k.race {
        ui.add_space(8.0);
        ui.label(egui::RichText::new(status).font(font("bold", 16.0)).color(RED_2));
        let w = width(ui, "Stop race");
        let r = Rect::from_min_size(ui.cursor().min + vec2(0.0, 8.0), vec2(w, 34.0));
        if button(ui, Id::new("stop race"), r, "Stop race", false, Sense::click()) { ask.push(Ask::StopEvent); }
    }
}

fn settings(ui: &mut Ui, page: Page, m: &mut Menu, c: &mut Config, k: &Known, ask: &mut Vec<Ask>) {
    ScrollArea::vertical().id_salt(format!("{page:?}")).auto_shrink(false).show(ui, |ui| {
        ui.set_width(ui.available_width() - BAR);
        ui.spacing_mut().item_spacing.y = 0.0;
        // a preset is shown as what it stands for
        let whole = c;
        let mut drawn = if page == Page::Graphics { Some(whole.drawn()) } else { None };
        for key in KEYS.iter().filter(|k| k.page == page) {
            let c = drawn.as_mut().unwrap_or(&mut *whole);
            let (name, id) = (key.name, Id::new(("set", key.name)));
            let was = c.text(name).to_string();
            let (r, keys) = row(ui, m, key);
            match key.kind {
                Kind::Number { low, high, whole: true, .. } if (low, high) == (0.0, 1.0) => {
                    if let Some(i) = choose(ui, name, r, &["No", "Yes"], Some((c.num(name) > 0.0) as usize), keys) {
                        c.set_num(name, i as f64);
                    }
                }
                Kind::Number { .. } if name == "number" => {
                    let mut s = was.clone();
                    field(ui, id, Rect::from_min_max(pos2(r.right() - 90.0, r.top()), r.max), &mut s, "1");
                    s.retain(|c| c.is_ascii_digit());
                    s.truncate(3);
                    c.set(name, &s);
                }
                Kind::Number { low, high, step, .. } => {
                    let (v, of) = (c.num(name), (low, high, step));
                    let value = Rect::from_min_max(pos2(r.right() - 84.0, r.top()), r.max);
                    let mut to = slider(ui, id, Rect::from_min_max(r.min, pos2(value.left() - 8.0, r.bottom())), v, of);
                    to = to.or((keys.0 != 0).then(|| near(v + keys.0 as f64 * step, of)));
                    let at = Id::new(("value", name));
                    if m.typing.as_ref().is_some_and(|t| t.0 == name) {
                        let text = &mut m.typing.as_mut().unwrap().1;
                        let got = field(ui, at, value, text, "");
                        if got.lost_focus() {
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                to = text.trim().replace(',', ".").parse().ok().filter(|v: &f64| v.is_finite());
                            }
                            m.typing = None;
                        }
                    } else {
                        let got = ui.interact(value, at, MOUSE).on_hover_cursor(CursorIcon::Text);
                        ui.painter().text(value.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, short(v), font("bold", 15.0), if got.hovered() { RED_2 } else { INK });
                        if got.clicked() || keys.1 {
                            m.typing = Some((name, String::new()));
                            got.request_focus();
                        }
                    }
                    if let Some(to) = to.filter(|to| (to - v).abs() > 1e-9) {
                        if name == "stability" { c.steady(to) } else { c.set_num(name, to) }
                    }
                }
                Kind::Choice(of) => {
                    let ask = if of.len() > 4 { turn } else { choose };
                    if let Some(i) = ask(ui, name, r, of, of.iter().position(|o| *o == was), keys) {
                        c.set(name, of[i]);
                    }
                }
                Kind::Text if name == "name" => {
                    let mut s = was.clone();
                    field(ui, id, r, &mut s, "");
                    c.set(name, &s);
                }
                Kind::Text => {
                    let gone = k.missing.iter().any(|m| !was.is_empty() && m.contains(was.as_str()) && m.contains("stock look"));
                    let text = match was.as_str() { "" => "Stock".into(), _ if gone => format!("{was} (stock look)"), _ => was.clone() };
                    let (got, hit) = press(ui, id, r, MOUSE);
                    ui.painter().rect_filled(r, RADIUS, if got.hovered() { RED } else { NIGHT_2 });
                    ui.painter().with_clip_rect(ui.clip_rect().intersect(r.shrink(8.0).expand2(vec2(0.0, 8.0)))).text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, text, font("bold", 14.0), if got.hovered() { ON_RED } else { INK });
                    if hit || keys.1 {
                        (m.pick, m.seen) = (Some(name), false);
                        m.search.clear();
                    }
                }
                Kind::Control => {
                    let waits = m.wait == Some(name);
                    let text = if waits { "Press it now, Esc to leave it".into() } else { Binding::parse(&was).plain() };
                    if button(ui, id, r, &text, waits, MOUSE) || keys.1 {
                        ask.push(Ask::Bind(name));
                    }
                }
            }
            let now = c.text(name).to_string();
            if now != was {
                if let Some(d) = &mut drawn {
                    whole.pick(name, &now);
                    *d = whole.drawn();
                }
                ask.push(Ask::Changed(name));
            }
        }
        if page == Page::Look {
            ui.add_space(14.0);
            for why in k.missing {
                ui.label(egui::RichText::new(format!("{why}.")).font(font("regular", 13.0)).color(INK_2));
                ui.add_space(4.0);
            }
        }
    });
}

fn picking(ui: &mut Ui, name: &'static str, m: &mut Menu, c: &mut Config, k: &Known, ask: &mut Vec<Ask>) {
    let none = vec![];
    let bikes: Vec<_> = if name == "bike" { k.bikes.iter().map(|b| (b.clone(), false)).collect() } else { vec![] };
    let of = if name == "bike" { &bikes } else { k.gear.get(name).unwrap_or(&none) };
    let mut rows: Vec<Entry> = vec![];
    if name != "bike" {
        rows.push(Entry { text: "Stock", name: "", aside: String::new(), head: false });
    }
    rows.extend(of.iter().map(|(o, locked)| Entry { text: o, name: o, aside: if o == c.text(name) { "now".into() } else if *locked { "model only, its picture is locked".into() } else { String::new() }, head: false }));
    if let Some(i) = list(ui, name, (&mut m.search, &mut m.inside, m.seen), "Search", &rows) {
        let to = if name != "bike" && i == 0 { "" } else { rows[i].text };
        c.set(name, to);
        if ["rider_texture", "head_texture"].contains(&name) { c.set("rider_model", "Simulator"); } // or it would not be seen
        if ["bike_texture", "wheel_texture"].contains(&name) { c.set("bike_model", "Simulator"); }
        ask.push(Ask::Changed(name));
        m.pick = None;
        m.search.clear();
    }
}

/// The whole menu, over a ride that waits or over nothing. Settings are changed in place; what else it wants done it says.
pub fn menu(ctx: &Context, m: &mut Menu, c: &mut Config, k: &Known) -> Vec<Ask> {
    let mut ask = vec![];
    let all = ctx.screen_rect();
    ctx.layer_painter(LayerId::background()).rect_filled(all, 0.0, if k.riding.is_some() { NIGHT.gamma_multiply(0.9) } else { NIGHT });
    let was = (m.leaf, m.pick);
    let inside = std::mem::take(&mut m.inside);
    let escape = ctx.input(|i| i.key_pressed(Key::Escape)) && m.typing.is_none();
    CentralPanel::default().frame(Frame::NONE).show(ctx, |ui| {
        let mut y = all.top() + 22.0;
        let p = ui.painter();
        let mx = p.text(pos2(all.left() + EDGE, y), Align2::LEFT_TOP, "M", font("wide", 25.0), INK);
        let x = p.text(pos2(mx.right(), y), Align2::LEFT_TOP, "X", font("wide", 25.0), RED);
        p.text(pos2(x.right(), y), Align2::LEFT_TOP, " RAW", font("wide", 25.0), RED);
        y += 50.0;
        let side = |y: f32, high: f32| Rect::from_min_size(pos2(all.left() + EDGE, y), vec2(SIDE - EDGE, high));
        if k.riding.is_some() {
            let buttons = if k.replay.is_some() { [("Resume replay", Ask::GoOn), ("Restart replay", Ask::ReplayRestart)] } else { [("Ride on", Ask::GoOn), ("Back to the start", Ask::Start)] };
            for (text, a) in buttons {
                if button(ui, Id::new(text), side(y, 36.0), text, a == Ask::GoOn, Sense::click()) {
                    ask.push(a);
                }
                y += 42.0;
            }
            y += 10.0;
        }
        let step = ((all.bottom() - 64.0 - y) / LEAVES.len() as f32).min(38.0);
        for (text, leaf) in LEAVES {
            let r = side(y, step - 2.0);
            let (got, hit) = press(ui, Id::new(text), r, Sense::click());
            let on = m.leaf == leaf;
            if on {
                ui.painter().rect_filled(r, RADIUS, NIGHT_2);
                ui.painter().rect_filled(Rect::from_min_size(r.left_top(), vec2(3.0, r.height())), 1.5, RED);
            }
            ui.painter().text(r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, text, font("bold", 15.0), if on { RED } else if got.hovered() { RED_2 } else { INK });
            if hit && !on || hit && m.pick.is_some() {
                (m.leaf, m.pick, m.typing, m.seen) = (leaf, None, None, false);
                m.search.clear();
                m.note.clear();
            }
            y += step;
        }
        if button(ui, Id::new("Quit"), Rect::from_min_size(pos2(all.left() + EDGE, all.bottom() - 52.0), vec2(80.0, 32.0)), "Quit", false, Sense::click()) {
            ask.push(Ask::Quit);
        }
        ui.painter().text(pos2(all.left() + SIDE - 10.0, all.bottom() - 36.0), Align2::RIGHT_CENTER, crate::VERSION, font("regular", 13.0), INK_2);

        let left = all.left() + SIDE + EDGE;
        let main = Rect::from_min_max(pos2(left, all.top() + 24.0), pos2((left + WIDE).min(all.right() - EDGE), all.bottom() - 12.0));
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(main), |ui| {
            if !m.note.is_empty() {
                let r = ui.painter().text(ui.cursor().min, Align2::LEFT_TOP, &m.note, font("regular", 15.0), RED_2);
                ui.add_space(r.height() + 12.0);
            }
            match (m.pick, m.leaf) {
                (Some(name), _) => picking(ui, name, m, c, k, &mut ask),
                (_, Leaf::Ride) => tracks(ui, m, &c.text("track").to_string(), k, &mut ask),
                (_, Leaf::Setups) => setups(ui, m, k, &mut ask),
                (_, Leaf::Replays) => replays(ui, m, k, &mut ask),
                (_, Leaf::Challenges) => challenges(ui, k, &mut ask),
                (_, Leaf::Race) => race(ui, k, &mut ask),
                (_, Leaf::Page(page)) => settings(ui, page, m, c, k, &mut ask),
            }
        });
        let arrows = [Key::ArrowUp, Key::ArrowDown, Key::ArrowLeft, Key::ArrowRight];
        let lost = ui.memory(|m| m.focused().is_none()) && ui.input(|i| arrows.iter().any(|&k| i.key_pressed(k)));
        if lost || escape && inside && m.pick.is_none() {
            let now = LEAVES.iter().find(|l| l.1 == m.leaf).unwrap().0;
            ui.memory_mut(|mem| mem.request_focus(Id::new(now)));
        }
    });
    if (m.leaf, m.pick) == was && !(m.leaf == Leaf::Ride && k.tracks.is_empty()) && !(m.leaf == Leaf::Replays && k.recordings.is_empty()) {
        m.seen = true;
    }
    if escape {
        if m.pick.take().is_none() && !inside && k.riding.is_some() {
            ask.push(Ask::GoOn);
        }
        (m.seen, _) = (false, m.search.clear());
    }
    ask
}

/// What a loading track says.
pub fn loading(ctx: &Context, name: &str, note: &str) {
    let (all, p) = (ctx.screen_rect(), ctx.layer_painter(LayerId::background()));
    p.rect_filled(all, 0.0, NIGHT);
    let r = p.text(all.center(), Align2::CENTER_BOTTOM, name, font("wide", 44.0), INK);
    p.text(pos2(all.center().x, r.bottom() + 12.0), Align2::CENTER_TOP, note, font("regular", 18.0), INK_2);
}

/// The lap from above, how large it is drawn, and who is where.
pub struct Map<'a> {
    pub line: &'a [DVec2],
    pub scale: f64,
    pub you: DVec2,
    pub other: Option<DVec2>,
}

/// What is shown over a ride. What is none is not wanted.
#[derive(Default)]
pub struct Hud<'a> {
    pub gear: u8, // from 1
    pub rpm: f64,
    pub limit: f64,
    pub time: Option<f64>,
    pub last: Option<f64>,
    pub best: Option<f64>,
    pub mph: Option<f64>,
    pub fps: Option<f64>,
    pub lean: Option<(f64, f64)>, // where the rider is from front to back, 0 to 1, and how far the bars are to the right, -1 to 1
    pub map: Option<Map<'a>>,
    pub said: (&'a str, &'a str),
    pub note: &'a str,
    pub replay: Option<ReplayHud>,
    pub event: Option<String>,
    pub camera: Option<&'a str>,
}

#[derive(Clone, Copy, Default)]
pub struct ReplayHud {
    pub time: f64,
    pub duration: f64,
    pub throttle: f64,
    pub front: f64,
    pub rear: f64,
    pub steer: f64,
    pub lean: f64,
}

pub fn hud(ctx: &Context, h: &Hud) {
    let (all, p) = (ctx.screen_rect().shrink(EDGE), ctx.layer_painter(LayerId::new(Order::Background, Id::new("hud"))));
    // light letters stay readable on light ground
    let say = |at: Pos2, side: Align2, text: &str, f: FontId, ink: Color32| {
        let r = side.anchor_size(at, p.layout_no_wrap(text.into(), f.clone(), ink).size());
        for by in [vec2(1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(-1.0, -1.0)] {
            p.add(Shape::galley_with_override_text_color(r.min + by, p.layout_no_wrap(text.into(), f.clone(), NIGHT), NIGHT.gamma_multiply(0.45)));
        }
        p.text(r.min, Align2::LEFT_TOP, text, f, ink)
    };
    let mut y = all.top();
    if let Some(t) = h.time {
        y = say(pos2(all.left(), y), Align2::LEFT_TOP, &clock(t), font("wide", 30.0), INK).bottom() + 2.0;
        for (what, t) in [("Last", h.last), ("Best", h.best)] {
            if let Some(t) = t {
                y = say(pos2(all.left(), y), Align2::LEFT_TOP, &format!("{what} {}", clock(t)), font("bold", 15.0), INK_2).bottom() + 2.0;
            }
        }
    }
    if let Some(f) = h.fps {
        say(pos2(all.left(), y), Align2::LEFT_TOP, &format!("{f:.0} frames a second"), font("regular", 13.0), INK_2);
    }

    // revs as a strip of ground that fills up, with the gear beside it
    let strip = Rect::from_min_size(pos2(all.right() - 190.0, all.bottom() - 12.0), vec2(190.0, 12.0));
    let q = (h.rpm / h.limit.max(1.0)).clamp(0.0, 1.0) as f32;
    p.rect_filled(strip.expand(2.0), 4.0, NIGHT.gamma_multiply(0.6));
    p.rect_filled(Rect::from_min_size(strip.min, vec2(strip.width() * q, strip.height())), 3.0, if q > 0.93 { RED } else { SAND });
    let gear = h.gear.to_string();
    say(pos2(strip.right(), strip.top() - 4.0), Align2::RIGHT_BOTTOM, &gear, font("wide", 42.0), INK);
    if let Some(v) = h.mph {
        say(pos2(strip.left(), strip.top() - 8.0), Align2::LEFT_BOTTOM, &format!("{v:.0} mph"), font("bold", 20.0), INK);
    }

    if let Some((back, bars)) = h.lean {
        let r = Rect::from_center_size(pos2(all.center().x, all.bottom() - 24.0), vec2(110.0, 48.0));
        p.rect_filled(r, RADIUS, NIGHT.gamma_multiply(0.5));
        p.vline(r.center().x, r.y_range().shrink(6.0), Stroke::new(1.0_f32, INK_2.gamma_multiply(0.5)));
        let at = pos2(r.center().x + bars.clamp(-1.0, 1.0) as f32 * 45.0, r.top() + 8.0 + back.clamp(0.0, 1.0) as f32 * 32.0);
        p.circle(at, 6.0, RED, Stroke::new(2.0_f32, INK));
    }

    if let Some(replay) = h.replay {
        let text = format!(
            "REPLAY  {} / {}     GAS {:>3.0}%     FRONT {:>3.0}%     REAR {:>3.0}%     STEER {:+.2}     LEAN {:+.2}",
            clock(replay.time), clock(replay.duration), replay.throttle * 100.0, replay.front * 100.0, replay.rear * 100.0, replay.steer, replay.lean,
        );
        say(pos2(all.left(), all.bottom() - 28.0), Align2::LEFT_BOTTOM, &text, font("bold", 14.0), INK);
    }

    if let Some(event) = &h.event {
        say(pos2(all.center().x, all.top() + 8.0), Align2::CENTER_TOP, event, font("bold", 16.0), RED_2);
    }
    if let Some(camera) = h.camera {
        say(pos2(all.left(), all.bottom() - 48.0), Align2::LEFT_BOTTOM, camera, font("bold", 13.0), INK_2);
    }

    if let Some(m) = h.map.as_ref().filter(|m| m.scale > 0.0 && m.line.len() > 1) {
        let (lo, hi) = m.line.iter().fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), &q| (a.min(q), b.max(q)));
        let size = hi - lo;
        let k = 170.0 * m.scale / size.max_element().max(1.0);
        let from = pos2(all.right() - (size.x * k) as f32, all.top());
        let to = |q: DVec2| from + vec2(((q.x - lo.x) * k) as f32, ((q.y - lo.y) * k) as f32);
        let mut line: Vec<Pos2> = m.line.iter().step_by(8).map(|&q| to(q)).collect();
        line.push(line[0]);
        p.add(Shape::line(line.clone(), Stroke::new(5.0_f32, NIGHT.gamma_multiply(0.55))));
        p.add(Shape::line(line, Stroke::new(2.0_f32, INK_2)));
        if let Some(o) = m.other {
            p.circle(to(o), 4.5, SAND, Stroke::new(1.5_f32, NIGHT));
        }
        p.circle(to(m.you), 5.5, RED, Stroke::new(2.0_f32, INK));
    }

    if !h.said.0.is_empty() {
        let mid = pos2(all.center().x, all.top() + all.height() * 0.12);
        fade(&p, Rect::from_min_max(pos2(all.left() - EDGE, all.top() - EDGE), pos2(all.right() + EDGE, mid.y + 120.0)), NIGHT.gamma_multiply(0.45), NIGHT.gamma_multiply(0.0));
        let r = say(mid, Align2::CENTER_TOP, h.said.0, font("wide", 40.0), INK);
        if !h.said.1.is_empty() {
            say(pos2(mid.x, r.bottom() + 4.0), Align2::CENTER_TOP, h.said.1, font("bold", 20.0), RED_2);
        }
    }
    if !h.note.is_empty() {
        say(pos2(all.left(), all.bottom()), Align2::LEFT_BOTTOM, h.note, font("regular", 15.0), INK_2);
    }
}

#[cfg(test)]
#[path = "tests/ui.rs"]
mod tests;
