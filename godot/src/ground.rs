//! The ground: pieces of 64 steps, drawn with fewer points the further away they are, over a picture of the heights that
//! is cut into tiles so that only what a wheel digs up is sent anew.
use glam::{DVec3, Vec3};
use godot::classes::image::Format;
use godot::classes::rendering_server::TextureLayeredType;
use godot::classes::{ArrayMesh, Image, RenderingServer, ShaderMaterial};
use godot::prelude::*;
use rayon::prelude::*;

use crate::make::{chain, image, look, surface, texture};

const PIECE: usize = 64;
const TILE: usize = 128;
const STRIDES: usize = 7;
const POINT: f32 = 6.0; // pixels of a picture 1920 wide

/// What can be worked out away from the window.
pub struct Ready {
    pub n: usize,
    pub scale: f32,
    tiles: Vec<Vec<u8>>,
    slopes: Vec<u8>,
    hollows: (usize, Vec<u8>),
    pieces: Vec<(Vec3, Vec3)>,
}

fn tile(h: &[f32], n: usize, k: usize) -> Vec<u8> {
    let across = (n - 1) / TILE;
    let (x0, z0) = (k % across * TILE, k / across * TILE);
    let row = |z: usize| (0..TILE + 3).map(move |x| h[(z0 + z).saturating_sub(1).min(n - 1) * n + (x0 + x).saturating_sub(1).min(n - 1)]);
    (0..TILE + 3).flat_map(row).flat_map(f32::to_le_bytes).collect()
}

/// How much lower the ground lies than what is around it, a byte for every second height: 128 is level, and each step more is
/// a 256th of a foot. Water stays there, so the dirt is darker.
pub fn hollows(h: &[f32], n: usize, scale: f32) -> (usize, Vec<u8>) {
    let side = (n - 1) / 2;
    let low: Vec<f32> = (0..side * side).into_par_iter().map(|k| h[k / side * 2 * n + k % side * 2]).collect();
    // the middle of a slope is as high as its two ends together, so what is left of it are bends
    let reach = ((2.0 / (2.0 * scale)).round() as usize).max(1);
    let across = |v: &[f32]| -> Vec<f32> {
        v.par_chunks_exact(side).flat_map_iter(|row| {
            (0..side).map(move |x| {
                let r = reach.min(x).min(side - 1 - x); // as far to either side, also at the edge
                row[x - r..=x + r].iter().sum::<f32>() / (2 * r + 1) as f32
            })
        }).collect()
    };
    let over = |v: &[f32]| -> Vec<f32> { (0..side * side).into_par_iter().map(|k| v[k % side * side + k / side]).collect() };
    let round = over(&across(&over(&across(&low))));
    (side, round.par_iter().zip(&low).map(|(r, h)| (128.0 + (r - h) * 256.0).round().clamp(0.0, 255.0) as u8).collect())
}

impl Ready {
    pub fn new(h: &[f32], n: usize, scale: f64) -> Ready {
        let (across, s) = ((n - 1) / TILE, scale as f32);
        let at = |x: usize, z: usize| h[z.min(n - 1) * n + x.min(n - 1)];
        let slopes: Vec<u8> = (0..n).into_par_iter().flat_map_iter(|z| (0..n).flat_map(move |x| {
            let v = Vec3::new(at(x.saturating_sub(1), z) - at(x + 1, z), 2.0 * s, at(x, z.saturating_sub(1)) - at(x, z + 1)).normalize();
            [v.x, v.z].map(|c| ((c * 0.5 + 0.5) * 255.0).round() as u8)
        })).collect();
        let wide = (n - 1) / PIECE;
        let pieces = (0..wide * wide).into_par_iter().map(|k| {
            let (x0, z0) = (k % wide * PIECE, k / wide * PIECE);
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for z in z0..=z0 + PIECE {
                for v in &h[z * n + x0..=z * n + x0 + PIECE] { (lo, hi) = (lo.min(*v), hi.max(*v)); }
            }
            let r = PIECE as f32 * s;
            (Vec3::new(x0 as f32 * s, lo - 3.0, z0 as f32 * s), Vec3::new(x0 as f32 * s + r, hi + 3.0, z0 as f32 * s + r))
        }).collect();
        Ready { n, scale: s, tiles: (0..across * across).into_par_iter().map(|k| tile(h, n, k)).collect(), slopes: chain(n, n, 2, slopes), hollows: { let (side, all) = hollows(h, n, s); (side, chain(side, side, 1, all)) }, pieces }
    }
}

pub struct Ground {
    pub look: Gd<ShaderMaterial>,
    n: usize,
    scale: f32,
    heights: Rid,
    pieces: Vec<(Vec3, Vec3, Rid, usize)>, // lowest and highest corner, its instance, how coarse
    levels: Vec<Gd<ArrayMesh>>,
}

fn pic(data: &[u8]) -> Gd<Image> {
    image(TILE + 3, TILE + 3, Format::RF, false, data)
}

