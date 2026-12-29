//! Turns what MX Raw reads into what Godot draws.
use glam::{DAffine3, DVec3};
use godot::classes::image::Format;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{ArrayMesh, Image, ImageTexture, Shader, ShaderMaterial, Texture2D};
use godot::prelude::*;
use rayon::prelude::*;
use mx_raw::figure::Piece;
use mx_raw::jm::Corner;
use mx_raw::track::Pic;

pub fn v3(v: DVec3) -> Vector3 {
    Vector3::new(v.x as f32, v.y as f32, v.z as f32)
}

pub fn placed(m: &DAffine3) -> Transform3D {
    let c = m.matrix3;
    Transform3D::new(Basis::from_cols(v3(c.x_axis), v3(c.y_axis), v3(c.z_axis)), v3(m.translation))
}

/// A stored colour as light adds up.
pub fn linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// The bytes of a picture followed by those of all its smaller copies, `k` bytes a pixel.
pub fn chain(w: usize, h: usize, k: usize, px: Vec<u8>) -> Vec<u8> {
    let (mut out, mut w, mut h, mut last) = (px, w, h, 0);
    while w > 1 || h > 1 {
        let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
        let from = &out[last..];
        let next: Vec<u8> = (0..nh).into_par_iter().flat_map_iter(|y| {
            (0..nw * k).map(move |i| {
                let (x, c) = (i / k, i % k);
                let at = |x: usize, y: usize| from[(y.min(h - 1) * w + x.min(w - 1)) * k + c] as u32;
                ((at(2 * x, 2 * y) + at(2 * x + 1, 2 * y) + at(2 * x, 2 * y + 1) + at(2 * x + 1, 2 * y + 1) + 2) / 4) as u8
            })
        }).collect();
        last = out.len();
        out.extend(next);
        (w, h) = (nw, nh);
    }
    out
}

pub fn image(w: usize, h: usize, format: Format, mips: bool, data: &[u8]) -> Gd<Image> {
    Image::create_from_data(w as i32, h as i32, mips, format, &PackedByteArray::from(data)).expect("a picture")
}

pub fn texture(i: &Gd<Image>) -> Gd<Texture2D> {
    ImageTexture::create_from_image(i).expect("a texture").upcast()
}

/// A picture made ready away from the window: all its sizes.
pub struct Full(pub usize, pub usize, pub Vec<u8>);

impl Full {
    pub fn of(p: Pic) -> Full {
        let (w, h) = (p.w as usize, p.h as usize);
        Full(w, h, chain(w, h, 4, p.px))
    }

    pub fn show(&self) -> Gd<Texture2D> {
        texture(&image(self.0, self.1, Format::RGBA8, true, &self.2))
    }
}

pub fn look(shader: &str) -> Gd<ShaderMaterial> {
    let mut m = ShaderMaterial::new_gd();
    m.set_shader(&load::<Shader>(&format!("res://shaders/{shader}.gdshader")));
    m
}

/// Bones and how much each moves a corner: four of each a corner.
pub type Bent = (Vec<i32>, Vec<f32>);

pub fn mesh(corners: &[Corner], index: &[u32], bent: Option<Bent>) -> Gd<ArrayMesh> {
    let at: Vec<Vector3> = corners.iter().map(|c| Vector3::from_array(c.at)).collect();
    let out: Vec<Vector3> = corners.iter().map(|c| Vector3::from_array(c.out).try_normalized().unwrap_or(Vector3::UP)).collect();
    let uv: Vec<Vector2> = corners.iter().map(|c| Vector2::from_array(c.uv)).collect();
    // Godot takes a face to look at you when its corners go round with the clock
    let index: Vec<i32> = index.chunks_exact(3).flat_map(|t| {
        let [a, b, c] = [t[0] as usize, t[1] as usize, t[2] as usize];
        let round = (at[b] - at[a]).cross(at[c] - at[a]).dot(out[a] + out[b] + out[c]) > 0.0;
        if round { [a as i32, c as i32, b as i32] } else { [a as i32, b as i32, c as i32] }
    }).collect();
    surface(at, Some(out), Some(uv), index, bent)
}

