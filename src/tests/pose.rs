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
    let p = Pose::of(&state(2.02, 0.05, 0.3, 0.2, 0.2), &Limbs { out: [1.0, 0.0], ..Default::default() }, 10.0, &|_, _| -9.0);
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
fn in_a_whip_the_bike_swings_under_the_rider() {
    // they lay down with it as if screwed to the seat
    for side in [-1.0, 1.0] {
        let mut s = state(2.02, 0.3, 0.0, 0.0, 0.0);
        s.turn = DQuat::from_rotation_y(-side * 1.0) * DQuat::from_rotation_z(-side * 1.2);
        s.rider = s.turn * DVec3::new(0.0, 2.02, 0.3);
        let mut l = Limbs::default();
        for _ in 0..192 {
            s.at += DVec3::new(0.0, 0.0, -55.0) / 128.0;
            l.step(Some(&s), None, 1.0 / 128.0);
        }
        let p = Pose::of(&s, &l, 55.0, &|_, _| -9.0);
        let back = s.turn.inverse() * (p.bones[8].matrix3 * DVec3::X);
        let hips = (s.turn.inverse() * (p.bones[8].transform_point3(DVec3::new(0.0, HIP.y, 0.0)) - s.at)).x * -side;
        let stays = (back.y * side).asin().to_degrees();
        assert!((32.0..55.0).contains(&stays), "the shoulders stay {stays:.0} degrees more upright than the bike");
        // on film they hang a little to the lower side as long as the arms are stretched
        assert!((-0.5..0.3).contains(&hips), "the hips are {hips:.2} feet off the seat, on the upper side");
    }
}

#[test]
fn the_rider_hangs_back_on_the_way_into_a_whip_and_stands_over_the_bars_on_the_way_out() {
    // on film the arms are stretched and the hips low and back while the front is up, and the rider stands tall over the bars
    // while it dives. Here they hugged the tank all the way
    for side in [-1.0, 1.0] {
        let held = |nose: f64, falls: f64| {
            let mut s = state(2.02, 0.3, 0.0, 0.0, 0.0);
            s.turn = DQuat::from_rotation_y(-side * 0.8) * DQuat::from_rotation_x(nose) * DQuat::from_rotation_z(-side * 1.0);
            let mut l = Limbs::default();
            for _ in 0..192 {
                s.at += DVec3::new(0.0, falls, -50.0) / 128.0;
                s.rider = s.turn * DVec3::new(0.0, 2.02, 0.3); // from the bike, which it is given with
                l.step(Some(&s), None, 1.0 / 128.0);
            }
            let p = Pose::of(&s, &l, 50.0, &|_, _| -9.0);
            let j = p.joints();
            let arms = (0..2).map(|k| j[1 + k].distance(j[7 + k])).sum::<f64>() / 2.0 / (SHOULDER.distance(ELBOW) + ELBOW.distance(HAND));
            let bars = (p.parts[UPPER].transform_point3(GRIP) + p.parts[UPPER].transform_point3(GRIP * DVec3::new(-1.0, 1.0, 1.0))) / 2.0;
            let ahead = (p.head.translation - bars).dot((s.turn * DVec3::NEG_Z * DVec3::new(1.0, 0.0, 1.0)).normalize());
            let high = ((j[1] + j[2]) / 2.0 - bars).dot(s.turn * DVec3::Y);
            (arms, (s.turn.inverse() * (p.bones[8].transform_point3(DVec3::new(0.0, HIP.y, 0.0)) - s.at)), ahead, high)
        };
        let ((far, low, _, high), (near, tall, ahead, _)) = (held(0.75, 12.0), held(-0.6, -8.0));
        // the bike is pushed away: the shoulders are above the bars, where they were beside them with the back bent flat
        assert!(high > 0.15, "the shoulders are {high:.2} feet above the bars");
        assert!(far > 0.78 && near > 0.75, "the arms are stretched to {far:.2} of their length, and {near:.2} on the way out");
        assert!(ahead < 0.5, "over the bars, and not {ahead:.2} feet ahead of them");
        assert!(low.y < tall.y - 0.3, "the hips are at {low:.2} and then at {tall:.2}");
    }
}

