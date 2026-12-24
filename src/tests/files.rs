use super::*;
use std::io::Write;

/// A folder for one test, gone again afterwards.
struct Tmp(PathBuf);

impl Tmp {
    fn new(name: &str) -> Tmp {
        let p = std::env::temp_dir().join(format!("rutline-{}-{name}", std::process::id()));
        drop(std::fs::remove_dir_all(&p));
        std::fs::create_dir_all(p.join("own")).unwrap();
        std::fs::create_dir_all(p.join("game")).unwrap();
        Tmp(p)
    }
    fn put(&self, name: &str, data: &[u8]) {
        let p = self.0.join(name);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, data).unwrap();
    }
    fn open(&self) -> Files {
        Files::open(&self.0.join("own"), &self.0.join("game"))
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}

fn saf(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out: Vec<u8> = files.iter().flat_map(|(n, d)| format!("{} {n}\n", d.len()).into_bytes()).collect();
    out.extend(b"-\n");
    files.iter().for_each(|f| out.extend(f.1));
    out
}

fn gz(data: &[u8]) -> Vec<u8> {
    let mut e = flate2::write::GzEncoder::new(Vec::new(), Default::default());
    e.write_all(data).unwrap();
    e.finish().unwrap()
}

#[test]
fn a_loose_file_comes_before_an_archive_and_yours_before_the_games() {
    let t = Tmp::new("order");
    t.put("game/zzzq.saf", &saf(&[("bike.png", b"new"), ("only.png", b"stock")]));
    t.put("game/zzzz.saf", &saf(&[("bike.png", b"old"), ("last.png", b"first game")]));
    t.put("own/b.saf", &saf(&[("bike.png", b"yours b"), ("skin.png", b"b")]));
    t.put("own/a.saf", &saf(&[("skin.png", b"a")]));
    let f = t.open();
    assert_eq!(f.read("bike.png").unwrap(), b"yours b");
    assert_eq!(f.read("skin.png").unwrap(), b"a");
    assert_eq!(f.read("@only.png").unwrap(), b"stock");
    assert_eq!(f.read("last.png").unwrap(), b"first game");
    t.put("own/bike.png", b"loose");
    assert_eq!(f.read("bike.png").unwrap(), b"loose");
    assert!(f.read("none.png").is_none());
}

#[test]
fn packed_files_are_unpacked_and_links_followed() {
    let t = Tmp::new("packed");
    t.put("game/z.saf", &saf(&[("frame.jm.gz", &gz(b"JM1")), ("crf450v2017.png", b"LINK @stock.png\n"), ("stock.png", b"picture"),
        ("round.png", b"LINK @round.png\n")]));
    let f = t.open();
    assert_eq!(f.read("frame.jm").unwrap(), b"JM1");
    assert_eq!(f.read("crf450v2017.png").unwrap(), b"picture");
    assert!(f.read("round.png").is_none(), "a link to itself has no end");
    assert!(f.has("frame.jm") && !f.has("fork.jm"));
}

#[test]
fn names_are_found_whatever_their_case_and_slashes() {
    let t = Tmp::new("case");
    t.put("own/Pack.saf", &saf(&[("MyTrack\\Terrain.hf", b"11"), ("MyTrack/desc", b"Mine")]));
    let f = t.open();
    assert_eq!(f.read("mytrack/terrain.hf").unwrap(), b"11");
    assert_eq!(f.read("MyTrack\\desc").unwrap(), b"Mine");
}

#[test]
fn nothing_outside_the_folders_is_read() {
    let t = Tmp::new("outside");
    t.put("secret.txt", b"no");
    t.put("own/fine.txt", b"yes");
    t.put("own/regkey", b"no");
    let f = t.open();
    assert_eq!(f.read("fine.txt").unwrap(), b"yes");
    assert!(f.read("../secret.txt").is_none());
    assert!(f.read("a/../../secret.txt").is_none());
    assert!(f.read(&t.0.join("secret.txt").to_string_lossy()).is_none());
    assert!(f.read("regkey").is_none(), "the key to the simulator is none of our business");
}

