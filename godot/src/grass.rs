//! Grass, wherever the ground is painted green, and shorter and thinner where it is painted dry. It stands around the camera, comes and goes with it, and is only seen.
use glam::{DVec2, DVec3, IVec2};
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::{ArrayMesh, Image, MultiMesh, MultiMeshInstance3D, Node3D, ShaderMaterial};
use godot::prelude::*;
use std::collections::HashMap;

use crate::make::{linear, look, surface};

const CELL: f64 = 16.0; // feet
const FAR: f64 = 150.0;
const ACROSS: i32 = 44; // tufts along a cell
const AT_ONCE: usize = 3; // cells to plant in one picture, after the first

pub struct Grass {
    tuft: Gd<ArrayMesh>,
    look: Gd<ShaderMaterial>,
    side: usize,
    paint: Vec<u8>,
    world: f64,
    much: f64,
    cells: HashMap<IVec2, Option<(Gd<MultiMeshInstance3D>, i32)>>,
}

/// How far away the last of it stands, when so much of it does.
fn reach(much: f64) -> f64 {
    FAR * (0.5 + 0.5 * much)
}

/// How likely a tuft stands where the ground has this colour, and how tall it grows there.
fn grows(c: [f32; 3]) -> (f32, f32) {
    let [red, green, blue] = c.map(|v| v / c[1].max(1.0));
    // dirt has more red than green, and grass that is not fresh about as much; thinner toward the edge of that
    let fresh = (((green - red).min(green - blue - 0.15) + 0.03) / 0.06).clamp(0.0, 1.0);
    // dry grass is a little redder still, but unlike dirt it stays yellow
    let dry = ((green - red + 0.1) / 0.04).clamp(0.0, 1.0) * ((green - blue - 0.2) / 0.04).clamp(0.0, 1.0);
    (fresh.max(0.8 * dry), 0.55 + 0.45 * fresh)
}

/// No meadow is as green as some are painted: such paint gets the yellow and the brown that are in real grass. The ground does the same.
fn grown(c: [f32; 3]) -> [f32; 3] {
    let light = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    let k = ((0.62 - c[0] / c[1].max(1e-4)) / 0.4).clamp(0.0, 1.0) * 0.6;
    std::array::from_fn(|i| c[i] + (light * [0.98, 1.06, 0.42][i] - c[i]) * k)
}

fn tuft() -> Gd<ArrayMesh> {
    let (mut at, mut uv, mut index) = (vec![], vec![], vec![]);
    for k in 0..6 {
        let (n, c) = (k as f32 * 2.4).sin_cos();
        let foot = Vector3::new(c, 0.0, n) * (0.1 + 0.09 * k as f32);
        let (side, lean) = (Vector3::new(-n, 0.0, c), Vector3::new(c, 0.0, n) * (0.2 + 0.12 * (k % 3) as f32));
        let tall = 0.75 + 0.25 * ((k * 5) % 6) as f32 / 5.0;
        let from = at.len() as i32;
        for (up, wide) in [(0.0f32, 0.06f32), (0.5, 0.045), (1.0, 0.0)] {
            let mid = foot + lean * up * up + Vector3::UP * up * tall;
            for s in if wide > 0.0 { &[-1.0, 1.0][..] } else { &[0.0][..] } {
                at.push(mid + side * wide * *s);
                uv.push(Vector2::new(*s * 0.5 + 0.5, up));
            }
        }
        index.extend([0, 1, 2, 2, 1, 3, 2, 3, 4].map(|i| i + from));
    }
    let out = vec![Vector3::UP; at.len()];
    surface(at, Some(out), Some(uv), index, None)
}

impl Grass {
    /// From a picture of the whole map.
    pub fn new(map: &Gd<Image>, world: f64) -> Grass {
        let mut small = map.duplicate_resource();
        let side = small.get_width().min(2048);
        small.resize(side, side);
        small.convert(godot::classes::image::Format::RGBA8);
        Grass { tuft: tuft(), look: look("grass"), side: side as usize, paint: small.get_data().to_vec(), world, much: 1.0, cells: HashMap::new() }
    }

