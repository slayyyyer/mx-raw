//! The bike and its rider, and the dirt they throw.
use glam::{DAffine3, DVec3};
use godot::classes::multi_mesh::TransformFormat;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{ArrayMesh, MeshInstance3D, MultiMesh, MultiMeshInstance3D, Node3D, RenderingServer, ShaderMaterial, Texture2D};
use godot::prelude::*;
use rayon::prelude::*;
use mx_raw::spray::Speck;
use mx_raw::jm::Mesh;
use mx_raw::look::{Look, Part, Piece};
use mx_raw::figure::{figure, Stuff, HELMET};
use mx_raw::hair::{strands, Hair, Style};
use mx_raw::kit::{Kit, Made};
use mx_raw::machine::{machine, WHEELS};
use mx_raw::pose::{bone, Pose, BONES, FRAME, FRONT, REAR};
use mx_raw::rig::{self, Who};
use mx_raw::track::Camera;

use crate::make::{look, mesh, placed, sculpted, surface, v3, Bent, Full};
use crate::smooth::{self, ways};

/// What a bike and its rider look like, as far as that can be made ready away from the window.
pub struct Worn {
    pieces: Vec<Piece>,
    pics: Vec<Full>,
    own: Option<Own>,
    bike: Option<&'static Kit>,
    prints: Option<Full>,
}

struct Own {
    who: Who,
    kit: &'static Kit,
    hair: Option<(Style, f64, [u8; 3])>,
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
        if let Some(o) = &l.own { figure(o.who); } // read here, away from the window
        if l.bike.is_some() { machine(); }
        Worn { own: l.own.map(|o| Own { who: o.who, kit: o.kit, hair: o.hair }), bike: l.bike, prints: l.prints.map(Full::of), pieces, pics: l.pics.into_par_iter().map(Full::of).collect() }
    }
}

type Shape = (Part, Stuff, Gd<ArrayMesh>);

/// The shapes of the game's own riders on the graphics card, once they were needed. They are the same whatever the colours.
#[derive(Default)]
pub struct Shapes {
    bodies: [Option<Vec<Shape>>; 2],
    hair: Vec<(Style, Gd<ArrayMesh>)>,
    bike: Vec<(usize, Gd<ArrayMesh>)>,
}

impl Shapes {
    fn hair(&mut self, style: Style) -> Gd<ArrayMesh> {
        if let Some(h) = self.hair.iter().find(|h| h.0 == style) { return h.1.clone(); }
        let p = strands(style);
        let shape = sculpted(&p.points, &p.index, true);
        self.hair.push((style, shape.clone()));
        shape
    }

    fn bike(&mut self) -> &[(usize, Gd<ArrayMesh>)] {
        if self.bike.is_empty() { self.bike = machine().iter().map(|p| (p.part, sculpted(&p.points, &p.index, false))).collect(); }
        &self.bike
    }

    fn body(&mut self, who: Who) -> &[Shape] {
        self.bodies[who as usize].get_or_insert_with(|| Self::sculpt(who))
    }

    fn sculpt(who: Who) -> Vec<Shape> {
        let mut all: Vec<_> = figure(who).iter().map(|p| (Part::Own(p.stuff), p.stuff, sculpted(&p.points, &p.index, !HELMET.contains(&p.stuff)))).collect();
        // of one's own jersey only what is below the elbows can be seen
        let low = |k: u32, p: &mx_raw::figure::Point| (rig::FOREARM..rig::FOREARM + 2).contains(&(p.bones[k as usize] as usize));
        if let Some(p) = figure(who).iter().find(|p| p.stuff == Stuff::Jersey) {
            let arms: Vec<u32> = p.index.chunks_exact(3).filter(|t| t.iter().all(|k| low(0, &p.points[*k as usize]))).flatten().copied().collect();
            all.push((Part::OwnArms, p.stuff, sculpted(&p.points, &arms, true)));
        }
        all
    }
}

/// The same on the graphics card, for as many as wear it.
pub struct Suit {
    parts: Vec<(Part, Gd<ArrayMesh>, Gd<ShaderMaterial>)>,
    own: Option<(Who, Option<(Style, f64)>)>, // which of the game's own riders wears it, and their hair
}

