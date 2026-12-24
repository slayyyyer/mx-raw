use super::*;
use crate::config::Config;
use crate::dirt::kinds;

const DIRT: &str = "name dirt\nfriction 1.0 0\nfriction 1.2 1.5\nfriction 1.1 15\nfriction 1.2 30\nroll_resist 50 70 45\naddtile\n";

fn ground(h: impl Fn(f64, f64) -> f64) -> Ground {
    let n = 1025;
    Ground::new((0..n * n).map(|k| h((k % n) as f64, (k / n) as f64) as f32).collect(), n, 1.0, vec![0], kinds(DIRT))
}

fn flat() -> Ground {
    ground(|_, _| 10.0)
}

/// The rider's own settings, which are what everything was measured at.
fn setup(more: &str) -> Setup {
    let text = "leveling=24\nroll_damping=57\nroll_limit_angle=40\nroll_limit_factor=5\nsteering_damping=32\nsteering_strength=100\nmax_steering_force=1000\ndirect_steering=1\n\
        slow_damping_speed=16\nslow_damping_factor=1.25\nland_damping_rampup=0.0625\nland_damping_falloff=0.125\nland_damping_factor=1.6\nfull_lock_speed=7\nrestricted_lock_speed=50\nrestricted_lock=5.5\n\
        auto_clutch_rpms=5000\nbrake_torque=500\nrear_brake_torque=500\nmax_dab_speed=60\nfork_compression_adjustment=92\nfork_slow_compression_adjustment=75\nfork_rebound_adjustment=85\nfork_slow_rebound_adjustment=65\n\
        fork_spring_rate_adjustment=100\nfork_preload_adjustment=45\nfork_oil_level_adjustment=85\nshock_compression_adjustment=87\nshock_slow_compression_adjustment=88\nshock_rebound_adjustment=87\nshock_slow_rebound_adjustment=89\n\
        shock_spring_rate_adjustment=55\nshock_preload_adjustment=45\nrider_yspring=85\nrider_ydamping=41\nrider_zspring=92\nrider_zdamping=42\nrider_mass_distribution=0.48\n";
    let mut c = Config::parse(text.as_bytes());
    c.lay(&Config::parse(more.as_bytes()));
    Setup::of(&c)
}

fn bike(more: &str) -> Bike {
    Bike::new("crf450(2018)", setup(more))
}

fn run(b: &mut Bike, g: &Ground, c: &Controls, seconds: f64) {
    for _ in 0..(seconds / STEP).round() as usize {
        b.step(g, &Solid::default(), c);
    }
}

/// Going north, which is along -z, from the middle of the map.
fn rolling(b: &mut Bike, g: &Ground, speed: f64) {
    b.place(g, DVec2::new(512.0, 900.0), 0.0);
    run(b, g, &Controls::default(), 1.0);
    b.push(speed);
}

const NONE: Controls = Controls { throttle: 0.0, front: 0.0, rear: 0.0, clutch: 0.0, steer: 0.0, lean: 0.0, foot: false, up: false, down: false, back: false };

#[test]
fn only_gravity_moves_it_in_the_air() {
    let g = flat();
    let mut b = bike("");
    b.place(&g, DVec2::new(512.0, 700.0), 0.7);
    b.at.y += 60.0;
    b.go = DVec3::new(11.0, 24.0, -50.0);
    b.spin = DVec3::new(0.9, -0.5, 0.8);
    b.rates[REAR - 6] = 60.0;
    b.rates[FRONT - 6] = 50.0;
    let c = Controls { throttle: 0.6, steer: 0.7, lean: 0.5, ..NONE };
    let ((m, at, p, l), mut t) = (b.momentum(), 0.0);
    for _ in 0..180 {
        b.step(&g, &Solid::default(), &c);
        t += STEP;
        let (_, now, q, k) = b.momentum();
        let want = at + p / m * t - DVec3::Y * GRAVITY / 2.0 * t * t;
        assert!(now.distance(want) < 0.02, "after {t:.2} s the balance point is {} from its path", now - want);
        assert!((q - p + DVec3::Y * m * GRAVITY * t).length() < 0.05 * m, "momentum {q} {p}");
        assert!((k - l).length() < 0.02 * l.length(), "turning {k} {l}");
    }
    assert!((m * GRAVITY - 381.0).abs() < 3.0, "bike and rider weigh {}", m * GRAVITY);
    assert!(b.bars.abs() > 0.6 && b.fork_share() < 0.01 && b.shock_share() < 0.01);
}

