use super::*;
use egui::{Event, Modifiers, PointerButton, RawInput};

struct Desk {
    ctx: Context,
    menu: Menu,
    config: Config,
    rows: Vec<Row>,
    riding: bool,
}

struct Spot(Pos2);

impl From<Pos2> for Spot {
    fn from(p: Pos2) -> Spot { Spot(p) }
}

impl From<Rect> for Spot {
    fn from(r: Rect) -> Spot { Spot(r.center()) }
}

impl Desk {
    fn new(leaf: Leaf) -> Desk {
        let ctx = Context::default();
        dress(&ctx);
        let row = |n: &str, best: Option<f64>, ago: Option<u64>| Row { name: n.into(), title: n.into(), locked: false, best, when: ago.map(|s| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000 - s)) };
        let rows = vec![row("Alpha", None, None), row("beta", Some(61.5), Some(500)), row("Gamma", Some(83.25), Some(10)), row("delta", None, None)];
        let mut d = Desk { ctx, menu: Menu { leaf, ..Default::default() }, config: Config::default(), rows, riding: false };
        d.does(vec![]);
        d.does(vec![]);
        d
    }

    fn does(&mut self, events: Vec<Event>) -> Vec<Ask> {
        let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 760.0))), events, ..Default::default() };
        let known = Known { tracks: &self.rows, setups: &["sand".into(), "mx".into()], bikes: &["crf450(2018)".into(), "yz125".into()], gear: &Default::default(), missing: &[], riding: self.riding.then_some("Gamma"), recordings: &[], replay: None, challenge: None, race: None, best: None, challenge_bests: [None; 3] };
        let mut ask = vec![];
        let _ = self.ctx.run(input, |ctx| ask = menu(ctx, &mut self.menu, &mut self.config, &known));
        ask
    }

    fn click(&mut self, p: impl Into<Spot>) -> Vec<Ask> {
        let p = p.into().0;
        let press = |pressed| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        let mut out = self.does(vec![Event::PointerMoved(p)]);
        out.extend(self.does(vec![press(true)]));
        out.extend(self.does(vec![press(false)]));
        out
    }

    /// Where a setting's control is.
    fn at(&self, id: impl std::hash::Hash) -> Rect {
        self.ctx.read_response(Id::new(id)).expect("a control").rect
    }

    fn key(&mut self, key: egui::Key) -> Vec<Ask> {
        let press = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::NONE };
        let a = self.does(vec![press(true)]);
        self.does(vec![press(false)]);
        a
    }

    /// Clicks its way over the window and collects what is asked for.
    fn all(&mut self, x: std::ops::Range<usize>, y: std::ops::Range<usize>, by: usize) -> Vec<Ask> {
        let mut out = vec![];
        for y in y.step_by(by) {
            for x in x.clone().step_by(by) {
                out.extend(self.click(pos2(x as f32, y as f32)));
            }
        }
        out.dedup();
        out
    }
}

#[test]
fn a_time_reads_like_a_clock() {
    assert_eq!([clock(0.0), clock(7.0456), clock(61.5), clock(754.9996)], ["0:00.000", "0:07.046", "1:01.500", "12:35.000"]);
}

#[test]
fn tracks_ridden_last_come_first_and_a_click_rides_one() {
    let mut d = Desk::new(Leaf::Ride);
    let names: Vec<String> = d.all(400..401, 90..740, 12).into_iter().filter_map(|a| if let Ask::Ride(n) = a { Some(n) } else { None }).collect();
    assert_eq!(names, ["Gamma", "beta", "Alpha", "beta", "delta", "Gamma"]);
}

#[test]
fn typing_finds_a_track_and_enter_rides_it() {
    let mut d = Desk::new(Leaf::Ride);
    d.does(vec![Event::Text("ELT".into())]);
    assert_eq!(d.menu.search, "ELT", "the search is ready to type in");
    assert_eq!(d.key(egui::Key::Enter), [Ask::Ride("delta".into())]);
}

#[test]
fn opened_again_it_waits_for_another_track() {
    let mut d = Desk::new(Leaf::Ride);
    d.does(vec![Event::Text("gam".into())]);
    assert_eq!(d.key(egui::Key::Enter), [Ask::Ride("Gamma".into())]);
    let _ = d.ctx.run(RawInput::default(), |_| {}); // the ride, without the menu
    d.menu.opened();
    d.does(vec![]);
    d.does(vec![Event::Text("bet".into())]);
    assert_eq!(d.key(egui::Key::Enter), [Ask::Ride("beta".into())]);
}