impl Suit {
    pub fn new(w: Worn, soil: &Gd<Texture2D>, shapes: &mut Shapes) -> Suit {
        let pics: Vec<_> = w.pics.iter().map(Full::show).collect();
        let mut more = vec![];
        let print = w.prints.as_ref().map(Full::show).unwrap_or_default();
        if let Some(kit) = w.bike {
            more.extend(shapes.bike().iter().map(|(k, shape)| (Part::Bike(*k), shape.clone(), coated(kit, *k, &print, soil))));
        }
        if let Some(o) = &w.own {
            more.extend(shapes.body(o.who).iter().map(|(part, stuff, shape)| (*part, shape.clone(), painted(o.kit, *stuff, &print, soil))));
            if let Some((style, _, colour)) = o.hair {
                let mut m = look("hair");
                m.set_shader_parameter("colour", &rgb(colour));
                more.push((Part::Own(Stuff::Hair), shapes.hair(style), m));
            }
        }
        let own = w.own.map(|o| (o.who, o.hair.map(|h| (h.0, h.1))));
        let parts = w.pieces.iter().map(|p| {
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
        }).chain(more).collect();
        Suit { parts, own }
    }
}

fn rgb(c: [u8; 3]) -> Variant {
    Vector3::from_array(c.map(|v| v as f32 / 255.0)).to_variant()
}

fn painted(kit: &Kit, stuff: Stuff, print: &Gd<Texture2D>, soil: &Gd<Texture2D>) -> Gd<ShaderMaterial> {
    let (p, mut m) = (kit.paint(stuff), look("own"));
    for (k, c) in [("base", p.base), ("panel0", p.panels[0]), ("panel1", p.panels[1]), ("panel2", p.panels[2]), ("panel3", p.panels[3]), ("line", p.line), ("ink", p.ink[0]), ("ink_edge", p.ink[1])] {
        m.set_shader_parameter(k, &rgb(c));
    }
    for (k, v) in [("thread", p.thread), ("fade", p.fade), ("tone", p.tone), ("seam", p.seam), ("ribs", p.ribs), ("matt", p.matt), ("cloth", p.cloth), ("rough", p.rough), ("coat", p.coat), ("glass", (stuff == Stuff::Lens) as u8 as f32)] { m.set_shader_parameter(k, &v.to_variant()); }
    for (k, [x, y, z, w]) in [("front", p.cells[0]), ("back", p.cells[1])] { m.set_shader_parameter(k, &Vector4::new(x, y, z, w).to_variant()); }
    m.set_shader_parameter("prints", &print.to_variant());
    m.set_shader_parameter("soil", &soil.to_variant());
    m
}

const COAT: [&str; 13] = ["colours", "panels", "lines", "finish", "letters", "number", "letters_at", "number_at", "flower_at", "wheel", "frame", "prints", "soil"];

fn coated(kit: &Kit, part: usize, print: &Gd<Texture2D>, soil: &Gd<Texture2D>) -> Gd<ShaderMaterial> {
    let (c, mut m) = (kit.coat(), look("bike"));
    let of = |f: &dyn Fn(&Made) -> [f32; 3]| c.stuffs.iter().map(|s| Vector3::from_array(f(s))).collect::<PackedVector3Array>().to_variant();
    let unit = |c: [u8; 3]| c.map(|v| v as f32 / 255.0);
    let at = |[x, y, z, w]: [f32; 4]| Vector4::new(x, y, z, w).to_variant();
    let all = [of(&|s| unit(s.colour)), of(&|s| unit(s.panel)), of(&|s| unit(s.line)), of(&|s| [s.rough, s.metal, s.coat]), rgb(c.letters), rgb(c.number), at(c.cells[0]), at(c.cells[1]), at(c.cells[2]), match part { FRONT => WHEELS[0], REAR => WHEELS[1], _ => 0.0 }.to_variant(), ((part == FRAME) as u8 as f32).to_variant(), print.to_variant(), soil.to_variant()];
    for (k, v) in COAT.iter().zip(&all) { m.set_shader_parameter(*k, v); }
    m
}

/// The same seen through: once over it for what lies in front, then its colours.
fn faint(part: Part, m: &Gd<ShaderMaterial>) -> Gd<ShaderMaterial> {
    let bike = matches!(part, Part::Bike(_));
    let own = bike || matches!(part, Part::Own(_) | Part::OwnArms);
    let hair = part == Part::Own(Stuff::Hair);
    let (mut first, mut then) = (look("ghost_first"), look(if bike { "bike_ghost" } else if hair { "hair_ghost" } else if own { "own_ghost" } else { "ghost" }));
    if own {
        for k in if bike { &COAT[..] } else if hair { &["colour"][..] } else { &["base", "panel0", "panel1", "panel2", "panel3", "line", "ink", "ink_edge", "thread", "fade", "tone", "seam", "ribs", "matt", "cloth", "rough", "coat", "glass", "front", "back", "prints", "soil"] } { then.set_shader_parameter(*k, &m.get_shader_parameter(*k)); }
        first.set_render_priority(-1);
        first.set_next_pass(&then);
        return first;
    }
    for k in ["picture", "once"] { first.set_shader_parameter(k, &m.get_shader_parameter(k)); }
    for k in ["picture", "soil", "stuff", "sharp", "once", "strong", "mirror"] { then.set_shader_parameter(k, &m.get_shader_parameter(k)); }
    first.set_render_priority(-1);
    first.set_next_pass(&then);
    first
}

