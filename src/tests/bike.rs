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
    // from what the bike and its wheels did in 62 recorded laps: feet the wheel has gone in, and pounds when it hardly moves
    let near = |name: &str, l: &Leg, all: &[(f64, f64)]| all.iter().for_each(|&(x, f)| {
        let is = l.force(x).0;
        assert!((is / f - 1.0).abs() < 0.12, "{name} {x}: {is:.0}, measured {f}");
    });
    near("fork", &s.fork, &[(0.024, 39.0), (0.076, 105.0), (0.116, 136.0), (0.169, 177.0), (0.24, 235.0), (0.318, 295.0), (0.402, 358.0), (0.499, 414.0), (0.6, 475.0), (0.692, 559.0), (0.789, 671.0), (0.886, 813.0)]);
    near("shock", &s.shock, &[(0.022, 65.0), (0.083, 118.0), (0.143, 128.0), (0.208, 145.0), (0.303, 168.0), (0.399, 197.0), (0.502, 231.0), (0.609, 269.0), (0.704, 306.0), (0.796, 349.0), (0.902, 415.0), (0.986, 474.0), (1.045, 541.0), (1.116, 623.0)]);
    // and what each foot a second adds to that, 0.4 feet in
    let moving = |name: &str, l: &Leg, all: &[(f64, f64)]| all.iter().for_each(|&(v, c)| {
        let is = l.damping(0.4, v).0 / v;
        assert!((is / c - 1.0).abs() < 0.15, "{name} at {v} ft/s: {is:.0}, measured {c}");
    });
    moving("fork", &s.fork, &[(1.1, 152.0), (2.7, 148.0), (6.0, 154.0), (-1.1, 71.0), (-2.7, 68.0), (-5.5, 64.0)]);
    // for the shock going in fast, landings say 62 and all the rest 78
    moving("shock", &s.shock, &[(1.1, 83.0), (2.7, 77.0), (6.1, 70.0), (-1.1, 71.0), (-2.8, 65.0), (-4.2, 58.0)]);
}

#[test]
fn a_leg_lets_go_as_its_wheel_hangs_free() {
    // within less than half an inch, and not with a jolt as big as its preload
    let s = setup("");
    for l in [&s.fork, &s.shock] {
        assert!(l.force(0.0).0.abs() < 1e-9 && l.force(0.004).0 < l.preload * 0.2 && l.force(0.04).0 > l.preload, "{} {} {}", l.force(0.0).0, l.force(0.004).0, l.force(0.04).0);
        for i in 0..250 { // what it says of its growth is so
            let x = 0.0013 + i as f64 * 0.0045;
            let (grows, is) = (l.force(x).1, (l.force(x + 1e-6).0 - l.force(x - 1e-6).0) / 2e-6);
            assert!((grows - is).abs() < 0.01 * is.abs() + 1.0, "{x}: {grows} and {is}");
        }
    }
}

#[test]
fn a_shock_stops_where_the_recorded_ones_do() {
    // in 10,565 recorded moments the rear wheel rests at 1.138 feet, with 500 to 3,000 pounds on it
    let s = setup("");
    assert!((LONG * (HIGH.sin() - LOW.sin()) - 1.138).abs() < 5e-4 && (s.shock.long - 1.138).abs() < 5e-4);
    let g = flat();
    let mut b = bike("");
    b.place(&g, DVec2::new(512.0, 512.0), 0.0);
    b.at.y += 14.0;
    let most = (0..256).map(|_| { b.step(&g, &Solid::default(), &NONE); LONG * (b.arm.sin() - LOW.sin()) }).fold(0.0, f64::max);
    assert!((1.138..1.175).contains(&most), "{most}");
}

#[test]
fn clicks_are_worth_what_recorded_laps_show() {
    // 308 laps on two bikes and eleven setups: percent that fifty more clicks add to what a leg has at fifty
    let gain = |keys: &[&str], f: &dyn Fn(&Setup) -> f64| {
        let at = |n: f64| f(&setup(&keys.iter().map(|k| format!("{k}_adjustment={n}\n")).collect::<String>()));
        100.0 * (at(60.0) - at(40.0)) / 20.0 * 50.0 / at(50.0)
    };
    let all: [(&str, f64, std::ops::Range<f64>); 8] = [
        ("fork spring", gain(&["fork_spring_rate"], &|s| s.fork.rate), 9.0..16.0),
        ("fork preload", gain(&["fork_preload"], &|s| s.fork.preload), 125.0..178.0),
        ("fork in", gain(&["fork_compression", "fork_slow_compression"], &|s| s.fork.damping(0.4, 3.0).0), 48.0..69.0),
        ("fork out", gain(&["fork_rebound", "fork_slow_rebound"], &|s| s.fork.damping(0.4, -3.0).0), 48.0..75.0),
        ("shock spring", gain(&["shock_spring_rate"], &|s| s.shock.rate), 12.0..30.0),
        ("shock preload", gain(&["shock_preload"], &|s| s.shock.preload), 55.0..69.0),
        ("shock in", gain(&["shock_compression", "shock_slow_compression"], &|s| s.shock.damping(0.4, 3.0).0), 31.0..51.0),
        ("shock out", gain(&["shock_rebound", "shock_slow_rebound"], &|s| s.shock.damping(0.4, -3.0).0), 0.1..12.0),
    ];
    for (name, is, range) in all {
        assert!(range.contains(&is), "{name}: {is:.0}%, measured {range:?}");
    }
}

#[test]
fn dirt_pushes_back_on_a_tyre_as_measured() {
    // recorded laps: pounds, and how far under the surface of the track that presses a tyre
    let body = Body::default();
    for (load, deep) in [(165.0, 0.101), (290.0, 0.118), (840.0, 0.154), (1450.0, 0.1755)] {
        let is = body.dirt(deep).0;
        assert!((is / load - 1.0).abs() < 0.1, "{deep}: {is:.0}, measured {load}");
        assert!((body.sinks(is) - deep).abs() < 1e-9);
    }
    assert_eq!((body.dirt(0.0).0, body.dirt(-0.1).0), (0.0, 0.0));
    let g = flat();
    let mut b = bike("");
    b.place(&g, DVec2::new(512.0, 512.0), 0.4);
    run(&mut b, &g, &NONE, 4.0);
    for (deep, load) in b.deep(&g).into_iter().zip(b.load) {
        assert!((deep - body.sinks(load)).abs() < 0.002 && (0.095..0.112).contains(&deep), "{load:.0} lb stand {deep:.3} feet deep");
    }
}

#[test]
fn a_wheel_deep_in_a_cliff_meets_a_stiff_spring_and_not_a_blast() {
    let body = Body::default();
    let mut last = 0.0;
    for i in 1..400 {
        let deep = i as f64 * 0.02 + 0.003;
        let (push, stiff, drag) = body.dirt(deep);
        let grows = (body.dirt(deep + 1e-6).0 - body.dirt(deep - 1e-6).0) / 2e-6;
        assert!(push > last && (stiff / grows - 1.0).abs() < 1e-3, "{deep}: {push} after {last}, {stiff} and {grows}");
        assert!(stiff <= 100_100.0 && drag < 2_000.0, "{deep} feet deep: {stiff:.0} lb/ft, {drag:.0} lb s/ft");
        last = push;
    }
}

#[test]
fn a_tyre_feels_only_ground_it_touches() {
    // a rough piece of ground with walls, posts and pits all over it, one height wide or more
    let mut dice = 88172645463325252u64;
    let mut throw = || { dice ^= dice << 13; dice ^= dice >> 7; dice ^= dice << 17; (dice >> 11) as f64 / (1u64 << 53) as f64 };
    let (n, scale) = (129, 0.6);
    let mut h = vec![0.0f32; n * n];
    for _ in 0..220 {
        let (x, z, wide, long, high) = (throw() * 125.0, throw() * 125.0, 1.0 + throw() * 9.0, 1.0 + throw() * 9.0, throw() * 14.0);
        for i in z as usize..((z + long) as usize).min(n) { for j in x as usize..((x + wide) as usize).min(n) { h[i * n + j] = high as f32; } }
    }
    h.iter_mut().for_each(|h| *h += throw() as f32 * 0.3);
    let g = Ground::new(h, n, scale, vec![0], kinds(DIRT));
    let (mut met, mut more, mut less) = (0, (0.0, String::new()), (0.0, String::new()));
    for _ in 0..6_000 {
        let (x, z) = (5.0 + throw() * 65.0, 5.0 + throw() * 65.0);
        let middle = DVec3::new(x, g.height(x, z) + 0.5 + throw() * 9.0, z);
        let (turn, lean) = (throw() * 6.3, (throw() - 0.5) * 2.4);
        let axis = DVec3::new(turn.cos() * lean.cos(), lean.sin(), turn.sin() * lean.cos());
        let (one, ring) = (axis.any_orthonormal_vector(), RING[0]);
        let round: Vec<DVec3> = (0..36).map(|i| { let a = i as f64 / 36.0 * std::f64::consts::TAU; middle + (one * a.cos() + one.cross(axis) * a.sin()) * ring }).collect();
        if round.iter().any(|p| p.y < g.height(p.x, p.z)) { continue }
        let mut found = vec![];
        Bike::tyre(&g, middle, axis, ring, 0.0, &mut found);
        let deep = found.iter().map(|f| f.2).fold(0.0, f64::max);
        // how near the ground really comes to it, by trying every spot near it: it is solid from its top down
        let near = round.iter().flat_map(|p| (-12..=12).flat_map(move |i| (-12..=12).map(move |j| (p, i as f64 * 0.05, j as f64 * 0.05))))
            .map(|(p, i, j)| DVec3::new(j, (p.y - g.height(p.x + j, p.z + i)).max(0.0), i).length_squared()).fold(f64::MAX, f64::min).sqrt();
        let truth = (TYRE - near).max(0.0);
        met += (truth > 0.0) as usize;
        let tale = format!("{deep:.2} feet deep by its own account, {truth:.2} in truth, axis {axis:.2}");
        if deep - truth > more.0 { more = (deep - truth, tale.clone()); }
        if truth - deep > less.0 { less = (truth - deep, tale); }
    }
    assert!(met > 500 && more.0 < 0.2 && less.0 < 0.2, "of {met} wheels that touch something the worst are {} and {}", more.1, less.1);
}

#[test]
fn a_cliff_beside_it_stops_a_flying_bike_and_never_throws_it_back_faster() {
    let g = ground(|x, _| if x < 500.0 { 10.0 } else { 30.0 });
    // nose first, tail first, on its side and standing on its tail, slowly and fast, from well above the ground at the foot
    for (way, lean, nose) in [(-1.57, 0.0, 0.0), (1.57, 0.0, 0.0), (0.0, 0.0, 0.0), (0.0, 1.3, 0.0), (0.0, 0.2, 1.4), (-1.57, 0.0, -1.0)] {
        for speed in [4.0, 15.0, 40.0, 100.0] {
            let mut b = bike("");
            b.place(&g, DVec2::new(493.0, 500.0), way);
            b.at.y += 13.0;
            b.turn = b.turn * DQuat::from_rotation_z(-lean) * DQuat::from_rotation_x(nose);
            (b.go, b.spin) = (DVec3::new(speed, 0.0, 0.0), DVec3::ZERO);
            let all = |b: &Bike| b.go.length_squared() / 2.0 + GRAVITY * b.at.y;
            let (first, mut most) = (all(&b), f64::MIN);
            for _ in 0..200 {
                b.step(&g, &Solid::default(), &NONE);
                most = most.max(all(&b) - first);
                assert!(b.deep(&g).iter().all(|&d| d < 1.0), "facing {way}, leaning {lean}, nose {nose}, {speed} ft/s: {:?} feet inside it", b.deep(&g));
            }
            assert!(most < 60.0, "facing {way}, leaning {lean}, nose {nose}, {speed} ft/s: worth {:.0} feet more height than before", most / GRAVITY);
        }
    }
}

