//! Local sounds (PlaybackHandler): radio clicks and the plugin's on/off sounds, embedded.

use std::sync::{Arc, LazyLock};

use super::state::State;
use super::types::{StereoMode, V3, Vec3Ext};
use crate::dsp::SAMPLE_RATE;
use crate::dsp::buffer::{StereoBuf, process_filter_stereo};
use crate::dsp::filter::{Design, Filter};
use crate::dsp::spatial::{simple_ild, volume_attenuation};

pub const SPEAKER_GAIN: f32 = 4.0;
pub const CANT_SPEAK_GAIN: f32 = 14.0;

macro_rules! sound {
    ($name:literal) => {
        ($name, include_bytes!(concat!("../../sounds/", $name, ".wav")) as &[u8])
    };
}

const FILES: &[(&str, &[u8])] = &[
    sound!("on"),
    sound!("off"),
    sound!("sw/local_start"),
    sound!("sw/local_end"),
    sound!("sw/remote_start"),
    sound!("sw/remote_end"),
    sound!("lr/local_start"),
    sound!("lr/local_end"),
    sound!("lr/remote_start"),
    sound!("lr/remote_end"),
    sound!("ab/local_start"),
    sound!("ab/local_end"),
    sound!("ab/remote_start"),
    sound!("ab/remote_end"),
    sound!("dd/local_start"),
    sound!("dd/local_end"),
    sound!("dd/remote_start"),
    sound!("dd/remote_end"),
];

/// Decodes a 16 bit PCM WAV into 16 bit scale stereo at 48 kHz.
fn decode(bytes: &[u8]) -> Option<StereoBuf> {
    if bytes.len() < 12 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return None;
    }
    let mut pos = 12;
    let (mut channels, mut rate, mut bits) = (0u16, 0u32, 0u16);
    while pos + 8 <= bytes.len() {
        let id = &bytes[pos..pos + 4];
        let len = u32::from_le_bytes(bytes[pos + 4..pos + 8].try_into().ok()?) as usize;
        let body = bytes.get(pos + 8..(pos + 8 + len).min(bytes.len()))?;
        if id == b"fmt " && body.len() >= 16 {
            channels = u16::from_le_bytes([body[2], body[3]]);
            rate = u32::from_le_bytes(body[4..8].try_into().ok()?);
            bits = u16::from_le_bytes([body[14], body[15]]);
        } else if id == b"data" {
            if bits != 16 || channels == 0 {
                return None;
            }
            let ch = usize::from(channels);
            let frames = body.len() / 2 / ch;
            let mut out = StereoBuf::new(0);
            for f in 0..frames {
                let s = |c: usize| -> f32 {
                    let i = (f * ch + c) * 2;
                    f32::from(i16::from_le_bytes([body[i], body[i + 1]]))
                };
                out.l.push(s(0));
                out.r.push(if ch > 1 { s(1) } else { s(0) });
            }
            if rate != 48000 && rate != 0 {
                // Plain linear resampling; the shipped sounds are 48 kHz already.
                let ratio = f64::from(rate) / SAMPLE_RATE;
                let n = (frames as f64 / ratio) as usize;
                let mut r = StereoBuf::new(n);
                for i in 0..n {
                    let src = i as f64 * ratio;
                    let a = src as usize;
                    let t = (src - a as f64) as f32;
                    let b = (a + 1).min(frames - 1);
                    r.l[i] = out.l[a] + (out.l[b] - out.l[a]) * t;
                    r.r[i] = out.r[a] + (out.r[b] - out.r[a]) * t;
                }
                return Some(r);
            }
            return Some(out);
        }
        pos += 8 + len + (len & 1);
    }
    None
}

static SOUNDS: LazyLock<Vec<(&'static str, Arc<StereoBuf>)>> = LazyLock::new(|| {
    FILES
        .iter()
        .filter_map(|(n, b)| decode(b).map(|s| (*n, Arc::new(s))))
        .collect()
});

fn sound(name: &str) -> Option<Arc<StereoBuf>> {
    SOUNDS.iter().find(|(n, _)| *n == name).map(|(_, s)| s.clone())
}

/// SoundDirectory::getRadioSound / getRemoteRadioSound
#[must_use]
pub fn radio_sound(subtype: super::types::Subtype, start: bool, remote: bool) -> Option<&'static str> {
    use super::types::Subtype;
    let dir = match subtype {
        Subtype::DigitalLr => "lr",
        Subtype::Digital => "sw",
        Subtype::Airborne => "ab",
        _ => return None,
    };
    let name = match (remote, start) {
        (false, true) => "local_start",
        (false, false) => "local_end",
        (true, true) => "remote_start",
        (true, false) => "remote_end",
    };
    FILES
        .iter()
        .map(|(n, _)| *n)
        .find(|n| *n == format!("{dir}/{name}"))
}