fn rigid(p: Part) -> bool {
    matches!(p, Part::Rigid(_) | Part::Bike(_) | Part::Head) || matches!(p, Part::Own(s) if HELMET.contains(&s))
}

pub struct Rider {
    all: Gd<Node3D>,
    stiff: Vec<(Part, Gd<MeshInstance3D>)>,
    figure: Vec<(Part, Gd<MeshInstance3D>)>,
    bones: Rid,
    own: Option<Who>, // the game's own riders have more bones
    hair: Option<Hair>, // and its own after them
}

/// The four bones that move each corner most.
fn bent(m: &Mesh) -> Bent {
    let torso = BONES.len() - 1;
    let which: Vec<usize> = m.bones.iter().map(|n| bone(n)).collect();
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
        let own = suit.own.map(|o| o.0);
        let hair = suit.own.and_then(|o| o.1).map(|(style, long)| Hair::new(style, long));
        rs.skeleton_allocate_data(bones, if own.is_some() { rig::BONES + hair.as_ref().map_or(0, Hair::bones) } else { BONES.len() } as i32);
        let mut all = Node3D::new_alloc();
        parent.add_child(&all);
        let (mut stiff, mut figure) = (vec![], vec![]);
        for (part, shape, m) in &suit.parts {
            let mut i = MeshInstance3D::new_alloc();
            i.set_mesh(shape);
            if ghost {
                i.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                i.set_material_override(&faint(*part, m));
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
        Rider { all, stiff, figure, bones, own, hair }
    }

    /// How much of it there is: a ghost that is close gets out of the way. At 0 it is not there.
    pub fn solid(&mut self, much: f32) {
        self.all.set_visible(much > 0.02);
        for (_, n) in self.stiff.iter_mut().chain(&mut self.figure) { n.set_instance_shader_parameter("solid", &much.to_variant()); }
    }

    /// `fast` is how the wind blows, feet a second, and `time` how long it was since the last picture.
    pub fn go(&mut self, p: &Pose, own_eyes: bool, hidden: bool, fast: f64, time: f64, floor: &dyn Fn(f64, f64) -> f64) {
        let from = p.parts[FRAME].translation; // numbers near nothing are finer
        let near = DAffine3::from_translation(-from);
        let joints = self.own.map(|who| rig::joints(p, who));
        let head = joints.as_ref().map_or(p.head, |j| j[rig::HEAD]);
        for (part, n) in &mut self.stiff {
            match part {
                Part::Rigid(k) | Part::Bike(k) => n.set_transform(placed(&p.parts[*k])),
                _ => { n.set_transform(placed(&head)); n.set_visible(!own_eyes && !hidden); }
            }
        }
        let own = self.own.map(|who| rig::moves(p, who));
        let mut hair = vec![];
        if let (Some(h), Some(j)) = (&mut self.hair, &joints) {
            h.go(j, time, floor);
            hair = h.moves();
        }
        for (k, b) in own.as_ref().map_or(&p.bones[..], |b| &b[..]).iter().chain(&hair).enumerate() {
            RenderingServer::singleton().skeleton_bone_set_transform(self.bones, k as i32, placed(&(near * *b)));
        }
        for (part, n) in &mut self.figure {
            n.set_position(v3(from));
            n.set_visible(!hidden && match part { Part::Own(Stuff::Gloves) => true, Part::Body | Part::Back | Part::Own(_) => !own_eyes, _ => own_eyes });
            let casts = !(own_eyes && matches!(part, Part::Arms | Part::OwnArms | Part::Own(Stuff::Gloves)));
            n.set_cast_shadows_setting(if casts { ShadowCastingSetting::ON } else { ShadowCastingSetting::OFF });
            if self.own.is_some() { n.set_instance_shader_parameter("wind", &(fast as f32).to_variant()); }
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