#[test]
fn a_helped_shock_takes_a_landing_before_its_end() {
    // the simulator's goes all the way in on more than half of the harder landings, and the rear sat on the ground
    let deepest = |help: f64, down: f64| {
        let (g, mut b) = (flat(), bike(""));
        b.setup.help = help;
        let s = State { at: DVec3::new(512.0, 12.6, 700.0), turn: DQuat::from_rotation_x(0.08), bars: 0.0, fork: 0.0, shock: 0.0, foot: false, ..b.state() };
        b.take(&s, DVec3::new(0.0, -down, -50.0), DVec3::ZERO, [0.0, 0.0, 0.0, 45.0, 45.0, 0.0, 0.0, 700.0]);
        let mut most = (0.0f64, 0.0f64);
        for _ in 0..64 { run(&mut b, &g, &NONE, STEP); most = (most.0.max(b.shock_share()), most.1.max(b.load[1])); }
        most
    };
    for down in [20.0, 22.0, 24.0] {
        let (own, helped) = (deepest(0.0, down), deepest(0.15, down));
        assert!(own.0 > 0.97, "at {down} the measured one goes to {:.2}", own.0);
        assert!((0.6..0.93).contains(&helped.0), "at {down} the helped one goes to {:.2}", helped.0);
    }
    // a hard one, which slammed into the end
    let (own, helped) = (deepest(0.0, 28.0), deepest(0.15, 28.0));
    assert!(helped.1 < own.1 * 0.8, "it hits with {:.0} pounds, not {:.0}", helped.1, own.1);
    // where it stands and on the gas it is the same shock
    let s = Setup { help: 0.15, ..setup("") };
    for x in [0.1, 0.3, 0.5] { assert_eq!(s.cushion(x, 5.0, 0.1), ((0.0, 0.0), (0.0, 0.0))); }
    assert!(s.cushion(1.0, 5.0, 0.1).0.0 > 500.0 && s.cushion(1.0, -5.0, 0.1).1 == (0.0, 0.0), "it does not hold the rear down");
    assert_eq!(s.cushion(1.0, 5.0, 0.7), ((0.0, 0.0), (0.0, 0.0)), "nor on the face of a jump");
    assert_eq!(setup("").cushion(1.1, 5.0, 0.1), ((0.0, 0.0), (0.0, 0.0)), "nothing without help");
}

#[test]
fn landings_press_fork_and_shock_in_as_recorded() {
    // every recorded landing at full gas on even ground, as if that were level and the way went north. The last moment in
    // the air: height over the ground, how it is turned, how it moves and turns, both wheels and the engine in radians a
    // second, the rider, the bars; then the gear; then the feet fork and shock have gone in at the next five records
    type Row = ([f64; 17], usize, [(f64, f64); 5]);
    #[rustfmt::skip]
    const ALL: [Row; 7] = [
        ([2.5, 0.0800, -0.0106, 0.0315, 0.9962, 0.00, -8.28, -56.36, 0.607, -0.309, -0.246, 46.3, 82.9, 806.9, 2.592, 0.477, 0.071], 4, [(0.009, 0.103), (0.018, 0.279), (0.000, 0.395), (0.045, 0.530), (0.117, 0.667)]),
        ([2.515, -0.0401, 0.0621, -0.0111, -0.9972, 0.00, -11.99, -49.58, -0.368, -0.218, -0.207, 44.0, 85.2, 1247.7, 2.649, 0.568, 0.514], 1, [(0.000, 0.000), (0.063, 0.314), (0.108, 0.694), (0.153, 0.877), (0.180, 0.958)]),
        ([3.741, 0.3420, 0.0074, -0.0523, 0.9382, 0.00, -12.19, -62.89, 0.322, 0.053, 0.264, 55.4, 76.2, 1256.6, 2.636, -0.230, -0.465], 1, [(0.000, 0.000), (0.000, 0.234), (0.027, 0.485), (0.000, 0.576), (0.000, 0.640)]),
        ([2.415, -0.0014, 0.0131, 0.0259, 0.9996, 0.00, -15.43, -45.30, -0.030, -0.088, 0.026, 38.5, 73.4, 1256.5, 2.650, 0.568, -0.323], 0, [(0.063, 0.026), (0.135, 0.631), (0.171, 0.994), (0.198, 1.075), (0.207, 1.066)]),
        ([2.674, 0.1119, -0.0579, -0.0453, 0.9910, 0.00, -15.68, -53.78, 0.329, -0.308, -0.082, 46.3, 96.2, 1256.0, 2.638, 0.579, 0.477], 3, [(0.000, 0.217), (0.027, 0.612), (0.009, 0.786), (0.126, 1.003), (0.162, 1.084)]),
        ([3.118, 0.1628, 0.1026, 0.0423, 0.9804, -0.00, -18.66, -68.85, 0.076, -0.325, -0.450, 60.9, 93.5, 1256.6, 2.652, 0.975, 0.373], 2, [(0.000, 0.094), (0.045, 0.585), (0.000, 0.840), (0.117, 0.904), (0.270, 1.039)]),
        ([2.538, -0.0504, 0.0631, 0.0810, -0.9934, -0.00, -21.41, -62.91, -0.028, -0.183, 0.165, 56.2, 85.2, 1256.5, 2.649, 0.583, 0.447], 1, [(0.000, 0.252), (0.216, 0.858), (0.350, 1.102), (0.359, 1.138), (0.296, 1.138)]),
    ];
    let g = flat();
    let mut off = Vec::new();
    for (v, gear, legs) in ALL {
        let mut b = bike("auto_dab=No\n");
        let s = State { at: DVec3::new(512.0, 10.0 + v[0], 700.0), turn: DQuat::from_xyzw(v[1], v[2], v[3], v[4]).normalize(), bars: v[16], fork: 0.0, shock: 0.0, gear: Some(gear), throttle: 1.0, foot: false, ..b.state() };
        b.take(&State { rider: s.turn * DVec3::new(0.0, v[14], v[15]), ..s }, DVec3::new(v[5], v[6], v[7]), DVec3::new(v[8], v[9], v[10]), [0.0, 0.0, 0.0, v[11], v[12], 0.0, 0.0, v[13]]);
        let is = legs.map(|_| {
            run(&mut b, &g, &Controls { throttle: 1.0, ..NONE }, 4.0 * STEP);
            (b.fork, LONG * (b.arm.sin() - LOW.sin()))
        });
        off.extend(is.iter().zip(&legs).flat_map(|(a, b)| [a.0 - b.0, a.1 - b.1]));
    }
    let mean = off.iter().sum::<f64>() / off.len() as f64;
    let far = (off.iter().map(|o| o * o).sum::<f64>() / off.len() as f64).sqrt();
    assert!(mean.abs() < 0.012 && far < 0.037, "in {mean:+.3} feet further than recorded, {far:.3} feet off");
}

