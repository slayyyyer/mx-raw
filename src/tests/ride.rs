use super::*;
use crate::dirt::kinds;
use crate::jm::Ball;
use crate::props::{Board, Flagger, Prop, Props};
use crate::track::Pic;
use glam::Vec3;

const DIRT: &str = "name dirt\nfriction 0.8 0\nfriction 0.7 15\nroll_resist 40 60 0\nerode_depth 20\nroost count=2 slip_threshold=1\ntreadmark texture=@a.png size=4 aspect=0.25 spacing=3\naddtile\n";
const GATES: &str = "startinggate:\n[508 0 900] 0 @g.jm @g.png @g.shp\n[512 0 900] 0 @g.jm @g.png @g.shp\n[516 0 900] 0 @g.jm @g.png @g.shp\ncheckpoints:\n\
    20 [500 0 800] [24 0 0]\n20 [500 0 700] [24 0 0]\n20 [500 0 500] [24 0 0]\n20 [500 0 300] [24 0 0]\nfirstlap:\n0 1\nnormallap:\n2 3 1\n";

/// Flat ground at a height of 5, 2 at its lowest, with a straight that is ridden north.
pub(crate) fn track() -> Track {
    let n = 1025;
    let mut h = vec![5.0; n * n];
    h[0] = 2.0;
    let shape = (-6..7).map(|k| Ball { at: DVec3::new(k as f64 * 0.25, -0.5, 2.75), radius: 0.25, friction: 0.5, spring: 2500.0, damping: 250.0 }).collect();
    let prop = |x: f32| Prop { at: Vec3::new(x, 5.0, 900.0), turn: 0.0, model: 0, pic: 0, shape: Some(0) };
    let board = Board { at: Vec3::ZERO, wide: 1.0, high: 1.0, tint: [255; 4], pic: 0 };
    let flagger = |kind: usize, faces: &[usize], gates: &[usize]| Flagger { board: kind, kind, faces: faces.to_vec(), gates: gates.to_vec() };
    Track {
        name: "test".into(), n, h, scale: 1.0, world: 1024.0, lowest: 2.0, decals: vec![], pics: vec![], bare: Pic::dot([0; 4]), sun: [[0.0, 1.0, 0.0]; 3], fog: [0.0; 4], glare: vec![], sky: [const { None }; 5],
        lap: Some((0..800).map(|k| DVec2::new(512.0, 900.0 - k as f64)).collect()), about: vec![], gates: Gates::read(GATES), kinds: kinds(DIRT), bits: vec![], cells: vec![0],
        props: Props { props: vec![prop(508.0), prop(512.0), prop(516.0)], shapes: vec![shape], gate: 0..3, boards: vec![board],
            flaggers: vec![flagger(0, &[10, 11, 12, 13, 14], &[]), flagger(1, &[20, 21, 22, 23], &[]), flagger(2, &[30, 31], &[2])], ..Default::default() },
        lost: vec![],
    }
}

fn config() -> Config {
    Config::parse(b"bike=crf450(2018)\n")
}

fn ride() -> Ride {
    Ride::new(&track(), &config())
}

const GAS: Controls = Controls { throttle: 1.0, front: 0.0, rear: 0.0, clutch: 0.0, steer: 0.0, lean: -0.3, foot: false, up: false, down: false, back: false };

fn go(r: &mut Ride, c: &Controls, seconds: f64) -> Vec<News> {
    (0..(seconds * 128.0) as usize).for_each(|_| r.step(c));
    std::mem::take(&mut r.news)
}

/// Rolling north along the straight.
pub(crate) fn rolling(z: f64, speed: f64) -> Ride {
    let mut r = ride();
    go(&mut r, &Controls::default(), 6.0);
    r.bike.place(&r.ground, DVec2::new(512.0, z), 0.0);
    r.bike.push(speed);
    r.back_on();
    r
}

