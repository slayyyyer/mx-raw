//! What stands beside the track.
use std::collections::{HashMap, HashSet};

use godot::classes::{MeshInstance3D, Node3D, ShaderMaterial, Texture2D};
use glam::Vec3;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::prelude::*;
use mx_raw::jm::Corner;
use mx_raw::props::{Face, Props};
use std::ops::Range;

use crate::dust::earth;
use crate::make::{Full, linear, look, mesh};

/// A picture, whether it is soft, how much sun comes through, whether it is airy, how much brighter it has to be, and whether it is solid.
pub type Judged = (Full, bool, f32, bool, f32, bool);

/// How much of a picture is there at all, and how much of that is mostly solid.
pub fn soft(px: &[u8]) -> bool {
    let (some, solid) = px.chunks_exact(4).fold((0u64, 0u64), |(a, b), p| (a + (p[3] > 5) as u64, b + (p[3] >= 128) as u64));
    some > 0 && solid * 4 < some
}

/// How much sun comes through: what is green and full of holes is taken for leaves.
pub fn leaves(px: &[u8]) -> f32 {
    let (gone, sum) = px.chunks_exact(4).fold((0usize, [0u64; 3]), |(g, s), p| (g + (p[3] < 128) as usize, std::array::from_fn(|k| s[k] + p[k] as u64)));
    if gone * 40 > px.len() / 4 && sum[1] * 20 > sum[0] * 19 && sum[1] * 20 > sum[2] * 21 { 0.6 } else { 0.0 }
}

/// Whether it is the skin of something solid, such as a bale or a board: no leaves, and hardly a hole in it.
pub fn solid(px: &[u8]) -> bool {
    leaves(px) == 0.0 && lift(px) == 1.0 && px.chunks_exact(4).filter(|p| p[3] < 128).count() * 4 * 4 < px.len()
}

/// Whether it is a crown or a bush, with much air between the leaves: that has light all round, and moves in the wind.
pub fn airy(px: &[u8]) -> bool {
    leaves(px) > 0.0 && px.chunks_exact(4).filter(|p| p[3] < 128).count() * 4 * 7 > px.len()
}

/// Leaves are a few flat cards, and a card is dark all over once it faces away from the sun. So they are lit as if they
/// were as round as what they stand for: a tree about the middle of its crown, a bush mostly from above.
fn rounded(corners: &[Corner]) -> Vec<Corner> {
    let (lo, hi) = corners.iter().fold((f32::MAX, f32::MIN), |(a, b), c| (a.min(c.at[1]), b.max(c.at[1])));
    let crown: Vec<_> = corners.iter().filter(|c| c.at[1] > (lo + hi) / 2.0).collect();
    let mean = |k: usize| crown.iter().map(|c| c.at[k]).sum::<f32>() / crown.len().max(1) as f32;
    let mid = Vec3::new(mean(0), lo + (hi - lo) * 0.45, mean(2));
    let above = if hi - lo < 12.0 { 1.5 } else { 0.25 };
    corners.iter().map(|c| {
        let away = (Vec3::from(c.at) - mid).normalize_or(Vec3::Y);
        let own = Vec3::from(c.out);
        let own = if own.dot(away) < 0.0 { -own } else { own };
        Corner { out: (away + own * 0.25 + Vec3::Y * above).normalize_or(Vec3::Y).into(), ..*c }
    }).collect()
}

/// The faces a crown casts its shadow with. It is many cards one behind the other, and every second of them shades as
/// much of the ground. What hangs together in more than a few faces, such as a trunk, is kept.
fn thinned(index: &[u32]) -> Vec<u32> {
    let faces: Vec<_> = index.chunks_exact(3).collect();
    // cards next to each other in the list do not share a corner
    let mut cards: Vec<std::ops::Range<usize>> = vec![];
    for (k, f) in faces.iter().enumerate() {
        match cards.last_mut() {
            Some(c) if faces[c.clone()].iter().any(|o| o.iter().any(|i| f.contains(i))) => c.end = k + 1,
            _ => cards.push(k..k + 1),
        }
    }
    let small = |c: &std::ops::Range<usize>| c.len() <= 4;
    if cards.iter().filter(|c| small(c)).count() < 16 { return index.to_vec(); }
    let mut n = 0;
    cards.iter().filter(|c| { n += small(c) as usize; !small(c) || n % 2 == 0 }).flat_map(|c| index[c.start * 3..c.end * 3].iter().copied()).collect()
}