#[test]
fn enter_never_leaves_the_game_as_it_opens() {
    // the menu is there before the tracks are, and Enter pressed Quit
    let mut d = Desk::new(Leaf::Ride);
    let rows = std::mem::take(&mut d.rows);
    (d.ctx, d.menu) = (Context::default(), Menu::default());
    dress(&d.ctx);
    d.does(vec![]);
    assert_eq!(d.key(egui::Key::Enter), [], "with no track to ride yet");
    d.rows = rows;
    d.does(vec![]);
    assert_eq!(d.key(egui::Key::Enter), [Ask::Ride("Gamma".into())]);
}

#[test]
fn a_track_is_listed_by_its_title_and_found_by_that_or_its_folder() {
    let mut d = Desk::new(Leaf::Ride);
    d.rows[3].title = "Aardvark Hill".into();
    let names: Vec<String> = d.all(400..401, 90..740, 12).into_iter().filter_map(|a| if let Ask::Ride(n) = a { Some(n) } else { None }).collect();
    assert_eq!(names, ["Gamma", "beta", "delta", "Alpha", "beta", "Gamma"]);
    for text in ["aard", "delt"] {
        let mut d = Desk::new(Leaf::Ride);
        d.rows[3].title = "Aardvark Hill".into();
        d.does(vec![Event::Text(text.into())]);
        assert_eq!(d.key(egui::Key::Enter), [Ask::Ride("delta".into())], "{text}");
    }
}

#[test]
fn the_track_in_the_config_comes_before_all_others() {
    let shown = |track: &str| {
        let mut d = Desk::new(Leaf::Ride);
        d.config.set("track", track);
        let known = Known { tracks: &d.rows, setups: &[], bikes: &[], gear: &Default::default(), missing: &[], riding: None, recordings: &[], replay: None, challenge: None, race: None, best: None, challenge_bests: [None; 3] };
        let all = written(|ctx| drop(menu(ctx, &mut d.menu, &mut d.config, &known)));
        let from = all.iter().position(|t| t == "Ridden last").expect("a list");
        all[from..].iter().filter(|t| ["Alpha", "beta", "Gamma", "delta"].contains(&t.as_str())).cloned().collect::<Vec<_>>()
    };
    let all = ["Alpha", "beta", "delta", "Gamma"];
    assert_eq!(shown("delta"), [&["delta", "Gamma", "beta"][..], &all].concat(), "no lap of it was kept");
    assert_eq!(shown("beta"), [&["beta", "Gamma"][..], &all].concat());
    assert_eq!(shown("gone"), [&["Gamma", "beta"][..], &all].concat());
}

#[test]
fn a_locked_track_says_so() {
    let row = |locked: bool| Row { name: "Hill".into(), title: "Hill MX".into(), locked, best: None, when: None };
    let known = |rows: &[Row]| written(|ctx| drop(menu(ctx, &mut Menu { leaf: Leaf::Ride, ..Default::default() }, &mut Config::default(), &Known { tracks: rows, setups: &[], bikes: &[], gear: &Default::default(), missing: &[], riding: None, recordings: &[], replay: None, challenge: None, race: None, best: None, challenge_bests: [None; 3] })));
    let (open, shut) = (known(&[row(false)]), known(&[row(true)]));
    assert!(open.contains(&"Hill MX".to_string()) && !open.contains(&"locked by its maker".to_string()), "{open:?}");
    assert!(shut.contains(&"Hill MX".to_string()) && shut.contains(&"locked by its maker".to_string()), "{shut:?}");
}

#[test]
fn every_page_shows_every_setting_it_has() {
    for k in crate::config::KEYS.iter().filter(|k| k.page != Page::Kept) {
        assert!(LEAVES.iter().any(|l| l.1 == Leaf::Page(k.page)), "{} has no place in the menu", k.name);
        assert!(!k.label.is_empty());
    }
}

#[test]
fn a_slider_sets_its_setting_and_nothing_else() {
    let mut d = Desk::new(Leaf::Page(Page::Handling));
    let was: Vec<String> = crate::config::KEYS.iter().map(|k| d.config.text(k.name).to_string()).collect();
    let at = d.at(("set", "leveling"));
    let ask = d.click(at.left_center() + vec2(at.width() * 0.75, 0.0));
    assert_eq!(ask, [Ask::Changed("leveling")]);
    assert!((d.config.num("leveling") - 150.0).abs() < 6.0, "{}", d.config.num("leveling"));
    for (k, v) in crate::config::KEYS.iter().zip(was).filter(|(k, _)| k.name != "leveling") {
        assert_eq!(d.config.text(k.name), v, "{}", k.name);
    }
}