#[test]
fn it_waits_at_the_starting_gate_until_that_falls() {
    let mut r = ride();
    assert!((r.bike.at.x - 512.0).abs() < 0.01 && (904.0..909.0).contains(&r.bike.at.z), "{}", r.bike.at);
    assert!(r.gate > 0.5 && (3.0..=5.0).contains(&r.wait));
    let news = go(&mut r, &GAS, 2.9);
    assert!(news.is_empty() && r.bike.at.z > 902.0 && r.time == 0.0, "{news:?} at {}", r.bike.at);
    let news = go(&mut r, &GAS, 4.5);
    assert_eq!(news[0], News::Gate);
    assert!(r.gate == 0.0 && r.bike.at.z < 890.0 && r.time > 2.0, "{} after {} s", r.bike.at, r.time);
}

#[test]
fn full_gas_against_the_gate_does_not_tip_the_bike() {
    // on dirt that holds as well as on most tracks, and with the settings a rider brought
    let mut t = track();
    t.kinds = kinds("name dirt\nfriction 1.0 0\nfriction 1.2 1.5\nfriction 1.1 15\nfriction 1.2 30\nroll_resist 50 70 45\naddtile\n");
    let c = Config::parse(b"bike=crf450(2018)\nleveling=24\nroll_damping=57\nsteering_strength=100\nmax_steering_force=1000\ndirect_steering=1\nauto_clutch_rpms=5000\nstop_wheelies=Yes\nauto_dab=Yes\n");
    for wait in [0.0, 0.6, 1.2, 2.1, 2.7] {
        let mut r = Ride::new(&t, &c);
        let mut news = go(&mut r, &Controls::default(), wait);
        news.extend(go(&mut r, &Controls { lean: 0.0, ..GAS }, 6.0 - wait));
        assert!(news == [News::Gate] && r.bike.lean().abs() < 0.2 && r.bike.at.z < 895.0, "gas after {wait} s: {news:?}, lean {:.2}, at {}", r.bike.lean(), r.bike.at);
    }
}

#[test]
fn the_wait_is_not_always_the_same() {
    let mut r = ride();
    let waits: Vec<f64> = (0..5).map(|_| { r.start(); r.wait }).collect();
    assert!(waits.windows(2).any(|w| (w[0] - w[1]).abs() > 0.1), "{waits:?}");
}

#[test]
fn laps_are_timed_and_kept() {
    let mut r = rolling(860.0, 40.0);
    let mut news = Vec::new();
    while r.bike.at.z > 690.0 {
        news.extend(go(&mut r, &Controls { throttle: 0.4, ..Default::default() }, 0.05));
    }
    assert_eq!(news, [News::Lap(Lap { number: 1, time: None })]);
    // back round to the finish at 700 by way of 500 and 300
    let began = r.laps.since.unwrap();
    for (from, to) in [(520.0, 490.0), (320.0, 290.0), (720.0, 690.0)] {
        r.bike.place(&r.ground, DVec2::new(512.0, from), 0.0);
        r.bike.push(40.0);
        r.back_on();
        while r.bike.at.z > to {
            news.extend(go(&mut r, &Controls { throttle: 0.4, ..Default::default() }, 0.05));
        }
    }
    let Some(News::Lap(Lap { number: 2, time: Some(took) })) = news.last() else { panic!("{news:?}") };
    assert!((r.laps.since.unwrap() - began - took).abs() < 1e-9);
    let made = r.made.as_ref().expect("the lap");
    assert!((made.length() - took).abs() < 0.07, "{} in a lap of {took}", made.length());
    let first = made.records[0].state(1024.0);
    assert!((698.0..=700.0).contains(&first.at.z), "it begins past the finish, at {}", first.at.z);
    let height = r.ground.height(512.0, 600.0);
    assert!((first.at.y - (r.bike.at.y - 2.0)).abs() < 0.4 && height == 5.0, "from the lowest place of the track");
}

#[test]
fn tyres_wear_the_ground_throw_dirt_and_leave_marks() {
    let mut r = rolling(860.0, 25.0);
    go(&mut r, &GAS, 1.0);
    assert!(!r.spray.bits.is_empty() && r.spray.marks.len() > 5);
    let dug = std::mem::take(&mut r.dug);
    assert!(!dug.is_empty() && dug.len() < 12, "{dug:?}");
    let changed: Vec<(usize, usize)> = (0..1025 * 1025).skip(1).filter(|&k| r.ground.h[k] != 5.0).map(|k| (k % 1025, k / 1025)).collect();
    assert!(!changed.is_empty());
    for (x, z) in changed {
        assert!(dug.iter().any(|d| (d.0..=d.2).contains(&x) && (d.1..=d.3).contains(&z)), "{x} {z} changed unsaid");
    }
}

