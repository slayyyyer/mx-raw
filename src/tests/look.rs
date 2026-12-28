use super::*;
use std::path::PathBuf;

struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("rutline-look-{}-{name}", std::process::id()));
        drop(std::fs::remove_dir_all(&p));
        std::fs::create_dir_all(p.join("game")).unwrap();
        Tmp(p)
    }
    fn put(&self, name: &str, data: &[u8]) {
        std::fs::write(self.0.join(name), data).unwrap();
    }
    /// A picture of one colour.
    fn dot(&self, name: &str, c: [u8; 4]) {
        image::RgbaImage::from_pixel(4, 4, image::Rgba(c)).save_with_format(self.0.join(name), image::ImageFormat::Png).unwrap();
    }
    /// A model with one triangle, `wide` feet across.
    fn model(&self, name: &str, wide: f64) {
        self.put(name, format!("JM1\n50 0.5 1 1 1\n3 1\n0 0 0 0 1 0 0 0\n{wide} 0 0 0 1 0 1 0\n0 1 0 0 1 0 0 1\n0 1 2\n").as_bytes());
    }
    fn stock(name: &str) -> Tmp {
        let t = Tmp::new(name);
        for p in ["frame", "fork_upper", "fork_lower", "swingarm", "front_plate", "side_plates"] {
            t.model(&format!("rm250_{p}.jm"), 1.0);
        }
        for p in ["front_wheel", "rear_wheel", "rider_body", "rider_body_fp", "rider_head", "rider_plate"] {
            t.model(&format!("{p}.jm"), 1.0);
        }
        for (p, r) in [("rm250", 10), ("wheels", 20), ("rider_body", 30), ("rider_head", 40), ("numbers", 50)] {
            t.dot(&format!("{p}.png"), [r, 0, 0, 255]);
        }
        t
    }
    fn open(&self) -> Files {
        Files::open(&self.0, &self.0.join("game"))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

fn of(l: &Look, part: Part) -> (f32, u8) {
    let p = l.pieces.iter().find(|p| p.part == part).unwrap();
    (p.mesh.corners[1].at[0], l.pics[p.pic].px[0])
}

#[test]
fn a_bike_is_the_newest_that_was_made_by_its_year() {
    let t = Tmp::new("year");
    for n in ["crf450_frame.jm", "crf450v2013_frame.jm", "crf450v2017_frame.jm", "125sx_frame.jm"] {
        t.put(n, b"");
    }
    let f = t.open();
    for (name, want) in [("crf450(2018)", "crf450v2017"), ("crf450(2014)", "crf450v2013"), ("crf450(2005)", "crf450"), ("crf450", "crf450"), ("125sx(2020)", "125sx"), ("crf450v2013", "crf450v2013")] {
        assert_eq!(stem(&f, name), want, "{name}");
    }
}

#[test]
fn everything_is_stock_where_the_config_says_nothing() {
    let l = Look::load(&Tmp::stock("stock").open(), &Config::parse(b"bike=rm250\n"));
    assert_eq!((of(&l, Part::Rigid(pose::FRAME)).1, of(&l, Part::Rigid(pose::FRONT)).1, of(&l, Part::Body).1, of(&l, Part::Head).1), (10, 20, 30, 40));
    assert_eq!(l.pieces.len(), 12);
    assert!(l.missing.is_empty(), "{:?}", l.missing);
}

#[test]
fn gear_comes_with_its_own_models() {
    let t = Tmp::stock("gear");
    t.model("rider_body-2014 Fox.jm", 2.0);
    t.dot("rider_body-2014 Fox-Ian [Red & Blue].png", [77, 0, 0, 255]);
    t.model("rm250_frame-Works.jm", 3.0);
    t.dot("rm250-Works-No 1.png", [78, 0, 0, 255]);
    t.dot("rider_head-alt.png", [79, 0, 0, 255]);
    let l = Look::load(&t.open(), &Config::parse(b"bike=rm250\nrider_texture=2014 Fox-Ian [Red & Blue]\nbike_texture=Works-No 1\nhead_texture=alt\n"));
    assert_eq!(of(&l, Part::Body), (2.0, 77));
    assert_eq!(of(&l, Part::Rigid(pose::FRAME)), (3.0, 78));
    assert_eq!(of(&l, Part::Rigid(pose::ARM)), (1.0, 78)); // what it has no model for is the stock one
    assert_eq!(of(&l, Part::Head), (1.0, 79));
}

#[test]
fn a_locked_picture_is_left_alone_and_said() {
    let t = Tmp::stock("locked");
    t.model("rider_body-New.jm", 2.0);
    t.put("rider_body-New-Me.png.scram", b"not for us");
    let l = Look::load(&t.open(), &Config::parse(b"bike=rm250\nrider_texture=New-Me\nwheel_texture=Gone\n"));
    assert_eq!(of(&l, Part::Body), (1.0, 30)); // the stock picture belongs on the stock model
    assert_eq!(l.missing, ["Gear \"New-Me\" is locked by its maker", "Wheels \"Gone\" was not found"]);
}

/// Digits of a colour of their own, each as wide as its number says, with a red dot where it begins.
fn digits() -> image::RgbaImage {
    let mut im = image::RgbaImage::new(512, 256);
    let mut at = (0, 0);
    for d in 0..10u32 {
        if d == 8 {
            at = (0, 117);
        }
        let wide = 40 + 2 * d;
        for y in 0..117 {
            for x in 0..wide {
                im.put_pixel(at.0 + x, at.1 + y, image::Rgba([10 * d as u8, 200, 200, 255]));
            }
        }
        im.put_pixel(at.0, at.1, image::Rgba([255, 0, 0, 255]));
        at.0 += wide;
        im.put_pixel(at.0, at.1, image::Rgba([255, 0, 0, 255]));
    }
    im.put_pixel(0, 234, image::Rgba([255, 0, 0, 255]));
    im
}

#[test]
fn a_number_is_put_together_from_its_digits() {
    let p = number(&digits(), 78);
    let at = |x: u32| p.px[((p.h / 2 * p.w + x) * 4) as usize..][..4].to_vec();
    assert_eq!((at(p.w / 2 - 25), at(p.w / 2 + 25)), (vec![70, 200, 200, 255], vec![80, 200, 200, 255]));
    let row: Vec<u8> = (0..p.w).map(|x| at(x)[3]).collect();
    let (from, to) = (row.iter().position(|a| *a > 0).unwrap(), row.iter().rposition(|a| *a > 0).unwrap());
    assert!((from + to).abs_diff(p.w as usize - 1) <= 2, "{from} {to}"); // in the middle
    assert!(from > 0 && to < p.w as usize - 1); // so that nothing is drawn beside it
    assert!(!p.px.chunks(4).any(|c| c[0] > 100)); // and without the dots
    assert_eq!(number(&digits(), 1234).px, number(&digits(), 999).px);
}

#[test]
fn a_short_number_is_drawn_bigger_and_a_long_one_still_fits() {
    let size = |n: u32| {
        let p = number(&digits(), n);
        let on = |x: u32, y: u32| p.px[((y * p.w + x) * 4 + 3) as usize] > 0;
        let (xs, ys): (Vec<u32>, Vec<u32>) = (0..p.w * p.h).map(|k| (k % p.w, k / p.w)).filter(|&(x, y)| on(x, y)).unzip();
        (xs.iter().max().unwrap() - xs.iter().min().unwrap(), ys.iter().max().unwrap() - ys.iter().min().unwrap())
    };
    let ((w1, h1), (w3, h3)) = (size(1), size(999));
    assert!(h1 as f64 > 1.1 * h3 as f64 && w3 > w1 && w3 < 250, "{w1} {h1} {w3} {h3}");
}

#[test]
fn only_what_can_be_seen_is_offered() {
    let t = Tmp::stock("offer");
    t.dot("rider_body-A-Red.png", [1; 4]);
    t.dot("rider_body-A_norm.png", [1; 4]);
    t.dot("rider_body-A_spec.png", [1; 4]);
    t.put("rider_body-B-Red.png.scram", b"");
    t.dot("rm250-A-One.png", [1; 4]);
    let f = t.open();
    assert_eq!(offered(&f, "rider_body"), ["A-Red"]);
    assert_eq!(offered(&f, "rm250"), ["A-One"]);
    assert_eq!(bikes(&f), ["rm250"]);
}

#[test]
fn a_figure_moves_with_its_bones() {
    let mesh = Mesh {
        corners: [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]].map(|at| Corner { at, out: [0.0, 1.0, 0.0], uv: [0.0; 2] }).to_vec(),
        index: vec![], bones: vec!["torso".into(), "armlowerleft".into()], weights: vec![1.0, 0.0, 0.5, 0.5], shine: [0.0; 5], mirror: 0.0,
    };
    let mut bones = [DAffine3::IDENTITY; 9];
    bones[8] = DAffine3::from_translation(DVec3::Y * 3.0);
    bones[0] = DAffine3::from_translation(DVec3::Z * 4.0);
    let mut out = vec![];
    skin(&mesh, &bones, &mut out);
    assert_eq!((out[0].at, out[1].at), ([0.0, 3.0, 0.0], [1.0, 1.5, 2.0]));
    assert_eq!(out[1].out, [0.0, 1.0, 0.0]);
}

#[test]
fn only_the_forearms_are_kept_for_your_own_eyes() {
    let corner = Corner { at: [0.0; 3], out: [0.0, 1.0, 0.0], uv: [0.0; 2] };
    let mesh = Mesh { corners: vec![corner; 4], index: vec![0, 1, 2, 1, 2, 3], bones: vec!["armlowerleft".into(), "armupperleft".into()], weights: vec![1.0, 0.0, 0.6, 0.4, 0.5, 0.5, 0.0, 1.0], shine: [0.0; 5], mirror: 0.0 };
    assert_eq!(forearms(mesh).index, [0, 1, 2]);
}

#[test]
fn recordings_name_what_is_worn_as_the_simulator_does() {
    let t = Tmp::stock("worn");
    for n in ["rider_body-Mine.png", "rm250-Locked.png.scram"] {
        t.put(n, b"x");
    }
    let c = Config::parse(b"bike=rm250\nrider_texture=Mine\nbike_texture=Locked\nwheel_texture=Gone\n");
    assert_eq!(worn(&t.open(), &c), ["@rider_body-Mine.png", "@rm250-Locked.png", "@wheels.png", "@rider_head.png"]);
}
