//! How finely the picture is drawn, as the Graphics page has it. All of it can change in the middle of a ride.
use godot::classes::directional_light_3d::ShadowMode;
use godot::classes::light_3d::Param;
use godot::classes::rendering_server::ShadowQuality;
use godot::classes::viewport::{Msaa, Scaling3DMode, ScreenSpaceAa};
use godot::classes::{DirectionalLight3D, Node3D, RenderingServer, WorldEnvironment};
use godot::prelude::*;
use mx_raw::config::Config;

use crate::scene::left_out;

/// How large the map of the shadows is, how far away they still fall in feet, where each of its parts ends, and how soft
/// their edges are. Close to the bike all of them are about as fine for their size.
fn shadows(level: &str) -> Option<(i32, f32, &'static [f32], ShadowQuality)> {
    match level {
        "Off" => None,
        "Low" => Some((2048, 150.0, &[0.2], ShadowQuality::HARD)),
        "Medium" => Some((2048, 300.0, &[0.08, 0.25, 0.55], ShadowQuality::SOFT_LOW)),
        _ => Some((4096, 500.0, &[0.05, 0.15, 0.4], ShadowQuality::SOFT_MEDIUM)),
    }
}

/// Has the window and the light drawn that way. `c` is the settings with what their preset stands for.
pub fn draw(node: &Gd<Node3D>, c: &Config, without: &str) {
    let (mut view, mut rs) = (node.get_viewport().unwrap(), RenderingServer::singleton());
    let scale = scale(c);
    view.set_scaling_3d_mode(if scale < 1.0 { Scaling3DMode::FSR } else { Scaling3DMode::BILINEAR });
    view.set_scaling_3d_scale(scale);
    let (many, after) = match c.text("antialiasing") {
        "Off" => (Msaa::DISABLED, ScreenSpaceAa::DISABLED),
        "Low" => (Msaa::DISABLED, ScreenSpaceAa::FXAA),
        "Medium" => (Msaa::DISABLED, ScreenSpaceAa::SMAA),
        _ => (Msaa::MSAA_2X, ScreenSpaceAa::SMAA),
    };
    view.set_msaa_3d(if left_out(without, "msaa") { Msaa::DISABLED } else { many });
    view.set_screen_space_aa(after);
    let mut sun = node.get_node_as::<DirectionalLight3D>("Sun");
    let shade = shadows(c.text("shadows")).filter(|_| !left_out(without, "shadow"));
    sun.set_shadow(shade.is_some());
    if let Some((side, far, parts, soft)) = shade {
        rs.directional_shadow_atlas_set_size(side, true);
        rs.directional_soft_shadow_filter_set_quality(soft);
        sun.set_shadow_mode(if parts.len() == 1 { ShadowMode::PARALLEL_2_SPLITS } else { ShadowMode::PARALLEL_4_SPLITS });
        sun.set_param(Param::SHADOW_MAX_DISTANCE, far);
        for (k, p) in [Param::SHADOW_SPLIT_1_OFFSET, Param::SHADOW_SPLIT_2_OFFSET, Param::SHADOW_SPLIT_3_OFFSET].into_iter().zip(parts) { sun.set_param(k, *p); }
    }
    let mut air = node.get_node_as::<WorldEnvironment>("Air").get_environment().unwrap();
    air.set_ssao_enabled(c.on("soft_shade") && !left_out(without, "ssao"));
    air.set_glow_enabled(c.on("glow") && !left_out(without, "glow"));
}

/// How many pixels are drawn along a side for each of the window's.
pub fn scale(c: &Config) -> f32 {
    (c.num("render_scale") as f32 / 100.0).clamp(0.5, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_shadows_reach_farther_and_never_get_coarser() {
        let all: Vec<_> = ["Low", "Medium", "High"].iter().map(|l| shadows(l).unwrap()).collect();
        assert!(shadows("Off").is_none());
        for w in all.windows(2) { assert!(w[0].1 < w[1].1 && w[0].0 <= w[1].0); }
        for (side, far, parts, _) in &all {
            // two parts lie one above the other, four in a square: feet a dot of the nearest one covers
            let dot = far * parts[0] * 2.0 / (*side as f32 / 2.0);
            assert!(dot < 0.07, "{dot} feet");
            assert!(parts.windows(2).all(|p| p[0] < p[1]));
        }
    }

    #[test]
    fn a_strange_value_still_draws() {
        let c = Config::parse(b"graphics=Custom\nrender_scale=0\nshadows=what\n");
        assert_eq!(scale(&c), 0.5);
        assert!(shadows(c.text("shadows")).is_some());
    }
}
