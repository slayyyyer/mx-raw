use super::*;
use crate::bike::{Bike, Setup};
use crate::config::Config;
use crate::pose::{Limbs, Pose};

fn ground(slope: f64) -> Ground {
    let h = (0..129 * 129).map(|k| ((k % 129) as f64 * slope) as f32).collect();
    Ground::new(h, 129, 1.0, vec![], vec![])
}

fn thrown(g: &Ground, up: f64, go: DVec3) -> Fall {
    let mut b = Bike::new("crf450", Setup::of(&Config::default()));
    b.at = DVec3::new(64.0, g.height(64.0, 64.0) + up, 64.0);
    Fall::new(&Pose::of(&b.state(), &Limbs::default(), 0.0, &|_, _| 0.0), |_| go)
}

fn lengths(f: &Fall) -> Vec<f64> {
    BONES.iter().map(|&(a, b)| f.at[a].distance(f.at[b])).collect()
}

#[test]
fn it_stays_in_one_piece_and_comes_to_rest_on_the_ground() {
    for (slope, up, go) in [(0.0, 4.0, DVec3::new(30.0, 5.0, 0.0)), (0.2, 12.0, DVec3::new(-20.0, 10.0, 25.0)), (0.0, 2.4, DVec3::ZERO)] {
        let g = ground(slope);
        let mut f = thrown(&g, up, go);
        let was = lengths(&f);
        for _ in 0..5 * 128 {
            f.step(&g, &Solid::default());
            for (a, b) in lengths(&f).iter().zip(&was) {
                assert!((a - b).abs() < 0.12 * b.max(1.0), "a bone of {b} feet is {a}");
            }
        }
        for p in &f.at {
            let above = p.y - g.height(p.x, p.z);
            assert!((-0.1..3.0).contains(&above), "a joint is {above} feet up");
        }
        assert!(f.speed() < 1.5, "still going {} feet a second", f.speed());
    }
}

#[test]
fn it_flies_like_anything_thrown() {
    let g = ground(0.0);
    let mut f = thrown(&g, 40.0, DVec3::new(20.0, 10.0, 0.0));
    let from = f.middle();
    (0..128).for_each(|_| f.step(&g, &Solid::default()));
    let want = from + DVec3::new(20.0, 10.0 - 16.0, 0.0);
    assert!(f.middle().distance(want) < 0.6, "{} is not {want}", f.middle());
}

#[test]
fn it_does_not_go_through_what_stands_there() {
    let g = ground(0.0);
    let wall = Solid::new((0..40).map(|k| crate::jm::Ball { at: DVec3::new(74.0, (k / 8) as f64 * 1.5, 58.0 + (k % 8) as f64 * 1.5), radius: 1.5, friction: 0.5, spring: 2500.0, damping: 250.0 }).collect());
    let mut f = thrown(&g, 3.0, DVec3::new(30.0, 2.0, 0.0));
    (0..256).for_each(|_| f.step(&g, &wall));
    assert!(f.middle().x < 74.0, "{}", f.middle());
}

#[test]
fn no_leg_folds_up_over_the_back() {
    let g = ground(0.0);
    let mut worst = 0.0f64;
    for k in 0..24 {
        // thrown every way, some of them spinning over
        let a = k as f64 * 0.7;
        let mut f = thrown(&g, 3.0 + (k % 4) as f64, DVec3::new(a.sin() * 25.0, (k % 3) as f64 * 6.0, a.cos() * 25.0));
        let spin = DVec3::new((a * 1.3).cos(), 0.3, (a * 1.3).sin()) * (k % 5) as f64 * 1.5;
        let middle = f.middle();
        for (p, was) in f.at.iter().zip(&mut f.was) { *was -= spin.cross(*p - middle) * STEP; }
        for n in 0..(4.0 / STEP) as usize {
            f.step(&g, &Solid::default());
            if n % 8 > 0 { continue; }
            let ahead = (f.at[0] - (f.at[3] + f.at[4]) / 2.0).cross(f.at[2] - f.at[1]).normalize();
            for (hip, knee) in [(3, 9), (4, 10)] { worst = worst.max((f.at[hip] - f.at[knee]).normalize().dot(ahead)); }
        }
    }
    assert!(worst < 0.6, "a thigh {:.0} degrees behind the body", worst.asin().to_degrees());
}
