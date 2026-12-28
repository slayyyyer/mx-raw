//! The menu and the display over a ride: Rutline's own, laid out by egui and painted by Godot's 2D drawing.
use std::collections::HashMap;
use std::time::Instant;

use egui::epaint::{ImageDelta, Primitive};
use egui::{pos2, vec2, Context, CursorIcon, Event, Modifiers, MouseWheelUnit, OutputCommand, PointerButton, RawInput, Rect, TextureId, ViewportId};
use godot::classes::canvas_item_material::BlendMode;
use godot::classes::display_server::CursorShape;
use godot::classes::image::Format;
use godot::classes::rendering_server::CanvasItemTextureFilter as Filter;
use godot::classes::{CanvasItemMaterial, DisplayServer, ImageTexture, InputEvent, InputEventKey, InputEventMouse, InputEventMouseButton, RenderingServer};
use godot::global::MouseButton;
use godot::prelude::*;
use rutline::ui;

use crate::keys::meant;
use crate::make::image;

/// A picture egui draws with, of which it changes parts as it needs new letters.
struct Sheet {
    size: [usize; 2],
    px: Vec<u8>,
    shown: Gd<ImageTexture>,
}

/// Lays a part of a picture into it.
fn lay(px: &mut [u8], wide: usize, part: &[u8], size: [usize; 2], at: [usize; 2]) {
    for (y, row) in part.chunks_exact(size[0] * 4).enumerate() {
        let from = ((at[1] + y) * wide + at[0]) * 4;
        px[from..from + row.len()].copy_from_slice(row);
    }
}

/// Pixels a point, as Windows has it set.
pub fn dots() -> f32 {
    (DisplayServer::singleton().screen_get_dpi() as f32 / 96.0).clamp(1.0, 4.0)
}

pub struct Over {
    ctx: Context,
    events: Vec<Event>,
    mods: Modifiers,
    canvas: Rid,
    items: Vec<Rid>,
    how: Gd<CanvasItemMaterial>,
    sheets: HashMap<TextureId, Sheet>,
    dots: f32,
    cursor: CursorIcon,
    since: Instant,
}

impl Over {
    pub fn new(canvas: Rid) -> Over {
        let ctx = Context::default();
        ui::dress(&ctx);
        let mut how = CanvasItemMaterial::new_gd();
        how.set_blend_mode(BlendMode::PREMULT_ALPHA);
        Over { ctx, events: vec![], mods: Modifiers::default(), canvas, items: vec![], how, sheets: HashMap::new(), dots: dots(), cursor: CursorIcon::Default, since: Instant::now() }
    }

