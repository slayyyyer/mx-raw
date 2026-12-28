use super::*;
use glam::dvec2;

const TEXT: &str = "startinggate:\n[10 0 5] 1.57 @g.jm @g.png @g.shp\n[14 0 5] 1.57 @g.jm @g.png @g.shp\ncheckpoints:\n10 [5 0 0] [0 0 10]\n10 [5 0 100] [0 0 10]\n10 [5 0 200] [0 0 10]\nfirstlap:\n1 2\nnormallap:\n0 100001 2\n";

#[test]
fn gates_and_their_order_are_read() {
    let g = Gates::read(TEXT);
    assert_eq!((g.start.len(), g.posts.len(), &g.first[..], &g.lap[..]), (2, 3, &[1usize, 2][..], &[0usize, 1, 2][..]));
    assert_eq!((g.start[0].0, g.start[0].1), (dvec2(10.0, 5.0), 1.57));
}

#[test]
fn a_gate_is_passed_by_riding_through_it() {
    let g = Gates::read(TEXT);
    assert!((g.passed(1, dvec2(5.0, 98.0), dvec2(5.0, 102.0)).unwrap() - 0.5).abs() < 1e-9, "halfway through the step");
    // the point is its middle, and it reaches as far as its size to either side: 119 whole recorded laps go through 99.6% of theirs so
    assert_eq!(g.middle(1), dvec2(5.0, 100.0));
    for (x, through) in [(-5.5, false), (-4.5, true), (14.5, true), (15.5, false)] {
        assert_eq!(g.passed(1, dvec2(x, 98.0), dvec2(x, 102.0)).is_some(), through, "at {x}");
    }
    assert!(g.passed(1, dvec2(5.0, 102.0), dvec2(5.0, 98.0)).is_none(), "the other way");
    assert!(g.passed(1, dvec2(5.0, 90.0), dvec2(5.0, 99.0)).is_none(), "not there yet");
}

#[test]
fn a_lap_is_timed_from_finish_to_finish() {
    let g = Gates::read(TEXT);
    let mut l = Laps::new(&g);
    let ride = |l: &mut Laps, t0: f64, from: f64| {
        let mut done = None;
        for i in 0..220 {
            let (a, b) = (from + i as f64, from + i as f64 + 1.0);
            done = l.step(&g, dvec2(5.0, a), dvec2(5.0, b), t0 + i as f64, 1.0).or(done);
        }
        done
    };
    assert_eq!(ride(&mut l, 0.0, -10.0).unwrap().time, None, "the first lap from the start is no lap time");
    let lap = ride(&mut l, 300.0, -10.0).unwrap();
    assert_eq!((lap.number, lap.time), (2, Some(300.0)));
    assert_eq!((l.best, l.last), (Some(300.0), Some(300.0)));
}

/// Rides a lap of ten checkpoints without some of them, in as many seconds as they are feet apart.
fn without(leave: &[usize]) -> (Lap, Laps) {
    let g = Gates::read(&format!("startinggate:\ncheckpoints:\n{}firstlap:\n9\nnormallap:\n0 1 2 3 4 5 6 7 8 9\n", (0..10).map(|k| format!("10 [0 0 {}] [0 0 10]\n", 10 + 10 * k)).collect::<String>()));
    let mut l = Laps::new(&g);
    assert_eq!(l.step(&g, dvec2(0.0, 99.0), dvec2(0.0, 100.5), 0.0, 1.5).map(|l| l.time), Some(None));
    let from = l.since.unwrap();
    let mut done = None;
    for i in 1..=100 {
        let x = if leave.iter().any(|k| 10 + 10 * k == i || 9 + 10 * k == i) { 50.0 } else { 0.0 };
        done = done.or(l.step(&g, dvec2(x, i as f64 - 0.5), dvec2(x, i as f64 + 0.5), from + i as f64 - 0.5, 1.0));
    }
    (done.expect("a lap is always finished"), l)
}

#[test]
fn one_missed_gate_is_let_go_more_cost_time_and_five_the_lap() {
    for (leave, time) in [(&[][..], Some(100.0)), (&[3], Some(100.0)), (&[3, 6], Some(105.0)), (&[0, 1, 2, 3], Some(115.0)), (&[0, 1, 2, 3, 8], None), (&[0, 1, 2, 3, 4, 5], None)] {
        let (lap, l) = without(leave);
        assert_eq!((lap.time, lap.missed, l.best), (time, leave.len(), time), "without {leave:?}");
        assert_eq!((l.next, l.done, l.missed, l.since.is_some()), (0, 2, 0, true), "and the next one has begun");
    }
}

#[test]
fn the_installed_tracks_have_a_lap() {
    let Some((own, game)) = crate::files::installed() else { return };
    let f = crate::files::Files::open(&own, &game);
    let (mut n, mut without) = (0, vec![]);
    for t in f.tracks() {
        let Some(d) = f.read(&format!("{t}/timing_gates")) else { continue };
        let g = Gates::read(&String::from_utf8_lossy(&d));
        n += 1;
        if (g.lap.is_empty() && !g.posts.is_empty()) || g.start.is_empty() {
            without.push(t); // some have only a starting gate, to ride about as you like
        }
    }
    println!("{n} tracks with gates, without a lap or a start: {}", without.len());
    assert!(n > 0 && without.len() * 10 <= n, "{without:?}");
}

#[test]
fn riding_over_the_finish_again_makes_no_lap() {
    for n in [1usize, 2, 3, 5, 12] {
        let order = (0..n).map(|k| k.to_string()).collect::<Vec<_>>().join(" ");
        let gates: String = (0..n).map(|k| format!("10 [0 0 {}] [0 0 10]\n", 10 + 10 * k)).collect();
        let g = Gates::read(&format!("startinggate:\ncheckpoints:\n{gates}firstlap:\n{}\nnormallap:\n{order}\n", n - 1));
        let (mut l, end) = (Laps::new(&g), 10.0 * n as f64);
        let mut over = |t: f64| l.step(&g, dvec2(0.0, end - 1.0), dvec2(0.0, end + 1.0), t, 1.0);
        assert!(over(0.0).is_some());
        assert!(n == 1 || over(5.0).is_none() && over(9.0).is_none(), "{n} checkpoints");
    }
}
