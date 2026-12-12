//! Stereo buffer in 16 bit scale and the plugin's buffer operations (SampleBuffer, helpers).

use super::effects::{Compressor, RadioEffect};
use super::filter::Filter;
use crate::plugin::types::StereoMode;

#[inline]
pub fn saturate(v: f32) -> f32 {
    if v.is_nan() { 0.0 } else { v.clamp(-32768.0, 32767.0) }
}

#[derive(Debug, Clone, Default)]
pub struct StereoBuf {
    pub l: Vec<f32>,
    pub r: Vec<f32>,
}

impl StereoBuf {
    #[must_use]
    pub fn new(n: usize) -> Self {
        Self {
            l: vec![0.0; n],
            r: vec![0.0; n],
        }
    }

    pub fn len(&self) -> usize {
        self.l.len()
    }

    pub fn is_empty(&self) -> bool {
        self.l.is_empty()
    }

    /// Fills both channels from a mono frame in -1..1.
    pub fn set_mono(&mut self, mono: &[f32]) {
        self.l.clear();
        self.r.clear();
        for s in mono {
            let v = saturate(s * 32767.0);
            self.l.push(v);
            self.r.push(v);
        }
    }

    pub fn copy_from(&mut self, other: &Self) {
        self.l.clear();
        self.l.extend_from_slice(&other.l);
        self.r.clear();
        self.r.extend_from_slice(&other.r);
    }

    pub fn set_null(&mut self) {
        self.l.fill(0.0);
        self.r.fill(0.0);
    }

    pub fn apply_gain(&mut self, g: f32) {
        for s in self.l.iter_mut().chain(self.r.iter_mut()) {
            *s = saturate(*s * g);
        }
    }

    pub fn apply_stereo_gain(&mut self, gl: f32, gr: f32) {
        for s in &mut self.l {
            *s = saturate(*s * gl);
        }
        for s in &mut self.r {
            *s = saturate(*s * gr);
        }
    }

    /// dst += self, saturating (SampleBuffer::mixIntoAdditive).
    pub fn mix_into(&self, dst: &mut Self) {
        for (d, s) in dst.l.iter_mut().zip(&self.l) {
            *d = saturate(*d + s);
        }
        for (d, s) in dst.r.iter_mut().zip(&self.r) {
            *d = saturate(*d + s);
        }
    }

    pub fn has_sound(&self) -> bool {
        self.l.iter().chain(self.r.iter()).any(|s| *s != 0.0)
    }
}

/// helpers::processFilterStereo: filters both channels in float, applies the gain on the way back.
pub fn process_filter_stereo(buf: &mut StereoBuf, gain: f32, filter: &mut Filter, copy_back: bool) {
    const SHRT_MAX: f32 = 32767.0;
    let mut l: Vec<f32> = buf.l.iter().map(|s| s / SHRT_MAX).collect();
    let mut r: Vec<f32> = buf.r.iter().map(|s| s / SHRT_MAX).collect();
    filter.process(0, &mut l);
    filter.process(1, &mut r);
    if !copy_back {
        return;
    }
    let back = |v: f32| -> f32 {
        let s = v * gain;
        if s > 1.0 {
            SHRT_MAX
        } else if s < -1.0 {
            -32768.0
        } else if s.is_nan() {
            0.0
        } else {
            s * (SHRT_MAX - 1.0)
        }
    };
    for (d, v) in buf.l.iter_mut().zip(l) {
        *d = back(v);
    }
    for (d, v) in buf.r.iter_mut().zip(r) {
        *d = back(v);
    }
}

/// processRadioEffect: downmix to mono, run the radio effect, write back per stereo mode.
pub fn process_radio_effect(buf: &mut StereoBuf, mut gain: f32, effect: &mut dyn RadioEffect, stereo: StereoMode) {
    if stereo != StereoMode::Stereo {
        gain *= 1.5;
    }
    let k = 0.5 * gain * (1.0 / 32766.0);
    let mut mono: Vec<f32> = buf.l.iter().zip(&buf.r).map(|(l, r)| (l + r) * k).collect();
    effect.process(&mut mono);
    for (i, s) in mono.iter().enumerate() {
        let v = saturate(s.clamp(-1.0, 1.0) * 32766.0);
        match stereo {
            StereoMode::Stereo => {
                buf.l[i] = v;
                buf.r[i] = v;
            }
            StereoMode::LeftOnly => {
                buf.l[i] = v;
                buf.r[i] = 0.0;
            }
            StereoMode::RightOnly => {
                buf.l[i] = 0.0;
                buf.r[i] = v;
            }
        }
    }
}

/// processCompressor
pub fn process_compressor(comp: &mut Compressor, buf: &mut StereoBuf) {
    for (l, r) in buf.l.iter_mut().zip(buf.r.iter_mut()) {
        let mut a = f64::from(*l);
        let mut b = f64::from(*r);
        comp.process(&mut a, &mut b);
        *l = saturate(a as f32);
        *r = saturate(b as f32);
    }
}