#[test]
fn a_rider_who_falls_is_thrown_off_and_gets_back_on_the_track() {
    let mut r = rolling(760.0, 30.0);
    r.laps.next = 1; // the first checkpoint is behind it
    r.bike.at.x = 530.0;
    r.bike.turn = glam::DQuat::from_rotation_z(-2.8);
    r.bike.at.y = 7.6;
    let news = go(&mut r, &Controls::default(), 1.0);
    assert_eq!(news, [News::Down]);
    assert!(r.fall.is_some() && r.bike.empty);
    let gone = r.fall.as_ref().unwrap().middle();
    assert!(gone.z < 760.0, "thrown the way it went: {gone}");
    let news = go(&mut r, &Controls::default(), 2.5);
    assert_eq!(news, [News::Back]);
    assert!(r.fall.is_none() && !r.bike.empty && r.bike.up() && (r.bike.at.x - 512.0).abs() < 1.0, "{}", r.bike.at);
    assert!((702.0..765.0).contains(&r.bike.at.z), "before the checkpoint it has yet to ride through: {}", r.bike.at.z);
}

#[test]
fn going_back_never_skips_a_checkpoint() {
    let mut r = rolling(600.0, 0.0);
    (r.laps.done, r.laps.next) = (1, 0); // the one at 500 is next
    for (z, low, high) in [(600.0, 595.0, 605.0), (350.0, 501.0, 530.0), (800.0, 680.0, 700.0)] {
        r.bike.at.z = z;
        r.back();
        assert!((low..high).contains(&r.bike.at.z), "from {z} to {}", r.bike.at.z);
    }
    (r.laps.done, r.laps.next) = (0, 0);
    r.back();
    assert!(r.bike.at.z > 900.0 && r.gate > 0.5, "nothing ridden through yet: back to the start");
}

#[test]
fn leaving_the_map_brings_it_back() {
    let mut r = rolling(600.0, 60.0);
    (r.laps.done, r.laps.next) = (1, 0);
    r.bike.at = DVec3::new(-3.0, 5.0, 600.0);
    assert_eq!(go(&mut r, &Controls::default(), 0.1), [News::Back]);
    assert!((r.bike.at.x - 512.0).abs() < 1.0);
}

#[test]
fn a_hard_landing_is_ridden_out_and_a_wall_is_not() {
    let mut r = rolling(600.0, 50.0);
    r.bike.at.y += 5.0;
    assert_eq!(go(&mut r, &Controls::default(), 1.5), [], "from five feet up");
    r.bike.go.y = -40.0;
    r.bike.at.y += 1.0;
    assert_eq!(go(&mut r, &Controls::default(), 0.5), [], "nor does one from twenty-five throw anybody off, as recorded");
    let mut t = track();
    let wall = (0..60).map(|k| Ball { at: DVec3::new(-10.0 + 2.0 * (k % 10) as f64, 1.0 + 2.0 * (k / 10) as f64, 0.0), radius: 1.5, friction: 0.5, spring: 25000.0, damping: 2500.0 }).collect();
    t.props.shapes.push(wall);
    t.props.props.push(Prop { at: Vec3::new(512.0, 5.0, 560.0), turn: 0.0, model: 0, pic: 0, shape: Some(1) });
    // no recorded rider was knocked harder than by 28 feet a second at once, and 26 were ridden out
    for (speed, news) in [(60.0, vec![News::Down]), (50.0, vec![News::Down]), (25.0, vec![]), (15.0, vec![])] {
        let mut r = Ride::new(&t, &config());
        go(&mut r, &Controls::default(), 6.0);
        r.stand(DVec2::new(512.0, 575.0), 0.0);
        r.bike.push(speed);
        r.back_on();
        assert_eq!(go(&mut r, &Controls::default(), 1.0), news, "into a wall at {speed}");
    }
}

