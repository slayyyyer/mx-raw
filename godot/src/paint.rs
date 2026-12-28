//! The ground's paint. Decals and the marks of tyres are laid onto pictures by Godot's 2D drawing: one of the whole map,
//! and two finer ones that follow the camera.
use glam::DVec2;
use godot::classes::canvas_item_material::BlendMode;
use godot::classes::rendering_server::CanvasItemTextureFilter as Filter;
use godot::classes::sub_viewport::{ClearMode, UpdateMode};
use godot::classes::{CanvasItemMaterial, RenderingServer, ShaderMaterial, SubViewport, Texture2D};
use godot::prelude::*;
use rutline::spray::Laid;
use rutline::track::Decal;

use crate::make::look;

pub const CLOSE: [(f64, i32); 2] = [(640.0, 4096), (220.0, 4096)]; // feet and pixels a side

fn sheet(parent: &mut Gd<Node3D>, w: i32, h: i32) -> Gd<SubViewport> {
    let mut v = SubViewport::new_alloc();
    v.set_size(Vector2i::new(w, h));
    v.set_disable_3d(true);
    v.set_update_mode(UpdateMode::DISABLED);
    parent.add_child(&v);
    v
}

fn item(v: &Gd<SubViewport>, order: i32, filter: Filter, how: Rid) -> Rid {
    let mut rs = RenderingServer::singleton();
    let i = rs.canvas_item_create();
    rs.canvas_item_set_parent(i, v.find_world_2d().expect("a canvas").get_canvas());
    rs.canvas_item_set_draw_index(i, order);
    rs.canvas_item_set_default_texture_filter(i, filter);
    rs.canvas_item_set_material(i, how);
    i
}

struct Sheet {
    full: Gd<SubViewport>,
    less: Option<Gd<SubViewport>>,
    items: [Rid; 3], // the bare ground, decals, new marks
    shrinks: Vec<Rid>, // what makes the smaller copies
    at: [f64; 3],
    done: bool,
}

pub struct Paint {
    world: f64,
    bare: Gd<Texture2D>,
    pics: Vec<Gd<Texture2D>>,
    bits: Vec<Gd<Texture2D>>,
    decals: Vec<(Laid, usize)>,
    marks: std::collections::VecDeque<(Laid, usize)>,
    over: Gd<CanvasItemMaterial>,
    shrinks: Vec<Gd<ShaderMaterial>>,
    whole: Option<Sheet>,
    near: Vec<Sheet>,
}

fn lay(i: Rid, l: &Laid, pic: &Gd<Texture2D>) {
    let (n, c) = l.turn.sin_cos();
    let mut rs = RenderingServer::singleton();
    rs.canvas_item_add_set_transform(i, Transform2D::from_cols(Vector2::new(c, -n), Vector2::new(n, c), Vector2::from_array(l.mid)));
    let size = Vector2::from_array(l.size);
    rs.canvas_item_add_texture_rect(i, Rect2::new(-size / 2.0, size), pic.get_rid());
}

impl Paint {
    pub fn new(parent: &mut Gd<Node3D>, world: f64, bare: Gd<Texture2D>, pics: Vec<Gd<Texture2D>>, bits: Vec<Gd<Texture2D>>, decals: &[Decal]) -> Paint {
        let mut over = CanvasItemMaterial::new_gd();
        over.set_blend_mode(BlendMode::PREMULT_ALPHA);
        let decals = decals.iter().map(|d| (Laid { mid: [d.x, d.z], turn: d.turn, size: [d.wide, d.high] }, d.pic)).collect();
        let mut p = Paint { world, bare, pics, bits, decals, marks: Default::default(), over, shrinks: vec![], whole: None, near: vec![] };
        let px = (8.0 * world).clamp(64.0, 8192.0) as i32;
        p.whole = Some(p.sheet(parent, px, false));
        for (_, px) in CLOSE {
            let s = p.sheet(parent, px, true);
            p.near.push(s);
        }
        let mut whole = p.whole.take().unwrap();
        p.fill(&mut whole, DVec2::ZERO, world);
        p.whole = Some(whole);
        p
    }

    fn sheet(&mut self, parent: &mut Gd<Node3D>, px: i32, less: bool) -> Sheet {
        let mut full = sheet(parent, px, px);
        full.set_transparent_background(true);
        let how = self.over.get_rid();
        let items = [item(&full, 0, Filter::NEAREST, how), item(&full, 1, Filter::LINEAR_WITH_MIPMAPS, how), item(&full, 2, Filter::LINEAR_WITH_MIPMAPS, how)];
        let mut shrinks = vec![];
        let less = less.then(|| {
            let v = sheet(parent, px / 2, px * 7 / 8);
            let mut top = 0.0;
            for k in 1..4 {
                let side = (px >> k) as f32;
                let mut m = look("shrink");
                m.set_shader_parameter("from", &full.get_texture().to_variant());
                m.set_shader_parameter("by", &(1i64 << k).to_variant());
                let i = item(&v, k, Filter::LINEAR, m.get_rid());
                RenderingServer::singleton().canvas_item_add_texture_rect(i, Rect2::new(Vector2::new(0.0, top), Vector2::new(side, side)), self.bare.get_rid());
                self.shrinks.push(m);
                shrinks.push(i);
                top += side;
            }
            v
        });
        Sheet { full, less, items, shrinks, at: [0.0; 3], done: false }
    }

