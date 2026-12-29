use super::*;
use crate::ride::tests::rolling;
use crate::ride::{News, Ride};

/// Rides on a straight until it throws the bike down, with a stick that is never still.
fn fall(r: &mut Ride) -> Crash {
    r.news.clear();
    for k in 0..2000 {
        let t = k as f64 * STEP;
        r.step(&Controls { throttle: 0.6 + 0.3 * (t * 5.0).sin(), steer: if t > 1.0 { 1.0 } else { 0.2 * (t * 7.0).sin() }, front: if t > 1.2 { 1.0 } else { 0.0 }, lean: -0.3, ..Default::default() });
        if r.news.contains(&News::Down) {
            return r.crash.take().expect("a fall is kept");
        }
    }
    panic!("it never fell");
}

/// The second fall at the same place.
fn second() -> (Ride, Crash) {
    let mut r = rolling(800.0, 40.0);
    fall(&mut r);
    r.bike.place(&r.ground, glam::DVec2::new(512.0, 800.0), 0.0);
    r.bike.push(40.0);
    r.back_on();
    let c = fall(&mut r);
    (r, c)
}

#[test]
fn a_fall_is_kept_as_it_was_ridden() {
    let (r, c) = second();
    let last = c.steps.last().unwrap().at();
    assert!(!c.why.what.is_empty() && c.bike.starts_with("crf450") && c.steps.len() > 128, "{:?} {}", c.why, c.steps.len());
    assert!(c.steps[0].at().z > last.z + 30.0 && (last - r.bike.at).length() < 1.0, "to the very end");
    assert!(!c.ground.is_empty(), "with the ruts of the first time");
    let back = Crash::read(&Crash { track: "A track".into(), ..c.clone() }.write()).unwrap();
    assert_eq!(back, Crash { track: "A track".into(), ..c });
}

#[test]
fn ridden_again_it_falls_again() {
    let (_, c) = second();
    let mut r = rolling(800.0, 0.0);
    c.ruts(&mut r.ground);
    c.steps[0].put(&mut r.bike);
    r.back_on();
    r.news.clear();
    let mut far: f64 = 0.0;
    for s in &c.steps {
        far = far.max((r.bike.at - s.at()).length());
        assert!(!r.news.contains(&News::Down));
        r.step(&s.controls());
    }
    assert!(far < 1e-6, "{far} feet from where it was");
    assert!(r.news.contains(&News::Down), "in the same step");
}

#[test]
fn it_begins_when_the_gate_is_down() {
    let mut r = Ride::new(&crate::ride::tests::track(), &Config::parse(b"bike=crf450(2018)\n"));
    while r.gate > 0.0 {
        r.step(&Controls { throttle: 0.3, clutch: 1.0, ..Default::default() });
    }
    let c = fall(&mut r);
    assert!(c.steps.len() as f64 * STEP <= r.time, "the wait behind it is not in there");
    let mut again = rolling(800.0, 0.0);
    c.ruts(&mut again.ground);
    c.steps[0].put(&mut again.bike);
    again.back_on();
    c.steps.iter().for_each(|s| again.step(&s.controls()));
    assert!((again.bike.at - r.bike.at).length() < 1e-6, "{} and not {}", again.bike.at, r.bike.at);
}

#[test]
fn only_the_last_seconds_are_held() {
    let r = rolling(800.0, 0.0);
    let mut k = Recorder::default();
    (0..KEEPS + 50).for_each(|i| k.step(&r.bike, &Controls { steer: i as f64, ..Default::default() }));
    let c = k.crash("crf450", Why::default(), &r.ground);
    assert_eq!((c.steps.len(), c.steps[0].controls().steer), (KEEPS, 50.0));
}

#[test]
fn what_is_no_recording_is_refused() {
    let r = rolling(800.0, 0.0);
    let mut k = Recorder::default();
    (0..9).for_each(|_| k.step(&r.bike, &Controls::default()));
    let whole = k.crash("crf450", Why::default(), &r.ground).write();
    // those from before the game had its name are read as well
    assert!(whole.starts_with(b"mx raw crash 1\n"));
    let older = [&b"rutline crash 1"[..], &whole[b"mx raw crash 1".len()..]].concat();
    assert_eq!(Crash::read(&older).unwrap(), Crash::read(&whole).unwrap());
    assert!(Crash::read(&whole).is_ok());
    for cut in [0, 5, 30, whole.len() - 20] {
        assert!(Crash::read(&whole[..cut]).is_err(), "{cut}");
    }
    assert!(Crash::read(b"mx raw crash 1\na\nb\n\nc\n1 2 3 4\n9999999999 1\nxxxx").is_err());
}

#[test]
fn it_holds_the_handling_and_nothing_that_says_who_rode() {
    let mut k = Recorder::default();
    k.tune(&Config::parse(b"name=Someone Private\nregkey=secret\nserver=1.2.3.4\nbike=crf450(2018)\nrider_help=80\nstability=31\nsteering_strength=88.5\n"));
    k.clear();
    let r = rolling(800.0, 0.0);
    k.step(&r.bike, &Controls::default());
    let c = k.crash("crf450(2018)", Why::default(), &r.ground);
    let has = |k: &str| c.settings.iter().find(|s| s.0 == k).map(|s| s.1);
    assert_eq!((has("stability"), has("steering_strength"), has("rider_help")), (Some(31.0), Some(88.5), Some(80.0)));
    let file = String::from_utf8_lossy(&c.write()).into_owned();
    assert!(!["Someone", "Private", "secret", "regkey", "name="].iter().any(|w| file.contains(w)));
    assert_eq!(has("number"), None);
    assert_eq!(Crash::read(&c.write()).unwrap(), c);
}

#[test]
fn a_whole_ride_is_kept_as_well_a_quarter_of_its_steps() {
    let mut r = rolling(800.0, 0.0);
    let steps = |s: f64| (s / STEP) as usize;
    (0..steps(SAVES - 6.0) - 4).for_each(|_| r.step(&Controls::default()));
    assert!(r.whole.is_none(), "only now and then");
    (0..steps(6.0) + 8).for_each(|_| r.step(&Controls::default()));
    let w = r.whole.take().expect("it is time");
    assert!(w.ground.is_empty() && w.bike.starts_with("crf450") && w.steps.len().abs_diff(steps(SAVES) / EACH) < 3, "{}", w.steps.len());
    // beginning again does not lose it, and it does not grow for ever
    let mut k = Recorder::default();
    (0..steps(LONG) + 400).for_each(|i| { if i % 5000 == 0 { k.clear(); } k.step(&r.bike, &Controls { steer: i as f64, ..Default::default() }); });
    let w = k.whole("crf450");
    assert_eq!((w.steps.len(), w.steps[0].controls().steer), (steps(LONG) / EACH, 400.0));
}

#[test]
fn a_ride_that_stops_between_two_savings_can_be_kept_too() {
    let mut r = rolling(800.0, 0.0); // which takes some seconds itself
    let had = r.so_far().map_or(0, |w| w.steps.len());
    assert_eq!(had, 0, "a few seconds do not take the place of a longer ride");
    (0..(FEW / STEP) as usize).for_each(|_| r.step(&Controls::default()));
    assert!(r.whole.is_none());
    let w = r.so_far().expect("long enough");
    assert!(w.steps.len() >= (FEW / STEP) as usize / EACH && w.bike.starts_with("crf450"), "{}", w.steps.len());
}