#[derive(Debug)]
struct Playing {
    samples: StereoBuf,
    pos: usize,
}

#[derive(Debug, Default)]
pub struct Playbacks {
    playing: Vec<Playing>,
}

impl Playbacks {
    fn push(&mut self, samples: StereoBuf) {
        if !samples.is_empty() {
            self.playing.push(Playing { samples, pos: 0 });
        }
    }

    /// Plays a sound unprocessed (Teamspeak::playWavFile).
    pub fn play(&mut self, name: &str) {
        if let Some(s) = sound(name) {
            self.push((*s).clone());
        }
    }

    /// playWavFile(serverId, file, gain, stereo)
    pub fn play_stereo(&mut self, name: &str, gain: f32, stereo: StereoMode) {
        let Some(s) = sound(name) else { return };
        let mut s = (*s).clone();
        match stereo {
            StereoMode::Stereo => {}
            StereoMode::LeftOnly => s.r.fill(0.0),
            StereoMode::RightOnly => s.l.fill(0.0),
        }
        s.apply_gain(gain);
        self.push(s);
    }

    /// playWavFile(serverId, file, gain, position, onGround, radioVolume, underwater,
    /// vehicleVolumeLoss, vehicleCheck, stereoMode)
    #[allow(clippy::too_many_arguments)]
    pub fn play_positional(
        &mut self,
        st: &State,
        name: &str,
        gain: f32,
        position: V3,
        on_ground: bool,
        radio_volume: i32,
        underwater: bool,
        vehicle_loss: f32,
        vehicle_check: bool,
        stereo: StereoMode,
    ) {
        let Some(s) = sound(name) else { return };
        let mut s = (*s).clone();
        if gain != 1.0 {
            s.apply_gain(gain);
        }
        let Some(me) = st.me() else {
            self.push(s);
            return;
        };
        let speaker_distance = (radio_volume as f32 / 10.0) * st.speaker_distance;
        let distance = position.distance(me.pos());
        if vehicle_loss > 0.01 && !vehicle_check {
            let mut f = Filter::new(
                Design::butterworth_low_pass(2, SAMPLE_RATE, 20000.0 * (1.0 - f64::from(vehicle_loss)) / 4.0),
                2,
            );
            let g = volume_attenuation(distance, true, speaker_distance.round(), 1.0 - vehicle_loss)
                * (1.0 - vehicle_loss).powf(1.2);
            process_filter_stereo(&mut s, g, &mut f, true);
        }
        if on_ground {
            s.apply_gain(volume_attenuation(distance, true, speaker_distance.round(), 1.0));
            let mut f = Filter::new(Design::butterworth_band_pass(1, SAMPLE_RATE, 2000.0, 1000.0), 2);
            process_filter_stereo(&mut s, SPEAKER_GAIN, &mut f, true);
            if underwater {
                let mut f = Filter::new(Design::butterworth_low_pass(4, SAMPLE_RATE, 100.0), 2);
                process_filter_stereo(&mut s, CANT_SPEAK_GAIN * 50.0, &mut f, true);
            }
            if !position.is_null() {
                let rel = me.pos().direction_to(position);
                let (gl, gr) = simple_ild(rel, me.view_dir.to_angle());
                s.apply_stereo_gain(gl, gr);
            }
        } else {
            match stereo {
                StereoMode::Stereo => {}
                StereoMode::LeftOnly => s.r.fill(0.0),
                StereoMode::RightOnly => s.l.fill(0.0),
            }
        }
        self.push(s);
    }

    /// Mixes into an output frame in -1..1.
    pub fn mix(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len();
        self.playing.retain_mut(|p| {
            let end = (p.pos + n).min(p.samples.len());
            for (i, j) in (p.pos..end).enumerate() {
                left[i] += p.samples.l[j] / 32768.0;
                right[i] += p.samples.r[j] / 32768.0;
            }
            p.pos = end;
            p.pos < p.samples.len()
        });
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn sounds_decode() {
        assert_eq!(super::SOUNDS.len(), super::FILES.len());
        assert!(super::SOUNDS.iter().all(|(_, s)| s.len() > 100));
    }
}