#[test]
fn tracks_are_folders_and_archives_with_ground_in_them() {
    let t = Tmp::new("tracks");
    t.put("own/Folder/terrain.hf", b"11");
    t.put("own/Laps/fastlap.mxdemo", b"");
    t.put("own/Packed.saf", &saf(&[("Packed/terrain.hf", b"11"), ("Packed/desc", b"In here")]));
    t.put("own/Flat.saf", &saf(&[("terrain.hf", b"11"), ("desc", b"No folder")]));
    t.put("game/z.saf", &saf(&[("Stock/terrain.hf", b"11")]));
    let f = t.open();
    assert_eq!(f.tracks(), ["Flat", "Folder", "Packed", "Stock"]);
    assert_eq!(f.read("Flat/desc").unwrap(), b"No folder");
}

#[test]
fn a_track_is_called_what_its_desc_says() {
    let t = Tmp::new("title");
    t.put("own/Folder/desc", b"\r\n  Big Hill: MX \r\nmore\r\n");
    t.put("own/Empty/desc", b" \n");
    t.put("own/Damaged/desc", &[0; 22]); // a disk can leave nothing but this of a file
    t.put("own/p.saf", &saf(&[("Packed/desc", b"Caf\xe9 SX")]));
    let f = t.open();
    assert_eq!(["Folder", "Packed", "Empty", "Damaged", "None"].map(|n| f.title(n)), ["Big Hill: MX", "Caf\u{e9} SX", "Empty", "Damaged", "None"]);
}

#[test]
fn names_that_begin_alike_are_listed_once_and_in_order() {
    let t = Tmp::new("alike");
    t.put("own/rider_body-Loose.png", b"");
    t.put("own/x.saf", &saf(&[("rider_body-Two [Red].png", b""), ("rider_body-Loose.png", b""), ("deep/rider_body-No.png", b"")]));
    t.put("game/z.saf", &saf(&[("rider_body-One.jm.gz", b"")]));
    assert_eq!(t.open().names("rider_body-"), ["rider_body-Loose.png", "rider_body-One.jm", "rider_body-Two [Red].png"]);
}

#[test]
fn a_broken_archive_does_not_stop_the_rest() {
    let t = Tmp::new("broken");
    t.put("own/a.saf", b"12 half a li");
    t.put("own/b.saf", &[&b"99999999999 huge.png\n4 ok.png\n-\n"[..], b"fine"].concat());
    t.put("own/c.saf", &saf(&[("here.png", b"here")]));
    let f = t.open();
    assert_eq!(f.read("here.png").unwrap(), b"here");
    assert!(f.read("huge.png").is_none_or(|d| d.len() <= 4), "never more than the archive holds");
}

#[test]
fn gear_is_found_in_any_folder_but_first_beside_the_others() {
    let t = Tmp::new("gear");
    t.put("own/pack.saf", &saf(&[("Full/Bikes/rm250-Works.png", b"packed"), ("Full/rider_head-A.png.scram", b"locked"), ("wheels-B.png", b"beside")]));
    t.put("own/other/wheels-B.png", b"in a folder");
    t.put("own/My wheels/deep/wheels-C.png", b"loose");
    let f = t.open();
    let read = |n: &str| f.gear(n).and_then(|n| f.read(&n));
    assert_eq!(read("rm250-works.png").unwrap(), b"packed");
    assert_eq!(read("wheels-B.png").unwrap(), b"beside");
    assert_eq!(read("wheels-C.png").unwrap(), b"loose");
    assert!(read("wheels-D.png").is_none());
    assert_eq!(f.gears("wheels-"), ["wheels-B.png", "wheels-C.png"]);
    assert_eq!(f.gears("rider_head-"), ["rider_head-A.png.scram"]);
}
