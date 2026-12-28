use super::*;

const TRIANGLE: &str = "0 0 0 0 1 0 0 0\n1 0 0 0 1 0 1 0\n0 0 1 0 1 0 0 1\n0 1 2\n";

#[test]
fn a_model_with_a_first_line_is_read() {
    let m = read(format!("JM1\r\n1 0.5 0.2 30 0\n3 1\n{TRIANGLE}").as_bytes()).unwrap();
    assert_eq!((m.corners.len(), &m.index[..], m.shine[3]), (3, &[0u32, 1, 2][..], 30.0));
    assert_eq!(m.corners[2].at, [0.0, 0.0, 1.0]);
    assert_eq!(m.corners[2].uv, [0.0, 0.0], "pictures are counted from the bottom");
    assert!(m.bones.is_empty());
}

#[test]
fn the_oldest_kind_begins_with_its_sizes() {
    let m = read(format!("3\n1\n{TRIANGLE}").as_bytes()).unwrap();
    assert_eq!((m.corners.len(), m.index.len()), (3, 3));
}

#[test]
fn bones_have_a_share_of_every_corner() {
    let text = "JM2\n2\ntorso,armupperleft\n1 1 1 10 0\n3 1\n0 0 0 0 1 0 0 0 1 0\n1 0 0 0 1 0 1 0 0.5 1.5\n0 0 1 0 1 0 0 1 0 0\n0\n1\n2\n";
    let m = read(text.as_bytes()).unwrap();
    assert_eq!(m.bones, ["torso", "armupperleft"]);
    assert_eq!(m.weights, [1.0, 0.0, 0.25, 0.75, 1.0, 0.0], "shares add up to one, and nothing belongs to the first");
}

#[test]
fn a_model_can_have_several_parts_that_shine_differently() {
    let text = format!("JM1\n50 1 1 1 1\n3 1\n{TRIANGLE}7 0.5 1 1 1\n3 2\n{TRIANGLE}2 1 0\n");
    let all = parts(text.as_bytes()).unwrap();
    assert_eq!(all.iter().map(|m| (m.shine[0], m.corners.len(), m.index.len())).collect::<Vec<_>>(), [(50.0, 3, 3), (7.0, 3, 6)]);
    let one = read(text.as_bytes()).unwrap();
    assert_eq!((one.corners.len(), &one.index[..]), (6, &[0u32, 1, 2, 3, 4, 5, 5, 4, 3][..]), "or all of it as one");
    assert!(read(format!("JM1\n50 1 1 1 1\n3 1\n{TRIANGLE}7 1 1 1 1\n3 1\n0 0 0").as_bytes()).is_none(), "a part of it is missing");
}

#[test]
fn a_part_there_twice_tells_how_much_it_mirrors() {
    let other = TRIANGLE.replace("1 0 0 0 1 0 1 0", "2 0 0 0 1 0 1 0");
    let text = format!("JM1\n50 1 1 1 1\n3 1\n{TRIANGLE}9 1 1 1 1\n3 1\n{other}-1 0.25 1 1 1\n3 1\n{TRIANGLE}-1 0.5 1 1 1\n3 0\n0 0 0 0 1 0 0 0\n0 0 0 0 1 0 0 0\n0 0 0 0 1 0 0 0\n");
    let all = parts(text.as_bytes()).unwrap();
    assert_eq!(all.iter().map(|m| (m.shine[0], m.mirror)).collect::<Vec<_>>(), [(50.0, 0.25), (9.0, 0.0), (-1.0, 0.0)], "what is no copy stays a part");
}

#[test]
fn every_part_of_a_figure_has_the_same_bones() {
    let row = "0 0 0 0 1 0 0 0 0 1\n";
    let text = format!("JM2\n2\ntorso,armupperleft\n1 1 1 1 1\n3 1\n{row}{row}{row}0 1 2\n2 1 1 1 1\n3 1\n{row}{row}{row}2 1 0\n");
    let all = parts(text.as_bytes()).unwrap();
    assert_eq!(all.len(), 2);
    assert!(all.iter().all(|m| m.bones.len() == 2 && m.weights == [0.0, 1.0, 0.0, 1.0, 0.0, 1.0]));
    assert_eq!(read(text.as_bytes()).unwrap().weights.len(), 12);
}

#[test]
fn a_model_can_be_empty_to_vanish_from_afar() {
    for s in ["JM1\n", "JM1\n0 0 0 0 0", "JM1\n0 0 0 0 0\n0 0\n"] {
        assert!(read(s.as_bytes()).unwrap().corners.is_empty(), "{s:?}");
    }
}

#[test]
fn a_damaged_model_is_refused() {
    for s in ["", "JM1\n1 1 1 1 1\n3 1\n0 0 0", "JM3\n", "hello", &format!("JM1\n1 1 1 1 1\n3 1\n{}", TRIANGLE.replace("0 1 2\n", "0 1 9\n")),
              "JM1\n1 1 1 1 1\n4000000000 4000000000\n"] {
        assert!(read(s.as_bytes()).is_none(), "{s:?}");
    }
}

#[test]
fn collision_shapes_are_balls() {
    let b = shape("2\n0 -.25 -.1 .5 .25 25000 2500\n0 1 0 1 1 2500 250\n");
    assert_eq!(b.len(), 2);
    assert_eq!((b[0].at.y, b[0].radius, b[0].friction, b[0].spring, b[0].damping), (-0.25, 0.5, 0.25, 25000.0, 2500.0));
    assert!(shape("nonsense").is_empty());
}

#[test]
fn every_model_and_shape_of_the_installed_simulator_is_read() {
    let Some((own, game)) = crate::files::installed() else { return };
    let f = crate::files::Files::open(&own, &game);
    let all: Vec<String> = f.all().filter(|n| n.ends_with(".jm") || n.ends_with(".shp")).map(String::from).collect();
    let bad: Vec<_> = all.par_iter().filter(|n| {
        let Some(d) = f.read(n) else { return true };
        if n.ends_with(".jm") { read(&d).is_none() } else { shape(&String::from_utf8_lossy(&d)).is_empty() }
    }).collect();
    println!("{} models and shapes in the archives, {} not read: {:?}", all.len(), bad.len(), &bad[..bad.len().min(12)]);
    assert!(bad.len() * 200 < all.len(), "more than one in two hundred");
}

#[test]
fn a_corner_no_bone_holds_goes_with_the_nearest_one() {
    let m = read(b"JM2\n2\nleft,right\n1 1 1 0 0\n4 1\n-2 0 0 0 1 0 0 0 1 0\n2 0 0 0 1 0 0 0 0 1\n1.5 0 0 0 1 0 0 0 0 0\n-1 0 0 0 1 0 0 0 0 0\n0 1 2\n").unwrap();
    assert_eq!(m.weights, [1.0, 0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0]);
}