    /// Takes on what the mouse or a key did.
    pub fn hear(&mut self, e: &Gd<InputEvent>) {
        if let Ok(k) = e.clone().try_cast::<InputEventKey>() {
            self.mods = Modifiers { alt: k.is_alt_pressed(), ctrl: k.is_ctrl_pressed(), shift: k.is_shift_pressed(), mac_cmd: false, command: k.is_ctrl_pressed() };
            let (on, key) = (k.is_pressed(), meant(k.get_keycode(), k.get_physical_keycode()));
            if on && self.mods.command {
                match key {
                    Some(egui::Key::C) => return self.events.push(Event::Copy),
                    Some(egui::Key::X) => return self.events.push(Event::Cut),
                    Some(egui::Key::V) => return self.events.push(Event::Paste(DisplayServer::singleton().clipboard_get().to_string())),
                    _ => {}
                }
            }
            if let Some(key) = key {
                self.events.push(Event::Key { key, physical_key: None, pressed: on, repeat: k.is_echo(), modifiers: self.mods });
            }
            if let Some(c) = char::from_u32(k.get_unicode()).filter(|c| on && !c.is_control() && !self.mods.command) {
                self.events.push(Event::Text(c.to_string()));
            }
        } else if let Ok(m) = e.clone().try_cast::<InputEventMouse>() {
            let p = m.get_position() / self.ctx.pixels_per_point();
            let pos = pos2(p.x, p.y);
            let Ok(b) = m.try_cast::<InputEventMouseButton>() else { return self.events.push(Event::PointerMoved(pos)) };
            let pressed = b.is_pressed();
            let button = match b.get_button_index() {
                MouseButton::LEFT => PointerButton::Primary,
                MouseButton::RIGHT => PointerButton::Secondary,
                MouseButton::MIDDLE => PointerButton::Middle,
                way @ (MouseButton::WHEEL_UP | MouseButton::WHEEL_DOWN) => {
                    let by = if way == MouseButton::WHEEL_UP { 1.0 } else { -1.0 };
                    if pressed { self.events.push(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, by), modifiers: self.mods }); }
                    return;
                }
                _ => return,
            };
            self.events.push(Event::PointerButton { pos, button, pressed, modifiers: self.mods });
        }
    }

    /// What was pressed on a gamepad, as keys.
    pub fn press(&mut self, key: egui::Key) {
        self.events.extend([true, false].map(|pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: Modifiers::default() }));
    }

    /// Forgets what was done while nothing here wanted to know.
    pub fn deaf(&mut self) {
        self.events.clear();
    }

    pub fn show(&self, on: bool) {
        self.items.iter().for_each(|i| RenderingServer::singleton().canvas_item_set_visible(*i, on));
    }

    pub fn draw(&mut self, size: Vector2, f: impl FnMut(&Context)) {
        let k = self.ctx.zoom_factor() * self.dots;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(size.x, size.y) / k)), time: Some(self.since.elapsed().as_secs_f64()),
            events: std::mem::take(&mut self.events), modifiers: self.mods, max_texture_side: Some(8192), focused: true, ..Default::default()
        };
        input.viewports.entry(ViewportId::ROOT).or_default().native_pixels_per_point = Some(self.dots);
        let out = self.ctx.run(input, f);
        let mut screen = DisplayServer::singleton();
        for c in &out.platform_output.commands {
            if let OutputCommand::CopyText(t) = c { screen.clipboard_set(t); }
        }
        if out.platform_output.cursor_icon != self.cursor {
            self.cursor = out.platform_output.cursor_icon;
            screen.cursor_set_shape(match self.cursor {
                CursorIcon::PointingHand => CursorShape::POINTING_HAND,
                CursorIcon::Text => CursorShape::IBEAM,
                CursorIcon::ResizeHorizontal => CursorShape::HSIZE,
                _ => CursorShape::ARROW,
            });
        }
        out.textures_delta.set.iter().for_each(|(id, d)| self.take(*id, d));
        let k = out.pixels_per_point;
        let shapes = self.ctx.tessellate(out.shapes, k);
        let mut rs = RenderingServer::singleton();
        while self.items.len() < shapes.len() {
            let i = rs.canvas_item_create();
            rs.canvas_item_set_parent(i, self.canvas);
            rs.canvas_item_set_draw_index(i, self.items.len() as i32);
            rs.canvas_item_set_default_texture_filter(i, Filter::LINEAR);
            rs.canvas_item_set_material(i, self.how.get_rid());
            rs.canvas_item_set_clip(i, true);
            self.items.push(i);
        }
        for (n, i) in self.items.iter().enumerate() {
            rs.canvas_item_clear(*i);
            let Some(s) = shapes.get(n) else { continue };
            let Primitive::Mesh(m) = &s.primitive else { continue };
            let Some(sheet) = self.sheets.get(&m.texture_id).filter(|_| !m.indices.is_empty()) else { continue };
            let (lo, size) = (s.clip_rect.min * k, s.clip_rect.size() * k);
            rs.canvas_item_set_custom_rect_ex(*i, true).rect(Rect2::new(Vector2::new(lo.x, lo.y), Vector2::new(size.x.max(0.0), size.y.max(0.0)))).done();
            let index: PackedInt32Array = m.indices.iter().map(|v| *v as i32).collect();
            let at: PackedVector2Array = m.vertices.iter().map(|v| Vector2::new(v.pos.x * k, v.pos.y * k)).collect();
            let uv: PackedVector2Array = m.vertices.iter().map(|v| Vector2::new(v.uv.x, v.uv.y)).collect();
            let tint: PackedColorArray = m.vertices.iter().map(|v| { let [r, g, b, a] = v.color.to_array().map(|c| c as f32 / 255.0); Color::from_rgba(r, g, b, a) }).collect();
            rs.canvas_item_add_triangle_array_ex(*i, &index, &at, &tint).uvs(&uv).texture(sheet.shown.get_rid()).done();
        }
        for id in &out.textures_delta.free { self.sheets.remove(id); }
    }

    fn take(&mut self, id: TextureId, d: &ImageDelta) {
        let (size, px): (_, Vec<u8>) = match &d.image {
            egui::ImageData::Color(c) => (c.size, c.pixels.iter().flat_map(|p| p.to_array()).collect()),
            egui::ImageData::Font(f) => (f.size, f.srgba_pixels(None).flat_map(|p| p.to_array()).collect()),
        };
        let show = |size: [usize; 2], px: &[u8]| image(size[0], size[1], Format::RGBA8, false, px);
        match (d.pos, self.sheets.get_mut(&id)) {
            (Some(at), Some(s)) => {
                lay(&mut s.px, s.size[0], &px, size, at);
                s.shown.update(&show(s.size, &s.px));
            }
            _ => {
                let shown = ImageTexture::create_from_image(&show(size, &px)).expect("a texture");
                self.sheets.insert(id, Sheet { size, px, shown });
            }
        }
    }
}

impl Drop for Over {
    fn drop(&mut self) {
        self.items.iter().for_each(|i| RenderingServer::singleton().free_rid(*i));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_part_is_laid_where_it_belongs() {
        let mut px = vec![0u8; 4 * 3 * 4];
        super::lay(&mut px, 4, &[1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4], [2, 2], [1, 1]);
        let row = |y: usize| (0..4).map(|x| px[(y * 4 + x) * 4]).collect::<Vec<_>>();
        assert_eq!((row(0), row(1), row(2)), (vec![0; 4], vec![0, 1, 2, 0], vec![0, 3, 4, 0]));
    }
}