/// The columns of a picture of leaves that hold only scraps: next to the tree, clear of it, and far smaller.
/// They hang in the air wherever a card shows the whole picture.
fn scraps(px: &[u8], w: usize) -> Vec<Range<usize>> {
    let mut solid = vec![0usize; w];
    px.chunks_exact(4).enumerate().for_each(|(k, p)| solid[k % w] += (p[3] >= 128) as usize);
    // what is less than a fiftieth of the picture apart belongs together
    let mut parts: Vec<Range<usize>> = vec![];
    for x in (0..w).filter(|x| solid[*x] > 0) {
        match parts.last_mut() {
            Some(l) if (x - l.end) * 50 < w => l.end = x + 1,
            _ => parts.push(x..x + 1),
        }
    }
    let all: usize = solid.iter().sum();
    parts.retain(|p| p.len() * 5 < w && solid[p.clone()].iter().sum::<usize>() * 6 < all);
    parts
}

/// Without its scraps, unless some face of a model shows those alone. `faces`: from where to where each goes across.
pub fn tidy(px: &mut [u8], w: usize, faces: &[(f32, f32)]) {
    let edge = 0.02;
    for s in scraps(px, w) {
        let (from, to) = (s.start as f32 / w as f32, s.end as f32 / w as f32);
        if faces.iter().any(|(a, b)| *a > from - edge && *b < to + edge) { continue; }
        let s = s.start.saturating_sub(2)..(s.end + 2).min(w); // with their soft edges
        px.chunks_exact_mut(4 * w).for_each(|row| row[s.start * 4..s.end * 4].chunks_exact_mut(4).for_each(|p| p[3] = 0));
    }
}

/// How much brighter a picture has to be. Some trees are painted so dark that they would be black in the light here:
/// no leaf or bark gives back as little.
pub fn lift(px: &[u8]) -> f32 {
    let solid: Vec<_> = px.chunks_exact(4).filter(|p| p[3] >= 128).collect();
    let all = px.len() / 4;
    if solid.is_empty() || (all - solid.len()) * 7 < all { return 1.0; }
    let [r, g, b] = std::array::from_fn(|k| solid.iter().map(|p| p[k] as f32).sum::<f32>() / solid.len() as f32 / 255.0);
    if g < r * 0.9 || b > g * 0.97 { return 1.0; } // cloth, boards and people
    (0.075 / (0.21 * linear(r) + 0.72 * linear(g) + 0.07 * linear(b))).clamp(1.0, 3.4)
}

/// Whether a flat picture so many feet wide and high is somebody who watches.
fn watches(wide: f32, high: f32, leafy: bool) -> bool {
    !leafy && (4.0..8.5).contains(&high) && wide < high
}

/// Which part of its picture, across, every face of the models shows. For each picture.
pub fn shows(all: &Props) -> Vec<Vec<(f32, f32)>> {
    let mut out = vec![vec![]; all.pics.len()];
    for (model, pic) in all.props.iter().map(|p| (p.model, all.shown(p.pic, 0.0))).collect::<HashSet<_>>() {
        for (_, range) in &all.models[model].levels {
            out[pic].extend(all.index[range.start as usize..range.end as usize].chunks_exact(3).map(|t| {
                t.iter().map(|k| all.corners[*k as usize].uv[0]).fold((f32::MAX, f32::MIN), |(a, b), u| (a.min(u), b.max(u)))
            }));
        }
    }
    out
}

pub struct Stands {
    pics: Vec<Gd<Texture2D>>,
    looks: Vec<(Gd<ShaderMaterial>, Gd<ShaderMaterial>, usize)>, // for each face: on a model, on a board, and the picture it shows
    boards: Vec<Gd<MeshInstance3D>>,
    gate: Vec<(Gd<Node3D>, Transform3D)>,
    all: Vec<Gd<Node3D>>,
}