#[test]
fn it_stands_at_rest_as_recorded() {
    let g = flat();
    let mut b = bike("");
    b.place(&g, DVec2::new(512.0, 512.0), 1.0);
    run(&mut b, &g, &NONE, 4.0);
    let s = b.state();
    assert!(b.go.length() < 0.05 && b.lean().to_degrees().abs() < 3.0, "{} {}", b.go, b.lean().to_degrees());
    assert!((320.0..381.0).contains(&(b.load[0] + b.load[1])), "on its wheels {:?}, the rest on the boots", b.load);
    // recorded: the fork at 0.145 of its way, the shock from 0.14 to 0.28; half an inch either way will do
    assert!((s.fork - 0.145).abs() < 0.05 && (0.1..0.32).contains(&s.shock), "fork {:.3} shock {:.3}", s.fork, s.shock);
    assert!((b.rpm() - 1500.0).abs() < 100.0 && s.foot, "{}", b.rpm());
    assert!((b.rider.x - 2.02).abs() < 0.04 && (b.rider.y - 0.05).abs() < 0.06, "seated well forward: {}", b.rider);
}

#[test]
fn suspension_is_as_stiff_as_measured() {
    let s = setup("");
    // by share of travel, pounds at the wheel when it hardly moves
    for (x, f) in [(0.15, 201.0), (0.25, 257.0), (0.45, 437.0), (0.55, 496.0), (0.65, 564.0), (0.75, 724.0), (0.85, 1006.0)] {
        let is = s.fork.force(x * s.fork.long).0;
        assert!((is / f - 1.0).abs() < 0.2, "fork {x}: {is:.0}, measured {f}");
    }
    for (x, f) in [(0.15, 122.0), (0.25, 150.0), (0.45, 215.0), (0.55, 260.0), (0.65, 295.0), (0.75, 343.0), (0.85, 389.0), (0.95, 679.0)] {
        let is = s.shock.force(x * s.shock.long).0;
        assert!((is / f - 1.0).abs() < 0.2, "shock {x}: {is:.0}, measured {f}");
    }
    let c = |l: &Leg, v: f64| l.damping(v).0 / v;
    assert!((140.0..180.0).contains(&c(&s.fork, 3.0)) && (40.0..85.0).contains(&c(&s.fork, -3.0)));
    assert!((80.0..125.0).contains(&c(&s.shock, 3.0)) && (50.0..80.0).contains(&c(&s.shock, -3.0)));
}

#[test]
fn each_suspension_setting_does_what_it_says() {
    let force = |more: &str| { let s = setup(more); (s.fork.force(0.6).0, s.fork.force(1.1).0, s.shock.force(0.6).0) };
    let damp = |more: &str| { let s = setup(more); [s.fork.damping(0.5).0, s.fork.damping(8.0).0, -s.fork.damping(-0.5).0, -s.fork.damping(-8.0).0, s.shock.damping(0.5).0, s.shock.damping(8.0).0, -s.shock.damping(-0.5).0, -s.shock.damping(-8.0).0] };
    let usual = force("");
    assert!(force("fork_spring_rate_adjustment=50").0 < usual.0 && force("fork_preload_adjustment=90").0 > usual.0);
    assert!(force("fork_oil_level_adjustment=30").1 < usual.1 && force("fork_oil_level_adjustment=30").0 == usual.0, "oil only matters deep in the travel");
    assert!(force("shock_spring_rate_adjustment=80").2 > usual.2 && force("shock_preload_adjustment=80").2 > usual.2);
    let was = damp("");
    for (k, name) in ["fork_slow_compression_adjustment", "fork_compression_adjustment", "fork_slow_rebound_adjustment", "fork_rebound_adjustment", "shock_slow_compression_adjustment", "shock_compression_adjustment", "shock_slow_rebound_adjustment", "shock_rebound_adjustment"].into_iter().enumerate() {
        let less = damp(&format!("{name}=20"));
        assert!(less[k] < was[k] * 0.9, "{name}: {} {}", less[k], was[k]);
        assert!((0..8).filter(|&j| j / 2 != k / 2).all(|j| less[j] == was[j]), "{name} changes nothing else");
    }
}

#[test]
fn bars_turn_in_the_air_as_measured() {
    let g = flat();
    let mut b = bike("");
    b.place(&g, DVec2::new(512.0, 512.0), 0.0);
    b.at.y += 80.0;
    b.go = DVec3::new(0.0, 20.0, -40.0);
    run(&mut b, &g, &NONE, 0.2);
    run(&mut b, &g, &Controls { steer: 1.0, ..NONE }, 0.12);
    assert!((b.rates[BAR - 6].abs() - 3.1).abs() < 0.6, "{} radians a second", b.rates[BAR - 6]);
    run(&mut b, &g, &Controls { steer: 1.0, ..NONE }, 0.6);
    assert!((b.bars.abs() - LOCK).abs() < 0.03, "all the way over: {}", b.bars);
}

#[test]
fn it_goes_straight_by_itself() {
    let g = flat();
    for speed in [20.0, 35.0, 60.0] {
        let mut b = bike("");
        rolling(&mut b, &g, speed);
        let c = Controls { throttle: 0.25, ..NONE };
        run(&mut b, &g, &c, 0.5);
        b.spin.z -= 0.8; // a knock
        run(&mut b, &g, &c, 3.0);
        assert!(b.lean().to_degrees().abs() < 6.0 && b.up(), "at {speed} it leans {}", b.lean().to_degrees());
    }
}