#[test]
fn no_elbow_goes_through_the_helmet_in_a_whip() {
    // on the way back the upper arm went right over it
    for side in [-1.0, 1.0] {
        let (mut s, mut l) = (state(2.1, 0.4, 0.0, 0.0, 0.0), Limbs::default());
        let (mut least, mut when) = (f64::MAX, 0.0);
        for k in 0..320 {
            let t = k as f64 / 128.0;
            let over = (t / 2.2).min(1.0) * PI;
            s.turn = DQuat::from_rotation_y(-side * 1.4 * over.sin()) * DQuat::from_rotation_z(-side * 1.5 * over.sin());
            s.at += DVec3::new(0.0, 0.0, -55.0) / 128.0;
            s.rider = s.turn * DVec3::new(0.0, 2.1, 0.4);
            l.step(Some(&s), None, 1.0 / 128.0);
            let p = Pose::of(&s, &l, 55.0, &|_, _| -9.0);
            let (j, middle) = (p.joints(), p.head.transform_point3(CROWN * 0.5));
            for e in [j[5], j[6]] {
                if e.distance(middle) < least { (least, when) = (e.distance(middle), t); }
            }
        }
        assert!(least > 0.95, "after {when:.1} seconds an elbow is {least:.2} feet from the middle of the head");
    }
}

#[test]
fn the_outer_elbow_is_out_in_a_corner_and_not_in_the_sky() {
    // it pointed straight at the sky, a foot above the shoulder, in every corner
    for side in [-1.0, 1.0] {
        for lean in [0.6, 0.8, 1.0] {
            for round in [0.0, 1.0] {
                let mut s = state(2.05, 0.1, 0.0, 0.2, 0.2);
                s.turn = DQuat::from_rotation_z(side * lean);
                s.rider = s.turn * DVec3::new(0.0, 2.05, 0.1);
                let l = Limbs { round: (0.0, side * round), ..Limbs::default() };
                let p = Pose::of(&s, &l, 35.0, &|_, _| -9.0);
                let (j, k) = (p.joints(), if side > 0.0 { 1 } else { 0 }); // leaning to the left it is the right one
                let up = j[5 + k].y - j[1 + k].y;
                assert!((-0.35..0.6).contains(&up), "leaning {lean}, the outer elbow is {up:.2} feet over the shoulder");
            }
        }
    }
}

