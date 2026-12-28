//! The bike and its rider, and the dirt they throw.
use glam::{DAffine3, DVec3};
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{ArrayMesh, MeshInstance3D, MultiMesh, MultiMeshInstance3D, Node3D, RenderingServer, ShaderMaterial, Texture2D};
use godot::prelude::*;
use rayon::prelude::*;
use rutline::spray::Speck;
use rutline::jm::Mesh;
use rutline::look::{Look, Part, Piece};
use rutline::pose::{Pose, BONES, FRAME, FRONT, REAR};
use rutline::track::Camera;

use crate::make::{look, mesh, placed, surface, v3, Bent, Full};
use crate::smooth::{self, ways};

/// What a bike and its rider look like, as far as that can be made ready away from the window.
pub struct Worn {
    pieces: Vec<Piece>,
    pics: Vec<Full>,
}

impl Worn {
    pub fn of(l: Look, round: bool) -> Worn {
        let mut pieces = l.pieces;
        // what lies on something else has to bend out just as that does
        let with = |p: Part| if p == Part::Back { Part::Body } else { p };
        let ways: Vec<_> = pieces.iter().map(|p| ways(pieces.iter().filter(|o| with(o.part) == with(p.part)).flat_map(|o| &o.mesh.corners))).collect();
        for (p, w) in pieces.iter_mut().zip(&ways) {
            // wheels are fine as they are, and so is what has many triangles
            if round && !matches!(p.part, Part::Rigid(FRONT | REAR)) && p.mesh.index.len() < 3 * 2500 { smooth::round(&mut p.mesh, w); }
        }
        Worn { pieces, pics: l.pics.into_par_iter().map(Full::of).collect() }
    }
}

/// The same on the graphics card, for as many as wear it.
pub struct Suit(Vec<(Part, Gd<ArrayMesh>, Gd<ShaderMaterial>)>);

impl Suit {
    pub fn new(w: Worn, soil: &Gd<Texture2D>) -> Suit {
        let pics: Vec<_> = w.pics.iter().map(Full::show).collect();
        Suit(w.pieces.iter().map(|p| {
            let mut m = look("part");
            m.set_shader_parameter("picture", &pics[p.pic].to_variant());
            m.set_shader_parameter("soil", &soil.to_variant());
            m.set_shader_parameter("stuff", &match p.part { Part::Body | Part::Arms | Part::Back => 1, Part::Head => 2, Part::Rigid(FRONT | REAR) => 3, _ => 0 }.to_variant());
            m.set_shader_parameter("sharp", &p.mesh.shine[0].to_variant());
            m.set_shader_parameter("once", &(p.part == Part::Back).to_variant());
            m.set_shader_parameter("strong", &p.mesh.shine[1].to_variant());
            m.set_shader_parameter("mirror", &p.mesh.mirror.to_variant());
            let bends = !rigid(p.part) && !p.mesh.bones.is_empty();
            (p.part, mesh(&p.mesh.corners, &p.mesh.index, bends.then(|| bent(&p.mesh))), m)
        }).collect())
    }
}

/// The same seen through: once over it for what lies in front, then its colours.
fn faint(m: &Gd<ShaderMaterial>) -> Gd<ShaderMaterial> {
    let (mut first, mut then) = (look("ghost_first"), look("ghost"));
    for k in ["picture", "once"] { first.set_shader_parameter(k, &m.get_shader_parameter(k)); }
    for k in ["picture", "soil", "stuff", "sharp", "once", "strong", "mirror"] { then.set_shader_parameter(k, &m.get_shader_parameter(k)); }
    first.set_render_priority(-1);
    first.set_next_pass(&then);
    first
}

fn rigid(p: Part) -> bool {
    matches!(p, Part::Rigid(_) | Part::Head)
}

pub struct Rider {
    all: Gd<Node3D>,
    stiff: Vec<(Part, Gd<MeshInstance3D>)>,
    figure: Vec<(Part, Gd<MeshInstance3D>)>,
    bones: Rid,
}

/// The four bones that move each corner most.
fn bent(m: &Mesh) -> Bent {
    let torso = BONES.len() - 1;
    let which: Vec<usize> = m.bones.iter().map(|n| BONES.iter().position(|b| b.eq_ignore_ascii_case(n)).unwrap_or(torso)).collect();
    let mut out: Bent = (vec![], vec![]);
    for k in 0..m.corners.len() {
        let mut by: Vec<(usize, f32)> = which.iter().enumerate().map(|(b, bone)| (*bone, m.weights[k * which.len() + b])).collect();
        by.sort_by(|a, b| b.1.total_cmp(&a.1));
        by.resize(4, (torso, 0.0));
        let all: f32 = by.iter().map(|b| b.1).sum();
        if all <= 0.0 { by[0] = (torso, 1.0); }
        for (b, w) in by {
            out.0.push(b as i32);
            out.1.push(if all > 0.0 { w / all } else { w });
        }
    }
    out
}