impl Stands {
    pub fn new(parent: &mut Gd<Node3D>, all: &Props, pics: &[Judged], soil: &Gd<Texture2D>) -> Stands {
        let shown: Vec<_> = pics.iter().map(|p| p.0.show()).collect();
        let looks: Vec<_> = (0..all.faces.len()).map(|k| {
            let pic = all.shown(k, 0.0);
            let make = |turns: bool| {
                let mut m = look(if pics[pic].1 { "soft" } else if pics[pic].5 && !turns { "stand" } else { "prop" });
                m.set_shader_parameter("soil", &soil.to_variant());
                m.set_shader_parameter("picture", &shown[pic].to_variant());
                m.set_shader_parameter("leaves", &pics[pic].2.to_variant());
                m.set_shader_parameter("sways", &pics[pic].3.to_variant());
                m.set_shader_parameter("lift", &pics[pic].4.to_variant());
                m.set_shader_parameter("turns", &turns.to_variant());
                m
            };
            (make(false), make(true), pic)
        }).collect();
        let airy: HashSet<usize> = all.props.iter().filter(|p| pics[looks[p.pic].2].3).map(|p| p.model).collect();
        let models: Vec<Vec<_>> = all.models.iter().enumerate().map(|(k, m)| m.levels.iter().map(|(far, range)| {
            let index = &all.index[range.start as usize..range.end as usize];
            let (lo, hi) = index.iter().fold((u32::MAX, 0), |(a, b), k| (a.min(*k), b.max(*k)));
            (*far, (lo <= hi).then(|| {
                let own = &all.corners[lo as usize..=hi as usize];
                let round = airy.contains(&k).then(|| rounded(own));
                let index: Vec<_> = index.iter().map(|k| k - lo).collect();
                let own = round.as_deref().unwrap_or(own);
                (mesh(own, &index, None), airy.contains(&k).then(|| mesh(own, &thinned(&index), None)))
            }))
        }).collect()).collect();
        let (mut gate, mut every, mut shades) = (vec![], vec![], HashMap::new());
        for (k, p) in all.props.iter().enumerate() {
            let at = Transform3D::new(Basis::from_axis_angle(Vector3::UP, p.turn), Vector3::from_array(p.at.into()));
            let levels = &models[p.model];
            for (l, (far, m)) in levels.iter().enumerate() {
                let Some((m, shade)) = m else { continue };
                let mut i = MeshInstance3D::new_alloc();
                i.set_mesh(m);
                i.set_material_override(&looks[p.pic].0);
                if let (Some(shade), true) = (shade, pics[looks[p.pic].2].3) {
                    i.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                    let mut s = MeshInstance3D::new_alloc();
                    s.set_mesh(shade);
                    s.set_material_override(&*shades.entry(p.pic).or_insert_with(|| {
                        let mut m = look("shade");
                        m.set_shader_parameter("picture", &shown[looks[p.pic].2].to_variant());
                        m
                    }));
                    s.set_cast_shadows_setting(ShadowCastingSetting::SHADOWS_ONLY);
                    s.set_transform(at);
                    if l > 0 { s.set_visibility_range_begin(*far); }
                    if let Some(next) = levels.get(l + 1) { s.set_visibility_range_end(next.0); }
                    parent.add_child(&s);
                    every.push(s.upcast());
                }
                i.set_transform(at);
                if l > 0 { i.set_visibility_range_begin(*far); }
                if let Some(next) = levels.get(l + 1) { i.set_visibility_range_end(next.0); }
                parent.add_child(&i);
                every.push(i.clone().upcast());
                if all.gate.contains(&k) { gate.push((i.upcast(), at)); }
            }
        }
        let mut crowd = HashMap::new();
        let boards = all.boards.iter().map(|b| {
            let mut i = MeshInstance3D::new_alloc();
            if let Some((_, Some((m, _)))) = models[0].first() { i.set_mesh(m); }
            let l = &looks[b.pic];
            let lively = watches(b.wide, b.high, pics[l.2].2 > 0.0) && !matches!(all.faces[b.pic], Face::Moving { .. });
            i.set_material_override(if lively {
                crowd.entry(b.pic).or_insert_with(|| {
                    let mut m = l.1.duplicate_resource();
                    m.set_shader_parameter("lively", &true.to_variant());
                    m
                })
            } else { &l.1 });
            i.set_transform(Transform3D::new(Basis::from_scale(Vector3::new(b.wide, b.high, b.wide)), Vector3::from_array(b.at.into())));
            let t = b.tint.map(|v| v as f32 / 255.0);
            i.set_instance_shader_parameter("tint", &Vector4::new(t[0], t[1], t[2], t[3]).to_variant());
            parent.add_child(&i);
            i
        }).collect();
        Stands { pics: shown, looks, boards, gate, all: every }
    }

