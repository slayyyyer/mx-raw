//! What moves past quickly is smeared a little, as a camera's shutter does it. You and your bike stay sharp.
use glam::{DMat3, DMat4, DQuat, DVec3};

/// From where something is before the camera now to where it was before it so many seconds ago, given where the camera was a picture
/// ago and which way it looked.
pub fn before(now: (DVec3, DMat3), last: (DVec3, DMat3), dt: f64, open: f64) -> DMat4 {
    let went = now.0 - last.0;
    if dt <= 0.0 || went.length() > 30.0 { return DMat4::IDENTITY; }
    let share = open / dt;
    // every bump turns the camera, and that should not smear all there is
    let turn = DQuat::from_mat3(&now.1).slerp(DQuat::from_mat3(&last.1), (share * 0.35).min(3.0));
    DMat4::from_rotation_translation(turn, now.0 - went * share).inverse() * DMat4::from_cols(now.1.x_axis.extend(0.0), now.1.y_axis.extend(0.0), now.1.z_axis.extend(0.0), now.0.extend(1.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_goes_by_speed_and_not_by_pictures_a_second() {
        let here = DMat3::IDENTITY;
        // straight ahead at fifty feet a second
        let far = |rate: f64| before((DVec3::NEG_Z * 50.0 / rate, here), (DVec3::ZERO, here), 1.0 / rate, 0.01).transform_point3(DVec3::NEG_Z * 20.0);
        for rate in [40.0, 160.0] { assert!(far(rate).distance(DVec3::NEG_Z * 20.5) < 1e-6, "{}", far(rate)); }
    }

    #[test]
    fn turning_smears_less_than_going() {
        let turned = DMat3::from_rotation_y(0.02);
        let p = before((DVec3::ZERO, turned), (DVec3::ZERO, DMat3::IDENTITY), 0.01, 0.01).transform_point3(DVec3::NEG_Z);
        let angle = p.angle_between(DVec3::NEG_Z);
        assert!(angle > 0.003 && angle < 0.012, "{angle}");
    }

    #[test]
    fn nothing_is_smeared_when_the_camera_stands_or_jumps() {
        let a = (DVec3::ONE, DMat3::from_rotation_y(1.0));
        assert!(before(a, a, 0.01, 0.01).abs_diff_eq(DMat4::IDENTITY, 1e-9));
        assert!(before(a, (DVec3::ONE * 400.0, a.1), 0.01, 0.01).abs_diff_eq(DMat4::IDENTITY, 1e-9), "back at the start");
        assert!(before(a, (DVec3::ZERO, a.1), 0.0, 0.01).abs_diff_eq(DMat4::IDENTITY, 1e-9), "no time went by");
    }
}