#[test]
fn a_value_outside_the_slider_stays_until_it_is_moved() {
    let mut d = Desk::new(Leaf::Page(Page::Handling));
    d.config.set("leveling", "512.000000");
    d.does(vec![]);
    d.does(vec![]);
    assert_eq!(d.config.text("leveling"), "512.000000");
}

#[test]
fn rows_lie_one_below_the_other() {
    for page in [Page::Look, Page::Handling, Page::Help, Page::Graphics] {
        let d = Desk::new(Leaf::Page(page));
        let mids: Vec<f32> = crate::config::KEYS.iter().filter(|k| k.page == page).filter_map(|k| d.ctx.read_response(Id::new(("set", k.name))).map(|r| r.rect.center().y)).collect();
        assert!(mids.len() > 1 || page == Page::Help);
        assert!(mids.windows(2).all(|w| w[1] - w[0] >= ROW - 0.5), "{page:?}: {mids:?}");
    }
}

#[test]
fn choices_are_buttons() {
    let mut d = Desk::new(Leaf::Page(Page::Help));
    assert_eq!(d.click(d.at(("set", "arcade", 1))), [Ask::Changed("arcade")]);
    assert_eq!(d.config.text("arcade"), "Yes");
}

#[test]
fn controls_wait_for_what_is_pressed() {
    let mut d = Desk::new(Leaf::Page(Page::Controls));
    assert_eq!(d.click(d.at(("set", "throttle_key"))), [Ask::Bind("throttle_key")]);
}

#[test]
fn stability_moves_the_others_along() {
    let mut d = Desk::new(Leaf::Page(Page::Handling));
    let at = d.at(("set", "stability"));
    d.click(at.left_center() + vec2(at.width() * 0.15, 0.0));
    let s = d.config.num("stability");
    assert!((s - 13.5).abs() < 3.0 && d.config.num("roll_damping") == 2.5 * s, "{s} {}", d.config.num("roll_damping"));
}

#[test]
fn a_number_can_be_typed() {
    let mut d = Desk::new(Leaf::Page(Page::Handling));
    d.click(d.at(("value", "leveling")));
    d.does(vec![Event::Text("321.5".into())]);
    assert_eq!(d.key(egui::Key::Enter), [Ask::Changed("leveling")]);
    assert_eq!(d.config.text("leveling"), "321.500000", "also one past the slider's end");
}

#[test]
fn a_pad_reaches_every_row_changes_it_and_gets_out_again() {
    let mut d = Desk::new(Leaf::Page(Page::Help));
    d.riding = true;
    d.key(egui::Key::ArrowDown);
    d.key(egui::Key::ArrowRight);
    (0..12).for_each(|_| drop(d.key(egui::Key::ArrowUp)));
    let mut asked = vec![];
    for _ in 0..12 {
        asked.extend(d.key(egui::Key::ArrowRight));
        d.key(egui::Key::ArrowDown);
    }
    asked.dedup();
    let names = ["rider_help", "arcade", "front_brake", "rear_brake", "stop_wheelies", "auto_shift", "auto_align", "max_dab_speed"]; // the others say Yes already
    assert_eq!(asked, names.map(Ask::Changed));
    assert_eq!((d.config.text("arcade"), d.config.text("stop_wheelies")), ("Yes", "Front Only"));
    assert_eq!(d.key(egui::Key::Escape), [], "out of the page, not of the menu");
    d.key(egui::Key::ArrowDown);
    d.key(egui::Key::Enter);
    assert_eq!(d.menu.leaf, Leaf::Page(Page::Power));
    assert_eq!(d.key(egui::Key::Escape), [Ask::GoOn]);
}

#[test]
fn a_bike_is_chosen_from_a_list() {
    let mut d = Desk::new(Leaf::Page(Page::Look));
    assert_eq!(d.click(d.at(("set", "bike"))), []);
    d.does(vec![Event::Text("450".into())]);
    assert_eq!(d.key(egui::Key::Enter), [Ask::Changed("bike")]);
    assert_eq!(d.config.text("bike"), "crf450(2018)");
}

#[test]
fn a_long_row_of_choices_is_gone_through_one_by_one() {
    let mut d = Desk::new(Leaf::Page(Page::Look));
    let first = d.config.text("hair_colour").to_string();
    assert_eq!(d.click(d.at(("next", "hair_colour"))), [Ask::Changed("hair_colour")]);
    let next = d.config.text("hair_colour").to_string();
    assert_ne!(first, next);
    d.click(d.at(("last", "hair_colour")));
    assert_eq!(d.config.text("hair_colour"), first);
    // round and round
    let of = crate::kit::HAIR.len() + 1;
    for _ in 0..of { d.click(d.at(("next", "hair_colour"))); }
    assert_eq!(d.config.text("hair_colour"), first);
}

