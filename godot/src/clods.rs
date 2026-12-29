//! Loose lumps of dirt on bare ground close to the camera, from pebbles to what fills a hand. They are only seen.
use glam::{DVec2, DVec3, IVec2, Vec2};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{ArrayMesh, MultiMesh, MultiMeshInstance3D, Node3D, ShaderMaterial, Texture2D};
use godot::prelude::*;
use std::collections::HashMap;

use crate::ground::Ground;
use crate::make::{linear, look, surface};
use crate::soil::noise;

const CELL: f64 = 12.0; // feet
const FAR: f64 = 80.0;
const NEAR: f64 = 30.0; // as far as they cast a shadow
const ACROSS: i32 = 30; // places along a cell
const AT_ONCE: usize = 3; // cells to strew in one picture, after the first

pub struct Clods {
    lump: Gd<ArrayMesh>,
    look: Gd<ShaderMaterial>,
    side: usize,
    paint: Vec<u8>, // of the whole map
    world: f64,
    cells: HashMap<IVec2, Option<(Gd<MultiMeshInstance3D>, i32)>>,
}

/// How much loose dirt lies where the ground has this colour: none on grass, and none on concrete, which is gray.
fn loose(c: [f32; 3]) -> f32 {
    let [_, green, blue] = c.map(|v| v / c[0].max(1.0)); // beside its red
    ((1.0 - blue - 0.1) / 0.08).clamp(0.0, 1.0) * ((1.0 - green - 0.02) / 0.05).clamp(0.0, 1.0) * ((green - blue + 0.02) / 0.04).clamp(0.0, 1.0)
}

/// A ball of twenty faces, knocked about.
fn lump() -> Gd<ArrayMesh> {
    let g = 1.618_034f32;
    let ball = [[-1.0, g, 0.0], [1.0, g, 0.0], [-1.0, -g, 0.0], [1.0, -g, 0.0], [0.0, -1.0, g], [0.0, 1.0, g], [0.0, -1.0, -g], [0.0, 1.0, -g], [g, 0.0, -1.0], [g, 0.0, 1.0], [-g, 0.0, -1.0], [-g, 0.0, 1.0]];
    let knocked: Vec<Vector3> = ball.iter().enumerate().map(|(k, p)| Vector3::from_array(*p).normalized() * (0.72 + 0.34 * ((k * 7 + 3) % 12) as f32 / 11.0)).collect();
    let faces = [[0, 11, 5], [0, 5, 1], [0, 1, 7], [0, 7, 10], [0, 10, 11], [1, 5, 9], [5, 11, 4], [11, 10, 2], [10, 7, 6], [7, 1, 8], [3, 9, 4], [3, 4, 2], [3, 2, 6], [3, 6, 8], [3, 8, 9], [4, 9, 5], [2, 4, 11], [6, 2, 10], [8, 6, 7], [9, 8, 1]];
    let (mut at, mut out) = (vec![], vec![]);
    for f in faces {
        let p = f.map(|k: usize| knocked[k]);
        let flat = (p[1] - p[0]).cross(p[2] - p[0]).normalized();
        let flat = if flat.dot(p[0]) < 0.0 { -flat } else { flat };
        for q in p {
            at.push(q);
            out.push((flat * 0.75 + q.normalized() * 0.25).normalized()); // broken, with worn edges
        }
    }
    // Godot's front is the other way round
    let index = (0..at.len() as i32 / 3).flat_map(|k| [k * 3, k * 3 + 2, k * 3 + 1]).collect();
    surface(at, Some(out), None, index, None)
}

impl Clods {
    /// From the whole map painted, so many pixels along a side.
    pub fn new(paint: (usize, Vec<u8>), world: f64, ground: &Ground, soil: &Gd<Texture2D>) -> Clods {
        let mut look = look("clod");
        ground.lend(&mut look);
        look.set_shader_parameter("soil", &soil.to_variant());
        look.set_shader_parameter("reach", &(FAR as f32).to_variant());
        Clods { lump: lump(), look, side: paint.0, paint: paint.1, world, cells: HashMap::new() }
    }

