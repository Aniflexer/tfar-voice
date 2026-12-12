//! Positional gains: TFAR's two helpers::applyILD variants and its distance curves.
//!
//! The TeamSpeak plugin called X3DAudioCalculate for direct speech with a custom 25 point distance
//! curve and a voice cone. This evaluates the same curve and cone and pans with equal power between
//! the two ears, which is what X3DAudio does for a mono source on a stereo output.

use crate::plugin::types::{V3, Vec3Ext};

pub const CANT_SPEAK_DISTANCE: f32 = 5.0;

/// helpers::volumeAttenuation ("Unreal Engine NaturalSound").
#[must_use]
pub fn volume_attenuation(distance: f32, should_player_hear: bool, max_audible: f32, multiplier: f32) -> f32 {
    if distance <= 1.0 {
        return 1.0;
    }
    let max_distance = if should_player_hear {
        max_audible * multiplier
    } else {
        CANT_SPEAK_DISTANCE
    };
    let gain = 10f32.powf(((distance / (max_distance * 2.0)) * -60.0) / 20.0);
    if gain < 0.001 {
        return 0.0;
    }
    gain.min(1.0)
}

/// helpers::volumeMultiplifier: radio volume 0..10 to gain.
#[must_use]
pub fn volume_multiplier(volume: f32) -> f32 {
    ((volume + 1.0) / 10.0).powi(4)
}

/// helpers::applyILD(samples, direction, viewAngle): the simple level difference used for
/// loudspeakers. Returns (left, right) gains.
#[must_use]
pub fn simple_ild(direction: V3, view_angle: f32) -> (f32, f32) {
    let mut dir = direction[1].atan2(direction[0]) + view_angle;
    while dir > std::f32::consts::PI * 2.0 {
        dir -= std::f32::consts::PI * 2.0;
    }
    let k = 21.5f32.to_radians();
    let c = dir.cos();
    (-k * c + 0.625, k * c + 0.625)
}

/// X3DAudio distance curve points as TFAR built them for a voice volume.
fn curve_points(should_player_hear: bool, voice_volume: i32) -> [(f32, f32); 25] {
    let vv = voice_volume as f32;
    let per_meter = vv / 20.0;
    let att = |m: f32| volume_attenuation(per_meter * m, should_player_hear, vv, 1.0);
    let mut pts = [(0.0f32, 1.0f32); 25];
    for k in 1..=19 {
        pts[k] = (0.05 * k as f32, att(k as f32));
    }
    pts[20] = (1.05, att(20.0));
    pts[21] = (1.10, att(24.0));
    pts[22] = (1.15, att(28.0));
    pts[23] = (1.20, att(32.0));
    pts[24] = (1.25, 0.0);
    pts
}

fn eval_curve(points: &[(f32, f32)], x: f32) -> f32 {
    if x <= points[0].0 {
        return points[0].1;
    }
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if x <= b.0 {
            let t = (x - a.0) / (b.0 - a.0);
            return a.1 + (b.1 - a.1) * t;
        }
    }
    points[points.len() - 1].1
}

/// X3DAudio cone: inner angle 90 deg (volume 1.8), outer 135 deg (volume 1.0).
fn cone(front: V3, to_listener: V3) -> f32 {
    let (inner, outer) = (90f32.to_radians() / 2.0, 135f32.to_radians() / 2.0);
    let (iv, ov) = (1.8f32, 1.0f32);
    let (Some(f), Some(t)) = (front.normalized_opt(), to_listener.normalized_opt()) else {
        return ov;
    };
    let angle = f.dot(t).clamp(-1.0, 1.0).acos();
    if angle <= inner {
        iv
    } else if angle >= outer {
        ov
    } else {
        iv + (ov - iv) * (angle - inner) / (outer - inner)
    }
}

/// helpers::applyILD for direct speech. Arma vectors (x east, y north, z up). Returns (left, right).
#[must_use]
pub fn direct_speech_gains(
    my_pos: V3,
    my_view: V3,
    emitter_pos: V3,
    emitter_view: V3,
    should_player_hear: bool,
    voice_volume: i32,
    voice_cone: bool,
) -> (f32, f32) {
    let v = emitter_pos.sub(my_pos);
    let distance = v.length();
    let points = curve_points(should_player_hear, voice_volume);
    let scaler = voice_volume.max(1) as f32;
    let mut volume = eval_curve(&points, distance / scaler);
    if voice_cone {
        // The plugin flipped the emitter's horizontal facing and swapped the positions, so the
        // cone compares the speaker's facing with the direction towards us.
        volume *= cone(emitter_view, my_pos.sub(emitter_pos));
    }
    // Lateral position in our frame.
    let front = my_view.normalized_opt().unwrap_or([0.0, 1.0, 0.0]);
    let mut right = front.cross([0.0, 0.0, 1.0]);
    if right.length_sqr() <= 1e-8 {
        right = [1.0, 0.0, 0.0];
    }
    let right = right.normalized_opt().unwrap_or([1.0, 0.0, 0.0]);
    let up = right.cross(front);
    let x = v.dot(right);
    let horiz_front = v.dot(front);
    let _ = up;
    let horizontal = (x * x + horiz_front * horiz_front).sqrt();
    let pan = if horizontal > 1e-6 { x / horizontal } else { 0.0 };
    let angle = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
    let (l, r) = (volume * angle.cos(), volume * angle.sin());
    if l.is_finite() && r.is_finite() {
        (l, r)
    } else {
        let g = volume_attenuation(distance, should_player_hear, voice_volume as f32, 1.0);
        (g, g)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn east_is_right_when_facing_north() {
        let (l, r) = direct_speech_gains([0.0; 3], [0.0, 1.0, 0.0], [5.0, 0.0, 0.0], [-1.0, 0.0, 0.0], true, 20, true);
        assert!(r > l * 10.0, "{l} {r}");
    }

    #[test]
    fn far_is_silent() {
        let (l, r) = direct_speech_gains([0.0; 3], [0.0, 1.0, 0.0], [0.0, 100.0, 0.0], [0.0, -1.0, 0.0], true, 20, true);
        assert!(l == 0.0 && r == 0.0);
    }
}