#[test]
fn it_leans_and_turns_the_way_it_is_pushed() {
    let g = flat();
    for (way, name) in [(1.0, "right"), (-1.0, "left")] {
        let mut b = bike("");
        rolling(&mut b, &g, 35.0);
        let (mut most, mut then) = (0.0f64, 0.0);
        for k in 0..70 {
            b.step(&g, &Solid::default(), &Controls { steer: if k < 45 { way } else { 0.2 * way }, throttle: 0.3, ..NONE });
            most = most.max(-b.spin.z * way);
            then = b.lean().to_degrees() * way;
        }
        assert!((25.0..60.0).contains(&then), "{name}: leans {then}");
        assert!((1.0..3.2).contains(&most), "{name}: leans over at {most} radians a second");
        run(&mut b, &g, &Controls { throttle: 0.4, ..NONE }, 0.4);
        let ahead = b.turn * -DVec3::Z;
        assert!(ahead.x * way > 0.15, "{name}: turned {ahead}");
        run(&mut b, &g, &Controls { throttle: 0.3, ..NONE }, 2.0);
        // as fast as leveling and roll damping have it: 24 against 57
        assert!(b.lean().to_degrees() * way < then * 0.6 && b.up(), "{name}: let go, it comes up again: {}", b.lean().to_degrees());
    }
    // the other way round when it is asked to
    let mut b = bike("reverse_steering=No");
    rolling(&mut b, &g, 35.0);
    run(&mut b, &g, &Controls { steer: 1.0, throttle: 0.3, ..NONE }, 0.4);
    assert!(b.lean() < -0.1, "{}", b.lean());
}

/// Whether a foot is out, and on which side, after so many seconds at a lean in degrees and a speed in feet a second.
fn foot(b: &mut Bike, lean: f64, speed: f64, seconds: f64) -> Option<f64> {
    b.turn = DQuat::from_rotation_z(-lean.to_radians());
    b.go = DVec3::new(0.0, 0.0, -speed);
    for _ in 0..(seconds / STEP).round() as usize { b.habits(&NONE); }
    b.foot
}

#[test]
fn a_foot_goes_out_where_it_does_in_recorded_laps() {
    let riding = |more: &str| { let mut b = bike(more); (b.load, b.calm) = ([150.0, 230.0], 1.0); b };
    let at = |more: &str, lean: f64, speed: f64| foot(&mut riding(more), lean, speed, STEP);
    // always when it is slower than ten miles an hour, and at 45 degrees of lean
    assert_eq!((at("", 0.0, 14.0), at("", 0.0, 15.5)), (Some(1.0), None));
    assert_eq!((at("", 44.0, 30.0), at("", 46.0, 30.0), at("", -46.0, 30.0)), (None, Some(1.0), Some(-1.0)));
    // max_dab_speed counts miles an hour
    assert_eq!((at("", 50.0, 87.0), at("", 50.0, 89.0)), (Some(1.0), None));
    assert_eq!((at("max_dab_speed=30", 50.0, 43.0), at("max_dab_speed=30", 50.0, 45.0)), (Some(1.0), None));
    // not by itself when the rider does not want that, and not in the air
    assert_eq!((at("auto_dab=No", 50.0, 30.0), at("auto_dab=No", 0.0, 5.0)), (None, None));
    let mut b = riding("");
    b.load = [0.0; 2];
    assert_eq!(foot(&mut b, 50.0, 30.0, 0.1), None);
    // coming up again it stays out for a quarter of a second
    let mut b = riding("sticky_dab=Yes");
    assert_eq!(foot(&mut b, 50.0, 30.0, 0.5), Some(1.0));
    assert_eq!((foot(&mut b, 40.0, 30.0, 0.22), foot(&mut b, 35.0, 30.0, 0.05)), (Some(1.0), None));
    let mut b = riding("sticky_dab=No");
    foot(&mut b, 50.0, 30.0, 0.5);
    assert_eq!(foot(&mut b, 40.0, 30.0, STEP), None);
}

/// Over on its tyres at a lean to the right, going straight ahead.
fn leaning(g: &Ground, lean: f64, speed: f64) -> Bike {
    let mut b = bike("");
    b.place(g, DVec2::new(512.0, 900.0), 0.0);
    run(&mut b, g, &NONE, 1.0);
    b.turn = DQuat::from_rotation_z(b.lean() - lean.to_radians()) * b.turn;
    (0..8).for_each(|_| b.at.y += b.deep(g).into_iter().fold(f64::MIN, f64::max));
    if speed > 0.0 { b.push(speed); }
    b
}

