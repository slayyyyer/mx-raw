use super::*;
use crate::bike::{Bike, Setup};
use crate::config::Config;

fn state(up: f64, back: f64, bars: f64, fork: f64, shock: f64) -> State {
    let mut b = Bike::new("crf450", Setup::of(&Config::default()));
    let turn = DQuat::from_rotation_y(0.7) * DQuat::from_rotation_z(-0.5) * DQuat::from_rotation_x(0.2);
    let s = State { at: DVec3::new(100.0, 9.0, 200.0), turn, bars, fork, shock, rider: turn * DVec3::new(0.0, up, back), ..b.state() };
    b.take(&s, DVec3::ZERO, DVec3::ZERO, [0.0; 8]);
    b.state()
}

fn close(a: DVec3, b: DVec3, by: f64) {
    assert!(a.distance(b) < by, "{a} is {} from {b}", a.distance(b));
}

#[test]
fn the_wheels_are_drawn_where_they_touch_the_ground() {
    for (bars, fork, shock) in [(0.0, 0.0, 0.0), (0.4, 0.3, 0.5), (-0.7, 1.0, 1.0)] {
        let s = state(2.4, 0.5, bars, fork, shock);
        let mut b = Bike::new("crf450", Setup::of(&Config::default()));
        b.take(&s, DVec3::ZERO, DVec3::ZERO, [0.0; 8]);
        let (p, axles) = (Pose::of(&s, &Limbs::default(), 30.0, &|_, _| -9.0), b.axles());
        close(p.parts[FRONT].translation, axles[0], 1e-6);
        close(p.parts[REAR].translation, axles[1], 1e-6);
        // the ends of the swingarm and the fork hold them
        close(p.parts[ARM].transform_point3(ARM_AXLE), axles[1], 1e-6);
        close(p.parts[LOWER].transform_point3(LOWER_AXLE), axles[0], 1e-6);
    }
}

#[test]
fn hands_hold_the_grips_and_boots_stand_on_the_pegs_wherever_the_body_goes() {
    for up in [2.02, 2.3, 2.66] {
        for back in [-0.2, 0.5, 1.2] {
            for bars in [-0.5, 0.0, 0.5] {
                let p = Pose::of(&state(up, back, bars, 0.3, 0.3), &Limbs::default(), 30.0, &|_, _| -9.0);
                for (side, k) in [(-1.0, 0), (1.0, 1)] {
                    let hand = p.bones[k].transform_point3(HAND * DVec3::new(side, 1.0, 1.0));
                    // an inch short with the body right at the back and the bars turned away
                    close(hand, p.parts[UPPER].transform_point3(GRIP * DVec3::new(side, 1.0, 1.0)), 0.08);
                    let sole = p.bones[4 + k].transform_point3(SOLE * DVec3::new(side, 1.0, 1.0));
                    close(sole, p.parts[FRAME].transform_point3(PEG * DVec3::new(side, 1.0, 1.0)), 0.06);
                }
            }
        }
    }
}

#[test]
fn limbs_stay_joined_and_keep_their_shape() {
    let p = Pose::of(&state(2.02, 0.05, 0.3, 0.2, 0.2), &Limbs { out: [1.0, 0.0] }, 10.0, &|_, _| -9.0);
    for b in p.bones.iter().chain(&p.parts).chain([&p.head]) {
        assert!((b.matrix3.determinant() - 1.0).abs() < 1e-9 && (b.matrix3.transpose() * b.matrix3 - DMat3::IDENTITY).to_cols_array().iter().all(|v| v.abs() < 1e-9));
    }
    for (side, k) in [(-1.0, 0), (1.0, 1)] {
        let m = DVec3::new(side, 1.0, 1.0);
        close(p.bones[k].transform_point3(ELBOW * m), p.bones[2 + k].transform_point3(ELBOW * m), 1e-6);
        close(p.bones[4 + k].transform_point3(KNEE * m), p.bones[6 + k].transform_point3(KNEE * m), 1e-6);
        close(p.bones[2 + k].transform_point3(SHOULDER * m), p.bones[8].transform_point3(SHOULDER * m), 1e-6);
        close(p.bones[6 + k].transform_point3(HIP * m), p.bones[8].transform_point3(HIP * m), 1e-6);
    }
}

