use super::*;

#[test]
fn a_type_of_ground_has_the_usual_values_unless_it_says_otherwise() {
    let k = kinds("name soil\ntexture @dirt.ppm\nfriction 1.0 0\nfriction 1.2 1.5\nroll_resist 40 60 35\nerode_depth 0.5\naddtile\nname ice\nfriction 0.2 0\naddtile\n");
    assert_eq!(k.len(), 2);
    assert_eq!((k[0].name.as_str(), k[0].texture.as_str(), k[1].name.as_str()), ("soil", "dirt.ppm", "ice"));
    assert_eq!((k[0].erode_depth, k[0].erode_lower, k[0].erode_upper, k[0].erode_radius), (0.5, 50.0, 150.0, 4.0));
    assert_eq!(k[1].erode_limit, [(0.0, 1.0, 1.0), (1.0, 0.0, 0.0)]);
}

#[test]
fn grip_depends_on_how_fast_a_tyre_slides() {
    let k = &kinds("friction 1.0 0\nfriction 1.2 2\nfriction 1.0 10\naddtile")[0];
    assert_eq!((k.grip(0.0, 0.0), k.grip(2.0, 0.0), k.grip(50.0, 0.0)), (1.0, 1.2, 1.0));
    assert!((k.grip(1.0, 0.0) - 1.05).abs() < 1e-9, "a quarter of the way at half the speed: squares are what counts");
    let k = &kinds("slip_function 1\nfriction 1.0 0\nfriction 1.2 2\naddtile")[0];
    assert!((k.grip(1.0, 0.0) - 1.1).abs() < 1e-9);
    let k = &kinds("slip_function 2\nfriction 0.5 -4\nfriction 1.0 0\nfriction 0.8 4\naddtile")[0];
    assert!((k.grip(4.0, -4.0) - 0.5).abs() < 1e-9 && (k.grip(4.0, 4.0) - 0.8).abs() < 1e-9, "driving and braking are told apart");
}

#[test]
fn rolling_is_harder_at_speed() {
    let k = &kinds("roll_resist 40 60 0\nroll_resist 50 70 40\naddtile")[0];
    assert_eq!((k.roll(0.0, 0.0), k.roll(20.0, 0.0), k.roll(90.0, 0.0)), (40.0, 45.0, 50.0), "it grows with speed up to the last one given");
    assert!(k.roll(20.0, 200.0) > 45.0 && k.roll(20.0, 200.0) < 65.0 && k.roll(20.0, 1e5) == 65.0, "and with the load on the tyre, from the first number to the second");
    assert_eq!(kinds("roll_resist 0\naddtile")[0].roll(30.0, 300.0), 0.0, "one number is for every tyre and speed");
}

#[test]
fn thrown_dirt_and_marks_are_read() {
    let k = &kinds("roost texture=@r.png count=12.5 dig=2 r=120 fade_a=-128\nroost splash=1\ntreadmark texture=@t.png front=0 slip_threshold=-3\naddtile")[0];
    assert_eq!((k.roost.len(), k.marks.len()), (2, 1));
    assert_eq!((k.roost[0].count, k.roost[0].dig, k.roost[0].colour[0], k.roost[0].fade[3], k.roost[0].size), (12.5, 2.0, 120.0, -128.0, 0.25));
    assert_eq!((k.roost[1].splash, k.marks[0].front, k.marks[0].slip_threshold, k.marks[0].size), (true, 0, -3.0, 8.0));
}

fn hill() -> Ground {
    // rises one foot in every two to the east, and has a step to other dirt halfway south
    let n = 65;
    let h = (0..n * n).map(|k| (k % n) as f32 * 0.5).collect();
    Ground::new(h, n, 1.0, (0..16u8).map(|c| (c >= 8) as u8).collect(), kinds("name a\nfriction 1 0\naddtile\nname b\nfriction 0.5 0\naddtile"))
}