#[test]
fn a_foot_lifts_a_standing_bike_as_fast_as_recorded() {
    // by twice its lean each second, but no faster than 25 degrees a second
    let g = flat();
    let mut b = leaning(&g, 60.0, 0.0);
    let mut past = |mark: f64| { let mut t = 0.0; while b.lean().to_degrees() > mark && t < 8.0 { run(&mut b, &g, &NONE, STEP); t += STEP; } (t, b.fork_share()) };
    past(48.0);
    let (first, second, third) = (past(35.0), past(20.0), past(5.0));
    assert!((21.0..28.0).contains(&(13.0 / first.0)) && (21.0..28.0).contains(&(15.0 / second.0)), "{:.1} and then {:.1} degrees a second", 13.0 / first.0, 15.0 / second.0);
    assert!((0.6..1.0).contains(&third.0), "slower and slower at the end: {:.2} s", third.0);
    // the foot carries most of it for as long as it lies far over
    assert!(first.1 < 0.03 && second.1 < 0.06 && third.1 > 0.08, "fork {:.3} {:.3} {:.3}", first.1, second.1, third.1);
    // and then it stands
    run(&mut b, &g, &NONE, 3.0);
    assert!(b.lean().to_degrees().abs() < 3.0 && b.go.length() < 0.1, "{:.1} {}", b.lean().to_degrees(), b.go);
}

#[test]
fn a_foot_helps_only_a_slow_bike() {
    // how many degrees it is further up after a quarter of a second than without that leg
    let g = flat();
    let helps = |lean: f64, speed: f64| {
        let after = |most: f64| { let mut b = leaning(&g, lean, speed); b.body.boot.most *= most; run(&mut b, &g, &NONE, 0.25); (b.lean().to_degrees(), b.at.y) };
        let (with, without) = (after(1.0), after(0.0));
        (without.0 - with.0, with.1 - without.1)
    };
    let (slow, over, bend, fast) = (helps(35.0, 3.0), helps(62.0, 10.0), helps(30.0, 11.0), helps(50.0, 25.0));
    assert!(slow.0 > 3.0, "at a walk {slow:?}");
    assert!(over.0 > 1.0, "far over {over:?}");
    assert!(bend.0.abs() < 0.5, "in a slow bend {bend:?}");
    assert!(fast.0.abs() < 0.2 && fast.1.abs() < 0.02, "at speed {fast:?}");
}

/// How fast the rear tyre's tread slides over the ground: back along the way it rolls, and to the left.
fn sliding(b: &Bike) -> DVec2 {
    let p = b.prints.iter().find(|p| p.wheel == 1).expect("the rear wheel is on the ground");
    -DVec2::new(p.slide.dot(p.along), p.slide.dot(p.along.cross(p.up)))
}

/// Leaning to the right in a turn, when the rear wheel breaks loose: it spins faster than it rolls and has stepped out.
fn power_slide(g: &Ground, lean: f64, speed: f64, spin: f64, out: f64) -> Bike {
    let mut b = bike("stop_wheelies=No\n");
    rolling(&mut b, g, speed);
    for _ in 0..200 {
        // over to that lean and held there, against the bike's own way up
        let steer = (57.0 * 4.0 * (lean - b.lean()) + 24.0 * b.lean()) / 100.0;
        b.step(g, &Solid::default(), &Controls { steer: steer.clamp(-0.8, 0.8), throttle: 0.4, ..NONE });
    }
    b.turn = DQuat::from_rotation_y(-out / speed) * b.turn;
    b.bars += out / speed;
    b.rates[REAR - 6] += spin;
    b.gear = Some(1);
    b.rates[CRANK - 6] = b.rates[REAR - 6] * b.ratio(1);
    b
}

#[test]
fn a_slide_keeps_its_way_over_the_ground_and_not_the_wheels() {
    // 58,372 pairs of recorded moments: the way a tyre slides stays where it is over the ground, but for a share of what
    // its surface turns with the wheel, which only the lean decides, and for three tenths of what its own spin changes
    let g = flat();
    for (lean, share, speed, spin, out) in [(0.45, 0.28, 35.0, 16.0, 5.0), (0.75, 0.43, 32.0, 20.0, 5.0), (0.75, 0.43, 24.0, 26.0, 9.0), (0.78, 0.45, 30.0, 14.0, 0.0)] {
        let mut b = power_slide(&g, lean, speed, spin, out);
        let gas = Controls { throttle: 1.0, ..NONE };
        b.step(&g, &Solid::default(), &gas);
        let look = |b: &Bike| {
            let p = b.prints.iter().find(|p| p.wheel == 1).expect("the rear wheel is on the ground");
            (p.along, p.slide, sliding(b))
        };
        let turned = |a: DVec3, b: DVec3| (a.z * b.x - a.x * b.z).atan2(a.dot(b)); // to the left, seen from above
        let (mut goes, mut law) = (0.0, 0.0);
        for _ in 0..8 {
            let (ahead, slide, back) = look(&b);
            b.step(&g, &Solid::default(), &gas);
            let (ahead2, slide2, back2) = look(&b);
            let size = (back.length() + back2.length()) / 2.0;
            let angle = (back.y / size, back.x / size); // out and back
            goes -= turned(slide, slide2) * size;
            law += share * (b.go.length() + back.x) * -turned(ahead, ahead2) * angle.1 - 0.3 * (back2.x - back.x) * angle.0;
        }
        // feet a second over a sixteenth of a second; the wheel itself turned by twenty to forty in that time
        assert!((goes - law).abs() < 0.2, "leaning {:.2} at {:.1}, sliding {}: its way changed by {goes:.2} feet a second instead of {law:.2}", b.lean(), b.go.length(), sliding(&b));
    }
}

