//! Where a ride is seen from: behind the bike, or the rider's own eyes.
use glam::{DQuat, DVec2, DVec3};

use crate::config::Config;
use crate::dirt::Ground;
use crate::track::Camera;

const SWING: f64 = 0.28; // seconds in which it goes most of the way round after the bike
const SOFT: f64 = 0.06; // and up and down after it
const DOWN: f64 = 0.21; // radians the rider looks down at the track

#[derive(Default)]
pub struct View {
    last: Option<(DVec3, f64)>, // where the bike was, and which way it was seen from
}

impl View {
    /// From behind something that goes so fast, some seconds after the last time.
    pub fn behind(&mut self, at: DVec3, turn: DQuat, go: DVec3, c: &Config, g: &Ground, dt: f64) -> Camera {
        let own = turn * DVec3::NEG_Z;
        // where it goes, or while it hardly moves where it points
        let fast = ((DVec3::new(go.x, 0.0, go.z).length() - 6.0) / 10.0).clamp(0.0, 1.0);
        let ahead = if c.on("rigid_camera") { own } else { own.with_y(0.0).normalize_or_zero().lerp(go.with_y(0.0).normalize_or_zero(), fast) };
        let want = f64::atan2(ahead.x, -ahead.z);
        let (y, yaw) = match self.last {
            Some((was, yaw)) if was.distance(at) < 30.0 => {
                let k = if c.on("rigid_camera") { 1.0 } else { 1.0 - (-dt / SWING).exp() };
                let off = (want - yaw + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
                (at.y + (was.y - at.y) * (-dt / SOFT).exp(), yaw + off * k)
            }
            _ => (at.y, want),
        };
        let at = at.with_y(y);
        self.last = Some((at, yaw));
        let (far, high) = (c.num("third_person_distance").max(1.0), c.num("third_person_height"));
        let mut eye = at + DVec3::new(-yaw.sin() * far, high, yaw.cos() * far);
        eye.y = eye.y.max(g.height(eye.x, eye.z) + 1.5);
        let to = at + DVec3::Y * 2.0 - eye;
        Camera { eye, yaw: yaw.to_degrees(), pitch: f64::atan2(-to.y, far).to_degrees(), roll: 0.0, fov: c.num("fov").clamp(20.0, 160.0) }
    }
}

/// From a rider's eyes on a bike turned so.
pub fn eyes(eye: DVec3, turn: DQuat, c: &Config) -> Camera {
    let ahead = turn * DVec3::NEG_Z;
    let level = DQuat::from_rotation_y(f64::atan2(-ahead.x, -ahead.z));
    let turn = turn.slerp(level, c.num("first_person_gimbal").clamp(0.0, 1.0));
    let down = DOWN + c.num("first_person_angle").to_radians();
    Camera::along(eye + turn * DVec3::Y * c.num("first_person_height"), turn * DQuat::from_rotation_x(-down), c.num("fov").clamp(20.0, 160.0))
}

/// Where the ground is painted finest for a camera: a little ahead of it.
pub fn ahead_of(c: &Camera) -> DVec2 {
    let a = c.axes().0;
    let flat = DVec3::new(a.x, 0.0, a.z).normalize_or_zero() * 60.0;
    DVec2::new(c.eye.x + flat.x, c.eye.z + flat.z)
}

#[cfg(test)]
#[path = "tests/view.rs"]
mod tests;
