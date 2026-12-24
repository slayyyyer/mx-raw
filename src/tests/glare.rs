use super::*;

const TEXT: &str = "sun_vector [ 1 1 1 ]
flare_element [ 0.0 1.0 ] [ 0.5 0.25 1.5 ] 0.75 @glare.png
flare_element [ 0.25 -0.5 ] [ 0.0 0.0 0.125 ] 0.5 @sx2018/sky/ring.png
flare_vector [ 0.0 1.0 -2.0 ]
flare_element [ 0.0 1.0 ] [ 1.0 1.0 1.0 ] 0.3 @glare.png
flare_point [862.5 250.0 474.5]
flare_element [ 0.0 1.0 ] [ 1.0 1.0 1.0 ] 0.3 @never.png
";

fn read_it() -> (Vec<Glare>, Vec<String>) {
    let mut names = Vec::new();
    let all = read(TEXT, &mut |n: &str| { names.push(n.to_string()); names.len() - 1 });
    (all, names)
}

fn camera(yaw: f64, pitch: f64) -> Camera {
    Camera { eye: DVec3::new(100.0, 10.0, 100.0), yaw, pitch, roll: 0.0, fov: 90.0 }
}

#[test]
fn each_light_has_the_pictures_written_above_it() {
    let (all, names) = read_it();
    assert_eq!(names, ["glare.png", "sx2018/sky/ring.png", "glare.png"]);
    assert_eq!(all.len(), 2);
    assert!(matches!(all[0].from, Light::Way(w) if w.distance(DVec3::new(0.0, 1.0, -2.0).normalize()) < 1e-9));
    assert!(matches!(all[1].from, Light::Place(p) if p.distance(DVec3::new(862.5, 250.0, 474.5)) < 1e-9));
    assert_eq!((all[0].bits.len(), all[1].bits.len()), (2, 1));
    let b = &all[0].bits[1];
    assert_eq!((b.across, b.along, b.size, b.pic, b.colour), (0.25, -0.5, 0.5, 1, [0, 0, 32]));
    assert_eq!(all[0].bits[0].colour, [128, 64, 255]);
}

/// Where on the picture something lies: right and up of its middle, in halves of its width, and how wide it is.
fn on(c: &Camera, s: &Speck) -> (f64, f64, f64) {
    let (ahead, right, up) = c.axes();
    let d = DVec3::from(s.at.map(f64::from)) - c.eye;
    let k = d.dot(ahead) * (c.fov / 2.0).to_radians().tan();
    (d.dot(right) / k, d.dot(up) / k, s.size as f64 / k / 2.0)
}

#[test]
fn it_lies_on_a_line_from_the_light_through_the_middle() {
    let (all, _) = read_it();
    let c = camera(0.0, 0.0);
    let got = laid(&all[..1], &c, 1.0, |_, _, _| 1.0);
    assert_eq!(got.iter().map(|g| g.0).collect::<Vec<_>>(), [0, 1]);
    let (a, b) = (on(&c, &got[0].1), on(&c, &got[1].1));
    // the light is straight ahead and halfway up; the second lies half as far below the middle, and beside that line
    assert!((a.0.abs() < 1e-4) && (a.1 - 0.5).abs() < 1e-4, "{a:?}");
    assert!((b.0.abs() - 0.125).abs() < 1e-4 && (b.1 + 0.25).abs() < 1e-4, "{b:?}");
    // sizes are shares of the picture's height
    assert!((a.2 - 0.75).abs() < 1e-4 && (b.2 - 0.5).abs() < 1e-4, "{a:?} {b:?}");
    let wide = on(&c, &laid(&all[..1], &c, 2.0, |_, _, _| 1.0)[0].1);
    assert!((wide.2 - 0.375).abs() < 1e-4 && (wide.1 - 0.5).abs() < 1e-4, "{wide:?}");
}

#[test]
fn none_shows_when_the_light_is_out_of_the_picture_or_hidden() {
    let (all, _) = read_it();
    let many = |yaw: f64, pitch: f64, clear: f64| laid(&all[..1], &camera(yaw, pitch), 16.0 / 9.0, |_, _, _| clear);
    assert_eq!(many(180.0, 0.0, 1.0).len(), 0, "behind you");
    assert_eq!(many(0.0, 60.0, 1.0).len(), 0, "far above the picture");
    assert_eq!(many(0.0, 0.0, 0.0).len(), 0, "behind a hill");
    let (full, half) = (many(0.0, 0.0, 1.0)[0].1.colour, many(0.0, 0.0, 0.5)[0].1.colour);
    assert_eq!((full, half), ([128, 64, 255, 255], [64, 32, 128, 255]));
}

#[test]
fn a_lamp_is_asked_for_only_as_far_as_it_stands() {
    let (all, _) = read_it();
    let c = Camera { eye: DVec3::new(862.5, 250.0, 574.5), ..camera(0.0, 0.0) };
    let mut asked = vec![];
    let got = laid(&all[1..], &c, 1.0, |eye, way, far| { asked.push((eye, way, far)); 1.0 });
    assert_eq!(got.len(), 1);
    assert!(asked.len() == 1 && (asked[0].2 - 100.0).abs() < 1e-9 && asked[0].1.distance(DVec3::NEG_Z) < 1e-9, "{asked:?}");
}