#[test]
fn going_back_to_an_earlier_moment_forgets_the_slide_since() {
    let g = flat();
    let gas = Controls { throttle: 1.0, ..NONE };
    let then = power_slide(&g, 0.7, 32.0, 20.0, -4.0);
    let mut since = power_slide(&g, 0.7, 32.0, 20.0, 7.0);
    run(&mut since, &g, &gas, 0.1);
    let mut fresh = bike("stop_wheelies=No\n");
    for b in [&mut since, &mut fresh] {
        b.take(&then.state(), then.go, then.spin, then.rates);
        run(b, &g, &gas, 0.1);
    }
    assert!(since.at.distance(fresh.at) < 1e-6 && since.turn.angle_between(fresh.turn) < 1e-6, "{} and {}", since.at, fresh.at);
}

#[test]
fn full_power_from_a_standstill_keeps_the_back_in_line() {
    // recorded starts keep lean and heading while the rear wheel spins at twenty to fifty feet a second
    let g = flat();
    for wait in [0.0, 0.7, 1.6] {
        let mut b = bike("");
        b.place(&g, DVec2::new(512.0, 900.0), 0.0);
        run(&mut b, &g, &NONE, 1.0 + wait);
        run(&mut b, &g, &Controls { throttle: 1.0, ..NONE }, 1.0);
        let ahead = b.turn * DVec3::NEG_Z;
        assert!(b.lean().to_degrees().abs() < 3.0 && ahead.x.abs() < 0.05 && (b.at.x - 512.0).abs() < 0.3, "after {wait} s: lean {:.1}, heading {:.2}, {:.2} aside", b.lean().to_degrees(), ahead.x, b.at.x - 512.0);
        assert!(b.at.z < 899.0, "it goes: {}", b.at.z);
    }
}

#[test]
fn a_leg_never_pushes_the_bike_over() {
    // it only works against what tips it: sinking on its springs next to a leg that is out, a bike stays as upright as without
    let g = flat();
    let sinks = |most: f64| {
        let mut b = bike("");
        b.place(&g, DVec2::new(512.0, 900.0), 0.0);
        run(&mut b, &g, &NONE, 1.0);
        b.body.boot.most *= most;
        b.go.y = -4.0;
        let from = b.lean();
        run(&mut b, &g, &NONE, 0.15);
        (b.lean() - from).to_degrees()
    };
    let (with, without) = (sinks(1.0), sinks(0.0));
    assert!((with - without).abs() < 0.3, "it tips by {with:.2} degrees with the leg and by {without:.2} without");
}

/// How hard a spinning rear wheel drives the bike on dirt of some kind, and what presses on it: pounds.
fn drive(dirt: &str) -> (f64, f64) {
    let n = 1025;
    let g = Ground::new(vec![10.0; n * n], n, 1.0, vec![0], kinds(&format!("name dirt\n{dirt}\naddtile\n")));
    let mut b = bike("stop_wheelies=No\n");
    rolling(&mut b, &g, 30.0);
    (b.gear, b.rates[REAR - 6]) = (Some(0), 50.0);
    b.rates[CRANK - 6] = b.rates[REAR - 6] * b.ratio(0);
    let (mut push, mut load) = (0.0, 0.0);
    for k in 0..38 {
        let from = b.go;
        b.step(&g, &Solid::default(), &Controls { throttle: 1.0, lean: -1.0, ..NONE });
        if k > 12 {
            assert!(sliding(&b).x > 4.0, "the wheel spins on {dirt}");
            push += (from - b.go).z / STEP * 381.0 / GRAVITY;
            load += b.load[1];
        }
    }
    (push / 25.0, load / 25.0)
}

#[test]
fn a_spinning_tyre_holds_its_load_and_never_more() {
    // 129 recorded tracks say friction from 1.0 to 1.3 in their files, and the push is as much as the load on all of them
    let easy = "roll_resist 0 0 0";
    let share = |friction: f64| { let (push, load) = drive(&format!("friction {friction} 0\n{easy}")); push / load };
    let (one, more, half) = (share(1.0), share(1.3), share(0.5));
    assert!((one - 1.01).abs() < 0.02, "{one}");
    assert!((more - one).abs() < 0.02, "{more} instead of {one}");
    assert!((half / one - 0.5).abs() < 0.04, "{half} of {one}");
}

