use super::*;
use glam::dvec2;

const TEXT: &str = "startinggate:\n[10 0 5] 1.57 @g.jm @g.png @g.shp\n[14 0 5] 1.57 @g.jm @g.png @g.shp\ncheckpoints:\n10 [0 0 0] [10 0 0]\n10 [0 0 100] [10 0 0]\n10 [0 0 200] [10 0 0]\nfirstlap:\n1 2\nnormallap:\n0 100001 2\n";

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
    assert!(g.passed(1, dvec2(12.0, 98.0), dvec2(12.0, 102.0)).is_none(), "around it");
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

#[test]
fn a_gate_left_out_has_to_be_ridden_first() {
    let g = Gates::read(TEXT);
    let mut l = Laps::new(&g);
    assert!(l.step(&g, dvec2(5.0, 199.0), dvec2(5.0, 201.0), 0.0, 0.1).is_none());
    assert_eq!(l.next, 0, "still waiting for the first");
    assert!(l.missed(&g, dvec2(5.0, 199.0), dvec2(5.0, 201.0)), "and it says so");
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
