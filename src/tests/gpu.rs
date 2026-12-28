use super::*;
use crate::{files::Files, jm::Corner, look::Piece};

/// Draws flat parts four feet before a camera on a flat track with the sun ahead of it. Each part has a colour and is
/// turned to the camera or away; all lean back by `lean`. Without a graphics card there is nothing to test.
fn drawn(name: &str, parts: &[([u8; 4], bool)], solid: f64, lean: f64) -> Option<image::RgbImage> {
    drawn_as(Part::Rigid(0), 0.5, name, parts, solid, lean)
}

/// The same with parts of another kind, whose pictures are looked up `u` across.
fn drawn_as(part: Part, u: f32, name: &str, parts: &[([u8; 4], bool)], solid: f64, lean: f64) -> Option<image::RgbImage> {
    let gpu = Gpu::new(&Instance::new(&Default::default()), None).ok()?;
    let at = std::env::temp_dir().join(format!("rutline-gpu-{}-{name}", std::process::id()));
    drop(std::fs::remove_dir_all(&at));
    ["game", "Flat"].iter().for_each(|d| std::fs::create_dir_all(at.join(d)).unwrap());
    std::fs::write(at.join("Flat/terrain.hf"), b"4 2.0 5.0 25.0\n").unwrap();
    std::fs::write(at.join("Flat/lighting"), b"sun_vector [ 0 .2 -1 ]\nsun_color [ .6 .6 .6 ]\nambient [ .4 .4 .4 ]\n").unwrap();
    image::ImageBuffer::<image::Luma<u16>, _>::new(17, 17).save(at.join("Flat/terrain.png")).unwrap();
    let track = Track::load(&Files::open(&at, &at.join("game")), "Flat").unwrap();
    drop(std::fs::remove_dir_all(&at));

    let eye = DVec3::new(16.0, 60.0, 16.0);
    let pieces = parts.iter().enumerate().map(|(pic, (_, toward))| {
        let corner = |x: f32, y: f32| Corner { at: [x, y, 0.0], out: [0.0, 0.0, if *toward { 1.0 } else { -1.0 }], uv: [u, 0.5] };
        let index = if *toward { vec![0, 1, 2, 0, 2, 3] } else { vec![0, 2, 1, 0, 3, 2] };
        let rigid = matches!(part, Part::Rigid(_));
        let mut corners = vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
        let (mut bones, mut weights) = (vec![], vec![]);
        if !rigid {
            corners.iter_mut().for_each(|c| c.at = (Vec3::from(c.at) + eye.as_vec3() - Vec3::Z * 4.0).into());
            (bones, weights) = (vec!["torso".into()], vec![1.0; 4]);
        }
        Piece { part, pic, mesh: Mesh { corners, index, bones, weights, ..Default::default() } }
    }).collect();
    let look = Look { pieces, pics: parts.iter().map(|p| Pic::dot(p.0)).collect(), missing: vec![] };
    let r = Renderer::new(gpu, TextureFormat::Rgba8Unorm, 1);
    let (s, dress) = (r.scene(track).unwrap(), r.dress(look));
    let still = DAffine3::IDENTITY;
    let mut pose = Pose { parts: [still; 6], bones: [still; 9], head: still, eye };
    pose.parts[0] = DAffine3::from_translation(eye + DVec3::NEG_Z * 4.0) * DAffine3::from_rotation_x(-lean) * DAffine3::from_rotation_y(lean);
    let show = Show { actors: vec![Actor { dress: &dress, pose: &pose, own_eyes: false, hidden: false, solid: solid as _ }], ..Default::default() };
    Some(r.snap(&s, Some(&Camera { eye, yaw: 0.0, pitch: 0.0, roll: 0.0, fov: 60.0 }), &show, 64, 64).unwrap())
}

fn middle(name: &str, parts: &[([u8; 4], bool)], solid: f64) -> Option<[u8; 3]> {
    Some(drawn(name, parts, solid, 0.0)?.get_pixel(32, 32).0)
}

const RED: [u8; 4] = [255, 0, 0, 255];
const GREEN: [u8; 4] = [0, 255, 0, 255];

#[test]
fn what_lies_exactly_on_a_part_shows() {
    let Some([r, g, _]) = middle("on", &[(RED, true), (GREEN, true)], 1.0) else { return };
    assert!(g > 60 && r < 10, "the number on a jersey is not seen: red {r}, green {g}");
}

#[test]
fn a_part_is_seen_from_behind() {
    let Some([r, g, b]) = middle("behind", &[(RED, false)], 1.0) else { return };
    assert!(r > 60 && g < 10 && b < 10, "{r} {g} {b}");
}

#[test]
fn a_part_seen_from_behind_has_no_holes() {
    let Some(p) = drawn("holes", &[(RED, false)], 1.0, 0.7) else { return };
    let holes = (26..38).flat_map(|y| (24..38).map(move |x| (x, y))).filter(|(x, y)| { let c = p.get_pixel(*x, *y).0; c[0] < 60 || c[1] > 10 }).count();
    assert_eq!(holes, 0, "of 168 pixels");
}

#[test]
fn the_side_away_from_the_sun_is_in_the_shade() {
    // the sun is ahead, so it shines on the far side of either
    let (Some(front), Some(back)) = (middle("near", &[(RED, true)], 1.0), middle("far", &[(RED, false)], 1.0)) else { return };
    assert!(back[0].abs_diff(front[0]) < 4, "from behind {back:?}, from the front {front:?}");
}

#[test]
fn a_ghost_does_not_show_its_inside() {
    let (Some(empty), Some(ghost)) = (middle("empty", &[], 1.0), middle("ghost", &[(RED, false)], 0.4)) else { return };
    assert_eq!(empty, ghost);
}

#[test]
fn the_number_on_the_back_is_there_once() {
    let of = |name: &str, u| Some(drawn_as(Part::Back, u, name, &[(RED, true)], 1.0, 0.0)?.get_pixel(32, 32).0);
    let (Some(on), Some(past), Some(empty)) = (of("once", 0.5), of("past", 1.3), middle("none", &[], 1.0)) else { return };
    assert!(on[0] > 60 && on[1] < 10, "{on:?}");
    assert_eq!(past, empty, "the picture began again past its edge");
}