#[test]
fn heavy_ground_holds_the_bike_back_and_not_only_its_wheels() {
    // 100 pounds at each wheel: all of it at the front, and at the rear, which spins anyway, the half that pulls at the axle
    let (firm, deep) = (drive("friction 1.0 0\nroll_resist 0 0 0"), drive("friction 1.0 0\nroll_resist 100 100 0"));
    let held = 1.01 * deep.1 - deep.0 - (1.01 * firm.1 - firm.0);
    assert!((110.0..160.0).contains(&held), "{held:.0} pounds: {firm:?} and {deep:?}");
}

#[test]
fn automatic_gears_wait_for_the_bike_and_not_for_a_spinning_wheel() {
    let g = flat();
    let mut b = bike("auto_shift=Yes");
    b.place(&g, DVec2::new(500.0, 500.0), 0.0);
    b.gear = Some(0);
    for _ in 0..3 * 128 {
        b.go *= 0.8; // something holds it, as the starting gate does
        b.step(&g, &Solid::default(), &Controls { throttle: 1.0, ..NONE });
    }
    assert!(b.go.length() < 5.0 && b.rates[REAR - 6] > 30.0, "{:.1} ft/s with the wheel at {:.0}", b.go.length(), b.rates[REAR - 6]);
    assert_eq!(b.gear, Some(0));
}

#[test]
fn it_speeds_up_shifts_and_reaches_its_top_speed() {
    let g = flat();
    let mut b = bike("auto_shift=Yes");
    b.place(&g, DVec2::new(512.0, 1000.0), 0.0);
    run(&mut b, &g, &NONE, 1.0);
    let (full, mut t, mut at) = (Controls { throttle: 1.0, lean: -0.6, ..NONE }, 0.0, vec![]);
    while t < 14.0 {
        b.step(&g, &Solid::default(), &full);
        if b.at.z < 100.0 { b.at.z += 800.0; }
        t += STEP;
        if [2.0, 4.0].iter().any(|m| (t - m).abs() < STEP / 2.0) { at.push(b.go.length()); }
    }
    assert!((35.0..62.0).contains(&at[0]) && (60.0..100.0).contains(&at[1]), "after 2 and 4 seconds {at:?}");
    let mph = b.go.length() / MPH;
    assert!((95.0..125.0).contains(&mph), "tops out at {mph:.0} miles an hour in gear {:?}", b.gear);
    assert!(b.up() && b.gear == Some(4));
}

#[test]
fn the_clutch_holds_the_engine_where_it_was_measured() {
    // with the throttle open and the wheel too slow, it stays near where the clutch can carry it
    let g = flat();
    let mut b = bike("");
    b.place(&g, DVec2::new(512.0, 900.0), 0.0);
    run(&mut b, &g, &NONE, 1.0);
    b.gear = Some(2);
    let mut seen = vec![];
    for k in 0..90 {
        b.step(&g, &Solid::default(), &Controls { throttle: 1.0, lean: -1.0, ..NONE });
        if k > 30 { seen.push(b.rpm()); }
    }
    let middle = seen[seen.len() / 2];
    assert!((5200.0..6300.0).contains(&middle), "{middle}");
    let mut b = bike("auto_clutch_rpms=3000");
    b.place(&g, DVec2::new(512.0, 900.0), 0.0);
    run(&mut b, &g, &NONE, 1.0);
    b.gear = Some(2);
    run(&mut b, &g, &Controls { throttle: 1.0, lean: -1.0, ..NONE }, 0.5);
    assert!(b.rpm() < middle - 800.0, "{} with the clutch in from 3000", b.rpm());
}

#[test]
fn stop_wheelies_cuts_the_engine_while_the_nose_rises() {
    // up a slope, sitting right at the back
    let g = ground(|_, z| 10.0 + (1000.0 - z) * 0.2);
    let mut most = vec![];
    for kind in ["Yes", "Front Only", "No"] {
        let mut b = bike(&format!("stop_wheelies={kind}"));
        rolling(&mut b, &g, 20.0);
        b.gear = Some(0);
        let mut high = 0.0f64;
        for _ in 0..(3.0 / STEP) as usize {
            b.step(&g, &Solid::default(), &Controls { throttle: 1.0, lean: 1.0, ..NONE });
            let nose = ((b.turn * -DVec3::Z).y.asin() - 0.2f64.atan()).to_degrees();
            high = high.max(nose);
            if nose > 75.0 { break }
        }
        most.push(high);
        assert!(kind != "Yes" || b.go.length() > 40.0, "it still pulls away: {}", b.go.length());
    }
    // without it the nose goes on up, until the bike is over backwards or lies on its side
    assert!((3.0..20.0).contains(&most[0]), "{most:?}");
    assert!(most[1] > 40.0 && most[2] > 40.0, "{most:?}");
}

