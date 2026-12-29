use super::*;
use crate::demo::{Record, State};
use glam::{DQuat, DVec3};

struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("mx-raw-home-{}-{name}", std::process::id()));
        drop(std::fs::remove_dir_all(&p));
        std::fs::create_dir_all(p.join("sim/setups")).unwrap();
        std::fs::create_dir_all(p.join("sim/Track")).unwrap();
        std::fs::create_dir_all(p.join("game")).unwrap();
        Tmp(p)
    }
    fn home(&self) -> Home {
        Home::open(self.0.join("saved"), Arc::new(Files::open(&self.0.join("sim"), &self.0.join("game"))))
    }
    fn sim(&self, name: &str) -> PathBuf {
        self.0.join("sim").join(name)
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

fn lap(seconds: f64) -> Demo {
    let s = |t: f64| State { time: t, at: DVec3::new(100.0, 1.0, 100.0 + t), turn: DQuat::IDENTITY, bars: 0.0, fork: 0.1, shock: 0.1, rider: DVec3::Y * 2.0, front: 0.0, rear: 0.0, throttle: 0.5, foot: false, gear: Some(1), rpm: 7000.0 };
    Demo::new("crf450(2018)", (0..=(seconds * 32.0) as usize).map(|k| Record::of(&s(k as f64 / 32.0), 1024.0)).collect())
}

#[test]
fn it_starts_from_the_simulators_settings_and_keeps_its_own_beside_them() {
    let t = Tmp::new("settings");
    let theirs = b"xres=1920\r\nname=Someone\r\nregkey=secret\r\nstability=24.000000\r\nmade_up=7\r\n";
    std::fs::write(t.sim("config"), theirs).unwrap();
    let h = t.home();
    let mut c = h.config();
    assert_eq!((c.text("name"), c.num("stability"), c.text("made_up")), ("Someone", 24.0, "7"));
    assert!(!c.keys().any(|k| k == "regkey"), "their key stays where it is");
    c.set("stability", "31.000000");
    h.keep(&c).unwrap();
    assert_eq!(t.home().config().num("stability"), 31.0);
    assert_eq!(std::fs::read(t.sim("config")).unwrap(), theirs);
    assert_eq!(std::fs::read(t.0.join("saved/config")).unwrap(), b"xres=1920\r\nname=Someone\r\nstability=31.000000\r\nmade_up=7\r\nrider_help=20\r\nmotion_blur=40\r\n");
    assert_eq!(h.theirs().num("stability"), 24.0, "and can be taken over anew");
}

#[test]
fn the_rider_of_the_first_days_is_still_the_same() {
    let t = Tmp::new("raw");
    std::fs::write(t.sim("config"), b"name=x\n").unwrap();
    std::fs::create_dir_all(t.0.join("saved")).unwrap();
    std::fs::write(t.0.join("saved/config"), b"rider_model=MX Raw\n").unwrap();
    assert_eq!(t.home().config().text("rider_model"), "Man");
}

#[test]
fn without_any_settings_the_usual_ones_hold() {
    let t = Tmp::new("none");
    assert_eq!((t.home().config().num("fov"), t.home().config().text("bike")), (90.0, "yz125"));
    assert!(t.home().setups().is_empty());
}

#[test]
fn the_rider_helps_until_told_not_to() {
    let t = Tmp::new("help");
    std::fs::write(t.sim("config"), "stability=24\n").unwrap();
    let h = t.home();
    assert_eq!((h.config().num("rider_help"), h.theirs().num("rider_help")), (20.0, 20.0));
    std::fs::create_dir_all(t.0.join("saved")).unwrap();
    std::fs::write(t.0.join("saved/config"), "stability=30\n").unwrap();
    assert_eq!((h.config().num("rider_help"), h.config().num("stability")), (20.0, 30.0), "also with settings kept before there was such a thing");
    let mut c = h.config();
    c.set_num("rider_help", 0.0);
    h.keep(&c).unwrap();
    assert_eq!(h.config().num("rider_help"), 0.0);
    assert!(!String::from_utf8(c.setup().bytes()).unwrap().contains("rider_help"), "setups stay the simulator's");
}

#[test]
fn setups_come_from_both_folders_and_go_to_one() {
    let t = Tmp::new("setups");
    for (n, s) in [("sand", "11"), ("Hard", "12")] {
        std::fs::write(t.sim(&format!("setups/{n}")), format!("bike=yz250f\nstability={s}\n")).unwrap();
    }
    let h = t.home();
    assert_eq!(h.setups(), ["Hard", "sand"]);
    let mut mine = h.setup("sand").unwrap();
    assert_eq!(mine.num("stability"), 11.0);
    mine.set("stability", "40");
    h.keep_setup("sand", &mine).unwrap();
    h.keep_setup("new one", &mine).unwrap();
    assert_eq!(h.setups(), ["Hard", "new one", "sand"]);
    assert_eq!((h.setup("sand").unwrap().num("stability"), h.setup("Hard").unwrap().num("stability")), (40.0, 12.0));
    assert_eq!(std::fs::read(t.sim("setups/sand")).unwrap(), b"bike=yz250f\nstability=11\n");
    assert!(std::fs::read_dir(t.sim("setups")).unwrap().count() == 2);
    for bad in ["", "..", "a/b", "a\\b", "c:x", "con?"] {
        assert!(h.keep_setup(bad, &mine).is_err(), "{bad} is no name");
    }
    assert!(h.setup("nobody").is_none());
}

#[test]
fn the_faster_of_two_kept_laps_is_the_one_to_beat() {
    let t = Tmp::new("laps");
    let h = t.home();
    assert!(h.lap("Track").is_none());
    std::fs::write(t.sim("Track/fastlap.mxdemo"), lap(50.0).write()).unwrap();
    assert!((h.lap("Track").unwrap().length() - 50.0).abs() < 0.1);
    let c = Config::parse(b"bike=crf450(2018)\nname=Someone\nnumber=71\n");
    h.keep_lap("Track", lap(40.0), &c).unwrap();
    assert!((h.lap("Track").unwrap().length() - 40.0).abs() < 0.1);
    let head = b"MX06 1 0 1000 1666\nTrack\ncrf450(2018)|@rider_body.png|@crf450.png|@wheels.png|@rider_head.png\n71\nSomeone\n\n";
    assert!(std::fs::read(t.0.join("saved/Track/fastlap.mxdemo")).unwrap().starts_with(head), "it says whose it is");
    h.keep_lap("Track", lap(60.0), &c).unwrap();
    assert!((h.lap("Track").unwrap().length() - 50.0).abs() < 0.1);
    assert_eq!(std::fs::read(t.sim("Track/fastlap.mxdemo")).unwrap(), lap(50.0).write());
}

#[test]
fn every_screenshot_has_a_name_of_its_own() {
    let t = Tmp::new("shots");
    let h = t.home();
    let a = h.shot().unwrap();
    std::fs::write(&a, b"x").unwrap();
    let b = h.shot().unwrap();
    assert!(a != b && b.extension().unwrap() == "png" && b.starts_with(t.0.join("saved")));
}

#[test]
fn the_last_falls_are_kept_and_nothing_else_is_touched() {
    let t = Tmp::new("falls");
    let h = t.home();
    let fall = |k: usize| Crash { track: String::new(), bike: "crf450".into(), settings: vec![], why: crate::crash::Why { knock: k as f64, ..Default::default() }, steps: vec![], ground: vec![(k as u32, 1.5, 0.5)] };
    h.keep_crash("Track", fall(0)).unwrap();
    std::fs::write(t.0.join("saved/crashes/crash of mine.txt"), b"x").unwrap();
    (1..FALLS + 5).for_each(|k| h.keep_crash("Track", fall(k)).unwrap());
    let all: Vec<Crash> = h.crashes().iter().map(|p| Crash::read(&std::fs::read(p).unwrap()).unwrap()).collect();
    assert_eq!((all.len(), all[0].why.knock, all[FALLS - 1].why.knock, &all[0].track[..]), (FALLS, 5.0, FALLS as f64 + 4.0, "Track"));
    assert!(t.0.join("saved/crashes/crash of mine.txt").exists());
    // and of whole rides only the last
    assert!(h.last_ride().is_none());
    (1..3).for_each(|k| h.keep_ride("Track", fall(k)).unwrap());
    assert_eq!((h.last_ride().unwrap().why.knock, h.crashes().len()), (2.0, FALLS));
}

#[test]
fn a_track_knows_its_fastest_lap_and_when_it_was_last_ridden() {
    let t = Tmp::new("best");
    let h = t.home();
    assert_eq!(h.best("Track"), (None, None));
    std::fs::write(t.sim("Track/fastlap.mxdemo"), lap(50.0).write()).unwrap();
    let (theirs, first) = h.best("Track");
    assert!((theirs.unwrap() - 50.0).abs() < 0.1 && first.is_some());
    h.keep_lap("Track", lap(40.0), &Config::default()).unwrap();
    let (mine, then) = h.best("Track");
    assert!((mine.unwrap() - 40.0).abs() < 0.1 && then >= first);
}

#[test]
fn it_remembers_whether_it_filled_the_screen() {
    let t = Tmp::new("full");
    let h = t.home();
    assert!(!h.full());
    h.keep_full(true).unwrap();
    assert!(t.home().full());
    h.keep_full(false).unwrap();
    assert!(!t.home().full());
}

#[test]
fn what_was_saved_under_the_old_name_comes_along() {
    let t = Tmp::new("renamed");
    let (old, new) = (t.0.join("Rutline"), t.0.join("MX Raw"));
    assert_eq!(settled(&t.0), new, "with nothing there yet it is simply the new one");
    assert!(!new.exists());
    std::fs::create_dir_all(old.join("crashes")).unwrap();
    std::fs::write(old.join("config"), "a").unwrap();
    std::fs::write(old.join("crashes/last.ride"), "b").unwrap();
    assert_eq!(settled(&t.0), new);
    assert!(!old.exists() && std::fs::read(new.join("config")).unwrap() == b"a" && std::fs::read(new.join("crashes/last.ride")).unwrap() == b"b");
    // and what is there already is never replaced
    std::fs::create_dir_all(&old).unwrap();
    std::fs::write(old.join("config"), "c").unwrap();
    assert_eq!(settled(&t.0), new);
    assert!(old.join("config").exists() && std::fs::read(new.join("config")).unwrap() == b"a");
}
