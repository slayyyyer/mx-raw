use super::*;
use crate::sculpt::{rod, skin};

/// A sleeve round an arm along x, from end to end, and its triangles.
fn sleeve() -> (Vec<Vec3>, Vec<u32>) {
    let (at, squares) = skin(&|p: Vec3| rod(p, Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0), 0.2, 0.2), Vec3::splat(-0.8), Vec3::splat(0.8), 0.03);
    (at, squares.iter().flat_map(|&[a, b, c, d]| [a, b, c, a, c, d]).collect())
}

fn arm(p: Vec3) -> f32 {
    rod(p, Vec3::new(-0.5, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0), 0.15, 0.15)
}

fn worn(ease: f32) -> (Vec<Vec3>, Vec<bool>, Vec<Vec3>) {
    let (at, index) = sleeve();
    let fixed: Vec<bool> = at.iter().map(|p| p.x.abs() > 0.5).collect();
    let long = |a: usize, b: usize| { let d = at[a] - at[b]; Vec3::new(d.x * ease, d.y, d.z).length() };
    let x = drape(&Sheet { at: &at, index: &index, fixed: &fixed }, &long, &arm, Vec3::new(0.0, -0.0005, 0.0), 0.003, 200);
    (at, fixed, x)
}

/// How much of it faces along the arm, as only the sides of folds do.
fn folded(x: &[Vec3]) -> f32 {
    let out = faces(x, &sleeve().1);
    let some: Vec<f32> = x.iter().zip(&out).filter(|(p, _)| p.x.abs() < 0.3).map(|(_, n)| n.x.abs()).collect();
    some.iter().sum::<f32>() / some.len() as f32
}

#[test]
fn cloth_stays_outside_of_the_body_and_where_it_is_sewn_on() {
    let (at, fixed, x) = worn(1.1);
    for ((a, f), x) in at.iter().zip(&fixed).zip(&x) {
        assert!(x.is_finite() && arm(*x) > -0.01, "{x} is {} deep", arm(*x));
        if *f { assert_eq!(a, x); }
        assert!(a.distance(*x) < 0.25, "{a} went to {x}");
    }
}

#[test]
fn a_sleeve_that_is_too_long_folds_and_one_that_fits_does_not() {
    let (fits, long) = (folded(&worn(1.0).2), folded(&worn(1.15).2));
    assert!(long > fits * 2.0 && long > 0.1, "fits {fits:.3}, too long {long:.3}");
}

#[test]
fn it_hangs_down() {
    let (_, _, x) = worn(1.0);
    let far = |up: f32| x.iter().filter(|p| p.x.abs() < 0.3 && p.y * up > 0.1).map(|p| arm(*p)).sum::<f32>() / x.iter().filter(|p| p.x.abs() < 0.3 && p.y * up > 0.1).count() as f32;
    assert!(far(-1.0) > far(1.0) + 0.01, "below {:.3}, above {:.3}", far(-1.0), far(1.0));
}