#[test]
fn each_suspension_setting_does_what_it_says() {
    let force = |more: &str| { let s = setup(more); (s.fork.force(0.6).0, s.fork.force(1.1).0, s.shock.force(0.6).0) };
    let damp = |more: &str| { let s = setup(more); [s.fork.damping(0.5, 0.5).0, s.fork.damping(0.5, 8.0).0, -s.fork.damping(0.5, -0.5).0, -s.fork.damping(0.5, -8.0).0, s.shock.damping(0.5, 0.5).0, s.shock.damping(0.5, 8.0).0, -s.shock.damping(0.5, -0.5).0, -s.shock.damping(0.5, -8.0).0] };
    let usual = force("");
    assert!(force("fork_spring_rate_adjustment=50").0 < usual.0 && force("fork_preload_adjustment=90").0 > usual.0);
    assert!(force("fork_oil_level_adjustment=30").1 < usual.1 && force("fork_oil_level_adjustment=30").0 == usual.0, "oil only matters deep in the travel");
    assert!(force("shock_spring_rate_adjustment=80").2 > usual.2 && force("shock_preload_adjustment=80").2 > usual.2);
    let was = damp("");
    for (k, name) in ["fork_slow_compression_adjustment", "fork_compression_adjustment", "fork_slow_rebound_adjustment", "fork_rebound_adjustment", "shock_slow_compression_adjustment", "shock_compression_adjustment", "shock_slow_rebound_adjustment", "shock_rebound_adjustment"].into_iter().enumerate() {
        let less = damp(&format!("{name}=20"));
        assert!(less[k] < was[k] * 0.95, "{name}: {} {}", less[k], was[k]);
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

#[test]
fn the_stick_pushes_the_bars_the_same_way_at_every_speed() {
    // recorded laps with a foot out show pushes of the full strength at every speed from a walk on, and none that turns round
    for speed in [0.0, 2.0, 5.0, 7.0, 9.0, 12.0, 30.0] {
        for out in [None, Some(1.0), Some(-1.0)] {
            let mut b = bike("");
            (b.go, b.foot) = (DVec3::new(0.0, 0.0, -speed), out);
            let push = |steer: f64| b.push_on_bars(&Controls { steer, ..NONE });
            assert!((push(1.0) - push(0.0) - 100.0).abs() < 1e-6 && (push(0.0) - push(-1.0) - 100.0).abs() < 1e-6, "at {speed} ft/s, foot {out:?}: {} {}", push(1.0), push(-1.0));
        }
    }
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
    // always when it is slower than fifteen feet a second, and at 45 degrees of lean
    assert_eq!((at("", 0.0, 14.9), at("", 0.0, 15.1)), (Some(1.0), None));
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

/// How hard the leg can push against a bike that tips on to the right, with the bars held so far into the lean: radians a
/// second each second, from two ticks with it and without.
fn rights(g: &Ground, lean: f64, speed: f64, bars: f64) -> f64 {
    let after = |most: f64| {
        let mut b = leaning(g, lean, speed);
        b.body.boot.most *= most;
        (b.bars, b.spin.z) = (-bars, -0.2);
        b.at.y -= b.body.sinks(ALL / 2.0); // as deep in the ground as its weight presses it
        b.lead = Some(Lead { bars: Some((-bars, 0.0)), wheels: None, rider: (b.rider, DVec2::ZERO) });
        run(&mut b, g, &NONE, 2.0 * STEP);
        -b.spin.z
    };
    (after(0.0) - after(1.0)) / (2.0 * STEP)
}

#[test]
fn a_foot_pushes_as_hard_as_in_recorded_laps() {
    let g = flat();
    // only with the bars turned into the lean, and the harder the further they are: half of the recorded pushes against
    // tipping bikes are under 3, 8 and 18 at the last three angles, four in five under 5, 11 and 25
    let at = |bars: f64| rights(&g, 46.0, 11.0, bars);
    let (away, little, some, more, much) = (at(-0.3), at(0.24), at(0.305), at(0.365), at(0.455));
    assert!(away.abs() < 0.1 && little.abs() < 0.1, "bars out of the lean {away:.1}, hardly into it {little:.1}");
    assert!((3.0..6.0).contains(&some) && (8.0..14.0).contains(&more) && (18.0..28.0).contains(&much), "{some:.1}, {more:.1}, {much:.1}");
    // a bike far over gets more of it: four in five pushes are under 8 and 14 at these two leans
    let (up, over) = (rights(&g, 33.0, 11.0, 0.365), rights(&g, 58.0, 11.0, 0.365));
    assert!((5.0..11.0).contains(&up) && (11.0..18.0).contains(&over), "{up:.1}, {over:.1}");
    // up to fifteen feet a second
    let (below, above) = (rights(&g, 46.0, 14.7, 0.4), rights(&g, 46.0, 15.3, 0.4));
    assert!(below > 5.0 && above == 0.0, "{below:.1}, {above:.1}");
    // and at a walk whatever the bars do
    for bars in [-0.3, 0.0, 0.3] {
        let walks = rights(&g, 46.0, 2.0, bars);
        assert!((9.0..18.0).contains(&walks), "at a walk with the bars at {bars}: {walks:.1}");
    }
}

#[test]
fn a_bike_far_over_in_a_slow_corner_comes_up_again() {
    // the rider lets go of the stick: the bars fall into the lean, and there the foot finds its hold
    let g = flat();
    for speed in [5.0, 8.0, 11.0] {
        let mut b = leaning(&g, 50.0, speed);
        let mut most = 0.0f64;
        for _ in 0..192 { b.step(&g, &Solid::default(), &NONE); most = most.max(b.lean().to_degrees()); }
        assert!(most < 66.0 && b.lean().to_degrees() < 30.0, "at {speed} ft/s it goes over to {most:.0} degrees and is at {:.0} after a second and a half", b.lean().to_degrees());
    }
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
    b.gear = 1;
    b.rates[CRANK - 6] = b.rates[REAR - 6] * b.ratio(1);
    b
}

#[test]
fn a_slide_keeps_its_way_over_the_ground_and_not_the_wheels() {
    // 63,427 pairs of recorded moments: the way a tyre slides stays where it is over the ground, but for what comes from
    // its round tyre touching elsewhere as it turns, and for 0.17 of what is missing to its balance
    let g = flat();
    for (lean, speed, spin, out) in [(0.45, 35.0, 16.0, 5.0), (0.75, 32.0, 20.0, 5.0), (0.75, 24.0, 26.0, 9.0), (0.78, 30.0, 14.0, 0.0), (0.3, 50.0, 12.0, 8.0), (0.3, 60.0, 20.0, 10.0)] {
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
            goes -= turned(slide, slide2) * size;
            let (turn, (sine, cosine), wheel) = (-turned(ahead, ahead2), b.lean().sin_cos(), b.go.length());
            let round = 0.75 * sine * sine / (0.75 + TYRE * cosine) * (wheel + back.x) * turn;
            let thrown = 0.17 * cosine * (cosine * wheel * turn - 32.0 * sine * STEP);
            law += (round + thrown) * back.x / size;
        }
        // feet a second over a sixteenth of a second; the wheel itself turned by twenty to forty in that time
        assert!((goes - law).abs() < 0.06, "leaning {:.2} at {:.1}, sliding {}: its way changed by {goes:.2} feet a second instead of {law:.2}", b.lean(), b.go.length(), sliding(&b));
    }
}

#[test]
fn a_sliding_tyre_pushes_no_harder_than_the_dirt_can_take() {
    // 10,779 recorded moments at full gas: up to 40 degrees of lean a spinning wheel pushes with all that presses on
    // it, and the further a turn leans the bike the more that is; from there on it gets what the track says the dirt holds,
    // and a little more the further over it lies
    let g = flat();
    for (lean, speed, spin, out, capped) in [(0.2, 32.0, 14.0, 0.0, false), (0.4, 32.0, 20.0, 5.0, false), (0.72, 25.0, 20.0, 0.0, true), (0.84, 25.0, 20.0, 0.0, true), (0.9, 40.0, 14.0, -4.0, true), (0.96, 25.0, 20.0, 0.0, true)] {
        let mut b = power_slide(&g, lean, speed, spin, out);
        b.step(&g, &Solid::default(), &Controls { throttle: 1.0, ..NONE });
        let p = b.prints.iter().find(|p| p.wheel == 1).expect("the rear wheel is on the ground");
        let (slip, force) = (p.slide.length(), p.force / p.load);
        // the wheel stands on the ground at its lean, held up by the ground and by what pushes it into the turn
        let (sine, cosine) = b.lean().sin_cos();
        let pressed = cosine - force.dot(p.along.cross(p.up)) * sine;
        let dirt = g.kind(b.at.x, b.at.z).grip(slip, -slip) + 0.4 * (1.0 / cosine - 1.3).max(0.0);
        let push = force.dot(p.slide) / slip;
        assert!((pressed > dirt) == capped, "leaning {lean}: {pressed:.3} press on it and the dirt takes {dirt:.3}");
        assert!((push - pressed.min(dirt)).abs() < 0.03, "leaning {lean}: it pushes with {push:.3} of its load, where {pressed:.3} press on it and the dirt takes {dirt:.3}");
    }
}

#[test]
fn a_wheel_rolls_on_the_outside_of_its_tyre_however_deep_it_presses() {
    let g = flat();
    for firm in [1.6e6, 2e5] {
        let mut b = bike("");
        b.body.firm = firm;
        b.place(&g, DVec2::new(400.0, 800.0), 0.0);
        b.push(50.0);
        run(&mut b, &g, &Controls { clutch: 1.0, ..NONE }, 1.0);
        for (w, ring) in [(FRONT, RING[0]), (REAR, RING[1])] {
            let turns = b.rates[w - 6] * (ring + TYRE);
            assert!((turns - b.go.length()).abs() < 0.12, "ground of {firm}, wheel {}: {turns:.2} at {:.2} ft/s", w - FRONT, b.go.length());
        }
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
    (b.gear, b.rates[REAR - 6]) = (0, 50.0);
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
    b.gear = 0;
    for _ in 0..3 * 128 {
        b.go *= 0.8; // something holds it, as the starting gate does
        b.step(&g, &Solid::default(), &Controls { throttle: 1.0, ..NONE });
    }
    assert!(b.go.length() < 5.0 && b.rates[REAR - 6] > 30.0, "{:.1} ft/s with the wheel at {:.0}", b.go.length(), b.rates[REAR - 6]);
    assert_eq!(b.gear, 0);
}

#[test]
fn automatic_gears_go_up_as_soon_as_the_next_one_pulls_harder() {
    let g = flat();
    for name in ["crf450(2018)", "250sxf(2018)", "125sx(2018)", "250sx(2018)"] {
        let mut b = Bike::new(name, setup("auto_shift=Yes"));
        b.place(&g, DVec2::new(512.0, 1000.0), 0.0);
        run(&mut b, &g, &NONE, 1.0);
        let pull = |b: &Bike, gear: usize| b.engine.torque(b.rates[REAR - 6] * b.ratio(gear) * 30.0 / std::f64::consts::PI, 1.0) * b.ratio(gear);
        let (mut gear, mut seen) = (b.gear, 0);
        for k in 0..12 * 128 {
            let was = (pull(&b, gear), pull(&b, gear + 1), b.go.length());
            b.step(&g, &Solid::default(), &Controls { throttle: 1.0, lean: -0.6, ..NONE });
            if b.at.z < 100.0 { b.at.z += 800.0; }
            let is = b.gear;
            if is != gear {
                assert!(is == gear + 1, "{name}: only up while it speeds up, not from {} to {} after {:.1} s", gear + 1, is + 1, k as f64 * STEP);
                assert!(was.1 > was.0 * 0.98, "{name}: gear {} would still pull harder: {:.0} against {:.0}", gear + 1, was.0, was.1);
                seen += 1;
            } else if gear + 2 < b.engine.gears.len() && b.go.length() > 48.0 {
                assert!(was.1 < was.0 * 1.1, "{name}: gear {} pulls {:.0}, the next one {:.0} at {:.0} ft/s", gear + 1, was.0, was.1, was.2);
            }
            gear = is;
        }
        assert!(seen >= 3, "{name}: {seen} changes");
    }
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
    assert!((30.0..62.0).contains(&at[0]) && (60.0..100.0).contains(&at[1]), "after 2 and 4 seconds {at:?}");
    let mph = b.go.length() / MPH;
    assert!((95.0..125.0).contains(&mph), "tops out at {mph:.0} miles an hour in gear {}", b.gear + 1);
    assert!(b.up() && b.gear == 4);
}

#[test]
fn the_clutch_holds_the_engine_where_it_was_measured() {
    // with the throttle open and the wheel too slow, it stays near where the clutch can carry it
    let g = flat();
    let mut b = bike("");
    b.place(&g, DVec2::new(512.0, 900.0), 0.0);
    run(&mut b, &g, &NONE, 1.0);
    b.gear = 2;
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
    b.gear = 2;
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
        b.gear = 0;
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
    b.gear = 0;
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
        b.gear = 2;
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

/// How fast it leans at most, in radians a second, on the way from upright to 40 degrees with the stick held all the way over.
fn leans(speed: f64) -> f64 {
    let g = flat();
    let mut b = bike("");
    rolling(&mut b, &g, speed);
    run(&mut b, &g, &Controls { throttle: 0.25, ..NONE }, 0.25);
    let c = Controls { throttle: 0.25, steer: 1.0, ..NONE };
    let mut most = 0f64;
    for _ in 0..200 {
        b.step(&g, &Solid::default(), &c);
        most = most.max(b.spin.z.abs());
        if b.lean().abs() > 40f64.to_radians() { return most }
    }
    panic!("at {speed} ft/s it does not get to 40 degrees");
}

#[test]
fn a_full_stick_leans_the_bike_as_fast_as_recorded_ones_go_also_when_it_is_fast() {
    // one recorded moment in fifty is faster than 2.0 to 2.5 radians a second, at every speed from 30 to 90 feet a second
    for speed in [35.0, 50.0, 65.0, 80.0] {
        let most = leans(speed);
        assert!((2.0..2.8).contains(&most), "at {speed} ft/s: {most:.2}");
    }
}

#[test]
fn a_spinning_front_wheel_hardly_turns_the_bars_of_a_rolling_bike() {
    // with the stick let go in the air recorded bars go a little into the roll's outside, and not into the roll as on a real one
    let g = flat();
    let mut b = bike("");
    rolling(&mut b, &g, 50.0);
    b.at.y += 200.0;
    b.spin = DVec3::new(0.0, 0.0, -1.5);
    run(&mut b, &g, &NONE, 0.16);
    assert!((0.0..0.04).contains(&b.bars), "{:.3} to the left", b.bars);
}

fn helped(help: f64) -> Bike {
    Bike::new("crf450(2018)", Setup { help, auto_shift: true, ..setup("") })
}

/// Rides at a speed with the stick where it is told, and gives time, lean and height of each step.
fn steered(b: &mut Bike, g: &Ground, speed: f64, seconds: f64, stick: impl Fn(f64) -> f64) -> Vec<(f64, f64)> {
    rolling(b, g, speed);
    (0..(seconds / STEP) as usize).map(|k| {
        let t = k as f64 * STEP;
        let gas = ((speed - b.go.length()) * 0.5 + 0.15).clamp(0.0, 1.0);
        b.step(g, &Solid::default(), &Controls { throttle: gas, steer: stick(t), ..NONE });
        (t, b.lean().to_degrees())
    }).collect()
}

#[test]
fn a_helping_rider_leans_as_far_as_the_stick_and_no_further() {
    let g = flat();
    for speed in [20.0, 35.0, 50.0] {
        let all = steered(&mut helped(0.8), &g, speed, 5.0, |t| if t < 3.0 { 1.0 } else { 0.0 });
        let soon = all.iter().find(|a| a.1 > 30.0).unwrap().0;
        let most = all.iter().map(|a| a.1).fold(0.0, f64::max);
        let (held, free) = (all[(2.9 / STEP) as usize].1, all[(3.7 / STEP) as usize].1);
        assert!(soon < 0.35 && most < 68.0 && held > 40.0, "{speed}: {soon} {most} {held}");
        assert!(free.abs() < 6.0 && all.iter().all(|a| a.1 > -8.0), "{speed}: upright again when it is let go, {free}");
        let half = steered(&mut helped(0.8), &g, speed, 3.0, |_| 0.4);
        assert!((10.0..35.0).contains(&half.last().unwrap().1), "{speed}: {}", half.last().unwrap().1);
    }
}

#[test]
fn a_helping_rider_swings_it_from_side_to_side_without_falling() {
    let g = flat();
    let swing = |help: f64| steered(&mut helped(help), &g, 35.0, 8.0, |t| if (t / 0.7) as usize % 2 == 0 { 1.0 } else { -1.0 });
    let far = |a: &[(f64, f64)]| a.iter().map(|a| a.1.abs()).fold(0.0, f64::max);
    let all = swing(0.8);
    assert!(far(&all) < 70.0 && all.iter().any(|a| a.1 < -35.0) && all.iter().any(|a| a.1 > 35.0), "{}", far(&all));
    assert!(far(&swing(0.0)) > 80.0, "as the simulator has it that takes skill");
}

#[test]
fn a_helping_rider_brings_it_down_on_its_wheels() {
    let g = flat();
    let land = |help: f64| {
        let mut b = helped(help);
        rolling(&mut b, &g, 45.0);
        b.at.y += 14.0;
        b.go.y = 8.0;
        b.turn *= DQuat::from_rotation_z(-0.5) * DQuat::from_rotation_x(0.45);
        run(&mut b, &g, &NONE, 1.15); // just before it touches
        let n = (b.turn * -DVec3::Z).y.asin();
        (b.lean().abs().to_degrees(), n.abs().to_degrees())
    };
    let (with, without) = (land(0.8), land(0.0));
    assert!(with.0 < 10.0 && with.1 < 14.0, "{with:?}");
    assert!(without.0 > 20.0 && without.1 > 12.0, "{without:?}");
}

#[test]
fn a_helping_rider_corners_as_tight_as_the_lean_allows() {
    let g = flat();
    for speed in [20.0, 35.0, 50.0] {
        let mut b = helped(0.8);
        let all = steered(&mut b, &g, speed, 2.5, |_| 1.0);
        let (lean, v, way) = (all.last().unwrap().1.to_radians(), b.go.length(), b.go.x.atan2(-b.go.z));
        let ride = steered_on(&mut b, &g, speed, 0.25, 1.0);
        let round = ride / (b.go.x.atan2(-b.go.z) - way).rem_euclid(std::f64::consts::TAU);
        let needs = v * v / (32.0 * lean.tan());
        assert!(round < needs * 2.0 && round > needs * 0.6, "{speed}: {round} feet around, leaning for {needs}");
    }
}

/// Goes on, and gives how many feet.
fn steered_on(b: &mut Bike, g: &Ground, speed: f64, seconds: f64, stick: f64) -> f64 {
    (0..(seconds / STEP) as usize).map(|_| {
        let gas = ((speed - b.go.length()) * 0.5 + 0.15).clamp(0.0, 1.0);
        b.step(g, &Solid::default(), &Controls { throttle: gas, steer: stick, ..NONE });
        b.go.length() * STEP
    }).sum()
}

#[test]
fn a_helping_rider_leaves_whips_to_the_player_until_it_comes_down() {
    let g = flat();
    let whip = |help: f64| {
        let mut b = helped(help);
        rolling(&mut b, &g, 50.0);
        b.at.y += 25.0;
        b.go.y = 20.0; // two seconds of flight
        let (mut bars, mut lean): (f64, f64) = (0.0, 0.0);
        for k in 0..(1.95 / STEP) as usize {
            b.step(&g, &Solid::default(), &Controls { steer: if (k as f64) * STEP < 0.7 { 1.0 } else { 0.0 }, ..NONE });
            if (k as f64) * STEP < 1.2 { (bars, lean) = (bars.max(b.bars.abs()), lean.max(b.lean().abs())); }
        }
        (bars.to_degrees(), lean.to_degrees(), b.lean().abs().to_degrees())
    };
    let (own, with) = (whip(0.0), whip(0.15));
    assert!(with.1 > own.1 * 0.2, "it leans, if not as far as without: {with:?} {own:?}");
    assert!(with.2 < 15.0 && with.2 < own.2, "and straight when it lands: {with:?} {own:?}");
}

/// A bowl whose inside leans 38 degrees toward its middle, from 40 feet out to 70.
fn bowl() -> Ground {
    ground(|x, z| { let far = DVec2::new(x - 512.0, z - 512.0).length(); 10.0 + 0.78 * (far - 40.0).clamp(0.0, 40.0) })
}

#[test]
fn a_helping_rider_leans_into_a_berm_as_far_as_it_holds() {
    // round it to the left at 50 ft/s, which takes 1.5 g: the lean for that is 56 degrees, past what flat dirt holds
    let g = bowl();
    let mut b = helped(0.8);
    b.place(&g, DVec2::new(512.0 + 39.0, 512.0), 0.0);
    run(&mut b, &g, &NONE, 0.3);
    b.push(50.0);
    let (mut most, mut widest) = (0.0f64, 0.0f64);
    for _ in 0..(3.0 / STEP) as usize {
        let gas = ((50.0 - b.go.length()) * 0.5 + 0.2).clamp(0.0, 1.0);
        b.step(&g, &Solid::default(), &Controls { throttle: gas, steer: -1.0, ..NONE });
        most = most.max(b.lean().abs());
        widest = widest.max(DVec2::new(b.at.x - 512.0, b.at.z - 512.0).length());
    }
    assert!(most > 1.05 && most < 1.4, "it leans {:.0} degrees", most.to_degrees());
    assert!(widest < 72.0, "it runs {widest:.0} ft out of a bowl of 80");
}

/// Flat, and then a bank that is higher to the right by so many degrees, all of it after 25 feet.
fn banked(degrees: f64) -> Ground {
    let up = degrees.to_radians().tan();
    let h = (0..513 * 513).map(|k| { let (x, z) = ((k % 513) as f64 * 2.0 - 512.0, (k / 513) as f64 * 2.0); (100.0 + up * x * ((480.0 - z) / 25.0).clamp(0.0, 1.0)) as f32 }).collect();
    Ground::new(h, 513, 2.0, vec![], vec![])
}

#[test]
fn a_helping_rider_does_not_lay_it_down_on_a_bank_that_rises_inside_the_corner() {
    // two real falls: the stick held to the right, 54 degrees over as on the flat, and the ground tilted 34 to 41 degrees against it
    for (speed, degrees) in [(44.0, 34.0), (60.0, 34.0), (60.0, 41.0)] {
        let g = banked(degrees);
        for help in [0.2, 0.8] {
            let mut b = helped(help);
            b.place(&g, DVec2::new(512.0, 510.0), 0.0);
            run(&mut b, &g, &NONE, 0.3);
            b.push(speed);
            let mut least = 1.0f64;
            for _ in 0..(2.5 / STEP) as usize {
                let gas = ((speed - b.go.length()) * 0.5 + 0.2).clamp(0.0, 1.0);
                b.step(&g, &Solid::default(), &Controls { throttle: gas, steer: 1.0, ..NONE });
                least = least.min((b.turn * DVec3::Y).dot(g.normal(b.at.x, b.at.z)));
            }
            assert!(least > 0.35, "at {speed} ft/s on {degrees} degrees with help {help}: {:.0} degrees over the ground", least.acos().to_degrees());
        }
    }
}

/// Flies level for a second and a half, and gives how it went: lean, nose to the right of its flight, and how fast it pitched.
fn flown(b: &mut Bike, g: &Ground, up: f64, stick: impl Fn(f64) -> f64) -> Vec<(f64, f64, f64)> {
    rolling(b, g, 50.0);
    b.at.y += 5.0;
    b.turn = DQuat::from_rotation_x(up);
    b.go = DVec3::new(0.0, 22.0, -50.0);
    b.load = [0.0; 2];
    let mut o = vec![];
    while b.load[0] + b.load[1] == 0.0 && o.len() < 400 {
        b.step(g, &Solid::default(), &Controls { steer: stick(o.len() as f64 * STEP), ..NONE });
        let w = b.turn.inverse() * b.go;
        o.push((b.lean(), f64::atan2(-w.x, -w.z), b.spin.x));
    }
    o
}

#[test]
fn the_stick_leans_a_bike_in_the_air_and_letting_go_brings_it_back() {
    let g = flat();
    for side in [-1.0, 1.0] {
        let way = |t: f64| if t < 0.75 { side } else { 0.0 };
        let o = flown(&mut helped(0.15), &g, 0.0, way);
        let (lean, nose) = o.iter().fold((0.0f64, 0.0f64), |m, r| (m.0.max((r.0 * o[60].0.signum()).abs()), m.1.max(r.1.abs())));
        assert!((0.08..0.7).contains(&lean) && (0.01..0.7).contains(&nose), "leans {:.0} and turns {:.0} degrees", lean.to_degrees(), nose.to_degrees());
        assert!(o[80].0 * o[80].1 > 0.0, "the nose goes the way it leans");
        let end = o.last().unwrap();
        assert!(end.0.abs() < 0.2 && end.1.abs() < 0.2, "it lands leaning {:.0} and {:.0} degrees sideways", end.0.to_degrees(), end.1.to_degrees());
    }
}

#[test]
fn a_helping_rider_brings_the_nose_down_gently() {
    let g = flat();
    let o = flown(&mut helped(0.8), &g, 0.5, |_| 0.0);
    let fast = o.iter().map(|r| r.2.abs()).fold(0.0, f64::max);
    assert!(fast < 1.0, "the nose goes round at {fast:.1} radians a second");
}

#[test]
fn a_brake_grabbed_in_the_air_does_not_put_a_helped_bike_on_its_nose() {
    let g = flat();
    let lowest = |help: f64| {
        let mut b = helped(help);
        rolling(&mut b, &g, 55.0);
        b.at.y += 10.0;
        b.go.y = 40.0; // two and a half seconds of flight
        let mut low = 0.0f64;
        for k in 0..(2.4 / STEP) as usize {
            b.step(&g, &Solid::default(), &Controls { front: 1.0, rear: if k < 60 { 1.0 } else { 0.0 }, ..NONE });
            low = low.min((b.turn * -DVec3::Z).y.asin().to_degrees());
        }
        (low, (b.turn * -DVec3::Z).y.asin().to_degrees())
    };
    let (own, with) = (lowest(0.0), lowest(0.8));
    assert!(own.0 < -60.0, "without help it goes on turning: {own:?}");
    assert!(with.0 > -40.0, "with help it dips and no more: {with:?}");
    assert!(with.1.abs() < 17.0, "and is near enough level to land: {with:?}");
}

#[test]
fn a_helping_rider_catches_a_slide_before_the_rear_comes_round() {
    let g = flat();
    let slid = |help: f64| {
        let mut b = helped(help);
        steered(&mut b, &g, 45.0, 0.5, |_| 1.0);
        b.spin.y += b.lean().signum() * -5.0; // kicked out, as by a bump
        let mut most = 0.0f64;
        while b.go.length() > 12.0 && b.lean().abs() < 1.45 {
            b.step(&g, &Solid::default(), &Controls { rear: 1.0, steer: 1.0, ..NONE });
            let w = b.turn.inverse() * b.go;
            most = most.max(f64::atan2(w.x, -w.z).abs().to_degrees());
        }
        most
    };
    let most = slid(0.8);
    assert!((25.0..62.0).contains(&most), "with the rear wheel locked in a corner it slides {most:.0} degrees");
}

#[test]
fn a_helping_rider_lands_a_little_crooked_at_worst() {
    let g = flat();
    let land = |turn: DQuat| {
        let mut b = helped(0.8);
        rolling(&mut b, &g, 45.0);
        b.at.y += 14.0;
        b.go.y = 8.0;
        b.turn *= turn;
        run(&mut b, &g, &NONE, 1.15);
        (b.lean().abs().to_degrees(), (b.turn * -DVec3::Z).y.asin().to_degrees())
    };
    let (lean, nose) = (land(DQuat::from_rotation_z(-0.13)).0, land(DQuat::from_rotation_x(0.2)).1);
    assert!(lean < 12.0 && nose.abs() < 16.0, "leans {lean:.0}, nose {nose:.0} degrees up");
}

#[test]
fn a_helping_rider_leans_well_over_in_slow_corners_too() {
    // recorded at 15 ft/s: 37 degrees in the middle, 63 at most
    let g = flat();
    let all = steered(&mut helped(0.8), &g, 15.0, 2.0, |_| 1.0);
    let lean = all.last().unwrap().1;
    assert!((38.0..50.0).contains(&lean), "{lean:.0} degrees at 15 ft/s");
}

#[test]
fn a_rider_who_helps_little_still_lands_with_the_bars_straight() {
    // from kept falls: the stick held over in the air, the bars at the stop, and thrown over as it came down
    let g = flat();
    let land = |help: f64| {
        let mut b = helped(help);
        let o = flown(&mut b, &g, 0.0, |_| 1.0);
        let w = b.turn.inverse() * b.go;
        ((b.bars - f64::atan2(-w.x, -w.z)).abs().to_degrees(), o.last().unwrap().0.abs().to_degrees())
    };
    let (own, with) = (land(0.0), land(0.2));
    assert!(own.0 > 30.0, "{own:?}");
    assert!(with.0 < 25.0 && with.1 < 35.0, "well clear of the stop at 45: {with:?}");
}

#[test]
fn a_rider_who_helps_little_does_not_let_it_tip_over_slowly() {
    let g = flat();
    let far = |help: f64, speed: f64| steered(&mut helped(help), &g, speed, 3.0, |_| 1.0).iter().map(|a| a.1).fold(0.0, f64::max);
    for speed in [22.0, 32.0, 50.0] {
        let (own, with) = (far(0.0, speed), far(0.2, speed));
        assert!(own > 75.0 && with < 70.0, "{speed}: {own:.0} {with:.0}");
    }
}

#[test]
fn a_rider_who_helps_little_leaves_an_upright_bike_to_the_player() {
    // knocked a little on a straight, it wanders nearly as far as with nobody helping
    let g = flat();
    let far = |help: f64| {
        let mut b = helped(help);
        rolling(&mut b, &g, 35.0);
        b.spin.z = -1.2;
        (0..32).fold(0.0f64, |most, _| { b.step(&g, &Solid::default(), &Controls { throttle: 0.3, ..NONE }); most.max(b.lean()) }).to_degrees()
    };
    let (own, little, much) = (far(0.0), far(0.2), far(0.8));
    assert!((little - own).abs() < (much - own).abs() * 0.8, "{own:.1} {little:.1} {much:.1}");
    assert!(Setup { help: 0.0, ..setup("") }.catches() == 0.0, "none at all is the simulator's bike");
}

/// Rides into a corner, is knocked, and gives the farthest lean and the farthest slide of what follows, in degrees.
fn knocked(help: f64, knock: DVec3, seconds: f64, after: Controls) -> (f64, f64) {
    let g = flat();
    let mut b = helped(help);
    steered(&mut b, &g, 45.0, 0.5, |_| 1.0);
    b.spin += knock * b.lean().signum();
    (0..(seconds / STEP) as usize).fold((0.0f64, 0.0f64), |most, _| {
        b.step(&g, &Solid::default(), &after);
        let w = b.turn.inverse() * b.go;
        (most.0.max(b.lean().abs().to_degrees()), most.1.max(f64::atan2(w.x, -w.z).abs().to_degrees()))
    })
}

#[test]
fn a_rider_who_helps_little_gets_it_up_again_from_far_over_in_a_corner() {
    // simulated falls lay down this far on rough ground and skated on with the stick held
    let g = flat();
    let after = |help: f64, lean: f64, seconds: f64| {
        let mut b = helped(help);
        steered(&mut b, &g, 40.0, 0.5, |_| 1.0);
        b.turn *= DQuat::from_rotation_z(b.lean() - lean);
        for _ in 0..(seconds / STEP) as usize { b.step(&g, &Solid::default(), &Controls { steer: 1.0, throttle: 0.5, ..NONE }); }
        b.lean().to_degrees()
    };
    // nobody can hold it at 74 degrees, but from 64 a leg and the bars bring it back
    let (soon, later) = (after(0.2, 1.12, 0.4), after(0.2, 1.12, 1.0));
    assert!(soon < 66.0 && (45.0..62.0).contains(&later), "from 64 degrees over to {soon:.0}, and {later:.0} after a second");
}

#[test]
fn a_rider_who_helps_little_leaves_slides_alone_until_they_go_round() {
    let brakes = Controls { rear: 1.0, steer: 1.0, ..NONE };
    let (own, with) = (knocked(0.0, DVec3::NEG_Y * 5.0, 0.8, brakes).1, knocked(0.2, DVec3::NEG_Y * 5.0, 0.8, brakes).1);
    assert!(with < 62.0 && own > with + 8.0, "one that goes round is caught: {own:.0} without, {with:.0} with");
    // the rear steps out a little on the gas; nobody but the player takes it back
    let little = |help: f64, kick: f64| {
        let g = flat();
        let mut b = helped(help);
        steered(&mut b, &g, 35.0, 0.25, |_| 0.4);
        b.spin.y -= kick * b.lean().signum();
        (0..32).fold(0.0f64, |most, _| {
            b.step(&g, &Solid::default(), &Controls { throttle: 1.0, steer: 0.4, ..NONE });
            let w = b.turn.inverse() * b.go;
            most.max(f64::atan2(w.x, -w.z).abs().to_degrees())
        })
    };
    let far = little(0.2, 5.0);
    assert!((12.0..40.0).contains(&far), "one of thirty degrees stays the player's to play with: {far:.0}");
}

#[test]
fn a_rider_who_helps_little_turns_as_the_lean_allows() {
    // held up by the rider while the stick still pushed the bars outward, it lay over and hardly turned
    let g = flat();
    let turns = |speed: f64, stick: f64| {
        let mut b = helped(0.2);
        steered(&mut b, &g, speed, 1.2, |_| stick);
        let was = flat_way(&b);
        steered_on(&mut b, &g, speed, 0.5, stick);
        // how fast it goes round, of what would balance it at this lean
        was.angle_to(flat_way(&b)).abs() / 0.5 / (32.2 * b.lean().abs().tan() / b.go.length())
    };
    for (speed, stick) in [(18.0, 1.0), (30.0, 1.0), (45.0, 1.0), (18.0, 0.6), (35.0, 0.6)] {
        let share = turns(speed, stick);
        assert!((0.42..1.25).contains(&share), "at {speed} ft/s and {stick} of the stick it turns {share:.2} of that");
    }
}

fn flat_way(b: &Bike) -> DVec2 {
    DVec2::new(b.go.x, b.go.z)
}

#[test]
fn a_rider_who_helps_little_goes_round_as_tight_as_the_dirt_holds() {
    // it lay over by 56 degrees and made less than half the turn that belongs to it: 39 feet at 30 ft/s
    let g = flat();
    for (speed, most) in [(22.0, 17.5), (30.0, 32.0), (40.0, 58.0), (55.0, 115.0)] {
        let mut b = helped(0.2);
        steered(&mut b, &g, speed, 2.5, |_| 1.0);
        let was = flat_way(&b);
        steered_on(&mut b, &g, speed, 0.5, 1.0);
        let round = b.go.length() * 0.5 / was.angle_to(flat_way(&b)).abs();
        assert!(round < most, "{round:.0} feet at {speed} ft/s");
    }
}

#[test]
fn the_stick_takes_it_quickly_from_side_to_side() {
    let g = flat();
    // through an S: from one side to the other
    let mut b = helped(0.2);
    steered(&mut b, &g, 32.0, 1.2, |_| 1.0);
    let over = (0..200).find(|_| { steered_on(&mut b, &g, 32.0, STEP * 1.01, -1.0); b.lean() < -0.6 }).map_or(9.0, |k| k as f64 * STEP);
    assert!(over < 0.59, "{over:.2} s from side to side");
}

#[test]
fn at_little_help_the_turn_carries_the_bike() {
    // part of the stick still pushed the bars outward, and it lay over further than the turn it made
    let g = flat();
    for speed in [35.0, 50.0] {
        let mut b = helped(0.2);
        steered(&mut b, &g, speed, 1.5, |_| 1.0);
        let was = flat_way(&b);
        steered_on(&mut b, &g, speed, 0.5, 1.0);
        let share = was.angle_to(flat_way(&b)).abs() / 0.5 / (32.2 * b.lean().abs().tan() / b.go.length());
        assert!((0.82..1.1).contains(&share), "at {speed} ft/s {share:.2} of it");
    }
}

/// How fast it is and how much gas the engine gets after a while with the gas held wide open.
fn wide_open(help: f64, speed: f64, stick: f64, seconds: f64) -> (f64, f64) {
    let g = flat();
    let mut b = helped(help);
    rolling(&mut b, &g, speed);
    run(&mut b, &g, &Controls { throttle: 1.0, steer: stick, ..NONE }, seconds);
    (b.go.length(), b.gas)
}

#[test]
fn in_a_fast_corner_the_rider_does_not_let_the_gas_carry_it_wide() {
    // from kept falls: the stick right over and the gas wide open, from 24 to 42 mph in the middle of a corner
    let (fast, gas) = wide_open(0.2, 40.0, 1.0, 1.2);
    assert!(fast < 60.0 && (0.55..0.75).contains(&gas), "{fast:.0} ft/s with {gas:.2} of the gas");
    assert!(wide_open(0.2, 40.0, 0.5, 1.2).1 > 0.99, "half the stick leaves all of it");
    assert!(wide_open(0.2, 40.0, 0.0, 1.2).1 > 0.99, "and so does a straight");
    assert!(wide_open(0.0, 40.0, 1.0, 0.4).1 > 0.99, "nobody helps");
    assert!(wide_open(0.2, 16.0, 1.0, 0.15).1 > 0.99, "a slow one is left with the gas opened");
}

#[test]
fn a_whip_leaves_the_gas_alone() {
    let g = flat();
    let mut b = helped(0.2);
    rolling(&mut b, &g, 50.0);
    b.at.y += 25.0;
    b.go.y = 20.0;
    run(&mut b, &g, &Controls { throttle: 1.0, steer: 1.0, ..NONE }, 0.8);
    assert!(b.lean().abs() > 0.1 && b.gas > 0.99, "{} {}", b.lean(), b.gas);
}

/// How far the nose points to the inside of the corner it leans into, against where it goes.
fn nose_in(b: &Bike) -> f64 {
    let way = b.turn.inverse() * b.go;
    f64::atan2(-way.x, -way.z.min(-1.0)) * b.lean().signum()
}

/// The furthest the nose points out of a corner, from a second into one on, until it is slow. A tight one has it out a little by itself.
fn nose_out(help: f64, speed: f64, more: impl Fn(&mut Bike), c: Controls) -> (f64, f64) {
    let g = flat();
    let mut b = helped(help);
    rolling(&mut b, &g, speed);
    run(&mut b, &g, &Controls { throttle: 1.0, steer: 1.0, ..NONE }, 0.7);
    more(&mut b);
    let mut most = 0.0f64;
    for k in 0..154 {
        b.step(&g, &Solid::default(), &c);
        let v = b.go.length();
        if v < 9.0 { break; }
        // it has a moment to come back
        if k > 50 { most = most.max(-nose_in(&b) - (77.0 * b.lean().abs().min(1.2).tan() / (v * v)).atan()); }
    }
    (most.to_degrees(), b.go.length())
}

#[test]
fn a_front_brake_grabbed_in_a_corner_does_not_wash_the_front_out() {
    // seen in a recorded ride: the gas shut and the brake pulled, and it slid on with the nose 50 degrees out of the corner
    for speed in [35.0, 50.0] {
        let (out, left) = nose_out(0.2, speed, |_| {}, Controls { front: 1.0, steer: 1.0, ..NONE });
        assert!(out < 12.0 && left > 12.0, "from {speed} ft/s the nose goes {out:.0} degrees out, and {left:.0} ft/s are left");
        assert!(left < speed - 10.0, "it still brakes: {left:.0} ft/s are left of {speed}");
    }
}

/// Braked hard into a corner to the left at 52 miles an hour and shifted down to the first gear, on ground that is or is not
/// bumpy: how far the rear steps out and the least lean, in degrees, after the first half second.
fn braked_in(help: f64, bumps: f64, front: f64) -> (f64, f64) {
    let g = ground(|x, z| 10.0 + bumps * ((z * 0.45).sin() + (x * 0.31 + z * 0.2).sin()));
    let mut b = Bike::new("crf450(2018)", Setup { help, auto_shift: false, ..setup("") });
    rolling(&mut b, &g, 76.0);
    b.gear = 1;
    let (mut out, mut least) = (0.0f64, 90.0f64);
    for k in 0..(1.5 / STEP) as usize {
        let t = k as f64 * STEP;
        b.step(&g, &Solid::default(), &Controls { front, steer: -0.8, down: k == 45, ..NONE });
        let way = b.turn.inverse() * b.go;
        out = out.max(f64::atan2(-way.x, -way.z).to_degrees() * b.lean().signum());
        if t > 0.6 { least = least.min(-b.lean().to_degrees()); }
    }
    (out, least)
}

#[test]
fn an_engine_that_drags_does_not_pull_the_rear_round_in_a_corner() {
    // seen in a recorded ride: the rear 40 degrees out, and the bike upright with the stick held over
    for (bumps, front) in [(0.0, 1.0), (0.12, 1.0), (0.12, 0.0)] {
        let (out, least) = braked_in(0.15, bumps, front);
        assert!(out < 14.0 && least > 25.0, "bumps {bumps}, brake {front}: the rear goes {out:.0} degrees out, and it comes up to {least:.0}");
    }
}

#[test]
fn a_helping_rider_turns_as_hard_on_the_gas_as_recorded_laps_do() {
    // on flat ground with the gas open they go round with 1.24 g at 25 to 40 feet a second and 1.27 at 40 to 55. A little less
    // here since the tyres of a helping rider hold no better than anyone's: the rear slides
    for speed in [38.0, 50.0] {
        let g = flat();
        let mut b = helped(0.15);
        rolling(&mut b, &g, speed);
        let (mut turned, mut time, mut most) = (0.0, 0.0, 0.0f64);
        for k in 0..(2.0 / STEP) as usize {
            let was = DVec2::new(b.go.x, b.go.z);
            b.step(&g, &Solid::default(), &Controls { throttle: 1.0, steer: 1.0, ..NONE });
            if k < 77 { continue; }
            turned += was.angle_to(DVec2::new(b.go.x, b.go.z)) * b.go.length();
            time += STEP;
            most = most.max(b.lean().abs());
        }
        let side = turned / time / 32.2;
        assert!(side > 1.1 && most < 1.2, "from {speed} ft/s it goes round with {side:.2} g, at most {:.0} degrees over", most.to_degrees());
    }
}

#[test]
fn on_the_gas_a_fast_corner_takes_no_more_lean_than_in_recorded_laps() {
    // there a bike goes round with 79 % of what its lean would carry at any speed, 1.2 g at 57 degrees. One that is held up
    // further over than it turns hangs there
    for speed in [42.0, 50.0, 60.0, 75.0] {
        let g = flat();
        let mut b = helped(0.15);
        rolling(&mut b, &g, speed);
        let (mut turned, mut lean, mut steps) = (0.0, 0.0, 0.0);
        for k in 0..(1.6 / STEP) as usize {
            let was = DVec2::new(b.go.x, b.go.z);
            b.step(&g, &Solid::default(), &Controls { throttle: 1.0, steer: 1.0, ..NONE });
            if k < 90 { continue; }
            turned += was.angle_to(DVec2::new(b.go.x, b.go.z)) * b.go.length() / STEP / 32.2;
            lean += b.lean().abs();
            steps += 1.0;
        }
        let (side, lean) = (turned / steps, lean / steps);
        assert!(side > 1.2 && lean < 1.03 && side > lean.tan() * 0.76, "from {speed} ft/s it goes round with {side:.2} g at {:.0} degrees", lean.to_degrees());
    }
}

#[test]
fn a_rear_thrown_up_over_the_front_wheel_comes_down_again() {
    // from rides: over a berm with the stick held over, and then a second on the front wheel alone, the rear up to 65 degrees high
    let g = flat();
    let mut b = helped(0.15);
    rolling(&mut b, &g, 20.0);
    b.turn *= DQuat::from_rotation_z(-0.7) * DQuat::from_rotation_x(-0.5);
    b.at.y += 0.4;
    b.spin.x = -6.0;
    let (mut low, mut up): (f64, f64) = (0.0, 0.0);
    for _ in 0..(1.5 / STEP) as usize {
        b.step(&g, &Solid::default(), &Controls { throttle: 1.0, steer: 1.0, ..NONE });
        low = low.min((b.turn * -DVec3::Z).y.asin().to_degrees());
        if b.load[1] == 0.0 && low < -20.0 { up += STEP; }
    }
    assert!(low > -32.0 && up < 0.6, "the nose goes down to {low:.0} degrees and the rear is up for {up:.1} s");
}

#[test]
fn a_straight_front_brake_is_all_the_players() {
    let g = flat();
    let left = |help: f64| {
        let mut b = helped(help);
        rolling(&mut b, &g, 50.0);
        run(&mut b, &g, &Controls { front: 0.5, ..NONE }, 0.6);
        b.go.length()
    };
    assert!((left(0.0) - left(0.2)).abs() < 1.0, "{} {}", left(0.0), left(0.2));
}

#[test]
fn a_nose_thrown_out_of_the_corner_is_brought_back() {
    for speed in [45.0, 60.0] {
        let kicked = |b: &mut Bike| b.spin.y += b.lean().signum() * 4.0;
        let (out, _) = nose_out(0.2, speed, kicked, Controls { throttle: 0.3, steer: 1.0, ..NONE });
        assert!(out < 12.0, "from {speed} ft/s it stays {out:.0} degrees out");
    }
}

#[test]
fn let_go_in_a_corner_it_comes_up_and_does_not_fall_to_the_other_side() {
    // with the gas on it went 16 degrees over to the other side, and out of a corner nobody could aim it
    let g = flat();
    for speed in [25.0, 35.0, 50.0] {
        let mut b = helped(0.2);
        rolling(&mut b, &g, speed);
        run(&mut b, &g, &Controls { throttle: 1.0, steer: 1.0, ..NONE }, 0.9);
        let (mut far, mut up) = (0.0f64, 0.0);
        for k in 0..150 {
            b.step(&g, &Solid::default(), &Controls { throttle: 1.0, ..NONE });
            far = far.max(-b.lean().to_degrees());
            if up == 0.0 && b.lean() < 0.17 { up = k as f64 / 128.0; }
        }
        assert!(far < 10.0 && up > 0.0 && up < 0.5, "at {speed} ft/s {far:.0} degrees to the other side, up in {up:.2} s");
    }
}

/// A bike well over to the right at full stick that does not turn, with so much on each wheel.
fn stalled(load: [f64; 2]) -> (Bike, Ground) {
    let g = flat();
    let mut b = helped(0.2);
    rolling(&mut b, &g, 28.0);
    run(&mut b, &g, &Controls { throttle: 0.3, steer: 1.0, ..NONE }, 1.0);
    (b.spin, b.load) = (DVec3::ZERO, load);
    (b, g)
}

#[test]
fn bars_are_not_wound_round_while_the_front_wheel_is_light() {
    // from a recorded ride: over a bump in a corner nothing answered to them, so they went to the stop, and there the wheel
    // came down, dug in, and threw the rear up. They go no further than the lean needs, however little it turns
    let c = Controls { steer: 1.0, ..NONE };
    for load in [[250.0, 200.0], [0.0, 300.0]] {
        let (mut b, g) = stalled(load);
        b.bars -= 0.35;
        assert!(-b.helps(&g, &c).bars.0 < 12.0, "{:.0} at {:.0} degrees", -b.helps(&g, &c).bars.0, b.bars.to_degrees());
    }
}

#[test]
fn a_rider_keeps_it_going_round_while_the_front_wheel_is_light() {
    let c = Controls { steer: 1.0, ..NONE };
    let round = |load| { let (b, g) = stalled(load); -b.helps(&g, &c).yaw.0 };
    assert!(round([0.0, 300.0]) > 150.0 && round([300.0, 200.0]).abs() < 1.0, "{:.0} {:.0}", round([0.0, 300.0]), round([300.0, 200.0]));
}

#[test]
fn one_press_too_many_leaves_it_in_first() {
    // from a recorded ride: nine times in three minutes a press too many on the way into a corner found neutral, and no drive out of it
    let g = flat();
    for (help, speed) in [(0.0, 30.0), (0.2, 30.0), (0.2, 0.0)] {
        let mut b = helped(help);
        rolling(&mut b, &g, speed);
        for _ in 0..4 { b.step(&g, &Solid::default(), &Controls { down: true, ..NONE }); }
        assert_eq!(b.gear, 0);
        b.step(&g, &Solid::default(), &Controls { up: true, ..NONE });
        assert_eq!(b.gear, 1);
    }
}

/// Well over in a corner at full stick and full gas, the rear is kicked out: the farthest slide in degrees, and the speed kept.
fn kicked_out(help: f64, kick: f64) -> (f64, f64) {
    let g = flat();
    let mut b = helped(help);
    steered(&mut b, &g, 55.0, 1.2, |_| 1.0);
    b.spin.y -= kick * b.lean().signum();
    let from = b.go.length();
    let most = (0..90).fold(0.0f64, |most, _| {
        b.step(&g, &Solid::default(), &Controls { throttle: 1.0, steer: 1.0, ..NONE });
        most.max(nose_in(&b).to_degrees())
    });
    (most, b.go.length() / from)
}

#[test]
fn a_big_slide_in_a_corner_is_caught_before_it_costs_the_speed() {
    // from a recorded ride: over bumps the rear went 30 to 45 degrees out, six times in two minutes, and each cost up to 15 mph
    // a hand from outside caught it at 27. The bars turned into it and the gas eased take longer, but it comes back
    let (own, with) = (kicked_out(0.0, 5.0), kicked_out(0.2, 5.0));
    assert!(with.0 < 56.0 && own.0 > with.0 + 25.0, "{:.0} degrees, {:.0} with nobody to help", with.0, own.0);
    assert!(with.1 > 0.92, "it keeps {:.0}% of its speed", with.1 * 100.0);
}

#[test]
fn a_small_slide_in_a_corner_stays_loose() {
    let far = kicked_out(0.2, 2.5).0;
    assert!((7.0..20.0).contains(&far), "{far:.0}");
}

/// Two seconds in the air from a straight take-off, with a spin if one is given: how far it leans, turns its nose sideways and
/// moves it up or down until it is time to land, and the farthest the bars go, all in degrees.
fn in_the_air(help: f64, spin: DVec3, c: Controls) -> [f64; 4] {
    let g = flat();
    let mut b = helped(help);
    rolling(&mut b, &g, 55.0);
    b.at.y += 5.0;
    b.go.y = 32.0;
    b.spin = spin;
    let mut most = [0.0f64; 4];
    for _ in 0..(1.3 / STEP) as usize {
        b.step(&g, &Solid::default(), &c);
        let way = b.turn.inverse() * b.go;
        let now = [b.lean(), f64::atan2(-way.x, -way.z), (b.turn * DVec3::NEG_Z).y.asin(), b.bars];
        for (m, n) in most.iter_mut().zip(now) { *m = m.max(n.abs().to_degrees()); }
    }
    most
}

#[test]
fn a_helped_bike_stays_calm_in_the_air() {
    // the bars and the wheels that spin lean it a little up there. A whip comes off the lip
    let stick = |much: f64| Controls { steer: much, ..NONE };
    for help in [0.15, 0.2] {
        let [lean, yaw, _, bars] = in_the_air(help, DVec3::ZERO, stick(1.0));
        assert!((6.0..36.0).contains(&lean) && (1.0..46.0).contains(&yaw) && bars < 40.0, "a full stick leans it {lean:.0}, turns it {yaw:.0} and the bars {bars:.0} degrees");
        let [half, ..] = in_the_air(help, DVec3::ZERO, stick(0.5));
        assert!(half < lean + 1.0, "half a stick does no more: {half:.0} of {lean:.0} degrees");
        // a roll it brings along from the take-off the front wheel stops, but against a turn there is little up there
        let [rolled, ..] = in_the_air(help, DVec3::Z, NONE);
        let [_, turned, ..] = in_the_air(help, DVec3::Y, NONE);
        assert!(rolled < 15.0 && turned < 60.0, "a roll takes it {rolled:.0} degrees and a turn {turned:.0}");
    }
}

const LIP: f64 = 400.0;
/// Off a jump with a face of 20 degrees, laid over on the way up it and then with the stick as given for each second in the air:
/// how far sideways it leaves the lip and gets in the air, and how far it leans and points sideways as it lands, in degrees.
fn whipped(help: f64, stick: impl Fn(f64) -> f64) -> [f64; 4] {
    whipped_with(help, 62.0, 0.0, stick)
}

/// The same at another speed, and with the rider pulling back by so much for as long as the stick is over.
fn whipped_with(help: f64, speed: f64, back: f64, stick: impl Fn(f64) -> f64) -> [f64; 4] {
    let g = ground(|_, z| 0.364 * (LIP + 34.0 - z).clamp(0.0, 34.0) * f64::from(u8::from(z > LIP)));
    let mut b = helped(help);
    rolling(&mut b, &g, speed);
    b.at.z += LIP + 75.0 - b.at.z;
    let (mut up, mut o, mut most) = (0, [0.0; 4], 0.0f64);
    for _ in 0..(4.0 / STEP) as usize {
        let late = b.at.z < LIP + 40.0;
        b.step(&g, &Solid::default(), &{
            let steer = if up > 0 { stick(up as f64 * STEP) } else if late { 1.0 } else { 0.0 };
            Controls { throttle: 0.7, steer, lean: back * steer.abs(), ..NONE }
        });
        let off = nose_in(&b).to_degrees();
        if b.load[0] + b.load[1] == 0.0 && b.at.z < LIP + 3.0 {
            if up == 0 { o[0] = off; }
            up += 1;
            most = most.max(off);
            (o[2], o[3]) = (b.lean().abs().to_degrees(), off.abs());
        } else if up > 40 { break; }
    }
    o[1] = most;
    o
}

#[test]
fn a_slide_on_the_lip_starts_a_whip() {
    // help gave the tyres more grip there and stood the bike up in the air: 0 degrees at the lip and 7 at most
    for help in [0.15, 0.2] {
        for (name, hold) in [("held", 9.0), ("let go halfway", 0.8)] {
            let [lip, most, lean, off] = whipped(help, |t| if t < hold { 1.0 } else { 0.0 });
            assert!((5.0..20.0).contains(&lip), "{name}: the rear steps out {lip:.0} degrees on the lip");
            assert!((22.0..72.0).contains(&most), "{name}: and it whips round to {most:.0}");
            assert!(off < 20.0 && lean < if hold > 1.0 { 33.0 } else { 13.0 }, "{name}: lands {off:.0} degrees sideways, leaning {lean:.0}");
        }
    }
}

/// The same whip through the air: seconds since the lip, and how far it leans and points to that side, seen from above, in degrees.
fn thrown(help: f64, speed: f64, back: f64, lip: f64, stick: impl Fn(f64) -> f64) -> Vec<[f64; 5]> {
    thrown_from(help, speed, back, |feet| if feet < 40.0 { lip } else { 0.0 }, stick)
}

/// And with the stick as given for so many feet before the lip.
fn thrown_from(help: f64, speed: f64, back: f64, lip: impl Fn(f64) -> f64, stick: impl Fn(f64) -> f64) -> Vec<[f64; 5]> {
    thrown_onto(|_| 0.0, help, speed, back, lip, stick)
}

/// And onto ground that is so high so many feet past the lip.
fn thrown_onto(past: impl Fn(f64) -> f64, help: f64, speed: f64, back: f64, lip: impl Fn(f64) -> f64, stick: impl Fn(f64) -> f64) -> Vec<[f64; 5]> {
    let g = ground(|_, z| if z > LIP { 0.364 * (LIP + 34.0 - z).clamp(0.0, 34.0) } else { past(LIP - z) });
    let mut b = helped(help);
    rolling(&mut b, &g, speed);
    b.at.z += LIP + 75.0 - b.at.z;
    let mut o = vec![];
    for _ in 0..(4.0 / STEP) as usize {
        let steer = if !o.is_empty() { stick(o.len() as f64 * STEP) } else { lip(b.at.z - LIP) };
        b.step(&g, &Solid::default(), &Controls { throttle: 0.7, steer, lean: back * steer.abs(), ..NONE });
        if b.load[0] + b.load[1] == 0.0 && b.at.z < LIP + 3.0 {
            let ahead = b.turn * DVec3::NEG_Z;
            o.push([o.len() as f64 * STEP, b.lean().to_degrees(), DVec2::new(b.go.x, b.go.z).angle_to(DVec2::new(ahead.x, ahead.z)).to_degrees(), ahead.y.asin().to_degrees(), b.bars.to_degrees()]);
        } else if o.len() > 40 { break; }
    }
    o
}

/// The pitch just before landing, and the most either wheel carries while both are touching down.
fn whipped_landing(help: f64, speed: f64, grade: f64, hold: f64) -> (f64, f64) {
    // Keep the landing grade past the bike's full flight distance, rather than flattening it before touchdown.
    let past = |feet: f64| grade * feet.max(0.0);
    let g = ground(|_, z| if z > LIP { 0.364 * (LIP + 34.0 - z).clamp(0.0, 34.0) } else { past(LIP - z) });
    let mut b = helped(help);
    rolling(&mut b, &g, speed);
    b.at.z += LIP + 75.0 - b.at.z;
    let (mut air, mut contact, mut both) = (0usize, 0usize, 0.0f64);
    let mut pitch = None;
    for _ in 0..(5.0 / STEP) as usize {
        let steer = if air > 0 {
            if air as f64 * STEP < hold { 1.0 } else { 0.0 }
        } else if b.at.z < LIP + speed * 0.25 { 1.0 } else { 0.0 };
        b.step(&g, &Solid::default(), &Controls { throttle: 0.7, steer, ..NONE });
        if b.load[0] + b.load[1] == 0.0 && b.at.z < LIP + 3.0 {
            air += 1;
            pitch = Some((b.turn * DVec3::NEG_Z).y.asin().to_degrees());
        } else if air > 40 && b.load[0] + b.load[1] > 0.0 {
            contact += 1;
            both = both.max(b.load[0].min(b.load[1]));
            if both > 10.0 || contact >= 40 { break; }
        }
    }
    (pitch.unwrap_or(f64::NAN), both)
}

#[test]
fn a_lean_on_the_lip_throws_a_whip_flat() {
    // the simulator's own big whips leave the lip leaning 54 degrees, are still as far over half a second later with the nose far
    // round, and are back before they land. Here it stood up in the air and never got past 35 sideways
    for help in [0.15, 0.2, 0.8] {
        for speed in [62.0, 75.0] {
            let halfway = |t: f64| if t < 0.8 { 1.0 } else { 0.0 };
            let fly = thrown(help, speed, 0.0, 1.0, halfway);
            let at = |t: f64| fly[(t / STEP) as usize];
            let most = |fly: &[[f64; 5]], n: usize| fly.iter().map(|x| x[n]).fold(0.0, f64::max);
            assert!(at(0.0)[1] > 20.0, "it leans {:.0} degrees on the lip", at(0.0)[1]);
            assert!(at(0.5)[1] > 40.0, "then lies {:.0} degrees over, not {:.0}", at(0.5)[1], at(0.0)[1]);
            assert!((44.0..95.0).contains(&most(&fly, 2)) && most(&fly, 1) < 100.0, "{help} at {speed}: goes {:.0} degrees round", most(&fly, 2));
            let last = fly.last().unwrap();
            assert!(last[1].abs() < 16.0 && last[2].abs() < 18.0, "and lands leaning {:.0}, {:.0} sideways", last[1], last[2]);
            // held all the way it still comes back, and half a stick is half a whip
            let held = thrown(help, speed, 0.0, 1.0, |_| 1.0);
            let last = held.last().unwrap();
            assert!(last[1].abs() < 25.0 && last[2].abs() < 20.0, "held, it lands leaning {:.0}, {:.0} sideways", last[1], last[2]);
            let half = most(&thrown(help, speed, 0.0, 0.55, |t| 0.55 * halfway(t)), 2);
            assert!(half > 12.0 && half < most(&fly, 2), "with half a stick it goes {half:.0} round");
            // and with nothing on the lip it is no more than it was
            let late = most(&thrown(help, speed, 0.0, 0.0, |t| if t > 0.15 { halfway(t) } else { 0.0 }), 2);
            assert!(late < 45.0, "over only in the air it goes {late:.0} round");
        }
    }
}

#[test]
fn a_whip_is_thrown_with_no_more_than_a_rider_has() {
    // it was held to a way through the air with up to 1,750 foot-pounds, and went round like on a rail
    let g = ground(|_, z| 0.364 * (LIP + 34.0 - z).clamp(0.0, 34.0) * f64::from(u8::from(z > LIP)));
    for speed in [62.0, 75.0] {
        let mut b = helped(0.15);
        rolling(&mut b, &g, speed);
        b.at.z += LIP + 75.0 - b.at.z;
        let (mut hard, mut round, mut n) = (0.0f64, 0.0f64, 0);
        for _ in 0..(4.0 / STEP) as usize {
            let was = b.spin;
            b.step(&g, &Solid::default(), &Controls { throttle: 0.7, steer: if b.at.z < LIP + 40.0 && n < 80 { 1.0 } else { 0.0 }, ..NONE });
            if b.at.z > LIP - 8.0 { continue; }
            if b.load != [0.0; 2] { break; }
            n += 1;
            hard = hard.max((b.spin - was).length() / STEP);
            round = round.max(nose_in(&b).to_degrees());
        }
        assert!(round > 38.0 && n > 100, "it goes {round:.0} degrees round");
        assert!(hard < 40.0, "{speed}: its spin changes by {hard:.0} radians a second each second");
    }
}

#[test]
fn a_whip_onto_the_next_face_comes_level_in_time() {
    // short of the next jump it comes down on ground that rises at 20 degrees. It began to come level as late as for flat ground,
    // with twice as far to go, and hit it with the front still on its way up at 86 degrees a second
    for help in [0.15, 0.2] {
        for speed in [50.0, 56.0, 62.0] {
            let fly = thrown_onto(|feet| 0.364 * (feet - 0.8 * speed).clamp(0.0, 40.0), help, speed, 0.0, |feet| if feet < 40.0 { 1.0 } else { 0.0 }, |_| 1.0);
            let n = fly.len() - 1;
            let up = (fly[n][3] - fly[n - 6][3]) / (6.0 * STEP);
            assert!(up < 45.0, "{speed}: after {:.1} seconds the front still comes up at {up:.0} degrees a second", fly[n][0]);
            assert!((-5.0..32.0).contains(&fly[n][3]), "{speed}: its front points {:.0} degrees up", fly[n][3]);
        }
    }
}

#[test]
fn a_stick_that_comes_too_late_for_a_whip_does_not_throw_it_down() {
    // slammed over a tenth of a second before the lip, or while the bike still leans out of a corner to the other side, there is
    // nothing yet to throw it with. It fell over with the nose straight ahead and came down 18 degrees crooked
    for help in [0.15, 0.2] {
        for speed in [55.0, 62.0, 75.0] {
            for (name, fly) in [
                ("late", thrown_from(help, speed, 0.0, |feet| if feet < speed * 0.1 { 1.0 } else { 0.0 }, |_| 1.0)),
                ("out of a corner", thrown_from(help, speed, 0.0, |feet| if feet < speed * 0.2 { 1.0 } else if feet < speed * 0.8 { -1.0 } else { 0.0 }, |_| 1.0)),
                ("in the air", thrown_from(help, speed, 0.0, |_| 0.0, |_| 1.0)),
            ] {
                let most = fly.iter().map(|x| x[2]).fold(0.0, f64::max);
                assert!(most < 60.0, "{name} at {speed}: it goes {most:.0} degrees round");
                let last = fly.last().unwrap();
                assert!(last[1].abs() < 14.0 && last[2].abs() < 28.0, "{name} at {speed}: it lands leaning {:.0}, {:.0} sideways", last[1], last[2]);
            }
        }
    }
}

#[test]
fn a_whip_lands_on_both_wheels() {
    // Whips land on both wheels down a continuous slope, with a short or long stick and rider help 15 or 20.
    for help in [0.15, 0.2] {
        for speed in [58.0, 66.0, 75.0] {
            for grade in [-0.25, -0.36, -0.45] {
                for hold in [0.25, 0.5, 0.75] {
                    let (pitch, both) = whipped_landing(help, speed, grade, hold);
                    let slope = grade.atan().to_degrees();
                    assert!(both > 10.0, "help {help}, {speed} ft/s, {slope:.0} degrees: pitch {pitch:.1}, only {both:.1} lb on both wheels");
                    // A rear-first landing is safe; the bike must not point more than twenty degrees below the slope.
                    assert!(pitch >= slope - 20.0, "help {help}, {speed} ft/s, {slope:.0} degrees, stick {hold}: nose is {:.0} degrees", pitch);
                }
            }
        }
    }
}

#[test]
fn a_whip_never_stops_on_its_way() {
    // it leaned fast on the face, stood still as it left the lip, snapped round, lay there for up to a second and snapped back
    // at 250 degrees a second
    for help in [0.15, 0.2] {
        for speed in [62.0, 75.0, 88.0] {
            let fly = thrown(help, speed, 0.0, 1.0, |_| 1.0);
            let all = fly.len() as f64 * STEP;
            let pace = |t: f64, n: usize| { let k = ((t / STEP) as usize).min(fly.len() - 14); (fly[k + 13][n] - fly[k][n]) / (13.0 * STEP) };
            let soon = pace(0.03, 1).hypot(pace(0.03, 2));
            assert!(soon > 30.0, "just off the lip it goes on at {soon:.0} degrees a second");
            let snaps = (0..12).map(|k| pace(k as f64 * 0.05, 1).hypot(pace(k as f64 * 0.05, 2))).fold(0.0, f64::max);
            assert!(snaps < 3.5 * soon, "and does not snap round at {snaps:.0} after {soon:.0}");
            let fast = (0..(all / 0.05) as usize).map(|k| pace(k as f64 * 0.05, 2).abs()).fold(0.0, f64::max);
            assert!(fast < 215.0, "{speed}: {fast:.0} degrees a second at most");
            // how long it lies within a few degrees of its furthest
            let most = fly.iter().map(|x| x[2]).fold(0.0, f64::max);
            let lies = fly.iter().filter(|x| x[2] > most - 4.0).count() as f64 * STEP;
            assert!(most > 50.0 && lies < 0.3 * all, "{speed}: it lies {lies:.2} of {all:.2} seconds at {most:.0} degrees");
        }
    }
}

#[test]
fn a_whip_is_one_sweep_with_the_rear_over_the_top() {
    // on film the front goes up off the lip and stays there until the bike lies flat. Then the rear comes over the top and
    // the front dives 45 degrees and more, and comes up again for the landing. Here it stayed level all the way, and the
    // bike went back the way it had come
    for help in [0.15, 0.2] {
        for speed in [62.0, 75.0, 88.0] {
            let fly = thrown(help, speed, 0.0, 1.0, |t| if t < 0.7 { 1.0 } else { 0.0 });
            let all = fly.len() as f64 * STEP;
            let nose = |from: f64, to: f64| fly.iter().filter(move |x| x[0] >= from * all && x[0] <= to * all).map(|x| x[3]);
            let (up, down) = (nose(0.0, 0.4).fold(f64::MIN, f64::max), nose(0.5, 0.95).fold(f64::MAX, f64::min));
            assert!(up > 8.0, "{speed}: the front goes up to {up:.0} degrees");
            assert!(down < -5.0 && down > -65.0, "{speed}: and dives to {down:.0}");
            // where it is furthest round it is level already, and on the way back it stands up before it is straight again
            let k = (0..fly.len()).max_by(|a, b| fly[*a][2].total_cmp(&fly[*b][2])).unwrap();
            assert!(fly[k][3] < 14.0 && fly[k][3] > -32.0, "{speed}: furthest round the front is at {:.0} degrees", fly[k][3]);
            let half = fly[k..].iter().find(|x| x[2] < fly[k][2] / 2.0).unwrap();
            let leans = fly.iter().map(|x| x[1]).fold(0.0, f64::max);
            assert!(half[1] < 0.62 * leans && half[3] < 12.0, "{speed}: half way back it leans {:.0} of {leans:.0} degrees with the front at {:.0}", half[1], half[3]);
            // the bars were at the stop all the way and still far round as it came down, and the front still on its way up at 100 a second
            let turned = fly.iter().map(|x| x[4].abs()).fold(0.0, f64::max);
            assert!(turned < 40.0 && fly.last().unwrap()[4].abs() < 24.0, "{speed}: the bars turn {turned:.0} degrees, and {:.0} as it lands", fly.last().unwrap()[4]);
            let n = fly.len() - 1;
            assert!((fly[n][3] - fly[n - 6][3]) / (6.0 * STEP) < 60.0, "{speed}: the front still comes up at {:.0} degrees a second as it lands", (fly[n][3] - fly[n - 6][3]) / (6.0 * STEP));
            let last = fly.last().unwrap();
            assert!(last[3] > -20.0 && last[1].abs() < 12.0 && last[2].abs() < 24.0, "{speed}: lands leaning {:.0}, {:.0} sideways and the nose at {:.0}", last[1], last[2], last[3]);
        }
    }
}

#[test]
fn a_second_whip_in_the_same_jump_does_not_snap() {
    // thrown again on the way back it went out at 280 degrees a second, stopped dead and came back at once
    for speed in [80.0, 88.0] {
        for wait in [0.35, 0.5, 0.7] {
            let fly = thrown(0.15, speed, 0.0, 1.0, |t| if t < 0.45 || t > 0.45 + wait { 1.0 } else { 0.0 });
            let n = (0.05 / STEP) as usize;
            let pace: Vec<f64> = fly.windows(n + 1).map(|w| (w[n][1] - w[0][1]).hypot(w[n][2] - w[0][2]) / 0.05).collect();
            let fast = pace.iter().skip((0.5 / STEP) as usize).fold(0.0, |m: f64, x| m.max(*x));
            assert!(fast < 215.0, "{speed}, again after {wait}: {fast:.0} degrees a second");
        }
    }
}

#[test]
fn a_lean_low_over_the_lip_is_no_small_jump() {
    // laid over 50 degrees and more its middle was within two feet of the ground, which was taken for a landing: no whip
    let g = ground(|_, z| 0.364 * (LIP + 34.0 - z).clamp(0.0, 34.0) * f64::from(u8::from(z > LIP)));
    let mut b = helped(0.15);
    rolling(&mut b, &g, 62.0);
    b.at.z = LIP + 5.0; // the rear wheel is still on the face
    b.at.y = g.height(b.at.x, b.at.z) + 1.5;
    b.go = DVec3::new(0.0, 21.0, -58.0);
    assert!(b.lands(&g).0 > 1.2, "{:.2} seconds", b.lands(&g).0);
}

#[test]
fn a_whip_comes_back_when_the_stick_is_let_go() {
    // high up it hung there, 36 degrees over for more than a second, until it was time to land
    let g = flat();
    for help in [0.15, 0.2] {
        let mut b = helped(help);
        rolling(&mut b, &g, 60.0);
        b.at.y += 70.0;
        b.go.y = 10.0;
        b.turn *= DQuat::from_rotation_z(-0.65) * DQuat::from_rotation_y(-0.4);
        let was = (b.lean().abs(), nose_in(&b).abs());
        run(&mut b, &g, &NONE, 1.0);
        let now = (b.lean().abs(), nose_in(&b).abs());
        assert!(now.0 < was.0 * 0.85 && now.1 < was.1 * 0.45, "leans {:.0} of {:.0} degrees after a second, and points {:.0} of {:.0} sideways", now.0.to_degrees(), was.0.to_degrees(), now.1.to_degrees(), was.1.to_degrees());
        assert!(b.lean().abs() > 0.03 || b.spin.length() < 1.0, "without a snap");
    }
}
#[test]
fn a_whip_goes_right_round_with_the_rider_pulling_back_too() {
    // as riders do it: over on the lip, and pull the front up. Pulling did nothing, and no whip went past 40 degrees
    for help in [0.15, 0.2, 0.8] {
        for speed in [62.0, 75.0] {
            let halfway = |t: f64| if t < 0.9 { 1.0 } else { 0.0 };
            let ([_, plain, ..], [_, most, lean, off]) = (whipped_with(help, speed, 0.0, halfway), whipped_with(help, speed, 1.0, halfway));
            assert!((35.0..100.0).contains(&most) && most > plain - 15.0, "{help} at {speed}: it goes {most:.0} degrees round, and {plain:.0} without pulling");
            assert!(off < 24.0 && lean < 14.0, "and lands {off:.0} degrees sideways, leaning {lean:.0}");
            let [_, _, _, off] = whipped_with(help, speed, 1.0, |_| 1.0);
            assert!(off < 24.0, "held all the way down it still comes round: {off:.0} degrees");
        }
    }
}

/// All that turns, about where bike and rider balance and seen from the ground, the rider's own turning included.
fn whirl(b: &Bike) -> DVec3 {
    let s = b.shape();
    let (m, was) = (Bike::masses(&s), b.speeds(&s));
    let sums = |r: usize| DVec3::from_array(std::array::from_fn(|i| dot(&m[r + i], &was)));
    let all: f64 = s.lumps.iter().map(|l| l.mass).sum();
    let middle = s.lumps.iter().map(|l| l.at * l.mass).sum::<DVec3>() / all;
    b.turn * (sums(3) - middle.cross(sums(0)) + OWN * b.aims.twirl)
}

#[test]
fn nobody_pushes_a_bike_in_the_air() {
    // a hand from outside turned it with up to 2,000 foot-pounds up there. Now rider, bars and wheels only pass on what it left the lip with
    let g = ground(|_, z| 0.364 * (LIP + 34.0 - z).clamp(0.0, 34.0) * f64::from(u8::from(z > LIP)));
    for (stick, gas) in [(1.0, 0.0), (0.0, 0.0), (-1.0, 0.0)] {
        let mut b = helped(0.15);
        rolling(&mut b, &g, 62.0);
        b.at.z += LIP + 75.0 - b.at.z;
        let mut from: Option<DVec3> = None;
        let (mut soon, mut most, mut n) = (0.0f64, 0.0f64, 0);
        for _ in 0..(4.0 / STEP) as usize {
            let steer = if from.is_some() { stick } else if b.at.z < LIP + 40.0 { 1.0 } else { 0.0 };
            b.step(&g, &Solid::default(), &Controls { throttle: if from.is_some() { gas } else { 0.7 }, steer, ..NONE });
            if b.at.z > LIP - 4.0 { continue; }
            if b.load != [0.0; 2] { break; }
            let now = whirl(&b);
            let first = *from.get_or_insert(now);
            most = most.max((now - first).length());
            if n < 100 { soon = most; }
            n += 1;
        }
        // out of 48 that it left the lip with
        assert!(n > 130 && soon < 1.0 && most < 2.0, "with the stick at {stick} something gave it {soon:.1} and {most:.1}");
    }
}

#[test]
fn a_bike_is_thrown_off_a_lip_no_harder_than_tyres_can() {
    // grip of 1.2 under a bike that balances 3 feet up is 3.6 foot-pounds for each pound on the tyres. A rider's weight adds some
    let g = ground(|_, z| 0.364 * (LIP + 34.0 - z).clamp(0.0, 34.0) * f64::from(u8::from(z > LIP)));
    for speed in [50.0, 62.0, 75.0] {
        let mut b = helped(0.15);
        rolling(&mut b, &g, speed);
        b.at.z += LIP + 75.0 - b.at.z;
        let c = Controls { throttle: 0.7, steer: 1.0, ..NONE };
        let (mut over, mut n) = (0.0f64, 0);
        for _ in 0..(4.0 / STEP) as usize {
            if b.at.z < LIP - 4.0 { break; }
            let mut a = b.clone();
            a.habits(&c);
            a.feels(&g);
            a.senses(&g, &c);
            a.prints.clear();
            let (s, was, load) = (a.shape(), whirl(&a), a.load[0] + a.load[1]);
            let middle = a.at + a.turn * (s.lumps.iter().map(|l| l.at * l.mass).sum::<DVec3>() / s.lumps.iter().map(|l| l.mass).sum::<f64>());
            let h = STEP / PARTS as f64;
            a.part(&g, &Solid::default(), &c, h, true);
            if a.aims.sure > 0.9 && load > 0.0 {
                let tyres: DVec3 = a.prints.iter().map(|p| (p.at - middle).cross(p.up * p.load - p.force)).sum();
                over = over.max(((whirl(&a) - was) / h - tyres).length() - 3.6 * load);
                n += 1;
            }
            b.step(&g, &Solid::default(), &c);
        }
        assert!(n > 10 && over < 150.0, "at {speed} it is thrown {over:.0} foot-pounds harder than tyres can, {n} steps");
    }
}

#[test]
fn a_corner_starts_with_the_bars_to_the_other_side() {
    // as on a real bike: the front wheel is steered out from under it, and it falls into the corner
    let g = flat();
    for side in [-1.0, 1.0] {
        let mut b = helped(0.15);
        rolling(&mut b, &g, 40.0);
        let (mut out, mut lean) = (0.0f64, 0.0);
        for k in 0..90 {
            b.step(&g, &Solid::default(), &Controls { throttle: 0.5, steer: side, ..NONE });
            if k < 30 { out = out.max(b.bars.to_degrees() * side); }
            lean = b.lean().to_degrees() * side;
        }
        assert!(out > 1.5 && lean > 42.0, "the bars go {out:.1} degrees the other way, and it leans {lean:.0}");
    }
}

#[test]
fn a_rider_puts_no_more_than_their_weight_to_one_side() {
    let g = flat();
    let mut b = helped(0.15);
    rolling(&mut b, &g, 45.0);
    let (mut roll, mut nose, mut yaw, mut bars) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for k in 0..400 {
        let c = Controls { throttle: 0.6, steer: if k / 70 % 2 == 0 { 1.0 } else { -1.0 }, ..NONE };
        b.step(&g, &Solid::default(), &c);
        if b.lean().abs() > 0.9 || b.go.length() < 36.0 { continue; }
        let h = b.helps(&g, &c);
        roll = roll.max((h.roll.0 + h.roll.1 * b.spin.z).abs());
        nose = nose.max((h.nose.0 - h.nose.1 * b.spin.x).abs());
        yaw = yaw.max((h.yaw.0 - h.yaw.1 * b.spin.y).abs());
        bars = bars.max(h.bars.0.abs());
    }
    assert!(roll < 151.0 && nose < 151.0 && yaw < 101.0 && bars < 301.0, "{roll:.0} {nose:.0} {yaw:.0} {bars:.0} foot-pounds");
}

#[test]
fn a_hop_in_a_corner_is_landed_with_the_wheels_in_line() {
    let g = flat();
    for up in [4.0, 6.0, 8.0, 10.0] {
        let mut b = helped(0.15);
        steered(&mut b, &g, 45.0, 1.2, |_| 1.0);
        b.go.y += up;
        let mut off = 0.0f64;
        for _ in 0..(1.2 / STEP) as usize {
            b.step(&g, &Solid::default(), &Controls { throttle: 0.6, steer: 1.0, ..NONE });
            off = off.max(nose_in(&b).abs().to_degrees());
        }
        assert!(off < 15.0 && b.lean().abs() < 1.2, "off at {up} ft/s it goes {off:.0} degrees sideways, and leans {:.0}", b.lean().to_degrees());
    }
}

#[test]
fn a_rider_opens_the_gas_for_a_nose_that_dives() {
    // the wheel that spins up lifts the nose, and it came down on the front wheel, or went over it
    let g = flat();
    let dives = |help: f64| {
        let mut b = helped(help);
        rolling(&mut b, &g, 50.0);
        b.at.y += 14.0;
        b.spin.x = -0.9;
        for _ in 0..70 { b.step(&g, &Solid::default(), &NONE); }
        ((b.turn * DVec3::NEG_Z).y.asin().to_degrees(), b.gas)
    };
    let ((own, shut), (with, open)) = (dives(0.0), dives(0.15));
    assert!(shut == 0.0 && open > 0.5 && with > own + 8.0, "it points {own:.0} degrees up alone and {with:.0} with help, with the gas at {open:.1}");
}

#[test]
fn a_rider_who_helps_has_no_better_tyres() {
    // the same moment of a slide on the gas far over, with a rider who helps and with one who does not
    let g = flat();
    let pushes = |help: f64| {
        let mut b = power_slide(&g, 0.95, 40.0, 60.0, 0.1);
        b.setup.help = help;
        b.hand = 1.0;
        b.prints.clear();
        b.step(&g, &Solid::default(), &Controls { throttle: 0.65, steer: 1.0, ..NONE });
        let all = b.prints.iter().filter(|p| p.wheel == 1);
        all.clone().map(|p| p.force.length()).sum::<f64>() / all.map(|p| p.load).sum::<f64>()
    };
    let (own, with) = (pushes(0.0), pushes(0.15));
    assert!(own > 0.5 && with < own * 1.05, "its rear tyre pushes {with:.2} times its load, and {own:.2} without help");
}
