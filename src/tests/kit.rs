use super::*;

fn inked(p: &Pic, [left, top, wide, high]: [f32; 4], channel: usize) -> (f32, [f32; 4]) {
    let s = SIDE as f32;
    let (mut sum, mut b) = (0.0, [1.0f32, 1.0, 0.0, 0.0]);
    for y in (top * s) as usize..((top + high) * s) as usize {
        for x in (left * s) as usize..((left + wide) * s) as usize {
            if p.px[(y * SIDE + x) * 4 + channel] > 127 {
                sum += 1.0;
                let (u, v) = ((x as f32 / s - left) / wide, (y as f32 / s - top) / high);
                b = [b[0].min(u), b[1].min(v), b[2].max(u), b[3].max(v)];
            }
        }
    }
    (sum / (wide * high * s * s), b)
}

#[test]
fn numbers_and_letters_fit_on_what_they_are_printed_on() {
    for n in [1, 42, 888] {
        let p = prints(n);
        for (cell, name) in [(BACK, "back"), (FRONT, "front"), (LEG, "leg"), (PLATE, "plate")] {
            let (much, b) = inked(&p, cell, 0);
            assert!((0.04..0.6).contains(&much), "{name} of {n}: {much}");
            assert!(b[0] > 0.02 && b[1] > 0.01 && b[2] < 0.98 && b[3] < 0.98, "{name} of {n}: {b:?}");
            assert!(((b[0] + b[2]) / 2.0 - 0.5).abs() < 0.05, "{name} of {n} is off the middle: {b:?}");
        }
        assert!(inked(&p, BACK, 1).0 > 0.02, "an edge round the number");
    }
}

#[test]
fn a_bike_can_be_read_in_every_colour() {
    let light = |c: [u8; 3]| 0.2126 * (c[0] as f32 / 255.0).powf(2.2) + 0.7152 * (c[1] as f32 / 255.0).powf(2.2) + 0.0722 * (c[2] as f32 / 255.0).powf(2.2);
    let apart = |a: [u8; 3], b: [u8; 3]| (light(a).max(light(b)) + 0.05) / (light(a).min(light(b)) + 0.05);
    for k in &KITS {
        let c = k.coat();
        assert!(apart(c.letters, c.stuffs[crate::machine::MAIN as usize].colour) > 2.4, "the name on {}: {}", k.name, apart(c.letters, c.stuffs[0].colour));
        assert!(apart(c.number, c.stuffs[crate::machine::WHITE as usize].colour) > 7.0, "the number on {}", k.name);
    }
}

#[test]
fn grey_gear_goes_with_a_bike_in_the_colour_of_its_lines() {
    let main = |name: &str| kit(name).coat().stuffs[crate::machine::MAIN as usize].colour;
    assert_eq!(main("Black and white"), main("Pink"));
    assert_eq!(main("White"), CHALK);
}

#[test]
fn another_number_is_another_print() {
    assert_ne!(prints(1).px, prints(7).px);
    assert_eq!(prints(1000).px, prints(999).px);
}

#[test]
fn the_flower_has_petals_and_a_heart() {
    let p = prints(1);
    assert!(inked(&p, BLOOM, 0).0 > 0.1 && inked(&p, BLOOM, 1).0 > 0.02);
}

#[test]
fn every_kit_has_a_name_of_its_own_and_can_be_told_apart() {
    for (k, a) in KITS.iter().enumerate() {
        assert_eq!(kit(a.name).name, a.name);
        assert!(KITS[..k].iter().all(|b| b.name != a.name && b.main != a.main));
    }
    assert_eq!(kit("no such kit").name, KITS[0].name);
}
