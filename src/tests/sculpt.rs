use super::*;

/// Every edge belongs to two squares that go along it in opposite ways.
pub fn closed(squares: &[[u32; 4]]) -> bool {
    let mut edges: HashMap<(u32, u32), i32> = HashMap::new();
    for q in squares {
        for k in 0..4 {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            *edges.entry((a.min(b), a.max(b))).or_default() += if a < b { 1 } else { -1 };
        }
    }
    edges.values().all(|n| *n == 0)
}

#[test]
fn a_ball_gets_a_closed_skin_that_faces_out() {
    let r = Vec3::new(0.5, 0.7, 0.4);
    let (points, squares) = skin(&|p| ball(p, r), Vec3::splat(-1.0), Vec3::splat(1.0), 0.03);
    assert!(points.len() > 1000 && closed(&squares), "{}", points.len());
    assert!(points.iter().all(|p| ((*p / r).length() - 1.0).abs() < 0.02));
    for q in &squares {
        let [a, b, c, d] = q.map(|k| points[k as usize]);
        assert!((c - a).cross(d - b).dot(a + b + c + d) >= 0.0);
    }
}

#[test]
fn shapes_melt_together_and_are_cut() {
    assert_eq!(join(0.3, 0.9, 0.1), 0.3);
    assert!(join(0.3, 0.3, 0.1) < 0.3 && join(0.3, 0.3, 0.1) > 0.25);
    assert!(cut(-0.5, -0.4, 0.1) > 0.3, "inside what is cut away");
    assert_eq!(cut(-0.1, 0.8, 0.1), -0.1);
}

#[test]
fn a_tube_knows_where_a_point_is_along_and_around_it() {
    let ring = |y: f32, w: f32| Ring { at: Vec3::Y * y, right: Vec3::X, ahead: Vec3::NEG_Z, wide: Vec3::new(w, w * 1.5, w) };
    let t = Tube::soft(&[ring(0.0, 0.2), ring(1.0, 0.3), ring(2.0, 0.2)], 8, 2.0);
    let b = t.by(Vec3::new(0.3, 1.0, 0.0));
    assert!(b.far.abs() < 0.01 && (b.ring - 8.0).abs() < 0.1 && (b.right - 1.0).abs() < 0.03, "{} {} {}", b.far, b.ring, b.right);
    assert!(t.by(Vec3::new(0.0, 1.0, -0.45)).far.abs() < 0.01, "ahead it is deeper");
    assert!(t.by(Vec3::new(0.0, 1.0, 0.45)).far > 0.1);
    assert!(t.by(Vec3::new(0.0, 3.0, 0.0)).far > 0.7);
}

#[test]
fn hills_are_soft_and_everywhere_the_same_twice() {
    for k in 0..500 {
        let p = Vec3::new(k as f32 * 0.37 - 80.0, k as f32 * 0.11, -(k as f32) * 0.23);
        assert!((0.0..=1.0).contains(&hills(p)) && hills(p) == hills(p));
        assert!((hills(p) - hills(p + Vec3::splat(0.002))).abs() < 0.02);
    }
}
