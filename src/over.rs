//! Draws the menu and the display over a picture.
use egui_wgpu::ScreenDescriptor;
use wgpu::*;

use crate::gpu::Renderer;
use crate::ui::NIGHT;

pub struct Over {
    paint: egui_wgpu::Renderer,
}

impl Over {
    pub fn new(r: &Renderer) -> Over {
        Over { paint: egui_wgpu::Renderer::new(&r.gpu.device, r.format, None, 1, false) }
    }

    /// Hands everything to the graphics card, with what has been drawn already. `bare` says that there is nothing under it.
    pub fn draw(&mut self, r: &Renderer, mut e: CommandEncoder, to: &TextureView, size: [u32; 2], ctx: &egui::Context, out: egui::FullOutput, bare: bool) {
        let shapes = ctx.tessellate(out.shapes, out.pixels_per_point);
        let screen = ScreenDescriptor { size_in_pixels: size, pixels_per_point: out.pixels_per_point };
        let (d, q) = (&r.gpu.device, &r.gpu.queue);
        for (id, t) in &out.textures_delta.set {
            self.paint.update_texture(d, q, *id, t);
        }
        let mut first = self.paint.update_buffers(d, q, &mut e, &shapes, &screen);
        {
            let [r, g, b, _] = NIGHT.to_array().map(|c| c as f64 / 255.0);
            let load = if bare { LoadOp::Clear(Color { r, g, b, a: 1.0 }) } else { LoadOp::Load };
            let mut p = e.begin_render_pass(&RenderPassDescriptor {
                color_attachments: &[Some(RenderPassColorAttachment { view: to, resolve_target: None, ops: Operations { load, store: StoreOp::Store } })],
                ..Default::default()
            }).forget_lifetime();
            self.paint.render(&mut p, &shapes, &screen);
        }
        first.push(e.finish());
        q.submit(first);
        for id in &out.textures_delta.free {
            self.paint.free_texture(id);
        }
    }
}