/// Going along the straight with the bike turned over to the right by so many degrees, as low as it can lie then.
fn over(lean: f64, speed: f64, more: &str) -> Ride {
    let mut r = rolling(760.0, speed);
    r.tune(&Config::parse(format!("bike=crf450(2018)\n{more}").as_bytes()));
    r.bike.turn = glam::DQuat::from_rotation_z(-lean.to_radians());
    r.bike.at.y = 5.0 + if lean > 120.0 { 2.6 } else { 0.8 };
    r.back_on();
    r
}

#[test]
fn a_rider_stays_on_a_bike_that_lies_on_its_side_and_picks_it_up() {
    // in recorded laps 233 of the 321 bikes that lay more than 73 degrees over came up again with their riders on
    for (lean, speed) in [(74.0, 20.0), (78.0, 40.0), (85.0, 40.0), (80.0, 0.0), (90.0, 60.0)] {
        let mut r = over(lean, speed, "auto_dab=Yes\nmax_dab_speed=60\n");
        assert!(!go(&mut r, &Controls::default(), 3.0).contains(&News::Down), "from {lean} degrees at {speed} ft/s");
        assert!(r.bike.lean().to_degrees().abs() < 60.0, "from {lean} degrees at {speed} ft/s it is still {:.0} over", r.bike.lean().to_degrees());
    }
}

#[test]
fn a_rider_is_off_once_the_head_is_on_the_ground_below_the_bike() {
    for lean in [150.0, 180.0] {
        assert_eq!(go(&mut over(lean, 30.0, ""), &Controls::default(), 0.3), [News::Down], "turned over by {lean}");
    }
    // but not by touching it with the bike still above its side
    assert_eq!(go(&mut over(88.0, 30.0, ""), &Controls::default(), 0.3), [], "on its side");
}

#[test]
fn riding_on_from_the_middle_of_a_tumble_does_not_end_the_ride_by_itself() {
    // the rider goes round with a bike that turns over, and much faster than its middle
    let mut r = over(88.0, 30.0, "");
    r.bike.at.y += 6.0;
    r.bike.spin = DVec3::new(0.0, 0.0, 9.0);
    r.back_on();
    assert_eq!(go(&mut r, &Controls::default(), 0.1), []);
}

#[test]
fn a_rider_lets_go_of_a_bike_that_does_not_come_up() {
    // the longest anyone stayed on one in the middle of a recorded lap was 1.3 seconds
    let mut r = over(80.0, 0.0, "auto_dab=No\n");
    assert_eq!(go(&mut r, &Controls::default(), 1.5), []);
    assert_eq!(go(&mut r, &Controls::default(), 1.0), [News::Down]);
}

#[test]
fn what_is_drawn_lies_between_two_steps() {
    let mut r = rolling(600.0, 40.0);
    r.step(&Controls::default());
    r.step(&Controls::default());
    let (a, b, c) = (r.seen(0.0).at.z, r.seen(0.5).at.z, r.seen(1.0).at.z);
    assert!((a - c - 40.0 / 128.0).abs() < 0.01 && ((a + c) / 2.0 - b).abs() < 1e-9 && c == r.bike.at.z);
    r.back();
    assert_eq!(r.seen(0.0).at, r.seen(1.0).at, "no smear when it is put somewhere else");
}

#[test]
fn boards_say_how_it_goes() {
    let mut r = ride();
    let shown = |r: &Ride| r.faces(&track().props);
    assert_eq!(shown(&r), [(0, 12), (1, 20), (2, 30)]);
    while r.wait > 0.5 { r.step(&Controls::default()); }
    assert_eq!(shown(&r)[0], (0, 13), "it is about to fall");
    go(&mut r, &Controls::default(), 1.0);
    assert_eq!(shown(&r)[0], (0, 14));
    r = rolling(520.0, 30.0);
    (r.laps.done, r.laps.next) = (1, 0);
    r.bike.turn = glam::DQuat::from_rotation_z(-2.8);
    go(&mut r, &Controls::default(), 1.0);
    assert_eq!(shown(&r)[2], (2, 31), "a yellow flag where someone lies");
}
