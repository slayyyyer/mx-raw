use super::*;

/// A track whose heights are a slope with the numbers wanted, in a folder that is gone again afterwards.
struct Tmp(std::path::PathBuf);

impl Tmp {
    fn new(name: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("rutline-track-{}-{name}", std::process::id()));
        drop(std::fs::remove_dir_all(&p));
        std::fs::create_dir_all(p.join("game")).unwrap();
        std::fs::create_dir_all(p.join("Hill")).unwrap();
        let t = Tmp(p);
        t.put("Hill/terrain.hf", b"4 2.0 5.0 25.0\n");
        let im = image::ImageBuffer::<image::Luma<u16>, _>::from_fn(17, 17, |x, _| image::Luma([(x * 4095) as u16]));
        im.save(t.0.join("Hill/terrain.png")).unwrap();
        t
    }
    fn put(&self, name: &str, data: &[u8]) {
        std::fs::write(self.0.join(name), data).unwrap();
    }
    fn load(&self) -> Track {
        Track::load(&Files::open(&self.0, &self.0.join("game")), "Hill").unwrap()
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

#[test]
fn heights_and_size_are_as_the_file_says() {
    let t = Tmp::new("size").load();
    assert_eq!((t.n, t.world, t.lowest), (17, 32.0, 5.0));
    assert!((t.height(DVec2::new(16.0, 9.0)) - 15.0).abs() < 0.01, "{}", t.height(DVec2::new(16.0, 9.0)));
}

#[test]
fn older_tracks_keep_their_heights_behind_their_size() {
    let t = Tmp::new("old");
    std::fs::remove_file(t.0.join("Hill/terrain.png")).unwrap();
    let mut data = b"3 2.000000 5.000000 25.000000 :".to_vec();
    (0..17 * 17).for_each(|k| data.extend(((k % 17) as u16 * 4000 + (k / 17) as u16 * 90).to_le_bytes()));
    t.put("Hill/terrain.hf", &data);
    let g = t.load();
    assert_eq!((g.n, g.world), (17, 32.0));
    let want = 5.0 + 20.0 * (8.0 * 4000.0 + 4.5 * 90.0) / 65535.0; // the eighth of a row, between the fourth row and the fifth
    assert!((g.height(DVec2::new(16.0, 9.0)) - want).abs() < 0.001, "{} and not {want}", g.height(DVec2::new(16.0, 9.0)));
    data.pop();
    t.put("Hill/terrain.hf", &data);
    assert!(Track::load(&Files::open(&t.0, &t.0.join("game")), "Hill").is_err(), "a part of it is missing");
}

#[test]
fn ground_that_its_maker_locked_is_not_called_missing() {
    let t = Tmp::new("locked");
    let why = || Track::load(&Files::open(&t.0, &t.0.join("game")), "Hill").err().unwrap_or_default();
    std::fs::rename(t.0.join("Hill/terrain.png"), t.0.join("Hill/terrain.png.scram")).unwrap();
    assert!(why().contains("locked by its maker"), "{}", why());
    std::fs::remove_file(t.0.join("Hill/terrain.png.scram")).unwrap();
    assert!(why().contains("no terrain.png"), "{}", why());
}

#[test]
fn a_starting_gate_without_a_model_is_the_simulators_own() {
    let t = Tmp::new("gate");
    for n in ["startgate", "other"] {
        t.put(&format!("{n}.jm"), b"3\n1\n0 0 0 0 1 0 0 0\n1 0 0 0 1 0 1 0\n0 0 1 0 1 0 0 1\n0 1 2\n");
    }
    t.put("startgate.shp", b"2\n0 -0.5 2.75 0.25 1 2500 250\n1 -0.5 2.75 0.25 1 2500 250\n");
    for (n, c) in [("startgate.ppm", 40), ("other.png", 90)] {
        image::RgbImage::from_pixel(2, 2, image::Rgb([c, 0, 0])).save(t.0.join(n)).unwrap();
    }
    t.put("Hill/timing_gates", b"startinggate:\r\n[10.0 0.0 20.0] 1.5\r\n[14.0 0.0 20.0] 1.5 @other.jm @other.png\r\n [18.0 1.0 20.0]\t-1.25  \r\ncheckpoints:\r\n20 [5 0 5] [1 0 0]\r\n");
    let p = t.load().props;
    assert!(p.lost.is_empty(), "{:?}", p.lost);
    let got: Vec<_> = p.props[p.gate.clone()].iter().map(|g| (g.at.x, g.turn, p.pics[g.pic].px[0], g.shape.map(|s| p.shapes[s].len()))).collect();
    assert_eq!(got, [(10.0, 1.5, 40, Some(2)), (14.0, 1.5, 90, None), (18.0, -1.25, 40, Some(2))]);
}

#[test]
fn the_sky_has_four_sides_and_a_top() {
    let t = Tmp::new("sky");
    for (k, side) in ["n", "e", "s", "w", "u"].iter().enumerate() {
        image::RgbImage::from_pixel(2, 2, image::Rgb([10 + k as u8, 0, 0])).save(t.0.join(format!("sky-{side}.png"))).unwrap();
    }
    t.put("Hill/lighting", b"sky_u @sky-u.png\nsky_n @sky-n.png\nsky_e @sky-e.png\nsky_s @sky-s.png\nsky_w @sky-w.png\n");
    assert_eq!(t.load().sky.map(|p| p.unwrap().px[0]), [10, 11, 12, 13, 14]);
    assert!(Tmp::new("dark").load().sky.iter().all(|p| p.is_none()));
}

#[test]
fn dirt_and_tyre_marks_bring_their_pictures() {
    let t = Tmp::new("bits");
    image::RgbaImage::from_pixel(2, 2, image::Rgba([9, 0, 0, 255])).save(t.0.join("mark.png")).unwrap();
    image::RgbaImage::from_pixel(2, 2, image::Rgba([7, 0, 0, 255])).save(t.0.join("dust.png")).unwrap();
    t.put("Hill/tileinfo", b"name a\nroost texture=@dust.png\nroost texture=@gone.png\ntreadmark texture=@mark.png size=8\naddtile\nname b\nroost texture=@mark.png\naddtile\n");
    let t = t.load();
    let of = |k: usize| t.bits[k].px[0];
    assert_eq!((of(t.kinds[0].roost[0].pic), of(t.kinds[0].roost[1].pic), of(t.kinds[0].marks[0].pic), of(t.kinds[1].roost[0].pic)), (7, 0, 9, 9));
}

#[test]
fn fog_has_a_colour_and_a_density() {
    let t = Tmp::new("fog");
    let of = |text: &[u8]| { t.put("Hill/lighting", text); t.load().fog };
    assert_eq!(of(b"sun_color [ 1 1 1 ]\nfog [ .03 .02 .1 ] .00023\nnear_plane 0.25\n"), [0.03, 0.02, 0.1, 0.00023]);
    for none in ["", "fog [ 1 1 1 ]\n", "#fog [ .5 .5 .5 ] .001\n"] {
        assert_eq!(of(none.as_bytes())[3], 0.0, "{none}");
    }
}

#[test]
fn a_light_shows_until_a_hill_is_in_the_way() {
    // the ground climbs 20 feet over 32 to the right
    let t = Tmp::new("clear").load();
    let eye = DVec3::new(4.0, 12.0, 16.0);
    let of = |x: f64, y: f64, far: f64| t.clear(eye, DVec3::new(x, y, 0.0).normalize(), far);
    assert_eq!(of(1.0, 1.0, f64::MAX), 1.0);
    assert_eq!(of(1.0, 0.2, f64::MAX), 0.0);
    assert_eq!(of(1.0, 0.2, 5.0), 1.0, "a lamp in front of the hill");
    assert_eq!(of(-1.0, 0.0, f64::MAX), 1.0, "off the map nothing is in the way");
    let edge = (25.0f64 - 12.0) / 28.0;
    let part = of(1.0, edge, f64::MAX);
    assert!(part > 0.1 && part < 0.9, "half behind the top of the hill {part}");
}

#[test]
fn a_camera_can_lean() {
    let c = Camera { eye: DVec3::ZERO, yaw: 0.0, pitch: 0.0, roll: 90.0, fov: 90.0 };
    let (ahead, right, up) = c.axes();
    for (got, want) in [(ahead, DVec3::NEG_Z), (right, DVec3::NEG_Y), (up, DVec3::X)] {
        assert!(got.distance(want) < 1e-9, "{got} is not {want}");
    }
}

#[test]
fn a_camera_looks_the_way_it_is_turned() {
    use glam::DQuat;
    let turn = DQuat::from_rotation_y(-0.6) * DQuat::from_rotation_x(-0.3) * DQuat::from_rotation_z(-0.8);
    let (ahead, right, up) = Camera::along(DVec3::ONE, turn, 80.0).axes();
    for (got, want) in [(ahead, turn * DVec3::NEG_Z), (right, turn * DVec3::X), (up, turn * DVec3::Y)] {
        assert!(got.distance(want) < 1e-9, "{got} is not {want}");
    }
}

fn drawn(w: u32, h: u32, f: impl Fn(u32, u32) -> [u8; 4]) -> image::RgbaImage {
    image::RgbaImage::from_fn(w, h, |x, y| image::Rgba(f(x, y)))
}

#[test]
fn a_picture_with_its_smaller_copies_below_is_only_the_picture() {
    let look = |x: u32, y: u32| if (x / 8 + y / 8) % 2 == 0 { [200, 30, 10, 255] } else { [20, 90, 200, if x > 40 { 0 } else { 255 }] };
    let full = drawn(64, 32, look);
    let sheet = drawn(64, 48, |x, y| if y < 32 { look(x, y) } else if x < 32 { look(x * 2, (y - 32) * 2) } else { [0, 0, 0, 0] });
    assert_eq!(alone(sheet), full);
}

#[test]
fn a_photo_of_the_same_shape_stays_whole() {
    for photo in [drawn(64, 48, |x, y| [(x * 4) as u8, (y * 5) as u8, 90, 255]), drawn(64, 48, |_, _| [255; 4]), drawn(60, 45, |x, y| [(x * y) as u8, 0, 0, 255])] {
        assert_eq!(alone(photo.clone()), photo);
    }
}
