//! The four pictures of the sky around a track, made to meet.
use mx_raw::track::Pic;

const DIRTY: usize = 2; // pixels at an edge that are often spoiled by how the picture was made
const BAND: usize = 20; // of a picture's width, one part is where the change fades out

/// North, east, south and west: the right edge of each meets the left edge of the next, or a thin line stands in the sky.
pub fn join(sides: &mut [Option<Pic>]) {
    let some = |p: &Option<Pic>| p.as_ref().filter(|p| p.w as usize >= 4 * DIRTY.max(BAND)).map(|p| (p.w as usize, p.h as usize));
    for p in sides.iter_mut() {
        let Some((w, _)) = some(p) else { continue };
        for row in p.as_mut().unwrap().px.chunks_exact_mut(w * 4) {
            for x in 0..DIRTY {
                row.copy_within(DIRTY * 4..DIRTY * 4 + 4, x * 4);
                row.copy_within((w - 1 - DIRTY) * 4..(w - DIRTY) * 4, (w - 1 - x) * 4);
            }
        }
    }
    // what each edge has to change by, before any is changed
    let n = sides.len();
    let edge = |p: &Pic, x: usize, y: usize, c: usize| p.px[(y * p.w as usize + x) * 4 + c] as f32;
    let gaps: Vec<Option<Vec<[f32; 3]>>> = (0..n).map(|k| {
        let (a, b) = (&sides[k], &sides[(k + 1) % n]);
        let (w, h) = some(a).filter(|s| Some(*s) == some(b))?;
        let (a, b) = (a.as_ref()?, b.as_ref()?);
        let raw: Vec<[f32; 3]> = (0..h).map(|y| std::array::from_fn(|c| (edge(b, 0, y, c) - edge(a, w - 1, y, c)) / 2.0)).collect();
        // over a few rows together, or every row would leave a streak of its own
        Some((0..h).map(|y| {
            let near = &raw[y.saturating_sub(4)..(y + 5).min(h)];
            std::array::from_fn(|c| near.iter().map(|v| v[c]).sum::<f32>() / near.len() as f32)
        }).collect())
    }).collect();
    for k in 0..n {
        for (gap, right) in [(&gaps[k], true), (&gaps[(k + n - 1) % n], false)] {
            let (Some(gap), Some(p)) = (gap, sides[k].as_mut()) else { continue };
            let w = p.w as usize;
            let band = w / BAND;
            for (y, g) in gap.iter().enumerate() {
                for i in 0..band {
                    let t = 1.0 - i as f32 / band as f32;
                    let much = t * t * (3.0 - 2.0 * t) * if right { 1.0 } else { -1.0 };
                    let at = (y * w + if right { w - 1 - i } else { i }) * 4;
                    for c in 0..3 { p.px[at + c] = (p.px[at + c] as f32 + g[c] * much).round().clamp(0.0, 255.0) as u8; }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 200;

    fn side(at: impl Fn(usize, usize) -> u8) -> Option<Pic> {
        Some(Pic { w: SIDE as u32, h: SIDE as u32, px: (0..SIDE * SIDE).flat_map(|k| { let v = at(k % SIDE, k / SIDE); [v, v, v, 255] }).collect(), ..Pic::dot([0; 4]) })
    }

    fn at(p: &Option<Pic>, x: usize, y: usize) -> i32 {
        p.as_ref().unwrap().px[(y * SIDE + x) * 4] as i32
    }

    #[test]
    fn sides_meet_without_a_line_and_are_left_alone_farther_in() {
        // each a little brighter than the one before, with a black column at its edges
        let edge = |v: u8| side(move |x, _| if x == 0 || x == SIDE - 1 { 0 } else { v });
        let mut all = [edge(100), edge(110), edge(120), edge(130)];
        join(&mut all);
        for k in 0..4 {
            let (a, b) = (&all[k], &all[(k + 1) % 4]);
            for y in [0, 90, SIDE - 1] {
                assert!((at(a, SIDE - 1, y) - at(b, 0, y)).abs() <= 1, "side {k}");
                for x in SIDE - 12..SIDE - 1 { assert!((at(a, x, y) - at(a, x + 1, y)).abs() <= 6, "side {k} at {x}"); }
                assert_eq!(at(a, SIDE / 2, y), 100 + 10 * k as i32);
            }
        }
    }

    #[test]
    fn a_side_that_is_missing_or_of_another_size_is_left_as_it_is() {
        let mut all = [side(|x, _| x as u8), None, Some(Pic::dot([9; 4])), None];
        join(&mut all);
        assert_eq!((at(&all[0], 5, 5), all[2].as_ref().unwrap().px.len()), (5, 4));
    }
}