    /// What it stands on splashes up at it, in the colour it has there: from 0 to 1 as stored.
    pub fn soil(&mut self, ground: &dyn Fn(f32, f32) -> Option<[f32; 3]>) {
        for n in &self.all {
            let (at, Ok(mut i)) = (n.get_position(), n.clone().try_cast::<MeshInstance3D>()) else { continue };
            if let Some(c) = ground(at.x, at.z) { i.set_instance_shader_parameter("earth", &Vector3::from_array(earth(c).map(linear)).to_variant()); }
        }
    }

    pub fn hide(&mut self) {
        self.all.iter_mut().for_each(|n| n.set_visible(false));
    }

    pub fn go(&mut self, all: &Props, time: f64, gate: f64, faces: &[(usize, usize)]) {
        for (k, f) in all.faces.iter().enumerate().filter(|f| matches!(f.1, Face::Moving { .. })) {
            let pic = all.shown(k, time);
            let l = &mut self.looks[k];
            if l.2 != pic {
                l.2 = pic;
                l.0.set_shader_parameter("picture", &self.pics[pic].to_variant());
                l.1.set_shader_parameter("picture", &self.pics[pic].to_variant());
            }
            let _ = f;
        }
        for (board, face) in faces {
            let m = self.looks[*face].1.clone();
            self.boards[*board].set_material_override(&m);
        }
        // it lies flat in its model, and stands up about the line it hinges on
        let up = Transform3D::new(Basis::from_axis_angle(Vector3::RIGHT, -gate as f32), Vector3::ZERO);
        for (n, at) in &mut self.gate { n.set_transform(*at * up); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bale_is_solid_and_a_tree_or_a_net_is_not() {
        let of = |c: [u8; 3], holes: usize| (0..64usize).flat_map(|k| [c[0], c[1], c[2], if k % 8 < holes { 0 } else { 255 }]).collect::<Vec<u8>>();
        assert!(solid(&of([240, 240, 235], 0)) && solid(&of([200, 30, 30], 0)));
        assert!(!solid(&of([40, 90, 30], 4)), "leaves");
        assert!(!solid(&of([200, 200, 200], 4)), "a net");
    }

    #[test]
    fn a_crown_of_flat_cards_is_lit_all_round() {
        // two cards of a tree of 40 feet, one across the other, each facing one way only
        let card = |x: f32, z: f32, out: [f32; 3]| [(-1.0, 0.0), (1.0, 0.0), (-1.0, 40.0), (1.0, 40.0)].map(|(s, y): (f32, f32)| Corner { at: [x * s * 10.0, y, z * s * 10.0], out, uv: [0.0; 2] });
        let all: Vec<_> = card(1.0, 0.0, [0.0, 0.0, 1.0]).into_iter().chain(card(0.0, 1.0, [1.0, 0.0, 0.0])).collect();
        for c in rounded(&all).iter().filter(|c| c.at[1] > 20.0) {
            assert!(c.out[1] > 0.5, "light from above reaches the top");
            assert!(c.out[0] * c.at[0] + c.out[2] * c.at[2] > 0.0, "and every side faces outwards");
        }
    }

    #[test]
    fn a_crown_shades_with_half_its_cards_and_all_of_its_trunk() {
        // a trunk of ten faces in a row, then forty cards of two
        let trunk: Vec<u32> = (0..10).flat_map(|k| [k, k + 1, k + 2]).collect();
        let cards: Vec<u32> = (0..40).flat_map(|k| [0, 1, 2, 2, 1, 3].map(|i| 100 + k * 4 + i)).collect();
        let all: Vec<u32> = trunk.iter().chain(&cards).copied().collect();
        let is = thinned(&all);
        assert_eq!(is[..30], trunk[..]);
        assert_eq!(is.len(), 30 + 20 * 6);
        assert_eq!(thinned(&cards[..60]), cards[..60], "a tree of ten cards needs them all");
    }

    #[test]
    fn leaves_sway_and_a_board_with_a_hole_does_not() {
        let px = |c: [u8; 3], holes: usize| (0..100).flat_map(|k| if k < holes { [0; 4] } else { [c[0], c[1], c[2], 255] }).collect::<Vec<u8>>();
        assert!(airy(&px([50, 70, 30], 50)));
        assert!(!airy(&px([50, 70, 30], 5)), "a green board");
        assert!(!airy(&px([90, 70, 60], 50)), "people");
    }

    /// A picture 100 across and 10 high: solid where `solid` says so.
    fn leafy(solid: impl Fn(usize, usize) -> bool) -> Vec<u8> {
        (0..1000).flat_map(|k| if solid(k % 100, k / 100) { [60, 80, 40, 255] } else { [60, 80, 40, 0] }).collect()
    }

    #[test]
    fn scraps_beside_a_tree_are_left_out() {
        let tree = |x: usize, y: usize| x < 75 && (x + y) % 2 == 0;
        let both = leafy(|x, y| tree(x, y) || ((85..95).contains(&x) && y % 3 == 0));
        assert_eq!(scraps(&both, 100), [85..95]);
        let mut px = both.clone();
        tidy(&mut px, 100, &[(0.0, 1.0), (0.5, 1.0)]);
        assert_eq!(px.iter().skip(3).step_by(4).filter(|a| **a > 0).count(), 375, "the tree is all that is left");
        let mut px = both.clone();
        tidy(&mut px, 100, &[(0.0, 1.0), (0.84, 0.96)]);
        assert_eq!(px, both, "a face of its own shows them");
        assert!(scraps(&leafy(|x, y| x < 45 && y > 1 || x > 55 && y > 2), 100).is_empty(), "two trees side by side");
        assert!(scraps(&leafy(|x, y| tree(x, y) || x == 75 || x == 77), 100).is_empty(), "a twig right beside it");
    }

    #[test]
    fn people_move_and_signs_and_trees_do_not() {
        assert!(watches(3.0, 6.0, false) && watches(3.2, 6.4, false));
        assert!(!watches(3.0, 6.0, true), "a bush");
        assert!(!watches(30.0, 40.0, false), "a tree without leaves");
        assert!(!watches(12.0, 6.0, false), "a sign");
        assert!(!watches(1.0, 2.0, false), "a marker");
    }

    #[test]
    fn trees_painted_nearly_black_are_lifted_and_nothing_else() {
        let px = |c: [u8; 3], holes: usize| (0..100).flat_map(|k| if k < holes { [0; 4] } else { [c[0], c[1], c[2], 255] }).collect::<Vec<u8>>();
        assert!((2.6..=3.4).contains(&lift(&px([34, 36, 29], 50))), "dark leaves");
        assert!(lift(&px([52, 48, 41], 80)) > 1.2, "a tree that is mostly bark");
        assert_eq!(lift(&px([90, 110, 60], 50)), 1.0, "fresh leaves");
        assert_eq!(lift(&px([21, 21, 21], 40)), 1.0, "a black cloth");
        assert_eq!(lift(&px([43, 37, 53], 30)), 1.0, "a black tent");
        assert_eq!(lift(&px([34, 36, 29], 5)), 1.0, "a dark board");
    }
}
