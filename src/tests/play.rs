use super::*;
use crate::demo::{Record, State};
use crate::gates::Lap;
use crate::ride::tests::{rolling, track};

fn play() -> Play {
    Play::new(Ride::new(&track(), &Config::parse(b"bike=crf450(2018)\n")))
}

fn lap(seconds: f64, x: f64) -> Demo {
    let s = |t: f64| State { time: t, at: DVec3::new(x, 4.0, 700.0 - t * 10.0), turn: glam::DQuat::IDENTITY, bars: 0.3, fork: 0.08, shock: 0.08, rider: DVec3::Y * 2.0, front: 0.0, rear: 0.0, throttle: 0.5, foot: true, gear: Some(1), rpm: 7000.0 };
    Demo::new("crf450(2018)", (0..=(seconds * 32.0) as usize).map(|k| Record::of(&s(k as f64 / 32.0), 1024.0)).collect())
}

const NONE: Controls = Controls { throttle: 0.0, front: 0.0, rear: 0.0, clutch: 0.0, steer: 0.0, lean: 0.0, foot: false, up: false, down: false, back: false };

#[test]
fn time_passes_in_steps_whatever_the_screen_does() {
    for rate in [30.0, 60.0, 144.0, 500.0] {
        let mut p = play();
        let wait = p.ride.wait;
        (0..rate as usize).for_each(|_| drop(p.go(1.0 / rate, &NONE)));
        assert!((wait - p.ride.wait - 1.0).abs() < 1.5 / 128.0, "{} at {rate} pictures", wait - p.ride.wait);
    }
}

#[test]
fn a_long_stop_is_not_caught_up_with() {
    let mut p = play();
    let wait = p.ride.wait;
    p.go(5.0, &NONE);
    assert!(wait - p.ride.wait < 0.12);
}

#[test]
fn one_press_shifts_once_and_is_never_lost() {
    let mut p = play();
    p.go(0.3, &NONE);
    let gear = p.ride.bike.gear;
    p.go(0.05, &Controls { up: true, ..NONE });
    assert_eq!(p.ride.bike.gear, gear.map(|g| g + 1));
    p.go(0.0001, &Controls { up: true, ..NONE }); // too short for a step
    assert_eq!(p.ride.bike.gear, gear.map(|g| g + 1));
    p.go(0.05, &NONE);
    assert_eq!(p.ride.bike.gear, gear.map(|g| g + 2));
}

#[test]
fn while_still_only_single_steps_are_taken() {
    let mut p = play();
    p.still = true;
    let wait = p.ride.wait;
    p.go(0.1, &NONE);
    assert_eq!(p.ride.wait, wait);
    p.one(&NONE);
    assert!((wait - p.ride.wait - STEP).abs() < 1e-9);
}

#[test]
fn what_happens_is_said_for_a_while() {
    let mut p = play();
    p.ride.news.push(News::Lap(Lap { number: 1, time: Some(62.3456), missed: 0 }));
    p.go(0.01, &NONE);
    let c = Config::default();
    assert_eq!(p.hud(&c, 60.0).said.0, "1:02.346");
    (0..60).for_each(|_| drop(p.go(0.1, &NONE)));
    assert_eq!(p.hud(&c, 60.0).said, ("", ""));
    p.ride.news.push(News::Split(-0.314));
    p.go(0.01, &NONE);
    assert_eq!(p.hud(&c, 60.0).said.0, "-0.31");
}

#[test]
fn missed_gates_are_said_from_the_second_on() {
    let mut p = play();
    p.ride.laps.since = Some(0.0);
    let mut said = |n: News| { p.says = 0.0; p.said = Default::default(); p.ride.news.push(n); p.go(0.01, &NONE); p.said.clone() };
    let two = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(said(News::Missed(1)), two("", ""));
    assert_eq!(said(News::Missed(2)), two("Missed 2 gates", "5 seconds penalty"));
    assert_eq!(said(News::Missed(5)), two("Missed 5 gates", "This lap will not count"));
    assert_eq!(said(News::Lap(Lap { number: 3, time: None, missed: 6 })), two("Lap missed", "6 gates missed"));
    assert_eq!(said(News::Lap(Lap { number: 1, time: None, missed: 0 })), two("", ""));
    assert_eq!(said(News::Lap(Lap { number: 3, time: Some(70.0), missed: 3 })), two("1:10.000", "With 10 seconds penalty"));
}