#[test]
fn choosing_the_simulators_gear_also_puts_it_on() {
    for (key, worn, bike) in [("rider_texture", "Simulator", "MX Raw"), ("head_texture", "Simulator", "MX Raw"), ("wheel_texture", "Man", "Simulator"), ("bike_texture", "Man", "Simulator")] {
        let mut d = Desk::new(Leaf::Page(Page::Look));
        d.click(d.at(("set", key)));
        d.does(vec![Event::Text("st".into())]);
        assert_eq!(d.key(egui::Key::Enter), [Ask::Changed(key)]);
        assert_eq!(d.config.text("rider_model"), worn, "{key}");
        assert_eq!(d.config.text("bike_model"), bike, "{key}");
    }
}

#[test]
fn setups_are_loaded_with_a_click_and_saved_under_a_name() {
    let mut d = Desk::new(Leaf::Setups);
    assert_eq!(d.click(d.at(("setup", "mx"))), [Ask::Setup("mx".into())]);
    d.click(d.at("setup name"));
    d.does(vec![Event::Text("wet".into())]);
    assert_eq!(d.click(d.at("keep setup")), [Ask::KeepSetup("wet".into())]);
}

/// Everything written on a picture.
fn written(f: impl FnMut(&Context)) -> Vec<String> {
    fn of(s: &Shape, out: &mut Vec<String>) {
        match s {
            Shape::Text(t) => out.push(t.galley.text().into()),
            Shape::Vec(v) => v.iter().for_each(|s| of(s, out)),
            _ => {}
        }
    }
    let ctx = Context::default();
    dress(&ctx);
    let input = || RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 760.0))), ..Default::default() };
    let _ = ctx.run(input(), |_| {});
    let mut out = vec![];
    ctx.run(input(), f).shapes.iter().for_each(|s| of(&s.shape, &mut out));
    out.dedup(); // letters have an edge
    out
}

#[test]
fn the_display_shows_what_is_wanted_and_no_more() {
    let none = written(|ctx| hud(ctx, &Hud { gear: 3, rpm: 9000.0, limit: 12000.0, ..Default::default() }));
    assert_eq!(none, ["3"]);
    let all = written(|ctx| hud(ctx, &Hud { gear: 1, rpm: 1500.0, limit: 12000.0, time: Some(12.3456), last: Some(61.0), best: Some(60.5), mph: Some(41.6), fps: Some(59.7), said: ("Down", "in a moment"), ..Default::default() }));
    for want in ["1", "0:12.346", "1:01.000", "1:00.500", "42", "60", "Down", "in a moment"] {
        assert!(all.iter().any(|t| t.contains(want)), "{want} in {all:?}");
    }
}

#[test]
fn while_riding_the_first_button_goes_on() {
    let mut d = Desk::new(Leaf::Page(Page::View));
    assert!(!d.all(60..61, 60..740, 14).contains(&Ask::GoOn));
    d.riding = true;
    d.menu.leaf = Leaf::Page(Page::View);
    let asked = d.all(60..61, 60..740, 14);
    assert!(asked.contains(&Ask::GoOn) && asked.contains(&Ask::Start), "{asked:?}");
}

#[test]
fn a_preset_moves_every_row_and_a_row_makes_it_custom() {
    let mut d = Desk::new(Leaf::Page(Page::Graphics));
    let low = d.at(("set", "graphics", 0usize));
    assert_eq!(d.click(low), [Ask::Changed("graphics")]);
    assert_eq!(d.config.text("graphics"), "Low");
    // what the row shows for Low is on already, so a click there asks for nothing
    let k = ["Off", "Low", "Medium", "High"].iter().position(|o| *o == d.config.drawn().text("shadows")).unwrap();
    let (same, high) = (d.at(("set", "shadows", k)), d.at(("set", "shadows", 3usize)));
    assert_eq!(d.click(same), []);
    assert_eq!(d.click(high), [Ask::Changed("shadows")]);
    assert_eq!((d.config.text("graphics"), d.config.text("shadows")), ("Custom", "High"));
}

#[test]
fn the_menu_says_which_version_this_is() {
    let known = Known { tracks: &[], setups: &[], bikes: &[], gear: &Default::default(), missing: &[], riding: None, recordings: &[], replay: None, challenge: None, race: None, best: None, challenge_bests: [None; 3] };
    let all = written(|ctx| drop(menu(ctx, &mut Menu::default(), &mut Config::default(), &known)));
    assert!(all.iter().any(|t| t == crate::VERSION), "{all:?}");
    // and what is new in it is written down
    assert!(include_str!("../../CHANGELOG.md").lines().any(|l| l.starts_with(&format!("## {}", crate::VERSION))));
}