    fn plant(&self, parent: &mut Gd<Node3D>, cell: IVec2, height: &dyn Fn(DVec2) -> f64) -> Option<(Gd<MultiMeshInstance3D>, i32)> {
        let mut room: Vec<[f32; 16]> = vec![];
        let mut r = (cell.x as u32).wrapping_mul(0x9E37_79B1) ^ (cell.y as u32).wrapping_mul(0x85EB_CA77) | 1;
        let mut any = || { r ^= r << 13; r ^= r >> 17; r ^= r << 5; r as f64 / u32::MAX as f64 };
        for k in 0..ACROSS * ACROSS {
            let p = (cell.as_dvec2() + (DVec2::new((k % ACROSS) as f64, (k / ACROSS) as f64) + DVec2::new(any(), any())) / ACROSS as f64) * CELL;
            let (turn, mut tall, tone) = (any() * std::f64::consts::TAU, 0.4 + 0.75 * any().powi(3), 0.7 + 0.5 * any());
            if p.min_element() < 1.0 || p.max_element() > self.world - 1.0 { continue; }
            let px = (p / self.world * self.side as f64).as_ivec2();
            let c = &self.paint[(px.y as usize * self.side + px.x as usize) * 4..][..3];
            let [red, green, blue] = [c[0] as f32, c[1] as f32, c[2] as f32];
            let (many, high) = grows([red, green, blue]);
            if many as f64 <= any() { continue; }
            tall *= high as f64;
            let (n, c2) = (turn.sin() * tall, turn.cos() * tall);
            let tint = grown([red, green, blue].map(|v| linear(v / 255.0))).map(|v| v * tone as f32);
            room.push([c2 as f32, 0.0, n as f32, p.x as f32, 0.0, tall as f32, 0.0, height(p) as f32 - 0.03, -n as f32, 0.0, c2 as f32, p.y as f32, tint[0], tint[1], tint[2], 1.0]);
        }
        if room.is_empty() { return None; }
        for k in (1..room.len()).rev() { room.swap(k, (any() * k as f64) as usize); } // from afar only the first ones show
        let mut all = MultiMesh::new_gd();
        all.set_transform_format(TransformFormat::TRANSFORM_3D);
        all.set_use_colors(true);
        all.set_mesh(&self.tuft);
        all.set_instance_count(room.len() as i32);
        all.set_buffer(&PackedFloat32Array::from(room.as_flattened()));
        let mut n = MultiMeshInstance3D::new_alloc();
        n.set_multimesh(&all);
        n.set_material_override(&self.look);
        n.set_cast_shadows_setting(ShadowCastingSetting::OFF);
        parent.add_child(&n);
        Some((n, room.len() as i32))
    }

    /// `much` of it stands, from none at 0 to all at 1.
    pub fn go(&mut self, parent: &mut Gd<Node3D>, eye: DVec3, much: f64, height: &dyn Fn(DVec2) -> f64) {
        let far = reach(much);
        if much != self.much {
            self.much = much;
            self.look.set_shader_parameter("reach", &(far as f32).to_variant());
        }
        let e = DVec2::new(eye.x, eye.z);
        let away = |c: IVec2| ((c.as_dvec2() + 0.5) * CELL).distance(e);
        self.cells.retain(|c, n| {
            let stays = much > 0.0 && away(*c) < far + 3.0 * CELL;
            if let (false, Some((n, _))) = (stays, n) { n.queue_free(); }
            stays
        });
        let (mid, some) = ((e / CELL).floor().as_ivec2(), (far / CELL).ceil() as i32 + 1);
        let mut new: Vec<IVec2> = (-some..=some).flat_map(|y| (-some..=some).map(move |x| mid + IVec2::new(x, y))).filter(|c| much > 0.0 && away(*c) < far + CELL && !self.cells.contains_key(c)).collect();
        new.sort_by(|a, b| away(*a).total_cmp(&away(*b)));
        let some = if self.cells.is_empty() { new.len() } else { AT_ONCE };
        for c in new.into_iter().take(some) {
            let n = self.plant(parent, c, height);
            self.cells.insert(c, n);
        }
        for (c, n) in &mut self.cells {
            let Some((n, all)) = n else { continue };
            let share = much * (1.0 - 0.8 * ((away(*c) - 30.0) / (far - 30.0)).clamp(0.0, 1.0));
            n.get_multimesh().unwrap().set_visible_instance_count((*all as f64 * share) as i32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paint_that_is_too_green_is_toned_down_and_a_real_meadow_stays() {
        let meadow = [0.114, 0.178, 0.048];
        assert_eq!(grown(meadow), meadow);
        let paint = [0.02, 0.12, 0.03];
        let is = grown(paint);
        assert!(is[0] / is[1] > 0.4 && is[1] > is[0], "{is:?}");
        let light = |c: [f32; 3]| 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
        assert!((light(is) / light(paint) - 1.0).abs() < 0.03, "as bright as before");
    }

    #[test]
    fn grass_grows_where_it_is_painted_green_or_dry_and_never_on_dirt() {
        assert_eq!(grows([95.0, 117.0, 62.0]), (1.0, 1.0), "green");
        let (many, tall) = grows([139.0, 130.0, 92.0]);
        assert!((0.3..0.9).contains(&many) && (0.3..0.8).contains(&tall), "dry: {many} {tall}");
        for dirt in [[170.0, 155.0, 135.0], [215.0, 180.0, 130.0], [150.0, 120.0, 80.0], [139.0, 102.0, 72.0], [128.0, 122.0, 110.0], [120.0, 120.0, 120.0]] {
            assert_eq!(grows(dirt).0, 0.0, "{dirt:?}");
        }
    }
}
