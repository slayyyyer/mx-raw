use super::*;
use crate::rig::{joints, rest_pose, Who};

fn deep(_: f64, _: f64) -> f64 {
    -1e9
}

const ALL: [Style; 4] = [Style::Ponytail, Style::Loose, Style::Braid, Style::Braids];

fn body(at: DVec3) -> [DAffine3; BONES] {
    joints(&rest_pose(), Who::Woman).map(|b| DAffine3 { translation: b.translation + at, ..b })
}

/// Hair after so many seconds ahead at so many feet a second.
fn ridden(style: Style, fast: f64, time: f64) -> (Hair, [DAffine3; BONES]) {
    let mut h = Hair::new(style, 1.5);
    let mut at = DVec3::new(900.0, 20.0, 400.0);
    h.go(&body(at), 0.0, &deep);
    for _ in 0..(time * 60.0) as usize {
        at.z -= fast / 60.0;
        h.go(&body(at), 1.0 / 60.0, &deep);
    }
    (h, body(at))
}

/// Where the locks end, from where they begin.
fn ends(h: &Hair) -> DVec3 {
    h.locks.iter().map(|l| l.at[PARTS] - l.at[0]).sum::<DVec3>() / h.locks.len() as f64
}

#[test]
fn it_hangs_when_standing_and_flies_behind_when_riding() {
    for style in ALL {
        let (still, fast) = (ends(&ridden(style, 0.0, 3.0).0), ends(&ridden(style, 60.0, 3.0).0));
        assert!(still.y < -0.5, "{style:?} stands: {still}");
        assert!(fast.z > 0.9 && fast.y > still.y + 0.3, "{style:?} rides: {fast}, stood {still}");
    }
}

#[test]
fn it_never_stops_moving_in_the_wind_and_does_without() {
    let moved = |fast: f64| {
        let (mut h, _) = ridden(Style::Ponytail, fast, 4.0);
        let mut at = DVec3::new(900.0, 20.0, 400.0 - fast * 4.0);
        let (mut low, mut high) = (f64::MAX, f64::MIN);
        for _ in 0..60 { at.z -= fast / 60.0; h.go(&body(at), 1.0 / 60.0, &deep); let x = ends(&h).x; (low, high) = (low.min(x), high.max(x)); }
        high - low
    };
    let (still, windy) = (moved(0.0), moved(60.0));
    assert!(still < 0.05 && windy > 0.1, "still {still:.3}, in the wind {windy:.3}");
}

#[test]
fn loose_hair_does_not_fly_apart_over_bumps() {
    let mut h = Hair::new(Style::Loose, 1.6);
    let mut at = DVec3::new(0.0, 20.0, 0.0);
    let mut worst = 0f64;
    for k in 0..240 {
        at.z -= 45.0 / 60.0;
        let up = (k as f64 / 60.0 * 9.0).sin() * 0.7;
        h.go(&body(at + DVec3::Y * up), 1.0 / 60.0, &deep);
        // how far the ends of neighbours are apart, more than where they grow
        for w in h.locks.windows(2) { worst = worst.max((w[1].at[PARTS] - w[1].at[0]).distance(w[0].at[PARTS] - w[0].at[0])); }
    }
    assert!(worst < 0.75, "{worst:.2} ft");
}

#[test]
fn it_keeps_its_length_and_stays_out_of_the_back_and_the_helmet() {
    for style in ALL {
        for fast in [0.0, 25.0, 70.0] {
            let (h, b) = ridden(style, fast, 2.0);
            let shell = b[HEAD].transform_point3(DVec3::new(0.0, 0.42, 0.03));
            for l in &h.locks {
                let long: f64 = l.at.windows(2).map(|w| w[0].distance(w[1])).sum();
                assert!((long - l.long).abs() < 0.01, "{long} of {}", l.long);
                for p in &l.at[2..] {
                    assert!(p.distance(shell) > 0.4, "{style:?} at {fast}: in the helmet");
                    let (a, c) = (b[WAIST].translation, b[CHEST].translation);
                    let t = ((*p - a).dot(c - a) / (c - a).length_squared()).clamp(0.0, 1.0);
                    assert!(p.distance(a.lerp(c, t)) > 0.28, "{style:?} at {fast}: in the back");
                }
            }
        }
    }
}

#[test]
fn it_is_there_at_once_after_a_jump_and_never_lost() {
    let (mut h, _) = ridden(Style::Loose, 50.0, 1.0);
    let far = body(DVec3::new(-3000.0, 90.0, 5000.0));
    h.go(&far, 1.0 / 60.0, &deep);
    let near = |h: &Hair, b: &[DAffine3; BONES]| h.locks.iter().flat_map(|l| &l.at).all(|p| p.distance(b[HEAD].translation) < 2.5);
    assert!(near(&h, &far));
    // a rider thrown about, at a few pictures a second
    let mut at = DVec3::ZERO;
    for k in 0..300 {
        at += DVec3::new((k as f64 * 0.9).sin(), (k as f64 * 1.3).cos(), -1.0) * 4.0;
        let turn = DAffine3::from_rotation_x(k as f64 * 0.8);
        let b = body(DVec3::ZERO).map(|b| { let b = turn * b; DAffine3 { translation: b.translation + at, ..b } });
        h.go(&b, [0.004, 0.3, 0.0][k % 3], &deep);
        assert!(near(&h, &b), "lost at {k}");
        assert!(h.moves().iter().all(|m| m.is_finite()));
    }
}

#[test]
fn strands_hang_on_the_locks_of_their_style() {
    for style in ALL {
        let (p, h) = (strands(style), Hair::new(style, 1.5));
        assert!(p.index.len() / 3 < 70_000, "{style:?}: {} triangles", p.index.len() / 3);
        assert!(p.index.iter().all(|i| (*i as usize) < p.points.len()));
        assert!(h.moves().len() == h.bones() && BONES + h.bones() < 256);
        for q in &p.points {
            assert!((q.shares.iter().sum::<f32>() - 1.0).abs() < 1e-4 && q.at.is_finite() && (q.out.length() - 1.0).abs() < 1e-3);
            assert!(q.bones[..2].iter().all(|b| (BONES..BONES + h.bones()).contains(&(*b as usize))));
        }
    }
}

#[test]
fn it_lies_on_the_ground_with_a_rider_who_is_down() {
    let mut h = Hair::new(Style::Loose, 2.0);
    // on the side, with the ground just below the helmet
    let turn = DAffine3::from_rotation_z(1.4);
    let b = body(DVec3::ZERO).map(|b| turn * b);
    let ground = b[HEAD].translation.y - 0.5;
    for _ in 0..120 { h.go(&b, 1.0 / 60.0, &|_, _| ground); }
    let low = h.locks.iter().flat_map(|l| &l.at[2..]).map(|p| p.y).fold(f64::MAX, f64::min);
    assert!(low > ground - 0.03, "{:.2} below", ground - low);
}
