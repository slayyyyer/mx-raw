use super::*;

const TABLE: &str = "SOUNDTABLE 2 2\n1000\n2000\n0.25 0.75\n-1 1 @a.sw\n1 0\n1 1\n-1 2 @b.sw\n-1 1 @c.sw\n-1 1 @d.sw\n";

/// Loops of one height each, so that what is heard says which were mixed.
fn flat(name: &str) -> Option<Vec<u8>> {
    let v: i16 = match name { "a.sw" => 1000, "c.sw" => 3000, "d.sw" => 4000, _ => return (name == "b.sw").then(|| [[0i16; 50], [2000i16; 50]].concat().iter().flat_map(|v| v.to_le_bytes()).collect()) };
    Some([v; 100].iter().flat_map(|v| v.to_le_bytes()).collect())
}

#[test]
fn a_table_has_a_loop_for_every_speed_and_throttle() {
    let t = Table::read(TABLE.as_bytes(), &flat).unwrap();
    assert_eq!((&t.rpms[..], &t.throttles[..], t.cells.len()), (&[1000.0, 2000.0][..], &[0.25, 0.75][..], 4));
    assert_eq!((t.cells[1].cycles, &t.cells[1].order[..]), (2, &[1usize, 0, 1, 1][..]), "the order comes before its loop");
}

#[test]
fn between_speeds_and_throttles_the_loops_are_mixed() {
    let t = Table::read(TABLE.as_bytes(), &flat).unwrap();
    let hear = |rpm, throttle, turn| (t.sample(rpm, throttle, turn) * 32768.0).round();
    assert_eq!(hear(1000.0, 0.0, 0.3), 1000.0);
    assert_eq!(hear(500.0, 0.25, 7.9), 1000.0, "below the slowest it is the slowest");
    assert_eq!(hear(9000.0, 1.0, 1.2), 4000.0);
    assert_eq!(hear(2000.0, 0.5, 0.1), 3500.0);
    assert_eq!(hear(1000.0, 1.0, 0.5), 2000.0, "the first of its order is the second cycle");
    assert_eq!(hear(1000.0, 1.0, 1.5), 0.0, "and the next is the first");
}

#[test]
fn the_engine_turns_as_fast_as_it_says() {
    // a loop with one click in each cycle: at 6000 rpm fifty cycles of two turns a second
    let click = |_: &str| Some((0..882).flat_map(|i| (if i < 8 { 20000i16 } else { 0 }).to_le_bytes()).collect::<Vec<u8>>());
    let t = Table::read(b"SOUNDTABLE 1 1\n6000\n0.5\n-1 1 @a.sw\n", &click).unwrap();
    let mut e = Engine::new(t);
    let out: Vec<f32> = (0..48000).map(|_| e.next(6000.0, 1.0, 48000.0)).collect();
    let clicks = out.windows(2).filter(|w| w[0] < 0.3 && w[1] >= 0.3).count();
    assert!((49..=51).contains(&clicks), "{clicks}");
}

#[test]
fn a_broken_table_is_refused() {
    for s in ["", "SOUNDTABLE", "SOUNDTABLE 2 2\n1000\n", "SOUNDTABLE 1 1\n1000\n0.5\n-1 1 @lost.sw\n", "SOUNDTABLE 1 1\n1000\n0.5\n9 -1 1 @a.sw\n", "SOUNDTABLE 0 0\n"] {
        assert!(Table::read(s.as_bytes(), &flat).is_none(), "{s:?}");
    }
}

#[test]
fn every_engine_of_the_installed_simulator_is_heard() {
    let Some((own, game)) = crate::files::installed() else { return };
    let f = crate::files::Files::open(&own, &game);
    let all: Vec<String> = f.all().filter(|n| n.ends_with(".braap")).map(String::from).collect();
    for n in &all {
        let t = engine(&f, n.trim_end_matches(".braap")).unwrap_or_else(|| panic!("{n} is not read"));
        let loud = (0..4000).map(|i| t.sample(8000.0, 1.0, i as f64 / 100.0).abs()).fold(0.0, f32::max);
        println!("{n}: {} loops, {loud:.2} loud", t.cells.len());
        assert!(loud > 0.02);
    }
    assert!(all.len() >= 4);
}
