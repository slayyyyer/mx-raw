//! The ground's paint. Decals and the marks of tyres are laid onto pictures by Godot's 2D drawing: one of the whole map,
//! and two finer ones that follow the camera.
use glam::DVec2;
use godot::classes::canvas_item_material::BlendMode;
use godot::classes::rendering_server::CanvasItemTextureFilter as Filter;
use godot::classes::sub_viewport::{ClearMode, UpdateMode};
use godot::classes::{CanvasItemMaterial, RenderingServer, ShaderMaterial, SubViewport, Texture2D};
use godot::prelude::*;
use mx_raw::spray::Laid;
use mx_raw::track::Decal;

use crate::make::look;

pub const CLOSE: [(f64, i32); 2] = [(640.0, 4096), (220.0, 4096)]; // feet and pixels a side, and the pixels are the same for all, as they change places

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

/// A sheet painted anew a strip at a time, as all of it at once would hold up the picture. It takes the place of another when it is done.
struct Job {
    stands_for: usize,
    from: DVec2,
    side: f64,
    strip: i32,
    before: u64, // the marks there were when it began
    later: Vec<(Laid, usize)>,
}

const STRIPS: i32 = 10;

/// From where to where along a side a strip goes, in the same measure as the side. Each ends on a whole pixel.
fn strip(k: i32, px: i32, side: f64) -> (f64, f64) {
    let at = |k: i32| (px * k / STRIPS) as f64 / px as f64 * side;
    (at(k), at(k + 1))
}

