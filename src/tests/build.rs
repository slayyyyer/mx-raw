use super::*;

/// How much room it takes, if every edge has a face on both sides.
fn room(b: &Build) -> f32 {
    let mut edges: HashMap<[[i32; 3]; 2], i32> = HashMap::new();
    let key = |k: u32| (b.points[k as usize].at * 10000.0).round().as_ivec3().to_array();
    for t in b.index.chunks_exact(3) {
        for k in 0..3 {
            let (a, c) = (key(t[k]), key(t[(k + 1) % 3]));
            *edges.entry([a.min(c), a.max(c)]).or_default() += if a < c { 1 } else { -1 };
        }
    }
    assert!(edges.values().all(|n| *n == 0), "{} open edges", edges.values().filter(|n| **n != 0).count());
    b.index.chunks_exact(3).map(|t| { let p = [0, 1, 2].map(|k| b.points[t[k] as usize].at); p[0].dot(p[1].cross(p[2])) / 6.0 }).sum()
}

fn one(f: impl Fn(&mut Build)) -> Build {
    let mut b = Build::default();
    f(&mut b);
    b
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < b.abs() * 0.04
}

#[test]
fn every_part_is_closed_and_as_big_as_it_should_be() {
    use std::f32::consts::PI;
    let on = place(Vec3::new(3.0, 1.0, -2.0), Vec3::new(0.2, 1.0, 0.5), Vec3::Z);
    let v = room(&one(|b| b.turned(1, on, &[[0.0, 0.5], [2.0, 0.5]], 64)));
    assert!(near(v, PI * 0.5), "a drum {v}");
    let v = room(&one(|b| b.turned(1, on, &[[0.0, 0.5], [2.0, 0.5], [2.0, 0.4], [0.0, 0.4], [0.0, 0.5]], 64)));
    assert!(near(v, PI * 2.0 * 0.09), "a pipe {v}");
    let v = room(&one(|b| b.brick(1, on, Vec3::new(1.0, 0.5, 0.25), 0.001)));
    assert!(near(v, 1.0), "a brick {v}");
    let v = room(&one(|b| b.washer(1, on, 90, &|_| 1.0, &|_| 0.5, 0.05, None)));
    assert!(near(v, PI * 0.075), "a washer {v}");
    let v = room(&one(|b| b.pipe(1, &[[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 2.0]], 0.1, 8, 24)));
    assert!((0.07..0.09).contains(&v), "a bent tube {v}");
    let net: Vec<Vec<Vec3>> = (0..4).map(|i| (0..3).map(|j| Vec3::new(i as f32, 0.0, j as f32)).collect()).collect();
    let v = room(&one(|b| b.pressed(1, &net, (6, 6), 0.1, None)));
    assert!((0.5..0.6).contains(&v), "a sheet {v}");
}

#[test]
fn the_left_side_is_the_mirror_of_the_right() {
    let b = one(|b| b.both(|b| b.brick(2, place(Vec3::X * 2.0, Vec3::Y, Vec3::Z), Vec3::splat(0.5), 0.05)));
    let whole = room(&b);
    assert!(near(whole, 2.0), "{whole}: both face outward");
    let middle: Vec3 = b.points.iter().map(|p| p.at).sum::<Vec3>() / b.points.len() as f32;
    assert!(middle.length() < 1e-3);
}

#[test]
fn an_edge_is_sharp_and_a_drum_is_round() {
    let b = one(|b| b.turned(0, place(Vec3::ZERO, Vec3::Y, Vec3::Z), &[[0.0, 1.0], [1.0, 1.0]], 32));
    for p in &b.points {
        let flat = Vec3::new(p.at.x, 0.0, p.at.z).normalize_or_zero();
        assert!(p.out.y.abs() > 0.99 || p.out.dot(flat) > 0.99, "{} faces {}", p.at, p.out);
    }
}

#[test]
fn what_is_covered_is_dark() {
    let floor = [[Vec3::new(-9.0, 0.5, -9.0), Vec3::new(9.0, 0.5, -9.0), Vec3::new(0.0, 0.5, 18.0)]];
    let s = Shade::new(floor.to_vec());
    let open = s.open(&[(Vec3::ZERO, Vec3::Y), (Vec3::Y, Vec3::Y)], 1.6);
    assert!(open[0] < 0.2 && open[1] > 0.99, "{open:?}");
    assert!(Shade::new(vec![]).open(&[(Vec3::ZERO, Vec3::Y)], 1.6)[0] > 0.99);
}

#[test]
fn small_things_are_known_as_such() {
    let mut b = Build::default();
    let ball = [[-0.1, 0.05], [0.0, 0.1], [0.1, 0.05]];
    b.turned(1, Affine3A::IDENTITY, &ball, 8);
    let big = b.index.len();
    b.little(|b| b.turned(1, Affine3A::IDENTITY, &ball, 8));
    let both = b.index.len();
    b.turned(1, Affine3A::IDENTITY, &ball, 8);
    assert_eq!(b.smalls, vec![big..both]);
}

#[test]
fn a_ray_finds_the_near_side_and_not_what_was_made_before() {
    let mut b = Build::default();
    b.brick(1, Affine3A::from_translation(Vec3::X), Vec3::splat(0.1), 0.01);
    let first = b.index.len();
    b.left = true; // what is made is mirrored, and asked for as if it were not
    b.brick(1, Affine3A::from_translation(Vec3::X * 0.5), Vec3::splat(0.1), 0.01);
    let at = b.cast(first, Vec3::X * 3.0, -Vec3::X).unwrap();
    assert!((at.x - 0.6).abs() < 1e-3, "{at}");
    assert!(b.cast(first, Vec3::new(3.0, 1.0, 0.0), -Vec3::X).is_none());
}