#[test]
fn elbows_point_out_and_knees_point_ahead() {
    let s = state(2.6, 0.5, 0.0, 0.3, 0.3);
    let p = Pose::of(&s, &Limbs::default(), 30.0, &|_, _| -9.0);
    let seen = |v: DVec3| s.turn.inverse() * (v - s.at);
    let (hand, elbow, shoulder) = (seen(p.bones[1].transform_point3(HAND)), seen(p.bones[1].transform_point3(ELBOW)), seen(p.bones[8].transform_point3(SHOULDER)));
    assert!(elbow.x > hand.x.max(shoulder.x), "{elbow} {hand} {shoulder}");
    let (hip, knee, sole) = (seen(p.bones[8].transform_point3(HIP)), seen(p.bones[5].transform_point3(KNEE)), seen(p.bones[5].transform_point3(SOLE)));
    assert!(knee.z < (hip.z + sole.z) / 2.0 - 0.2, "{hip} {knee} {sole}");
}

#[test]
fn a_foot_goes_out_beside_the_front_wheel_and_not_into_the_ground() {
    let s = state(2.02, 0.05, 0.2, 0.2, 0.2);
    let seen = |p: &Pose, k: usize, side: f64| s.turn.inverse() * (p.bones[4 + k].transform_point3(SOLE * DVec3::new(side, 1.0, 1.0)) - s.at);
    let (on, out) = (Pose::of(&s, &Limbs::default(), 30.0, &|_, _| -9.0), Pose::of(&s, &Limbs { out: [0.0, 1.0] }, 30.0, &|_, _| -9.0));
    assert!(seen(&out, 1, 1.0).z < seen(&on, 1, 1.0).z - 0.9 && seen(&out, 1, 1.0).x > seen(&on, 1, 1.0).x + 0.2);
    close(seen(&out, 0, -1.0), seen(&on, 0, -1.0), 1e-6);
    let low = Pose::of(&s, &Limbs { out: [0.0, 1.0] }, 30.0, &|_, _| 8.8);
    assert!(low.bones[5].transform_point3(SOLE).y > 8.79);
}

#[test]
fn limbs_take_a_moment_to_move() {
    let mut l = Limbs::default();
    l.step(Some(-1.0), 0.05);
    assert!(l.out[0] > 0.1 && l.out[0] < 0.9 && l.out[1] == 0.0);
    (0..20).for_each(|_| l.step(Some(-1.0), 0.05));
    assert_eq!(l.out, [1.0, 0.0]);
    (0..20).for_each(|_| l.step(None, 0.05));
    assert_eq!(l.out, [0.0, 0.0]);
}

#[test]
fn a_figure_can_be_taken_apart_into_its_joints_and_put_together_again() {
    let s = state(2.5, 0.6, 0.3, 0.2, 0.2);
    let p = Pose::of(&s, &Limbs { out: [0.6, 0.0] }, 20.0, &|_, _| -9.0);
    let all = p.joints();
    let mut q = Pose::of(&state(2.02, 0.0, -0.3, 0.0, 0.0), &Limbs::default(), 0.0, &|_, _| -9.0);
    q.hang(&all);
    for (a, b) in q.joints().iter().zip(&all) {
        close(*a, *b, 1e-6);
    }
    for b in q.bones.iter().chain([&q.head]) {
        assert!((b.matrix3.determinant() - 1.0).abs() < 1e-9 && (b.matrix3.transpose() * b.matrix3 - DMat3::IDENTITY).to_cols_array().iter().all(|v| v.abs() < 1e-9));
    }
    // and it faces the same way
    assert!((q.bones[8].matrix3 * DVec3::NEG_Z).dot(p.bones[8].matrix3 * DVec3::NEG_Z) > 0.99);
    assert!((q.bones[5].matrix3 * DVec3::NEG_Z).dot(p.bones[5].matrix3 * DVec3::NEG_Z) > 0.99);
}
