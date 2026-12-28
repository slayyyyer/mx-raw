use super::*;
use crate::bike::Setup;
use crate::config::Config;
use crate::demo::{Record, State};

const WORLD: f64 = 1024.0;

fn ground() -> Ground {
    // it goes up and down a little
    Ground::new((0..1025 * 1025).map(|k| 7.0 + ((k / 1025) as f32 * 0.05).sin()).collect(), 1025, 1.0, vec![], vec![])
}

/// A lap north and back: 600 feet each way at 40 feet a second, over the finish at 700.
fn lap(g: &Ground, off: f64) -> Demo {
    let mut b = Bike::new("crf450", Setup::of(&Config::default()));
    let records = (0..=(29.9 * 32.0) as usize).map(|k| {
        let t = 0.05 + k as f64 / 32.0;
        let d = t * 40.0;
        let (z, x) = if d < 600.0 { (700.0 - d, 510.0) } else { (d - 500.0, 540.0) };
        let z = if z > 700.0 { 700.0 + (z - 700.0) * 0.2 } else { z };
        b.place(g, DVec2::new(x, z), 0.0);
        Record::of(&State { time: 100.0 + t, at: b.at - DVec3::Y * (3.0 + off), ..b.state() }, WORLD)
    }).collect();
    Demo::new("crf450(2018)", records)
}

const GATES: &str = "startinggate:\ncheckpoints:\n10 [510 0 700] [0 0 -10]\n10 [510 0 500] [0 0 -10]\n10 [510 0 300] [0 0 -10]\nfirstlap:\n1 2\nnormallap:\n1 2 0\n";

#[test]
fn its_lap_counts_from_the_finish_and_not_from_its_first_record() {
    let (g, gates) = (ground(), Gates::read(GATES));
    let ghost = Ghost::new(lap(&g, 0.0), &g, &gates, 3.0, WORLD).unwrap();
    // it was 2 feet past the finish when its record began
    assert!((ghost.splits[0].unwrap() - 5.0).abs() < 0.02 && (ghost.splits[1].unwrap() - 10.0).abs() < 0.02, "{:?}", ghost.splits);
    let s = ghost.at(5.0).unwrap();
    assert!((s.at.z - 500.0).abs() < 0.5 && (s.at.x - 510.0).abs() < 0.01, "{}", s.at);
    assert!(ghost.at(200.0).is_none());
    assert!((ghost.speed(5.0) - 40.0).abs() < 1.0);
}

#[test]
fn it_rides_on_the_ground_even_where_heights_have_changed_since() {
    let (g, gates) = (ground(), Gates::read(GATES));
    for off in [0.0, 0.8, -0.6] {
        let ghost = Ghost::new(lap(&g, off), &g, &gates, 3.0, WORLD).unwrap();
        let mut b = Bike::new("crf450", Setup::of(&Config::default()));
        b.place(&g, DVec2::new(510.0, 450.0), 0.0);
        let s = ghost.at((700.0 - 450.0) / 40.0).unwrap();
        assert!((s.at.y - b.at.y).abs() < 0.06, "{off} lower: at {} and not {}", s.at.y, b.at.y);
        // and so are all its records together
        let all = ghost.all();
        let near = all.iter().min_by(|p, q| (p.time - s.time).abs().total_cmp(&(q.time - s.time).abs())).unwrap();
        assert!(all.len() == 957 && (near.at - s.at).length() < 0.7, "{} records, {} and not {}", all.len(), near.at, s.at);
        assert!((near.at.y - s.at.y).abs() < 0.04, "{off} lower: {} and not {}", near.at.y, s.at.y);
    }
}

#[test]
fn nothing_comes_of_an_empty_or_a_foreign_ride() {
    let (g, gates) = (ground(), Gates::read(GATES));
    let mut l = lap(&g, 0.0);
    l.records.truncate(1);
    assert!(Ghost::new(l, &g, &gates, 3.0, WORLD).is_none());
    let none = Gates::read("startinggate:\n");
    let ghost = Ghost::new(lap(&g, 0.0), &g, &none, 3.0, WORLD).unwrap();
    assert!(ghost.splits.is_empty() && ghost.at(0.0).is_some());
}