#[test]
fn a_faster_lap_is_handed_on_and_becomes_the_one_to_beat() {
    let mut p = play();
    p.chase(Some(lap(20.0, 512.0)));
    let beat = p.beat.unwrap();
    assert!(beat >= 20.0 && beat < 60.0, "{beat}");
    let mut done = |seconds: f64, long: f64| {
        p.ride.news.push(News::Lap(Lap { number: 1, time: Some(seconds), missed: 0 }));
        p.ride.made = Some(lap(long, 512.0));
        let got = p.go(0.01, &NONE);
        (got.is_some(), p.hud(&Config::default(), 0.0).said.1.to_string())
    };
    assert_eq!(done(beat + 1.5, 21.0), (false, "+1.50".into()));
    assert_eq!(done(beat - 0.25, 19.0), (true, "Fastest lap, by 0.25".into()));
    assert!((p.beat.unwrap() - beat + 0.25).abs() < 1e-9);
    assert!(p.ride.ghost.as_ref().unwrap().time < beat);
}

#[test]
fn the_first_whole_lap_is_the_fastest() {
    let mut p = play();
    p.ride.news.push(News::Lap(Lap { number: 1, time: Some(30.0), missed: 0 }));
    p.ride.made = Some(lap(30.0, 512.0));
    assert!(p.go(0.01, &NONE).is_some() && p.beat == Some(30.0));
}

#[test]
fn the_ghost_rides_its_lap_beside_you_and_fades_when_close() {
    let mut p = Play::new(rolling(650.0, 30.0));
    let c = Config::parse(b"ghost_fade_distance=10\n");
    p.chase(Some(lap(20.0, 520.0)));
    assert!(p.rival(&c).is_none(), "no lap has begun");
    p.ride.laps.since = Some(p.ride.time - 2.0);
    p.go(0.02, &NONE);
    let (state, _, solid) = p.rival(&c).unwrap();
    assert!((state.at.x - 520.0).abs() < 0.1 && (state.at.y - 6.0).abs() < 0.5);
    let far = (state.at - p.ride.bike.at).length();
    assert!(far > 10.0 && solid > 0.7 && solid < 1.0, "{far} {solid}");
    p.ride.bike.at = state.at + DVec3::X * 3.0;
    assert!(p.rival(&c).unwrap().2 < 0.35);
}

#[test]
fn it_sounds_as_loud_as_the_settings_say() {
    let mut p = Play::new(rolling(650.0, 30.0));
    p.go(0.05, &NONE);
    let c = |v: &str| Config::parse(format!("volume={v}\ncomp_volume=10\n").as_bytes());
    let h = p.heard(&c("5"));
    assert!(h.voices[0].loud == 0.5 && h.voices[0].rpm > 1000.0 && h.voices[1].loud == 0.0);
    assert_eq!(p.heard(&c("0")).voices[0].loud, 0.0);
    p.chase(Some(lap(20.0, 520.0)));
    p.ride.laps.since = Some(p.ride.time - 2.0);
    p.go(0.02, &NONE);
    let near = p.heard(&c("5")).voices[1].loud;
    p.ride.bike.at.z += 200.0;
    let far = p.heard(&c("5")).voices[1].loud;
    assert!(near > 0.2 && far < near * 0.3 && far > 0.0, "{near} {far}");
    p.still = true;
    assert_eq!(p.heard(&c("5")).voices.map(|v| v.loud), [0.0, 0.0]);
}

#[test]
fn the_display_follows_the_settings() {
    let p = play();
    let shows = |s: &[u8]| { let c = Config::parse(s); let h = p.hud(&c, 60.0); (h.time.is_some(), h.mph.is_some(), h.fps.is_some(), h.lean.is_some(), h.map.is_some()) };
    assert_eq!(shows(b"draw_time=0\ndraw_speed=0\ndraw_fps=0\nmap_scale=0\nlean_indicator=No\n"), (false, false, false, false, false));
    assert_eq!(shows(b"draw_time=1\ndraw_speed=1\ndraw_fps=1\nmap_scale=1.5\nlean_indicator=Yes\n"), (true, true, true, true, true));
}

#[test]
fn a_fallen_rider_is_watched_from_behind() {
    let mut p = Play::new(rolling(650.0, 30.0));
    p.eyes = true;
    let c = Config::parse(b"third_person_distance=10\n");
    p.go(0.02, &NONE);
    let own = p.camera(&c, 0.02);
    assert!((own.eye - p.ride.bike.at).length() < 5.0);
    p.ride.bike.hit = [0.0, 5000.0];
    p.ride.fall = Some(crate::fall::Fall::new(&p.ride.pose(1.0), |_| DVec3::ZERO));
    let from = p.camera(&c, 0.02);
    assert!((from.eye - p.ride.fall.as_ref().unwrap().middle()).length() > 8.0);
}