#[test]
fn the_ground_has_a_height_a_slope_and_a_kind_everywhere() {
    let g = hill();
    assert!((g.height(10.5, 3.25) - 5.25).abs() < 1e-6);
    let up = g.normal(10.5, 3.25);
    assert!((up - glam::DVec3::new(-0.5, 1.0, 0.0).normalize()).length() < 1e-6);
    assert_eq!((g.kind(5.0, 5.0).name.as_str(), g.kind(5.0, 60.0).name.as_str()), ("a", "b"));
    assert!(g.height(-50.0, 900.0).is_finite());
}

#[test]
fn a_sliding_wheel_digs_and_a_rolling_one_presses_only_when_it_is_heavy() {
    let mut g = Ground::new(vec![5.0; 129 * 129], 129, 1.0, vec![0], kinds("erode_depth 0.1\naddtile"));
    let push = |force, slip| Push { at: glam::DVec2::splat(64.0), force: glam::DVec2::new(force, 0.0), load: 200.0, slip, speed: 30.0, way: glam::DVec2::new(-1.0, 0.0), front: false, time: 0.1 };
    assert!(g.dig(&push(20.0, 0.0)).is_none(), "too little force to move dirt");
    let r = g.dig(&push(150.0, 8.0)).unwrap();
    assert!(g.height(64.0, 64.0) < 5.0, "a rut where it was");
    let all: f64 = g.h.iter().map(|&h| h as f64 - 5.0).sum();
    assert!(all.abs() < 1e-3, "what is dug out lies beside it: {all}");
    assert!(r.0 >= 55 && r.2 <= 75, "only near the wheel {r:?}");
}

#[test]
fn a_few_laps_hardly_show_and_many_leave_a_rut() {
    // recorded laps lie within 0.02 feet of the ground in the track's own files; this is a bend on the dirt of a common track
    let dirt = "erode_depth 5.5\nerode_lower 25\nerode_upper 120\nerode_displacement 0.35\nerode_radius 1.97\nerode_inner_depth 7.67\nerode_inner_radius 1.55\nerode_slip_scale 1\n\
        erode_limit 0 5 8\nerode_limit 0.45 3 7\nerode_limit 0.95 2.35 5\nerode_limit 1.5 1.05 2.35\nerode_limit 2.25 0.75 1.15\nerode_limit 3.25 0.05 0.45\naddtile";
    let mut g = Ground::new(vec![5.0; 129 * 129], 129, 1.0, vec![0], kinds(dirt));
    let mut after = vec![];
    for lap in 1..=40 {
        for k in 0..(100.0 / 40.0 * 128.0) as usize {
            let at = glam::DVec2::new(64.0, 114.0 - 40.0 * k as f64 / 128.0);
            g.dig(&Push { at, force: glam::DVec2::new(200.0, 100.0), load: 240.0, slip: 8.0, speed: 40.0, way: glam::DVec2::new(0.0, -1.0), front: false, time: 1.0 / 128.0 });
        }
        if lap == 5 || lap == 40 { after.push((56..73).map(|x| 5.0 - g.height(x as f64, 64.0)).fold(0.0, f64::max)); }
    }
    assert!((0.004..0.03).contains(&after[0]) && (0.04..0.3).contains(&after[1]), "after 5 and 40 laps {after:.3?} feet");
}

#[test]
fn every_type_of_ground_of_the_installed_tracks_is_read() {
    let Some((own, game)) = crate::files::installed() else { return };
    let f = crate::files::Files::open(&own, &game);
    let (mut n, mut odd) = (0, vec![]);
    for t in f.tracks() {
        let Some(d) = f.read(&format!("{t}/tileinfo")) else { continue };
        let k = kinds(&String::from_utf8_lossy(&d));
        n += 1;
        if let Some(k) = k.iter().find(|k| !(0.0..=100.0).contains(&k.grip(3.0, 0.0)) || !k.roll(30.0, 200.0).is_finite()) {
            odd.push(format!("{t}: {} grips {}", k.name, k.grip(3.0, 0.0)));
        } else if k.is_empty() {
            odd.push(format!("{t}: nothing"));
        }
    }
    println!("{n} tracks say what their ground is like, odd ones: {odd:?}");
    assert!(n > 0 && odd.len() * 20 <= n);
}
