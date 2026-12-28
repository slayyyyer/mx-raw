//! What stands beside the track.
use godot::classes::{MeshInstance3D, Node3D, ShaderMaterial, Texture2D};
use godot::prelude::*;
use rutline::props::{Face, Props};

use crate::make::{look, mesh, Full};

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

pub struct Stands {
    pics: Vec<Gd<Texture2D>>,
    looks: Vec<(Gd<ShaderMaterial>, Gd<ShaderMaterial>, usize)>, // for each face: on a model, on a board, and the picture it shows
    boards: Vec<Gd<MeshInstance3D>>,
    gate: Vec<(Gd<Node3D>, Transform3D)>,
    all: Vec<Gd<Node3D>>,
}

impl Stands {
    pub fn new(parent: &mut Gd<Node3D>, all: &Props, pics: &[(Full, bool, f32)]) -> Stands {
        let shown: Vec<_> = pics.iter().map(|p| p.0.show()).collect();
        let looks: Vec<_> = (0..all.faces.len()).map(|k| {
            let pic = all.shown(k, 0.0);
            let make = |turns: bool| {
                let mut m = look(if pics[pic].1 { "soft" } else { "prop" });
                m.set_shader_parameter("picture", &shown[pic].to_variant());
                m.set_shader_parameter("leaves", &pics[pic].2.to_variant());
                m.set_shader_parameter("turns", &turns.to_variant());
                m
            };
            (make(false), make(true), pic)
        }).collect();
        let models: Vec<Vec<_>> = all.models.iter().map(|m| m.levels.iter().map(|(far, range)| {
            let index = &all.index[range.start as usize..range.end as usize];
            let (lo, hi) = index.iter().fold((u32::MAX, 0), |(a, b), k| (a.min(*k), b.max(*k)));
            (*far, (lo <= hi).then(|| mesh(&all.corners[lo as usize..=hi as usize], &index.iter().map(|k| k - lo).collect::<Vec<_>>(), None)))
        }).collect()).collect();
        let (mut gate, mut every) = (vec![], vec![]);
        for (k, p) in all.props.iter().enumerate() {
            let at = Transform3D::new(Basis::from_axis_angle(Vector3::UP, p.turn), Vector3::from_array(p.at.into()));
            let levels = &models[p.model];
            for (l, (far, m)) in levels.iter().enumerate() {
                let Some(m) = m else { continue };
                let mut i = MeshInstance3D::new_alloc();
                i.set_mesh(m);
                i.set_material_override(&looks[p.pic].0);
                i.set_transform(at);
                if l > 0 { i.set_visibility_range_begin(*far); }
                if let Some(next) = levels.get(l + 1) { i.set_visibility_range_end(next.0); }
                parent.add_child(&i);
                every.push(i.clone().upcast());
                if all.gate.contains(&k) { gate.push((i.upcast(), at)); }
            }
        }
        let boards = all.boards.iter().map(|b| {
            let mut i = MeshInstance3D::new_alloc();
            if let Some((_, Some(m))) = models[0].first() { i.set_mesh(m); }
            i.set_material_override(&looks[b.pic].1);
            i.set_transform(Transform3D::new(Basis::from_scale(Vector3::new(b.wide, b.high, b.wide)), Vector3::from_array(b.at.into())));
            let t = b.tint.map(|v| v as f32 / 255.0);
            i.set_instance_shader_parameter("tint", &Vector4::new(t[0], t[1], t[2], t[3]).to_variant());
            parent.add_child(&i);
            i
        }).collect();
        Stands { pics: shown, looks, boards, gate, all: every }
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
