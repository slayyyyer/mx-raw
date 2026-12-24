use super::*;
use crate::bike::{Bike, Setup};
use crate::demo::State;
use glam::DVec2;

fn ground() -> Ground {
    Ground::new((0..257 * 257).map(|k| if k % 257 < 100 { 30.0 } else { 0.0 }).collect(), 257, 1.0, vec![], vec![])
}

fn bike(x: f64, z: f64, way: f64) -> State {
    let mut b = Bike::new("crf450", Setup::of(&Config::default()));
    b.place(&ground(), DVec2::new(x, z), way);
    b.state()
}

fn config(more: &str) -> Config {
    Config::parse(format!("fov=92\nthird_person_height=5\nthird_person_distance=10\n{more}").as_bytes())
}

fn flat(v: DVec3) -> DVec2 {
    DVec2::new(v.x, v.z)
}

#[test]
fn it_follows_from_behind_and_above() {
    let (g, c, s) = (ground(), config(""), bike(200.0, 150.0, 0.0));
    let cam = View::default().behind(s.at, s.turn, DVec3::NEG_Z * 40.0, &c, &g, 0.01);
    assert!((flat(cam.eye).distance(flat(s.at)) - 10.0).abs() < 0.01 && cam.eye.z > s.at.z && (cam.eye.y - s.at.y - 5.0).abs() < 0.01);
    assert!(cam.axes().0.dot((s.at + DVec3::Y * 2.0 - cam.eye).normalize()) > 0.98 && cam.fov == 92.0 && cam.roll == 0.0);
}

#[test]
fn it_swings_round_after_the_bike_unless_it_is_fixed_to_it() {
    let g = ground();
    let (north, west) = (bike(200.0, 150.0, 0.0), bike(200.0, 150.0, std::f64::consts::FRAC_PI_2));
    let side = |v: &mut View, s: &State, c: &Config, dt: f64| flat(v.behind(s.at, s.turn, DVec3::ZERO, c, &g, dt).eye - s.at) / 10.0;
    let mut v = View::default();
    side(&mut v, &north, &config(""), 0.01);
    let soon = side(&mut v, &west, &config(""), 0.05);
    assert!(soon.x > 0.05 && soon.x < 0.6, "it has only begun to: {soon}");
    let later = (0..100).map(|_| side(&mut v, &west, &config(""), 0.05)).last().unwrap();
    assert!(later.distance(DVec2::X) < 0.01, "{later}");
    let mut v = View::default();
    side(&mut v, &north, &config("rigid_camera=Yes"), 0.01);
    assert!(side(&mut v, &west, &config("rigid_camera=Yes"), 0.001).distance(DVec2::X) < 1e-6);
}

#[test]
fn it_never_dips_into_the_ground() {
    let (g, s) = (ground(), bike(104.0, 150.0, -std::f64::consts::FRAC_PI_2)); // a cliff is behind it
    let cam = View::default().behind(s.at, s.turn, DVec3::ZERO, &config(""), &g, 0.01);
    assert!(cam.eye.x < 99.0 && cam.eye.y > 31.0, "{}", cam.eye);
}

#[test]
fn it_jumps_when_the_bike_is_put_somewhere_else() {
    let (g, c) = (ground(), config(""));
    let mut v = View::default();
    let a = bike(200.0, 50.0, 0.0);
    v.behind(a.at, a.turn, DVec3::ZERO, &c, &g, 0.01);
    let b = bike(200.0, 200.0, std::f64::consts::PI);
    let cam = v.behind(b.at, b.turn, DVec3::ZERO, &c, &g, 0.01);
    assert!(flat(cam.eye - b.at).distance(DVec2::new(0.0, -10.0)) < 0.01, "{}", cam.eye);
}

#[test]
fn eyes_go_with_the_bike_as_far_as_wanted() {
    let mut s = bike(200.0, 150.0, 0.0);
    let eye = s.at + DVec3::Y * 3.0;
    let level = eyes(eye, s.turn, &config(""));
    assert!(level.eye == eye && level.axes().0.y < -0.1 && level.roll.abs() < 0.01);
    let higher = eyes(eye, s.turn, &config("first_person_height=0.5\nfirst_person_angle=10"));
    assert!((higher.eye.y - eye.y - 0.5).abs() < 0.03 && higher.axes().0.y < level.axes().0.y - 0.1);
    s.turn *= DQuat::from_rotation_z(-0.8);
    let roll = |c: &str| eyes(eye, s.turn, &config(c)).axes().1.y;
    assert!(roll("") < -0.6 && roll("first_person_gimbal=1").abs() < 0.01 && (-0.5..-0.2).contains(&roll("first_person_gimbal=0.5")), "{} {}", roll(""), roll("first_person_gimbal=0.5"));
}