#[test]
fn what_is_recorded_is_the_riders_hand_and_not_what_an_aid_makes_of_it() {
    let g = ground(|_, z| 10.0 + (1000.0 - z) * 0.2);
    let mut b = bike("");
    rolling(&mut b, &g, 20.0);
    b.gear = Some(0);
    let mut cut = 0;
    for _ in 0..(2.0 / STEP) as usize {
        b.step(&g, &Solid::default(), &Controls { throttle: 1.0, lean: 1.0, ..NONE });
        cut += (b.gas == 0.0) as usize;
        assert_eq!(b.state().throttle, 1.0);
    }
    assert!(cut > 5, "{cut}");
}

#[test]
fn front_only_lets_go_of_the_front_brake_while_the_rear_wheel_rises() {
    let g = flat();
    let mut least = vec![];
    for kind in ["Front Only", "Yes", "No"] {
        let mut b = bike(&format!("stop_wheelies={kind}\nfront_brake=Normal\nbrake_torque=700"));
        rolling(&mut b, &g, 45.0);
        let mut low = 0.0f64;
        for _ in 0..(3.0 / STEP) as usize {
            b.step(&g, &Solid::default(), &Controls { front: 1.0, lean: -1.0, ..NONE });
            low = low.min((b.turn * -DVec3::Z).y.asin().to_degrees());
            if low < -70.0 || b.go.length() < 5.0 { break }
        }
        least.push(low);
        assert!(kind == "No" || b.go.length() < 12.0, "{kind}: it still stops, {}", b.go.length());
    }
    assert!(least[0] > -12.0 && least[1] > -12.0, "{least:?}");
    assert!(least[2] < -60.0, "{least:?}");
}

#[test]
fn brakes_stop_it_and_only_antilock_keeps_it_rolling() {
    let g = flat();
    let mut away = vec![];
    for kind in ["Antilock", "Normal"] {
        let mut b = bike(&format!("front_brake=Antilock\nrear_brake={kind}\nstop_wheelies=Yes"));
        rolling(&mut b, &g, 50.0);
        let from = b.at.z;
        let (mut t, mut least) = (0.0, 1.0f64);
        while b.go.length() > 3.0 && t < 6.0 {
            b.step(&g, &Solid::default(), &Controls { front: 0.6, rear: 1.0, lean: 0.8, ..NONE });
            t += STEP;
            if t > 0.3 && b.go.length() > 15.0 { least = least.min(b.rates[REAR - 6] * 1.0833 / b.go.length()); }
        }
        away.push(from - b.at.z);
        assert!((1.0..3.2).contains(&t), "{kind} stops in {t:.1} s");
        assert!(if kind == "Antilock" { least > 0.4 } else { least < 0.2 }, "{kind}: the rear wheel turns at {least:.2} of the road");
    }
    assert!((40.0..100.0).contains(&away[0]), "{away:?}");
}

#[test]
fn the_rider_moves_as_measured() {
    let g = flat();
    let mut b = bike("");
    b.place(&g, DVec2::new(512.0, 512.0), 0.0);
    b.at.y += 200.0;
    run(&mut b, &g, &Controls { lean: -1.0, ..NONE }, 1.0);
    assert!((b.rider.y + 0.24).abs() < 0.06 && b.rider.x > 2.6, "forward and up in the air {}", b.rider);
    let mut t = 0.0;
    while b.rider.y < 1.1 && t < 1.0 {
        b.step(&g, &Solid::default(), &Controls { lean: 1.0, ..NONE });
        t += STEP;
    }
    assert!((0.12..0.4).contains(&t), "from end to end in {t:.2} s");
    // a looser hold is slower
    let mut b = bike("rider_zspring=30");
    b.place(&g, DVec2::new(512.0, 512.0), 0.0);
    b.at.y += 200.0;
    run(&mut b, &g, &Controls { lean: -1.0, ..NONE }, 1.5);
    let mut slow = 0.0;
    while b.rider.y < 1.1 && slow < 2.0 {
        b.step(&g, &Solid::default(), &Controls { lean: 1.0, ..NONE });
        slow += STEP;
    }
    assert!(slow > t * 1.4, "{slow} {t}");
}