struct Sheet {
    name: usize, // the ground knows it by this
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
    spare: Option<Sheet>,
    job: Option<Job>,
    laid: u64, // marks so far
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
        let mut p = Paint { world, bare, pics, bits, decals, marks: Default::default(), over, shrinks: vec![], whole: None, near: vec![], spare: None, job: None, laid: 0 };
        let px = (8.0 * world).clamp(64.0, 8192.0) as i32;
        p.whole = Some(p.sheet(parent, px, false));
        for (_, px) in CLOSE {
            let s = p.sheet(parent, px, true);
            p.near.push(s);
        }
        p.spare = Some(p.sheet(parent, CLOSE[0].1, true));
        let mut whole = p.whole.take().unwrap();
        p.fill(&mut whole, DVec2::ZERO, world, None);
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
        Sheet { name: self.near.len() + self.spare.iter().len(), full, less, items, shrinks, at: [0.0; 3], done: false }
    }

    /// Paints everything there is in one place onto a sheet.
    /// Or only one strip of that, with no marks but the first so many.
    fn fill(&self, s: &mut Sheet, from: DVec2, side: f64, part: Option<(i32, u64)>) {
        let mut rs = RenderingServer::singleton();
        let k = s.full.get_size().x as f64 / side;
        let view = Transform2D::from_cols(Vector2::new(k as f32, 0.0), Vector2::new(0.0, k as f32), Vector2::new((-from.x * k) as f32, (-from.y * k) as f32));
        for i in s.items {
            rs.canvas_item_clear(i);
            rs.canvas_item_set_transform(i, view);
            rs.canvas_item_set_clip(i, false);
            rs.canvas_item_set_custom_rect(i, false);
        }
        rs.canvas_item_add_texture_rect(s.items[0], Rect2::new(Vector2::ZERO, Vector2::ONE * self.world as f32), self.bare.get_rid());
        let (mut lo, mut hi) = (from.as_vec2(), (from + side).as_vec2());
        let mut most = u64::MAX;
        if let Some((k, marks)) = part {
            let (a, b) = strip(k, s.full.get_size().y, side);
            (lo.y, hi.y, most) = ((from.y + a) as f32, (from.y + b) as f32, marks);
            for i in &s.items[..2] {
                rs.canvas_item_set_custom_rect_ex(*i, true).rect(Rect2::new(Vector2::new(lo.x, lo.y), Vector2::new(hi.x - lo.x, hi.y - lo.y))).done();
                rs.canvas_item_set_clip(*i, true);
            }
        }
        let first = self.laid - self.marks.len() as u64;
        let seen = |l: &Laid| {
            let r = l.size[0].hypot(l.size[1]) / 2.0;
            l.mid[0] + r > lo.x && l.mid[0] - r < hi.x && l.mid[1] + r > lo.y && l.mid[1] - r < hi.y
        };
        self.decals.iter().filter(|d| seen(&d.0)).for_each(|(l, p)| lay(s.items[1], l, &self.pics[*p]));
        self.marks.iter().enumerate().filter(|(k, d)| first + (*k as u64) < most && seen(&d.0)).for_each(|(_, (l, p))| lay(s.items[1], l, &self.bits[*p]));
        // the ground covers all that was there, so a strip needs nothing cleared
        s.full.set_clear_mode(if part.is_some() { ClearMode::NEVER } else { ClearMode::ONCE });
        s.full.set_update_mode(UpdateMode::ONCE);
        if let (Some(l), true) = (&mut s.less, part.is_none_or(|p| p.0 == STRIPS - 1)) { l.set_update_mode(UpdateMode::ONCE); }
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
        for s in self.near.iter().chain(&self.spare) {
            ground.set_shader_parameter(&format!("near{}", s.name + 1), &s.full.get_texture().to_variant());
            ground.set_shader_parameter(&format!("less{}", s.name + 1), &s.less.as_ref().and_then(|l| l.get_texture()).to_variant());
        }
    }

    /// Follows the camera and lays new marks, of which it keeps so many.
    pub fn follow(&mut self, at: DVec2, new: Vec<(usize, Laid)>, most: usize, ground: &mut Gd<ShaderMaterial>) {
        let mut near = std::mem::take(&mut self.near);
        self.marks.extend(new.iter().map(|(p, l)| (*l, *p)));
        self.laid += new.len() as u64;
        if let Some(j) = &mut self.job { j.later.extend(new.iter().map(|(p, l)| (*l, *p))); }
        while self.marks.len() > most { self.marks.pop_front(); }
        let mut busy = false; // the other sheet can wait for the next picture
        for (k, s) in near.iter_mut().enumerate() {
            let side = CLOSE[k].0.min(self.world);
            let from = (at - side / 2.0).clamp(DVec2::ZERO, DVec2::splat(self.world - side));
            let off = (from - DVec2::new(s.at[0], s.at[1])).abs().max_element();
            // at once only where there is nothing to see until then: at first, and after a jump to another place
            let now = !s.done || off > side * 0.3;
            if now && self.job.as_ref().is_some_and(|j| j.stands_for == k) { self.job = None; }
            if !now && off > side * 0.12 && self.job.is_none() {
                self.job = Some(Job { stands_for: k, from, side, strip: 0, before: self.laid, later: vec![] });
            }
            if !busy && now {
                self.fill(s, from, side, None);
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
        self.work(ground);
    }

    /// The next strip of what is being painted anew. The last one puts it in its place, with the marks laid since it began.
    fn work(&mut self, ground: &mut Gd<ShaderMaterial>) {
        if self.job.is_none() { return; }
        let (Some(mut j), Some(mut s)) = (self.job.take(), self.spare.take()) else { return };
        self.fill(&mut s, j.from, j.side, Some((j.strip, j.before)));
        j.strip += 1;
        if j.strip < STRIPS {
            (self.job, self.spare) = (Some(j), Some(s));
            return;
        }
        j.later.iter().for_each(|(l, p)| lay(s.items[2], l, &self.bits[*p]));
        // giving the ground other pictures would hold it up for longer than painting them, so it has all three from the start
        ground.set_shader_parameter(&format!("which{}", j.stands_for + 1), &(s.name as i64).to_variant());
        self.spare = Some(std::mem::replace(&mut self.near[j.stands_for], s));
        ground.set_shader_parameter(&format!("at{}", j.stands_for + 1), &Vector4::new(j.from.x as f32, j.from.y as f32, j.side as f32, 1.0).to_variant());
    }
}

impl Drop for Paint {
    fn drop(&mut self) {
        for s in self.near.iter().chain(&self.whole).chain(&self.spare) {
            s.items.iter().chain(&s.shrinks).for_each(|i| RenderingServer::singleton().free_rid(*i));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_cover_a_sheet_with_no_gap_and_end_on_whole_pixels() {
        let (px, side) = (4096, 220.0);
        assert_eq!((strip(0, px, side).0, strip(STRIPS - 1, px, side).1), (0.0, side));
        for k in 0..STRIPS {
            let (a, b) = strip(k, px, side);
            assert!(b > a);
            if k > 0 { assert_eq!(strip(k - 1, px, side).1, a); }
            let at = b / side * px as f64;
            assert!((at - at.round()).abs() < 1e-6, "{at}");
        }
    }
}
