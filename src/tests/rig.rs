use super::*;
use crate::bike::{Bike, Setup};
use crate::config::Config;
use crate::demo::State;
use crate::pose::{Limbs, FRAME, GRIP, PEG, UPPER};

fn state(up: f64, back: f64, bars: f64) -> State {
    let turn = DQuat::from_rotation_y(0.7) * DQuat::from_rotation_z(-0.5) * DQuat::from_rotation_x(0.2);
    State { at: DVec3::new(100.0, 9.0, 200.0), turn, bars, fork: 0.3, shock: 0.3, rider: turn * DVec3::new(0.0, up, back), ..Bike::new("crf450", Setup::of(&Config::default())).state() }
}

fn pose(s: &State, out: [f64; 2]) -> Pose {
    let mut l = Limbs::default();
    l.out = out;
    Pose::of(s, &l, 30.0, &|_, _| -9.0)
}

fn side(p: DVec3, k: usize) -> DVec3 {
    p * DVec3::new([-1.0, 1.0][k], 1.0, 1.0)
}

#[test]
fn hands_stay_round_the_grips_and_boots_on_the_pegs() {
    for who in [Who::Man, Who::Woman] {
        for (up, back, bars) in [(2.02, -0.2, 0.5), (2.02, 0.4, 0.0), (2.35, 0.5, 0.0), (2.66, 1.2, 0.0), (2.3, 1.2, -0.5), (2.66, 0.0, 0.3)] {
            let p = pose(&state(up, back, bars), [0.0; 2]);
            let j = joints(&p, who);
            for k in 0..2 {
                let held = j[HAND + k].transform_point3(DVec3::Y * PALM);
                let grip = p.parts[UPPER].transform_point3(side(GRIP, k));
                assert!(held.distance(grip) < 0.1, "up {up} back {back} bars {bars}: a hand is {:.2} off", held.distance(grip));
                let sole = j[FOOT + k].transform_point3(-ANKLE);
                let peg = p.parts[FRAME].transform_point3(side(PEG, k));
                assert!(sole.distance(peg) < 0.08, "up {up} back {back}: a boot is {:.2} off", sole.distance(peg));
            }
        }
    }
}

#[test]
fn every_bone_keeps_its_shape_and_its_joint() {
    for who in [Who::Man, Who::Woman] {
        let s = state(2.02, 0.1, 0.3);
        let mut fallen = pose(&s, [0.0; 2]);
        let mut all = fallen.joints();
        (all[7], all[11]) = (all[7] + DVec3::new(0.5, 0.6, 0.4), all[11] + DVec3::new(-0.4, 0.5, 0.9));
        fallen.hang(&all);
        for p in [pose(&s, [1.0, 0.0]), pose(&state(2.66, 1.2, 0.0), [0.0; 2]), fallen] {
            let j = joints(&p, who);
            for b in &j {
                assert!((b.matrix3.determinant() - 1.0).abs() < 1e-9 && (b.matrix3.transpose() * b.matrix3 - glam::DMat3::IDENTITY).to_cols_array().iter().all(|v| v.abs() < 1e-9));
            }
            for k in 0..2 {
                for (a, b, long) in [(ARM, FOREARM, UPPER_ARM), (FOREARM, HAND, LOWER_ARM), (THIGH, SHIN, UPPER_LEG), (SHIN, FOOT, LOWER_LEG)] {
                    let end = j[a + k].transform_point3(DVec3::Y * long);
                    assert!(end.distance(j[b + k].translation) < 1e-6, "bone {a}, side {k}: {:.3} apart", end.distance(j[b + k].translation));
                }
            }
        }
    }
}

#[test]
fn at_rest_nothing_is_moved() {
    for who in [Who::Man, Who::Woman] {
        for b in moves(&rest_pose(), who) {
            assert!(b.translation.length() < 1e-9 && b.matrix3.abs_diff_eq(glam::DMat3::IDENTITY, 1e-9));
        }
    }
}

#[test]
fn the_back_is_round_and_not_a_plank() {
    for who in [Who::Man, Who::Woman] {
        for (up, back) in [(2.02, 0.2), (2.35, 0.5), (2.66, 0.8)] {
            let j = joints(&pose(&state(up, back, 0.0), [0.0; 2]), who);
            let bends = j[HIPS].matrix3.y_axis.angle_between(j[CHEST].matrix3.y_axis).to_degrees();
            assert!((15.0..60.0).contains(&bends), "{bends:.0} degrees at {up} {back}");
            assert!(j[WAIST].matrix3.y_axis.angle_between(j[HIPS].matrix3.y_axis) < j[CHEST].matrix3.y_axis.angle_between(j[HIPS].matrix3.y_axis));
        }
    }
}

#[test]
fn sitting_down_does_not_sink_into_the_seat() {
    for who in [Who::Man, Who::Woman] {
        for back in [-0.2, 0.1, 0.4, 0.8] {
            let s = state(2.02, back, 0.0);
            let hips = s.turn.inverse() * (joints(&pose(&s, [0.0; 2]), who)[HIPS].translation - s.at);
            assert!(hips.y > SEAT - 0.02 && hips.y < SEAT + 0.3, "{:.2} high at {back}", hips.y);
        }
    }
}

#[test]
fn boots_are_level_on_the_pegs_and_follow_the_leg_when_off() {
    for who in [Who::Man, Who::Woman] {
        let s = state(2.3, 0.4, 0.0);
        let on = joints(&pose(&s, [0.0; 2]), who);
        let bike = DMat3::from_quat(s.turn);
        assert!(on[FOOT].matrix3.y_axis.angle_between(bike.y_axis).to_degrees() < 15.0);
        let out = joints(&pose(&s, [0.0, 1.0]), who);
        let (toes, up) = (-(s.turn.inverse() * out[FOOT + 1].matrix3.z_axis), s.turn.inverse() * out[SHIN + 1].matrix3.y_axis);
        assert!(toes.z < -0.5, "toes ahead: {toes}");
        assert!((60.0..120.0).contains(&toes.angle_between(-up).to_degrees()), "an ankle does not break");
    }
}

#[test]
fn it_never_jumps_from_one_moment_to_the_next() {
    for who in [Who::Man, Who::Woman] {
        // a hand comes off a grip and a boot off its peg, and the body goes all the way back
        let at = |x: f64| {
            let s = state(2.02 + 0.6 * x, 1.2 * x, 0.6 * x - 0.3);
            let mut p = pose(&s, [0.0, 0.0]);
            let mut j = p.joints();
            (j[8], j[12]) = (j[8] + s.turn * DVec3::new(0.2, 0.7, 0.5) * x, j[12] + s.turn * DVec3::new(0.5, -0.2, 0.8) * x);
            p.hang(&j);
            joints(&p, who)
        };
        for k in 0..400 {
            let (a, b) = (at(k as f64 / 400.0), at((k + 1) as f64 / 400.0));
            for (n, (a, b)) in a.iter().zip(&b).enumerate() {
                assert!(a.translation.distance(b.translation) < 0.03, "bone {n} at step {k} goes {:.3}", a.translation.distance(b.translation));
                let turns = DQuat::from_mat3(&a.matrix3).angle_between(DQuat::from_mat3(&b.matrix3)).to_degrees();
                assert!(turns < 4.0, "bone {n} at step {k} turns {turns:.1}");
            }
        }
    }
}