    /// Paints everything there is in one place onto a sheet.
    fn fill(&self, s: &mut Sheet, from: DVec2, side: f64) {
        let mut rs = RenderingServer::singleton();
        let k = s.full.get_size().x as f64 / side;
        let view = Transform2D::from_cols(Vector2::new(k as f32, 0.0), Vector2::new(0.0, k as f32), Vector2::new((-from.x * k) as f32, (-from.y * k) as f32));
        for i in s.items {
            rs.canvas_item_clear(i);
            rs.canvas_item_set_transform(i, view);
        }
        rs.canvas_item_add_texture_rect(s.items[0], Rect2::new(Vector2::ZERO, Vector2::ONE * self.world as f32), self.bare.get_rid());
        let (lo, hi) = (from.as_vec2(), (from + side).as_vec2());
        let seen = |l: &Laid| {
            let r = l.size[0].hypot(l.size[1]) / 2.0;
            l.mid[0] + r > lo.x && l.mid[0] - r < hi.x && l.mid[1] + r > lo.y && l.mid[1] - r < hi.y
        };
        self.decals.iter().filter(|d| seen(&d.0)).for_each(|(l, p)| lay(s.items[1], l, &self.pics[*p]));
        self.marks.iter().filter(|d| seen(&d.0)).for_each(|(l, p)| lay(s.items[1], l, &self.bits[*p]));
        s.full.set_clear_mode(ClearMode::ONCE);
        s.full.set_update_mode(UpdateMode::ONCE);
        if let Some(l) = &mut s.less { l.set_update_mode(UpdateMode::ONCE); }
        (s.at, s.done) = ([from.x, from.y, side], true);
    }

    /// The picture of the whole map, once it has been painted. It is only wanted once.
    pub fn whole(&mut self) -> Option<Gd<godot::classes::Image>> {
        let mut s = self.whole.take()?;
        let got = s.full.get_texture().and_then(|t| t.get_image());
        for i in s.items { RenderingServer::singleton().free_rid(i); }
        s.full.queue_free();
        got
    }

    pub fn shown(&self, ground: &mut Gd<ShaderMaterial>) {
        for (k, s) in self.near.iter().enumerate() {
            ground.set_shader_parameter(&format!("near{}", k + 1), &s.full.get_texture().to_variant());
            ground.set_shader_parameter(&format!("less{}", k + 1), &s.less.as_ref().and_then(|l| l.get_texture()).to_variant());
        }
    }

    /// Follows the camera and lays new marks, of which it keeps so many.
    pub fn follow(&mut self, at: DVec2, new: Vec<(usize, Laid)>, most: usize, ground: &mut Gd<ShaderMaterial>) {
        let mut near = std::mem::take(&mut self.near);
        self.marks.extend(new.iter().map(|(p, l)| (*l, *p)));
        while self.marks.len() > most { self.marks.pop_front(); }
        let mut busy = false; // the other sheet can wait for the next picture
        for (k, s) in near.iter_mut().enumerate() {
            let side = CLOSE[k].0.min(self.world);
            let from = (at - side / 2.0).clamp(DVec2::ZERO, DVec2::splat(self.world - side));
            if !busy && (!s.done || (from - DVec2::new(s.at[0], s.at[1])).abs().max_element() > side * 0.12) {
                self.fill(s, from, side);
                ground.set_shader_parameter(&format!("at{}", k + 1), &Vector4::new(from.x as f32, from.y as f32, side as f32, 1.0).to_variant());
                busy = true;
            } else if s.done && !new.is_empty() {
                // what is there stays, and only the new marks are laid over it
                let mut rs = RenderingServer::singleton();
                s.items.iter().for_each(|i| rs.canvas_item_clear(*i));
                new.iter().for_each(|(p, l)| lay(s.items[2], l, &self.bits[*p]));
                s.full.set_clear_mode(ClearMode::NEVER);
                s.full.set_update_mode(UpdateMode::ONCE);
                if let Some(l) = &mut s.less { l.set_update_mode(UpdateMode::ONCE); }
            }
        }
        self.near = near;
    }
}

impl Drop for Paint {
    fn drop(&mut self) {
        for s in self.near.iter().chain(&self.whole) {
            s.items.iter().chain(&s.shrinks).for_each(|i| RenderingServer::singleton().free_rid(*i));
        }
    }
}