#[test]
fn a_jump_is_flown_and_landed() {
    // a double of 5 feet with rounded faces, 44 feet from crest to crest
    let hill = |d: f64, up: f64, down: f64| { let u = if d < 0.0 { 1.0 + d / up } else { 1.0 - d / down }; if u <= 0.0 { 0.0 } else { 5.0 * u * u * (3.0 - 2.0 * u) } };
    let shape = |z: f64| hill(800.0 - z, 26.0, 14.0) + hill(756.0 - z, 16.0, 34.0);
    let g = ground(|_, z| 10.0 + shape(z));
    let mut b = bike("");
    b.place(&g, DVec2::new(512.0, 860.0), 0.0);
    run(&mut b, &g, &NONE, 1.0);
    b.push(44.0);
    let (mut air, mut high) = (0.0, 0.0f64);
    while b.at.z > 640.0 && air < 4.0 {
        b.step(&g, &Solid::default(), &Controls { throttle: if b.load[1] > 0.0 { 0.45 } else { 0.0 }, ..NONE });
        if b.load[0] + b.load[1] == 0.0 { air += STEP; }
        high = high.max(b.at.y - 10.0);
        assert!(b.at.is_finite());
    }
    assert!((0.5..2.2).contains(&air), "in the air for {air:.2} s");
    assert!((7.0..16.0).contains(&high) && b.up() && b.lean().abs() < 0.2, "{high} {}", b.lean().to_degrees());
}

#[test]
fn it_turns_in_the_air_with_the_bars_and_the_gas() {
    let g = flat();
    let fly = |c: Controls| {
        let mut b = bike("");
        b.place(&g, DVec2::new(512.0, 512.0), 0.0);
        b.at.y += 200.0;
        b.go = DVec3::new(0.0, 0.0, -50.0);
        (b.rates[FRONT - 6], b.rates[REAR - 6]) = (43.0, 43.0);
        b.gear = Some(2);
        b.rates[CRANK - 6] = 43.0 * 12.0;
        run(&mut b, &g, &c, 0.5);
        let ahead = b.turn * -DVec3::Z;
        (b.lean(), ahead.y.asin())
    };
    let nothing = fly(NONE);
    assert!(fly(Controls { steer: 1.0, ..NONE }).0 > nothing.0 + 0.1, "a whip to the right");
    assert!(fly(Controls { throttle: 1.0, ..NONE }).1 > nothing.1 + 0.03, "gas lifts the front");
    assert!(fly(Controls { rear: 1.0, ..NONE }).1 < nothing.1 - 0.03, "the rear brake drops it");
}

#[test]
fn it_can_fall_over_and_runs_into_things() {
    let g = flat();
    let mut b = bike("");
    rolling(&mut b, &g, 40.0);
    b.turn = DQuat::from_rotation_y(0.0) * DQuat::from_rotation_z(-1.45);
    run(&mut b, &g, &NONE, 0.5);
    assert!(!b.up(), "on its side it is down: {}", b.lean().to_degrees());
    // a bale straight ahead
    let bale = Solid::new(vec![Ball { at: DVec3::new(512.0, 11.0, 860.0), radius: 1.5, friction: 1.0, spring: 2500.0, damping: 250.0 }]);
    let mut b = bike("");
    rolling(&mut b, &g, 30.0);
    let speed = b.go.length();
    for _ in 0..200 { b.step(&g, &bale, &NONE); }
    assert!(b.go.length() < speed * 0.7 || b.at.x != 512.0, "{}", b.go);
}

#[test]
fn nothing_upsets_the_numbers() {
    let g = ground(|x, z| 20.0 + 3.0 * (x / 7.0).sin() * (z / 9.0).cos() + 1.2 * (z / 2.3).sin() + if (z as i64) % 90 < 4 { 6.0 } else { 0.0 });
    let mut seed = 99u64;
    let mut next = || { seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); (seed >> 40) as f64 / (1u64 << 24) as f64 };
    for ride in 0..6 {
        let mut b = bike(if ride % 2 == 0 { "" } else { "front_brake=Normal\nrear_brake=Normal\nstop_wheelies=No\narcade=Yes" });
        b.place(&g, DVec2::new(300.0 + 80.0 * ride as f64, 500.0), next() * 6.0);
        let mut c = NONE;
        for k in 0..1280 {
            if k % 20 == 0 { c = Controls { throttle: next(), front: (next() * 3.0 - 2.0).max(0.0), rear: (next() * 3.0 - 2.0).max(0.0), clutch: (next() * 4.0 - 3.0).max(0.0), steer: next() * 2.0 - 1.0, lean: next() * 2.0 - 1.0, foot: next() > 0.7, up: next() > 0.8, down: next() > 0.8, back: next() > 0.9 }; }
            b.step(&g, &Solid::default(), &c);
            c.up = false;
            c.down = false;
            assert!(b.at.is_finite() && b.turn.is_finite() && b.rates.iter().all(|r| r.is_finite()), "ride {ride} step {k}");
            assert!(b.go.length() < 200.0 && b.spin.length() < 60.0, "ride {ride} step {k}: {} {}", b.go, b.spin);
            assert!((-0.2..1.4).contains(&(b.fork / b.setup.fork.long)) && b.rates[CRANK - 6].abs() < 3000.0);
        }
    }
}