#[test]
fn in_a_whip_the_rider_looks_where_it_goes() {
    // the head was fixed to the bike, and stared at the ground beside the track while that lay flat across it
    for side in [-1.0, 1.0] {
        let mut s = state(2.02, 0.3, 0.0, 0.0, 0.0);
        s.turn = DQuat::from_rotation_y(-side * 1.2) * DQuat::from_rotation_z(-side * 1.3);
        let mut l = Limbs::default();
        for _ in 0..128 {
            s.at += DVec3::new(0.0, 0.0, -55.0) / 128.0;
            s.rider += DVec3::new(0.0, 0.0, -55.0) / 128.0;
            l.step(Some(&s), None, 1.0 / 128.0);
        }
        let sees = |l: &Limbs| (Pose::of(&s, l, 55.0, &|_, _| -9.0).head.matrix3 * DVec3::NEG_Z).angle_between(DVec3::NEG_Z).to_degrees();
        let (stiff, turned) = (sees(&Limbs::default()), sees(&l));
        assert!(turned < 45.0 && turned < stiff - 20.0, "it looks {turned:.0} degrees off the way it goes, and {stiff:.0} with a stiff neck");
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
    let (on, out) = (Pose::of(&s, &Limbs::default(), 30.0, &|_, _| -9.0), Pose::of(&s, &Limbs { out: [0.0, 1.0], ..Default::default() }, 30.0, &|_, _| -9.0));
    assert!(seen(&out, 1, 1.0).z < seen(&on, 1, 1.0).z - 0.9 && seen(&out, 1, 1.0).x > seen(&on, 1, 1.0).x + 0.2);
    close(seen(&out, 0, -1.0), seen(&on, 0, -1.0), 1e-6);
    let low = Pose::of(&s, &Limbs { out: [0.0, 1.0], ..Default::default() }, 30.0, &|_, _| 8.8);
    assert!(low.bones[5].transform_point3(SOLE).y > 8.79);
}

#[test]
fn limbs_take_a_moment_to_move() {
    let mut l = Limbs::default();
    l.step(None, Some(-1.0), 0.05);
    assert!(l.out[0] > 0.1 && l.out[0] < 0.9 && l.out[1] == 0.0);
    (0..20).for_each(|_| l.step(None, Some(-1.0), 0.05));
    assert_eq!(l.out, [1.0, 0.0]);
    (0..20).for_each(|_| l.step(None, None, 0.05));
    assert_eq!(l.out, [0.0, 0.0]);
}

#[test]
fn a_figure_can_be_taken_apart_into_its_joints_and_put_together_again() {
    let s = state(2.5, 0.6, 0.3, 0.2, 0.2);
    let p = Pose::of(&s, &Limbs { out: [0.6, 0.0], ..Default::default() }, 20.0, &|_, _| -9.0);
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

/// A rider on a bike that stands level, leans or moves as `turn` says at each moment, and what is seen at the end.
fn ridden(seconds: f64, turn: impl Fn(f64) -> DQuat, up: impl Fn(f64) -> f64) -> (State, Limbs) {
    let (mut l, mut s) = (Limbs::default(), state(2.4, 0.5, 0.0, 0.2, 0.2));
    for k in 0..=(seconds * 128.0) as usize {
        let t = k as f64 / 128.0;
        s.turn = turn(t);
        s.rider = s.turn * DVec3::new(0.0, up(t), 0.5);
        l.step(Some(&s), None, 1.0 / 128.0);
    }
    (s, l)
}

fn back(s: &State, l: &Limbs) -> DMat3 {
    Pose::of(s, l, 30.0, &|_, _| -9.0).bones[8].matrix3
}

/// How far over the back is, to the right.
fn over(m: DMat3) -> f64 {
    f64::atan2(-m.x_axis.y, DVec3::new(m.y_axis.x, m.y_axis.y, m.y_axis.z).cross(m.x_axis).length() * (1.0 - m.x_axis.y * m.x_axis.y).sqrt())
}

#[test]
fn a_bike_moves_about_under_its_rider() {
    // thrown 0.5 over in a tenth of a second
    let (s, l) = ridden(0.1, |t| DQuat::from_rotation_z(5.0 * t), |_| 2.4);
    let stiff = over(back(&s, &Limbs::default()));
    let loose = over(back(&s, &l));
    assert!(loose.abs() < stiff.abs() - 0.2, "the back is {loose:.2} over, as good as the bike with {stiff:.2}");
}

#[test]
fn the_back_stays_more_upright_than_a_leaning_bike() {
    for lean in [-0.7, 0.7] {
        let (s, l) = ridden(3.0, |_| DQuat::from_rotation_z(lean), |_| 2.4);
        let (stiff, loose) = (over(back(&s, &Limbs::default())), over(back(&s, &l)));
        assert!(loose * stiff > 0.0 && loose.abs() < stiff.abs() - 0.15 && loose.abs() > stiff.abs() - 0.4, "{loose:.2} of {stiff:.2}");
    }
}

#[test]
fn a_landing_bends_the_back_and_it_comes_up_again() {
    let bow = |l: &Limbs, s: &State| -back(s, l).y_axis.z;
    let sinks = |t: f64| 2.7 - 5.0 * t.clamp(0.0, 0.12);
    let (s, l) = ridden(0.14, |_| DQuat::IDENTITY, sinks);
    let (r, m) = ridden(3.0, |_| DQuat::IDENTITY, |_| sinks(1.0));
    assert!(bow(&l, &s) > bow(&m, &r) + 0.08, "{} {}", bow(&l, &s), bow(&m, &r));
    let (r, n) = ridden(3.5, |_| DQuat::IDENTITY, |_| sinks(1.0));
    assert!((bow(&n, &r) - bow(&m, &r)).abs() < 1e-3, "it goes on swinging");
}

#[test]
fn hands_and_boots_hold_on_however_the_back_bends() {
    for sway in [DVec3::new(-0.6, 0.5, 0.5), DVec3::new(0.6, -0.5, 0.5), DVec3::new(0.6, 0.5, -0.5), DVec3::new(-0.6, 0.0, -0.5)] {
        for (up, back, bars) in [(2.02, -0.2, 0.5), (2.66, 1.2, 0.0), (2.3, 1.2, -0.5), (2.66, 0.0, 0.3)] {
            let p = Pose::of(&state(up, back, bars, 0.3, 0.3), &Limbs { sway, ..Default::default() }, 30.0, &|_, _| -9.0);
            for (side, k) in [(-1.0, 0), (1.0, 1)] {
                let m = DVec3::new(side, 1.0, 1.0);
                close(p.bones[k].transform_point3(HAND * m), p.parts[UPPER].transform_point3(GRIP * m), 0.09);
                close(p.bones[4 + k].transform_point3(SOLE * m), p.parts[FRAME].transform_point3(PEG * m), 0.07);
            }
        }
    }
}

#[test]
fn a_bike_put_somewhere_else_does_not_throw_its_rider_about() {
    let (mut s, mut l) = ridden(3.0, |_| DQuat::IDENTITY, |_| 2.4);
    let before = l.sway;
    (s.at, s.turn) = (s.at + DVec3::X * 300.0, DQuat::from_rotation_y(2.0));
    s.rider = s.turn * DVec3::new(0.0, 2.4, 0.5);
    l.step(Some(&s), None, 1.0 / 128.0);
    assert!(l.sway.distance(before) < 0.02, "{} {}", l.sway, before);
}

#[test]
fn the_back_does_not_snap_when_an_arm_is_at_full_stretch() {
    // the body goes back and the bars turn away, a little at a time
    let limbs = Limbs { sway: DVec3::new(-0.3, 0.1, 0.1), ..Default::default() };
    let at = |k: i32| { let x = k as f64 / 1000.0; let s = state(2.3 + 0.36 * x, 1.4 * x, -0.6 * x, 0.3, 0.3); (s.turn.inverse() * DQuat::from_mat3(&back(&s, &limbs))).normalize() };
    let most = (0..1000).map(|k| at(k).angle_between(at(k + 1)).to_degrees()).fold(0.0, f64::max);
    assert!(most < 0.6, "{most:.1} degrees at once");
}

#[test]
fn in_a_corner_the_rider_looks_round_it_and_sits_on_the_outer_edge() {
    for side in [-1.0, 1.0] { // 1 is a corner to the right
        let (s, l) = ridden(2.0, |_| DQuat::from_rotation_z(-0.8 * side), |_| 2.0);
        let p = Pose::of(&s, &l, 30.0, &|_, _| -9.0);
        let sees = p.head.matrix3 * DVec3::NEG_Z;
        let round = (sees.x * side).atan2(-sees.z).to_degrees();
        assert!((18.0..45.0).contains(&round), "looks {round:.0} degrees into it");
        let high = (p.head.matrix3 * DVec3::Y).y.acos().to_degrees();
        assert!(high < 24.0, "the head stays nearly level: {high:.0}");
        let hips = s.turn.inverse() * (p.bones[8].transform_point3(DVec3::new(0.0, HIP.y, 0.0)) - s.at) * -side;
        assert!((0.15..0.6).contains(&hips.x), "{:.2} feet to the outside of the seat", hips.x);
    }
    // flying, the same lean is a whip, and they look where they come down
    let (mut s, mut l) = ridden(2.0, |_| DQuat::from_rotation_z(-0.8), |_| 2.0);
    (s.fork, s.shock) = (0.0, 0.0);
    for _ in 0..128 { l.step(Some(&s), None, 1.0 / 128.0); }
    let sees = Pose::of(&s, &l, 30.0, &|_, _| -9.0).head.matrix3 * DVec3::NEG_Z;
    assert!(sees.x.abs() < 0.12, "{sees}");
}

#[test]
fn a_whip_to_the_left_looks_like_one_to_the_right() {
    // the left arm and leg pulled the body along first, so that the hips were 2 inches higher on one side than on the other
    for (nose, falls) in [(0.75, 12.0), (0.0, 0.0), (-0.6, -8.0)] {
        let hips = [-1.0, 1.0].map(|side: f64| {
            let (mut s, mut l) = (state(2.02, 0.3, 0.0, 0.0, 0.0), Limbs::default());
            s.turn = DQuat::from_rotation_y(-side * 0.8) * DQuat::from_rotation_x(nose) * DQuat::from_rotation_z(-side * 1.0);
            for _ in 0..192 {
                s.at += DVec3::new(0.0, falls, -50.0) / 128.0;
                s.rider = s.turn * DVec3::new(0.0, 2.02, 0.3);
                l.step(Some(&s), None, 1.0 / 128.0);
            }
            let p = Pose::of(&s, &l, 50.0, &|_, _| -9.0);
            s.turn.inverse() * (p.bones[8].transform_point3(DVec3::new(0.0, HIP.y, 0.0)) - s.at) * DVec3::new(side, 1.0, 1.0)
        });
        close(hips[0], hips[1], 0.02);
    }
}

#[test]
fn the_rider_flies_as_soon_as_the_wheels_are_off() {
    // the shock takes a third of a second to come out again after a lip, and for so long they sat there as in a corner.
    // With the front up and the rear on the ground they do not fly
    for (from, by, flies) in [(1.0, 3.0, true), (0.35, 0.0, false)] {
        let (mut s, mut l) = (state(2.1, 0.4, 0.0, 0.0, 0.0), Limbs::default());
        s.turn = DQuat::from_rotation_x(0.6) * DQuat::from_rotation_z(0.5);
        for k in 0..32 {
            (s.fork, s.shock) = (0.0, from - by * k as f64 / 128.0);
            s.at += DVec3::new(0.0, 20.0, -45.0) / 128.0;
            s.rider = s.turn * DVec3::new(0.0, 2.1, 0.4);
            l.step(Some(&s), None, 1.0 / 128.0);
        }
        let (looks, round) = (l.looks.length(), l.round.1.abs());
        assert!(if flies { looks > 0.7 && round < 0.1 } else { looks < 0.1 && round > 0.3 }, "a quarter of a second on they look {looks:.2} where they fly, and are {round:.2} in a corner");
    }
}
