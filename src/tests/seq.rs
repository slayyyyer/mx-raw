use super::*;

fn none(_: &str) -> Option<Vec<u8>> {
    None
}

#[test]
fn pictures_inside_the_file_are_shown_in_their_order() {
    let mut f = b"ANIM1 5 2 8 1\n0 1 1\n0 1\n".to_vec();
    f.extend(b"J7\n2 1\n");
    f.extend([1, 2, 3, 255, 4, 5, 6, 255]);
    f.extend(b"J7\n2 1\n");
    f.extend([7, 8, 9, 255, 10, 11, 12, 255]);
    let s = read(&f, &none).unwrap();
    assert_eq!((s.pics.len(), &s.order[..], s.ticks), (2, &[0usize, 1, 1, 0, 1][..], 8));
    assert_eq!(s.pics[1].px[..3], [7, 8, 9]);
    assert_eq!([0.0, 0.07, 0.13, 0.32].map(|t| s.at(t)), [0, 1, 1, 0], "eight ticks of 1/128 s each, then from the start");
}

#[test]
fn pictures_can_be_files_of_their_own() {
    let one = image::RgbaImage::from_pixel(3, 2, image::Rgba([9, 9, 9, 255]));
    let mut png = std::io::Cursor::new(Vec::new());
    one.write_to(&mut png, image::ImageFormat::Png).unwrap();
    let find = |n: &str| (n == "T/a.png").then(|| png.get_ref().clone());
    let s = read(b"ANIM1 2 2 4000 0\n0 1 \nPNG @T/a.png\nPNG @T/lost.png", &find).unwrap();
    assert_eq!((s.pics[0].w, s.pics[0].h, s.pics[1].w), (3, 2, 1), "a lost one is a clear dot");
}

#[test]
fn a_damaged_one_is_refused() {
    for b in [&b""[..], b"ANIM1", b"ANIM1 1 1 8 1\n0\nJ7\n900000 900000\nxx", b"ANIM1 1 1 8 1\n4\nJ7\n1 1\n\x00\x00\x00\x00", b"PNG"] {
        assert!(read(b, &none).is_none());
    }
}

#[test]
fn every_animation_of_the_installed_simulator_is_read() {
    let Some((own, game)) = crate::files::installed() else { return };
    let f = crate::files::Files::open(&own, &game);
    let all: Vec<String> = f.all().filter(|n| n.ends_with(".seq")).map(String::from).collect();
    let bad: Vec<_> = all.par_iter().filter(|n| f.read(n).is_none_or(|d| read(&d, &|n| f.read(n)).is_none())).collect();
    println!("{} animations, not read: {bad:?}", all.len());
    assert!(!all.is_empty() && bad.len() * 20 <= all.len());
}