/// A piece with a skirt that hangs down all round.
fn piece(stride: usize, scale: f32) -> Gd<ArrayMesh> {
    let m = PIECE / stride;
    let mut at: Vec<Vector3> = (0..=m).flat_map(|z| (0..=m).map(move |x| Vector3::new((x * stride) as f32, 0.0, (z * stride) as f32))).collect();
    let k = |x: usize, z: usize| (z * (m + 1) + x) as i32;
    let mut index: Vec<i32> = (0..m).flat_map(|z| (0..m).flat_map(move |x| [k(x, z), k(x + 1, z), k(x, z + 1), k(x + 1, z), k(x + 1, z + 1), k(x, z + 1)])).collect();
    let deep = -2.0 - 2.0 * stride as f32 * scale;
    let round: Vec<i32> = (0..m).map(|x| k(x, 0)).chain((0..m).map(|z| k(m, z))).chain((0..m).map(|x| k(m - x, m))).chain((0..m).map(|z| k(0, m - z))).collect();
    let base = at.len() as i32;
    for p in &round { let v = at[*p as usize]; at.push(Vector3::new(v.x, deep, v.z)); }
    let r = round.len();
    for i in 0..r {
        let (a, b, c, d) = (round[i], round[(i + 1) % r], base + i as i32, base + ((i + 1) % r) as i32);
        index.extend([a, c, b, b, c, d]);
    }
    let out = vec![Vector3::UP; at.len()];
    surface(at, Some(out), None, index, None)
}

impl Ground {
    pub fn new(r: Ready, scenario: Rid) -> Ground {
        let mut rs = RenderingServer::singleton();
        let layers: Array<Gd<Image>> = r.tiles.iter().map(|t| pic(t)).collect();
        let heights = rs.texture_2d_layered_create(&layers, TextureLayeredType::LAYERED_2D_ARRAY);
        let mut look = look("ground");
        look.set_shader_parameter("heights", &heights.to_variant());
        look.set_shader_parameter("slopes", &texture(&image(r.n, r.n, Format::RG8, true, &r.slopes)).to_variant());
        look.set_shader_parameter("hollows", &texture(&image(r.hollows.0, r.hollows.0, Format::R8, true, &r.hollows.1)).to_variant());
        look.set_shader_parameter("grid", &r.scale.to_variant());
        look.set_shader_parameter("side", &(r.n as i64).to_variant());
        let levels: Vec<_> = (0..STRIDES).map(|l| piece(1 << l, r.scale)).collect();
        let pieces = r.pieces.iter().map(|(lo, hi)| {
            let i = rs.instance_create2(levels[STRIDES - 1].get_rid(), scenario);
            rs.instance_set_transform(i, Transform3D::new(Basis::IDENTITY, Vector3::new(lo.x, 0.0, lo.z)));
            let size = *hi - *lo;
            rs.instance_set_custom_aabb(i, Aabb::new(Vector3::new(0.0, lo.y, 0.0), Vector3::new(size.x, size.y, size.z)));
            rs.instance_geometry_set_material_override(i, look.get_rid());
            (*lo, *hi, i, STRIDES - 1)
        }).collect();
        Ground { look, n: r.n, scale: r.scale, heights, pieces, levels }
    }

    /// Lets something else know how high the ground is, now and whenever it is dug.
    pub fn lend(&self, to: &mut Gd<ShaderMaterial>) {
        to.set_shader_parameter("heights", &self.heights.to_variant());
        to.set_shader_parameter("grid", &self.scale.to_variant());
        to.set_shader_parameter("side", &(self.n as i64).to_variant());
    }

    /// Gives each piece as many points as its shape needs: about one every `POINT` pixels, since its light is worked out for
    /// each pixel anyway. `px` is how wide one is a foot away.
    pub fn see(&mut self, eye: DVec3, px: f32) {
        let (eye, mut rs) = (eye.as_vec3(), RenderingServer::singleton());
        for (lo, hi, i, was) in &mut self.pieces {
            let size = (eye.clamp(*lo, *hi) - eye).length() * px;
            let level = ((size * POINT / self.scale).max(1.0).log2() as usize).min(STRIDES - 1);
            if level != *was {
                *was = level;
                rs.instance_set_base(*i, self.levels[level].get_rid());
                rs.instance_geometry_set_material_override(*i, self.look.get_rid());
            }
        }
    }

    /// Takes over the ground where it was dug: from one column and row to another. Says how many tiles it sent.
    pub fn dug(&mut self, h: &[f32], areas: &[(usize, usize, usize, usize)]) -> usize {
        let across = (self.n - 1) / TILE;
        let mut which: Vec<usize> = areas.iter().flat_map(|&(x0, z0, x1, z1)| {
            // a tile holds one step more all round
            let to = |v: usize, by: isize| ((v as isize + by).max(0) as usize / TILE).min(across - 1);
            (to(z0, -2)..=to(z1, 2)).flat_map(move |z| (to(x0, -2)..=to(x1, 2)).map(move |x| z * across + x))
        }).collect();
        which.sort_unstable();
        which.dedup();
        for &k in &which {
            RenderingServer::singleton().texture_2d_update(self.heights, &pic(&tile(h, self.n, k)), k as i32);
        }
        which.len()
    }
}

impl Drop for Ground {
    fn drop(&mut self) {
        let mut rs = RenderingServer::singleton();
        self.pieces.iter().for_each(|p| rs.free_rid(p.2));
        rs.free_rid(self.heights);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rut_is_a_hollow_and_a_slope_is_not() {
        let n = 257;
        // it climbs one foot in five to the right, with a rut half a foot deep and three wide down the middle
        let h: Vec<f32> = (0..n * n).map(|k| { let x = (k % n) as f32 * 0.5; x * 0.2 - 0.5 * (1.0 - ((x - 64.0) / 1.5).powi(2)).max(0.0) }).collect();
        let (side, all) = hollows(&h, n, 0.5);
        assert_eq!((side, all.len()), (128, 128 * 128));
        let at = |feet: f32| all[64 * side + feet as usize];
        assert!(at(64.0) > 150, "the rut: {}", at(64.0));
        assert!((126..=130).contains(&at(30.0)) && (126..=130).contains(&at(100.0)), "the slope: {} {}", at(30.0), at(100.0));
        assert!((120..=136).contains(&at(0.0)), "the edge of the map: {}", at(0.0));
    }
}
