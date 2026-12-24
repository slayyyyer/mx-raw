use super::*;

const SAMPLE: &[u8] = b"xres=640\nstability=24.000000\nroll_damping=57.000000\narcade=No\nname=R\xe9my\nthrottle_key=(k)up\nnew_thing=7\nodd line\n";

#[test]
fn what_is_not_changed_is_written_back_byte_for_byte() {
    for s in [SAMPLE, b"", b"a=b", b"a=b\r\nc=d=e\r\n", b"a=\n\nb= x \n"] {
        assert_eq!(Config::parse(s).bytes(), s, "{:?}", String::from_utf8_lossy(s));
    }
}

#[test]
fn values_are_read_by_name_and_missing_ones_have_the_usual_value() {
    let c = Config::parse(SAMPLE);
    assert_eq!(c.num("roll_damping"), 57.0);
    assert!(!c.on("arcade"));
    assert_eq!(c.text("name"), "R\u{e9}my");
    assert_eq!(c.num("fork_slow_compression_adjustment"), 50.0, "older setups lack it");
    assert_eq!(c.text("front_brake"), "Antilock");
    assert_eq!(c.num("name"), 0.0, "not a number");
}

#[test]
fn a_changed_value_is_written_the_way_the_simulator_writes_it() {
    let mut c = Config::parse(b"stability=24.000000\r\narcade=No\r\n");
    c.set_num("stability", 30.5);
    c.set("arcade", "Yes");
    c.set_num("ground_detail", 80.0);
    assert_eq!(c.bytes(), b"stability=30.500000\r\narcade=Yes\r\nground_detail=80.000000\r\n");
}

#[test]
fn whole_numbers_stay_whole_where_the_simulator_keeps_them_so() {
    let mut c = Config::parse(b"xres=640\nnumber=51\nfov=92.000000\n");
    c.set_num("xres", 1920.0);
    c.set_num("number", 7.0);
    c.set_num("fov", 80.0);
    assert_eq!(c.bytes(), b"xres=1920\nnumber=7\nfov=80.000000\n");
}

#[test]
fn a_setup_brings_bike_and_handling_but_no_keys() {
    let mut c = Config::parse(SAMPLE);
    c.lay(&Config::parse(b"stability=15.000000\nroll_damping=37.500000\nbike=yz250f(2014)\nthrottle_key=(k)q\n"));
    assert_eq!((c.num("roll_damping"), c.text("bike"), c.text("throttle_key")), (37.5, "yz250f(2014)", "(k)up"));
    let s = c.setup();
    let text = String::from_utf8_lossy(&s.bytes()).into_owned();
    assert!(text.starts_with("bike=yz250f(2014)\n"), "{text}");
    assert!(text.contains("\nstability=15.000000\n") && text.contains("\nrider_mass_distribution="));
    assert!(!text.contains("_key=") && !text.contains("xres="));
}

#[test]
fn every_key_the_menu_shows_is_known_once() {
    let mut names: Vec<_> = KEYS.iter().map(|k| k.name).collect();
    names.sort();
    let n = names.len();
    names.dedup();
    assert_eq!(names.len(), n);
    for k in KEYS {
        if let Kind::Number { low, high, .. } = k.kind {
            let v: f64 = k.usual.parse().unwrap_or(f64::NAN);
            assert!(low <= v && v <= high, "{} is usually {}", k.name, k.usual);
        }
        if let Kind::Choice(all) = k.kind {
            assert!(all.contains(&k.usual), "{}", k.name);
        }
    }
}

#[test]
fn the_installed_config_and_setups_are_all_understood() {
    let Some((own, _)) = crate::files::installed() else { return };
    let mut read = 0;
    let setups = std::fs::read_dir(own.join("setups")).into_iter().flatten().flatten().map(|e| e.path());
    for p in setups.chain([own.join("config")]).filter(|p| p.is_file()) {
        let b = std::fs::read(&p).unwrap();
        let c = Config::parse(&b);
        assert!(c.bytes() == b, "one of the files is not written back as it was");
        for k in c.keys() {
            assert!(KEYS.iter().any(|q| q.name == k) || k.starts_with("server_name"), "{k} is not known");
        }
        read += 1;
    }
    println!("{read} files read and written back the same");
}

#[test]
fn stability_sets_what_makes_the_bike_steadier_and_nothing_else() {
    let mut c = Config::parse(b"leveling=1.000000\nslow_damping_factor=1.250000\nmax_steering_force=900.000000\nrestricted_lock=5.500000\n");
    c.steady(15.0);
    // a setup someone made with it at 15
    let is = |c: &Config, k: &str| c.num(k);
    assert_eq!(["stability", "leveling", "roll_damping", "roll_limit_angle", "roll_limit_factor", "steering_damping", "land_damping_factor"].map(|k| is(&c, k)), [15.0, 28.0, 37.5, 50.25, 3.75, 22.0, 1.375]);
    assert_eq!(["slow_damping_factor", "max_steering_force", "restricted_lock"].map(|k| is(&c, k)), [1.25, 900.0, 5.5]);
    c.steady(24.0);
    assert_eq!(is(&c, "land_damping_factor"), 1.6);
}
