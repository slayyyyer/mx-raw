use super::*;
use crate::pose::ARM_AXLE;

fn part(k: usize) -> &'static Part {
    machine().iter().find(|p| p.part == k).unwrap()
}

/// The closest any point near the middle comes to an axle, up and back.
fn closest(p: &Part, y: f32, z: f32, wide: f32) -> (f32, Vec3) {
    p.points.iter().filter(|q| q.at.x.abs() < wide).map(|q| ((q.at.y - y).hypot(q.at.z - z), q.at)).min_by(|a, b| a.0.total_cmp(&b.0)).unwrap()
}

#[test]
fn every_part_that_moves_is_there_and_sound() {
    assert_eq!(machine().iter().map(|p| p.part).collect::<Vec<_>>(), [FRAME, UPPER, LOWER, ARM, FRONT, REAR]);
    let all: usize = machine().iter().map(|p| p.index.len() / 3).sum();
    assert!((60_000..260_000).contains(&all), "{all} triangles");
    for p in machine() {
        assert!(p.index.iter().all(|k| (*k as usize) < p.points.len()));
        for q in &p.points {
            assert!(q.at.is_finite() && (q.out.length() - 1.0).abs() < 1e-3 && (0.0..=1.0).contains(&q.open), "part {} at {}", p.part, q.at);
            assert!((q.panels[3] as usize) < STUFFS && q.panels[3].fract() == 0.0);
        }
    }
}

#[test]
fn the_wheels_are_as_large_as_those_that_roll() {
    for (k, r) in [(FRONT, WHEELS[0]), (REAR, WHEELS[1])] {
        let far = part(k).points.iter().map(|q| q.at.y.hypot(q.at.z)).fold(0.0, f32::max);
        assert!((far - r).abs() < 0.012, "{far} of {r}");
    }
}

#[test]
fn no_wheel_touches_the_bike_however_far_it_is_pushed_in() {
    // the front wheel all the way up its fork
    let (y, z) = (-0.897, -0.457);
    let (d, at) = closest(part(UPPER), y, z, 0.17);
    assert!(d > WHEELS[0] + 0.005, "the front fender: {d} at {at}");
    let up = Vec3::new(0.0, 0.977, -1.522);
    let (d, at) = closest(part(FRAME), up.y + y, up.z + z, 0.17);
    assert!(d > WHEELS[0] + 0.005, "the frame ahead: {d} at {at}");
    // and the rear one all the way through
    for k in 0..=12 {
        let a = (-21.5f32 + (12.536 + 21.5) * k as f32 / 12.0).to_radians();
        let (d, at) = closest(part(FRAME), -0.245 + LONG as f32 * a.sin(), 0.545 + LONG as f32 * a.cos(), 0.21);
        assert!(d > WHEELS[1] + 0.005, "the frame behind at {} degrees: {d} at {at}", a.to_degrees());
    }
    let axle = ARM_AXLE.as_vec3();
    let steel = part(ARM).points.iter().filter(|q| (q.at - axle).length() > 0.5 && (q.at.y - axle.y).hypot(q.at.z - axle.z) < WHEELS[1]).map(|q| q.at.x.abs()).fold(9.0, f32::min);
    let tyre = part(REAR).points.iter().filter(|q| q.at.y.hypot(q.at.z) > 0.8).map(|q| q.at.x.abs()).fold(0.0, f32::max);
    assert!(steel > tyre, "chain and arm at {steel}, the tyre to {tyre}");
}

#[test]
fn light_reaches_the_spokes() {
    // their ends are in the hub and in the rim, so what is between those has to have points of its own
    for k in [FRONT, REAR] {
        let free: Vec<f32> = part(k).points.iter().filter(|q| q.panels[3] as u8 == CAST && (0.25..0.7).contains(&q.at.y.hypot(q.at.z))).map(|q| q.open).collect();
        assert!(free.len() > 300 && free.iter().sum::<f32>() / free.len() as f32 > 0.35, "{} of {:?}", free.len(), free.iter().take(4).collect::<Vec<_>>());
    }
}

#[test]
fn hands_and_feet_find_what_they_hold() {
    let grip = GRIP.as_vec3();
    for side in [1.0, -1.0] {
        let far: Vec<f32> = part(UPPER).points.iter().filter(|q| q.panels[3] as u8 == RUBBER && (q.at.x * side - grip.x).abs() < 0.05).map(|q| ((q.at - grip * Vec3::new(side, 1.0, 1.0)) * Vec3::new(0.0, 1.0, 1.0)).length()).filter(|d| *d < 0.2).collect();
        assert!(!far.is_empty() && far.iter().all(|d| (0.03..0.075).contains(d)), "{far:?}");
        let peg = PEG.as_vec3();
        let top = part(FRAME).points.iter().filter(|q| q.panels[3] as u8 == STEEL && (q.at.x * side - peg.x).abs() < 0.12 && (q.at.z - peg.z).abs() < 0.08).map(|q| q.at.y).fold(-9.0, f32::max);
        assert!((top - peg.y).abs() < 0.03, "{top} of {}", peg.y);
    }
    let seat = part(FRAME).points.iter().filter(|q| q.panels[3] as u8 == SEAT && q.at.x.abs() < 0.05 && (q.at.z - 0.6).abs() < 0.4).map(|q| q.at.y).fold(0.0, f32::max);
    assert!((1.2..1.36).contains(&seat), "{seat}");
}

#[test]
fn letters_read_right_from_either_side() {
    // on the left of the bike what is ahead is to the left, on the right it is the other way round
    for side in [1.0f32, -1.0] {
        let on: Vec<&Point> = part(FRAME).points.iter().filter(|q| q.face > 0.0 && q.at.x * side > 0.0).collect();
        let mean = |f: &dyn Fn(&Point) -> f32| on.iter().map(|q| f(q)).sum::<f32>() / on.len() as f32;
        let (z, u) = (mean(&|q| q.at.z), mean(&|q| q.print[0]));
        let slope = on.iter().map(|q| (q.at.z - z) * (q.print[0] - u)).sum::<f32>();
        assert!(slope * -side > 0.0, "on side {side}");
    }
}