/// A piece of the game's own rider. Its panels and how open it is go where Godot has room for numbers of one's own.
pub fn sculpted(p: &Piece, index: &[u32], bent: bool) -> Gd<ArrayMesh> {
    use godot::classes::mesh::ArrayFormat;
    use godot::obj::EngineEnum;
    let vec = |v: glam::Vec3| Vector3::new(v.x, v.y, v.z);
    let mut a = VarArray::new();
    a.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    let mut put = |k: ArrayType, v: Variant| a.set(k.ord() as usize, &v);
    put(ArrayType::VERTEX, PackedVector3Array::from(p.points.iter().map(|q| vec(q.at)).collect::<Vec<_>>()).to_variant());
    put(ArrayType::NORMAL, PackedVector3Array::from(p.points.iter().map(|q| vec(q.out)).collect::<Vec<_>>()).to_variant());
    put(ArrayType::TEX_UV, PackedVector2Array::from(p.points.iter().map(|q| Vector2::from_array(q.print)).collect::<Vec<_>>()).to_variant());
    put(ArrayType::TEX_UV2, PackedVector2Array::from(p.points.iter().map(|q| Vector2::new(q.face, q.loose)).collect::<Vec<_>>()).to_variant());
    put(ArrayType::CUSTOM0, PackedFloat32Array::from(p.points.iter().flat_map(|q| [q.at.x, q.at.y, q.at.z, q.open]).collect::<Vec<_>>()).to_variant());
    put(ArrayType::CUSTOM1, PackedFloat32Array::from(p.points.iter().flat_map(|q| q.panels).collect::<Vec<_>>()).to_variant());
    if bent {
        put(ArrayType::BONES, PackedInt32Array::from(p.points.iter().flat_map(|q| q.bones.map(i32::from)).collect::<Vec<_>>()).to_variant());
        put(ArrayType::WEIGHTS, PackedFloat32Array::from(p.points.iter().flat_map(|q| q.shares).collect::<Vec<_>>()).to_variant());
    }
    // they go round against the clock, and Godot wants them with it
    put(ArrayType::INDEX, PackedInt32Array::from(index.chunks_exact(3).flat_map(|t| [t[0] as i32, t[2] as i32, t[1] as i32]).collect::<Vec<_>>()).to_variant());
    const FOUR: u64 = 7; // numbers for each point
    let mut m = ArrayMesh::new_gd();
    m.add_surface_from_arrays_ex(PrimitiveType::TRIANGLES, &a).flags(ArrayFormat::from_ord(FOUR << 13 | FOUR << 16)).done();
    m
}

pub fn surface(at: Vec<Vector3>, out: Option<Vec<Vector3>>, uv: Option<Vec<Vector2>>, index: Vec<i32>, bent: Option<Bent>) -> Gd<ArrayMesh> {
    use godot::obj::EngineEnum;
    let mut a = VarArray::new();
    a.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    let mut put = |k: ArrayType, v: Variant| a.set(k.ord() as usize, &v);
    put(ArrayType::VERTEX, PackedVector3Array::from(at).to_variant());
    if let Some(o) = out { put(ArrayType::NORMAL, PackedVector3Array::from(o).to_variant()); }
    if let Some(u) = uv { put(ArrayType::TEX_UV, PackedVector2Array::from(u).to_variant()); }
    if let Some((b, w)) = bent {
        put(ArrayType::BONES, PackedInt32Array::from(b).to_variant());
        put(ArrayType::WEIGHTS, PackedFloat32Array::from(w).to_variant());
    }
    put(ArrayType::INDEX, PackedInt32Array::from(index).to_variant());
    let mut m = ArrayMesh::new_gd();
    m.add_surface_from_arrays(PrimitiveType::TRIANGLES, &a);
    m
}
