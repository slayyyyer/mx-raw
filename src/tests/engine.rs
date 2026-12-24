use super::*;

#[test]
fn engines_pull_as_measured() {
    // from recorded laps: at full throttle, pound-feet at the crank
    for (bike, rpm, pull) in [("crf450(2018)", 5500.0, 25.9), ("crf450v2017", 7500.0, 32.2), ("crf450", 10500.0, 23.2), ("fc450(2018)", 6500.0, 30.3), ("450sxf(2017)", 9500.0, 27.7), ("250sxf(2018)", 11500.0, 17.4)] {
        let e = Engine::of(bike);
        assert!((e.torque(rpm, 1.0) - pull).abs() < 0.4, "{bike} at {rpm}: {}", e.torque(rpm, 1.0));
        assert!(e.torque(rpm, 0.0) < 0.0, "a closed throttle holds back");
        assert!(e.torque(rpm, 0.5) > 0.0 && e.torque(rpm, 0.5) < pull);
        assert!(e.torque(e.limit + 200.0, 1.0) < 0.0, "nothing past the limit");
        assert!(e.torque(e.idle - 400.0, 0.0) > 0.0, "it keeps itself running");
    }
}

#[test]
fn an_engine_pulls_little_from_idle() {
    for (bike, rpm, pull) in [("crf450(2018)", 1500.0, 4.0), ("fc450(2018)", 3000.0, 10.9), ("250sxf(2018)", 3000.0, 6.0)] {
        let full = Engine::of(bike).torque(rpm + 40.0, 1.0);
        assert!((full - pull).abs() < 0.5, "{bike} at {rpm}: {full}");
    }
    for bike in ["125sx", "250sx", "350sxf", "450sxf", "250sxf"] {
        let e = Engine::of(bike);
        let best = (15..150).map(|r| e.torque(r as f64 * 100.0, 1.0)).fold(0.0, f64::max);
        assert!((0.1..0.16).contains(&(e.torque(1540.0, 1.0) / best)), "{bike}: {} of {best}", e.torque(1540.0, 1.0));
    }
}

#[test]
fn the_pull_fades_to_nothing_at_the_limit() {
    // 60,000 records in the air at full gas: a 450 closes half of what is missing to 12,000 every thirty-second of a second
    for (bike, rpm, pull) in [("crf450(2018)", 11187.0, 17.5), ("fc450(2018)", 11437.0, 12.2), ("crf450(2018)", 11687.0, 6.7), ("fc450(2018)", 12000.0, 0.0), ("crf450(2018)", 12312.0, -6.3), ("250sxf(2018)", 13625.0, 8.3), ("250sxf(2018)", 14000.0, 0.0), ("250sxf(2018)", 14375.0, -7.5)] {
        let e = Engine::of(bike);
        assert!((e.torque(rpm, 1.0) - pull).abs() < 0.7, "{bike} at {rpm}: {}", e.torque(rpm, 1.0));
        assert_eq!(e.torque(e.limit + 1500.0, 1.0), e.torque(e.limit + 1500.0, 0.0), "driven far past it, it holds back as with the gas closed");
    }
}

#[test]
fn the_450s_have_one_engine() {
    // once their sprockets are counted, recorded laps of both gain revs alike
    let (a, b) = (Engine::of("crf450(2018)"), Engine::of("fc450(2018)"));
    for rpm in (1500..12500).step_by(250) { assert_eq!(a.torque(rpm as f64, 1.0), b.torque(rpm as f64, 1.0)); }
    assert_eq!((a.inertia, b.inertia), (0.0078, 0.0078));
}

#[test]
fn a_closed_throttle_holds_back_as_measured() {
    // nothing at 1,300 turns a minute, and 0.89 pound-feet more for each thousand above that on a 450
    for (bike, each) in [("crf450(2018)", 0.89), ("fc450(2018)", 0.89), ("250sxf(2018)", 0.88)] {
        for rpm in [2000.0, 5000.0, 9000.0] {
            let holds = Engine::of(bike).torque(rpm, 0.0);
            assert!((holds + each * (rpm - 1300.0) / 1000.0).abs() < 0.02, "{bike} at {rpm}: {holds}");
        }
    }
}

#[test]
fn gears_are_as_measured() {
    // engine turns for each turn of the wheel, with a tooth less in front and one more behind
    let e = Engine::of("250sxf(2018)");
    for (g, r) in [29.44, 23.88, 19.65, 16.34, 14.23].into_iter().enumerate() {
        assert!((e.ratio(g, -1.0, 1.0) / r - 1.0).abs() < 0.02, "gear {} {} {r}", g + 1, e.ratio(g, -1.0, 1.0));
    }
    let e = Engine::of("fc450(2018)");
    assert!((e.ratio(0, 0.0, 0.0) - 18.5).abs() < 0.2);
    assert!(e.ratio(0, 1.0, 0.0) < e.ratio(0, 0.0, 0.0) && e.ratio(0, 0.0, 1.0) > e.ratio(0, 0.0, 0.0));
}

#[test]
fn every_bike_has_an_engine() {
    for b in ["125sx", "250sx", "250sxf", "350sxf", "450sxf", "cr125", "cr250", "crf250", "crf450", "fc250", "fc450", "kx125", "kx250", "kx250f", "kx450f", "rm125", "rm250", "rmz250", "rmz450", "yz125", "yz250", "yz250f", "yz450f"] {
        let e = Engine::of(&format!("{b}(2018)"));
        assert!(e.gears.windows(2).all(|g| g[0] > g[1] * 1.05), "{b}");
        let best = (3000..15000).step_by(100).map(|r| e.torque(r as f64, 1.0) * r as f64 / 5252.0).fold(0.0, f64::max);
        let (low, high) = if b.contains("125") { (28.0, 38.0) } else if b.contains("450") { (45.0, 58.0) } else { (33.0, 52.0) };
        assert!((low..high).contains(&best), "{b} has {best:.0} horsepower");
        assert!((190.0..240.0).contains(&e.weight), "{b}");
    }
    assert_eq!(Engine::of("yz125").sound, "default125");
    assert_eq!(Engine::of("yz250f(2014)").sound, "default250f");
    assert_eq!(Engine::of("rm250(2008)").sound, "default250");
    assert_eq!(Engine::of("something new").sound, "default450f");
}