    fn strew(&self, parent: &mut Gd<Node3D>, cell: IVec2, height: &dyn Fn(DVec2) -> f64) -> Option<(Gd<MultiMeshInstance3D>, i32)> {
        let mut some: Vec<(f32, [f32; 16])> = vec![];
        let mut r = (cell.x as u32).wrapping_mul(0x9E37_79B1) ^ (cell.y as u32).wrapping_mul(0x85EB_CA77) ^ 0x51_7C_C1 | 1;
        let mut any = || { r ^= r << 13; r ^= r >> 17; r ^= r << 5; r as f32 / u32::MAX as f32 };
        let (mut low, mut high) = (f64::MAX, f64::MIN);
        for k in 0..ACROSS * ACROSS {
            let p = (cell.as_dvec2() + (DVec2::new((k % ACROSS) as f64, (k / ACROSS) as f64) + DVec2::new(any() as f64, any() as f64)) / ACROSS as f64) * CELL;
            let (size, tone, chance) = (0.022 + 0.035 * any() + 0.12 * any().powi(7), 0.72 + 0.38 * any(), any());
            let turn = Quaternion::from_axis_angle(Vector3::new(any() - 0.5, any() - 0.5, any() - 0.499).normalized(), any() * std::f32::consts::TAU);
            let wide = Vector3::new(0.8 + 0.5 * any(), 0.6 + 0.4 * any(), 0.8 + 0.5 * any()) * size;
            if p.min_element() < 1.0 || p.max_element() > self.world - 1.0 { continue; }
            let px = (p / self.world * self.side as f64).as_ivec2();
            let c = &self.paint[(px.y as usize * self.side + px.x as usize) * 4..][..3];
            let c = [c[0] as f32, c[1] as f32, c[2] as f32];
            // they lie in drifts, not evenly
            let place: Vec2 = (p / 256.0).fract().as_vec2();
            let drift = 0.3 + 0.9 * noise(place, 32, 5) + 0.6 * noise(place, 96, 6);
            if chance > loose(c) * drift { continue; }
            let h = height(p);
            (low, high) = (low.min(h), high.max(h));
            // first flat, then turned any way, and sunk a little
            let b = Basis::from_quaternion(turn) * Basis::from_scale(wide);
            let [x, y, z] = b.rows;
            let tint = c.map(|v| linear(v / 255.0) * tone);
            some.push((size, [x.x, x.y, x.z, p.x as f32, y.x, y.y, y.z, size * 0.2, z.x, z.y, z.z, p.y as f32, tint[0], tint[1], tint[2], 1.0]));
        }
        if some.is_empty() { return None; }
        some.sort_by(|a, b| b.0.total_cmp(&a.0)); // from afar only the largest show
        let room: Vec<[f32; 16]> = some.into_iter().map(|s| s.1).collect();
        let mut all = MultiMesh::new_gd();
        all.set_transform_format(TransformFormat::TRANSFORM_3D);
        all.set_use_colors(true);
        all.set_mesh(&self.lump);
        all.set_instance_count(room.len() as i32);
        all.set_buffer(&PackedFloat32Array::from(room.as_flattened()));
        let mut n = MultiMeshInstance3D::new_alloc();
        n.set_multimesh(&all);
        n.set_material_override(&self.look);
        // the shader puts them on the ground, which only it knows
        let at = cell.as_dvec2() * CELL;
        n.set_custom_aabb(Aabb::new(Vector3::new(at.x as f32, low as f32 - 4.0, at.y as f32), Vector3::new(CELL as f32, (high - low) as f32 + 8.0, CELL as f32)));
        parent.add_child(&n);
        Some((n, room.len() as i32))
    }

    pub fn go(&mut self, parent: &mut Gd<Node3D>, eye: DVec3, on: bool, height: &dyn Fn(DVec2) -> f64) {
        let e = DVec2::new(eye.x, eye.z);
        let away = |c: IVec2| ((c.as_dvec2() + 0.5) * CELL).distance(e);
        self.cells.retain(|c, n| {
            let stays = on && away(*c) < FAR + 3.0 * CELL;
            if let (false, Some((n, _))) = (stays, n) { n.queue_free(); }
            stays
        });
        if !on { return; }
        let (mid, some) = ((e / CELL).floor().as_ivec2(), (FAR / CELL).ceil() as i32 + 1);
        let mut new: Vec<IVec2> = (-some..=some).flat_map(|y| (-some..=some).map(move |x| mid + IVec2::new(x, y))).filter(|c| away(*c) < FAR + CELL && !self.cells.contains_key(c)).collect();
        new.sort_by(|a, b| away(*a).total_cmp(&away(*b)));
        let some = if self.cells.is_empty() { new.len() } else { AT_ONCE };
        for c in new.into_iter().take(some) {
            let n = self.strew(parent, c, height);
            self.cells.insert(c, n);
        }
        for (c, n) in &mut self.cells {
            let Some((n, all)) = n else { continue };
            let off = away(*c);
            n.get_multimesh().unwrap().set_visible_instance_count((*all as f64 * share(off)).ceil() as i32);
            n.set_cast_shadows_setting(if off < NEAR { ShadowCastingSetting::ON } else { ShadowCastingSetting::OFF });
        }
    }
}

/// How many of them show so far away: the small ones are lost to the eye first.
fn share(off: f64) -> f64 {
    (1.0 - (off - 20.0) / (FAR - 20.0)).clamp(0.12, 1.0).powi(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loose_dirt_lies_on_dirt_and_nowhere_else() {
        for dirt in [[170.0, 155.0, 135.0], [215.0, 180.0, 130.0], [150.0, 120.0, 80.0], [139.0, 102.0, 72.0], [96.0, 74.0, 52.0], [160.0, 100.0, 70.0]] {
            assert!(loose(dirt) > 0.6, "{dirt:?}: {}", loose(dirt));
        }
        for other in [[95.0, 117.0, 62.0], [120.0, 120.0, 120.0], [240.0, 240.0, 240.0], [20.0, 20.0, 22.0], [220.0, 40.0, 130.0], [60.0, 80.0, 160.0], [130.0, 128.0, 122.0]] {
            assert_eq!(loose(other), 0.0, "{other:?}");
        }
    }

    #[test]
    fn fewer_show_the_farther_away() {
        assert_eq!(share(0.0), 1.0);
        for k in 0..9 { assert!(share(k as f64 * 10.0) >= share(k as f64 * 10.0 + 10.0)); }
        assert!(share(FAR) > 0.0);
    }
}