impl Rider {
    pub fn new(parent: &mut Gd<Node3D>, suit: &Suit, ghost: bool) -> Rider {
        let mut rs = RenderingServer::singleton();
        let bones = rs.skeleton_create();
        rs.skeleton_allocate_data(bones, BONES.len() as i32);
        let mut all = Node3D::new_alloc();
        parent.add_child(&all);
        let (mut stiff, mut figure) = (vec![], vec![]);
        for (part, shape, m) in &suit.0 {
            let mut i = MeshInstance3D::new_alloc();
            i.set_mesh(shape);
            if ghost {
                i.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                i.set_material_override(&faint(m));
            } else {
                i.set_material_override(m);
            }
            all.add_child(&i);
            if rigid(*part) { stiff.push((*part, i)); } else {
                i.set_custom_aabb(Aabb::new(Vector3::ONE * -8.0, Vector3::ONE * 16.0));
                rs.instance_attach_skeleton(i.get_instance(), bones);
                figure.push((*part, i));
            }
        }
        Rider { all, stiff, figure, bones }
    }

    /// How much of it there is: a ghost that is close gets out of the way. At 0 it is not there.
    pub fn solid(&mut self, much: f32) {
        self.all.set_visible(much > 0.02);
        for (_, n) in self.stiff.iter_mut().chain(&mut self.figure) { n.set_instance_shader_parameter("solid", &much.to_variant()); }
    }

    pub fn go(&mut self, p: &Pose, own_eyes: bool, hidden: bool) {
        let from = p.parts[FRAME].translation; // numbers near nothing are finer
        let near = DAffine3::from_translation(-from);
        for (part, n) in &mut self.stiff {
            match part {
                Part::Rigid(k) => n.set_transform(placed(&p.parts[*k])),
                _ => { n.set_transform(placed(&p.head)); n.set_visible(!own_eyes && !hidden); }
            }
        }
        for (k, b) in p.bones.iter().enumerate() {
            RenderingServer::singleton().skeleton_bone_set_transform(self.bones, k as i32, placed(&(near * *b)));
        }
        for (part, n) in &mut self.figure {
            n.set_position(v3(from));
            n.set_visible(!hidden && match part { Part::Body | Part::Back => !own_eyes, _ => own_eyes });
        }
    }
}

const MOST: usize = 2048; // bits of dirt with one picture

pub struct Dirt(Vec<(Gd<MultiMesh>, Vec<f32>)>);

impl Dirt {
    /// Bits of dirt, or what lights leave on the lens, as the shader has it.
    pub fn new(parent: &mut Gd<Node3D>, shader: &str, bits: &[Gd<godot::classes::Texture2D>]) -> Dirt {
        let half = 0.5;
        let square = surface([(-half, -half), (half, -half), (-half, half), (half, half)].map(|(x, y)| Vector3::new(x, y, 0.0)).to_vec(), None,
            Some([(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(x, y)| Vector2::new(x, y)).to_vec()), vec![0, 1, 2, 2, 1, 3], None);
        Dirt(bits.iter().map(|pic| {
            let mut m: Gd<ShaderMaterial> = look(shader);
            m.set_shader_parameter("picture", &pic.to_variant());
            let mut all = MultiMesh::new_gd();
            all.set_transform_format(TransformFormat::TRANSFORM_3D);
            all.set_use_colors(true);
            all.set_mesh(&square);
            all.set_instance_count(MOST as i32);
            all.set_visible_instance_count(0);
            all.set_custom_aabb(Aabb::new(Vector3::ONE * -1e5, Vector3::ONE * 2e5));
            let mut n = MultiMeshInstance3D::new_alloc();
            n.set_multimesh(&all);
            n.set_material_override(&m);
            parent.add_child(&n);
            (all, vec![0.0; MOST * 16])
        }).collect())
    }

    pub fn go(&mut self, specks: &[(usize, Vec<Speck>)], c: &Camera) {
        let (_, right, up) = c.axes();
        for (k, (all, room)) in self.0.iter_mut().enumerate() {
            let some = specks.iter().find(|s| s.0 == k).map_or(&[][..], |s| &s.1);
            let some = &some[some.len().saturating_sub(MOST)..];
            all.set_visible_instance_count(some.len() as i32);
            if some.is_empty() { continue; }
            for (s, r) in some.iter().zip(room.chunks_exact_mut(16)) {
                let (n, c) = (s.turn as f64).sin_cos();
                let (x, y) = ((right * c - up * n) * s.size as f64, (right * n + up * c) * s.size as f64);
                let z = DVec3::Z;
                for i in 0..3 { r[i * 4..i * 4 + 4].copy_from_slice(&[x[i] as f32, y[i] as f32, z[i] as f32, s.at[i]]); }
                for i in 0..4 { r[12 + i] = s.colour[i] as f32 / 255.0; }
            }
            all.set_buffer(&PackedFloat32Array::from(&room[..]));
        }
    }
}

impl Drop for Rider {
    fn drop(&mut self) {
        if self.all.is_instance_valid() { self.all.queue_free(); }
        RenderingServer::singleton().free_rid(self.bones);
    }
}
