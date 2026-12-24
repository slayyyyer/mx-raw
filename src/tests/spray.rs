use super::*;
use crate::dirt::kinds;

fn ground(text: &str) -> Ground {
    Ground::new(vec![10.0; 65 * 65], 65, 2.0, vec![0], kinds(&format!("name dirt\n{text}\naddtile\n")))
}

/// The rear wheel under power, riding north at 30 feet a second with its tyre sliding so fast.
fn print(at: DVec3, slip: f64) -> Print {
    Print { wheel: 1, at, up: DVec3::Y, along: -DVec3::Z, load: 300.0, force: DVec3::Z * 200.0, slide: DVec3::Z * slip }
}

const GO: DVec3 = DVec3::new(0.0, 0.0, -30.0);
const FAR: DVec3 = DVec3::new(60.0, 14.0, 120.0); // an eye well away from it
const DIRT: &str = "roost count=4 slip_threshold=3 slow_speed=0 fast_speed=64 slow_angle=1.57 fast_angle=0.196 size=0.5 grow=2 drag=0 randomize=0 r=100 g=80 b=60 a=200 fade_r=10 fade_a=-100";

#[test]
fn a_wheel_that_slides_enough_throws_dirt_back_and_up() {
    let g = ground(DIRT);
    let mut s = Spray::default();
    s.print(g.kind(60.0, 60.0), &print(DVec3::new(60.0, 10.0, 60.0), 2.0), GO, 1.0);
    assert!(s.bits.is_empty(), "it hardly slides");
    s.print(g.kind(60.0, 60.0), &print(DVec3::new(60.0, 10.0, 60.0), 20.0), GO, 1.0);
    assert_eq!(s.bits.len(), 4);
    s.print(g.kind(60.0, 60.0), &print(DVec3::new(60.0, 10.0, 60.0), 20.0), GO, 2.5);
    assert_eq!(s.bits.len(), 14, "two and a half times as much");
    for b in &s.bits {
        assert!(b.go.z > 0.0 && b.go.y > 5.0, "it flies {}", b.go);
    }
}

#[test]
fn dirt_falls_grows_fades_and_is_gone_within_a_second() {
    let g = ground(DIRT);
    let mut s = Spray::default();
    s.print(g.kind(60.0, 60.0), &print(DVec3::new(60.0, 14.0, 60.0), 20.0), GO, 1.0);
    let first = s.specks(0.0, FAR);
    (0..32).for_each(|_| s.step(&g));
    let later = s.specks(0.0, FAR);
    assert_eq!((first.len(), first[0].0, first[0].1.len()), (1, 0, 4));
    let (a, b) = (first[0].1[0], later[0].1[0]);
    assert!((a.size - 0.5).abs() < 0.03 && (b.size - 1.0).abs() < 0.03, "{} then {}", a.size, b.size);
    assert!(a.colour[3] == 200 && (b.colour[3] as i32 - 175).abs() < 3 && b.colour[0] > a.colour[0], "{:?} then {:?}", a.colour, b.colour);
    (0..100).for_each(|_| s.step(&g));
    assert!(s.bits.is_empty());
}

#[test]
fn dirt_that_comes_up_to_the_eye_thins_out() {
    let g = ground(DIRT);
    let mut s = Spray::default();
    let at = DVec3::new(60.0, 14.0, 60.0);
    s.print(g.kind(60.0, 60.0), &print(at, 20.0), GO, 1.0);
    let solid = |away: f64| s.specks(0.0, at + DVec3::Z * away)[0].1.iter().map(|b| b.colour[3]).max().unwrap();
    assert_eq!((solid(1.0), solid(10.0)), (0, 200), "none of it on the lens, all of it at the bike");
    assert!((50..150).contains(&solid(4.5)), "{} half way", solid(4.5));
}

#[test]
fn it_does_not_fall_through_the_ground() {
    let g = ground(DIRT);
    let mut s = Spray::default();
    s.print(g.kind(60.0, 60.0), &print(DVec3::new(60.0, 10.0, 60.0), 4.0), DVec3::ZERO, 1.0);
    for _ in 0..127 {
        s.step(&g);
        assert!(s.bits.iter().all(|b| b.at.y >= 9.9));
    }
}

#[test]
fn tyres_leave_a_mark_every_few_feet_along_their_way() {
    let g = ground("treadmark texture=@a.png size=4 aspect=0.25 spacing=3 speed_threshold=-20\ntreadmark texture=@b.png size=8 aspect=0.125 spacing=6 slip_threshold=4 front=0");
    let ride = |speed: f64, slip: f64, wheel: usize| {
        let (mut s, mut at) = (Spray::default(), DVec3::new(60.0, 10.0, 120.0));
        while at.z > 90.0 {
            s.print(g.kind(at.x, at.z), &Print { wheel, ..print(at, slip) }, DVec3::new(0.0, 0.0, -speed), 1.0);
            at.z -= speed / 128.0;
        }
        s.marks
    };
    let slow = ride(12.0, 0.5, 0);
    assert!((9..=10).contains(&slow.len()), "{} marks in 30 feet", slow.len());
    for w in slow.windows(2) {
        assert!((w[0].1.mid[1] - w[1].1.mid[1] - 3.0).abs() < 0.2 && w[0].1.size == [1.0, 4.0]);
    }
    assert!(slow.iter().all(|m| (m.1.turn.sin()).abs() < 1e-6), "along the way it went");
    assert!(ride(40.0, 0.5, 1).is_empty(), "too fast for one and too little slide for the other");
    assert!(ride(40.0, 6.0, 0).is_empty(), "the other is for the rear wheel");
    assert_eq!(ride(40.0, 6.0, 1)[0].1.size, [1.0, 8.0]);
}

#[test]
fn a_mark_does_not_reach_across_a_jump() {
    let g = ground("treadmark texture=@a.png size=4 aspect=0.25 spacing=3");
    let mut s = Spray::default();
    for z in [120.0, 117.0, 90.0, 87.0] {
        if z == 90.0 { (0..40).for_each(|_| s.step(&g)); }
        s.print(g.kind(60.0, z), &print(DVec3::new(60.0, 10.0, z), 0.0), GO, 1.0);
    }
    let at: Vec<f32> = s.marks.iter().map(|m| m.1.mid[1]).collect();
    assert_eq!(at.len(), 2, "{at:?}");
    assert!(at[0] > 116.0 && at[1] < 91.0, "{at:?}");
}
