//! Radio effects (RadioEffect.hpp), the chunkware SimpleComp compressor and the interaural time
//! difference that TFAR's Clunk wrapper produced.

use std::time::{Duration, Instant};

use super::SAMPLE_RATE;
use super::filter::{Biquad, Design, Filter};

/// Effect state must not carry over from one transmission into the next. The talk/tangent
/// handlers bump a generation; an object resets itself when the generation changed and it
/// wasn't in use during the last 100 ms.
#[derive(Debug, Clone)]
pub struct ResetTracker {
    generation: u32,
    last_use: Instant,
}

impl Default for ResetTracker {
    fn default() -> Self {
        Self {
            generation: 0,
            last_use: Instant::now(),
        }
    }
}

impl ResetTracker {
    pub fn should_reset(&mut self, current: u32) -> bool {
        let now = Instant::now();
        let reset =
            self.generation != current && now.duration_since(self.last_use) > Duration::from_millis(100);
        self.generation = current;
        self.last_use = now;
        reset
    }
}

// ---- compressor --------------------------------------------------------------------------------

const DC_OFFSET: f64 = 1.0e-25;

#[derive(Debug, Clone)]
struct EnvelopeDetector {
    coef: f64,
}

impl EnvelopeDetector {
    fn new(ms: f64, sample_rate: f64) -> Self {
        Self {
            coef: (-1000.0 / (ms * sample_rate)).exp(),
        }
    }
    fn run(&self, input: f64, state: &mut f64) {
        *state = input + self.coef * (*state - input);
    }
}

/// chunkware_simple::SimpleComp, as TFAR configured it: 48 kHz, threshold 80 dB (16 bit scale),
/// ratio 0.1, attack 1 ms, release 300 ms.
#[derive(Debug, Clone)]
pub struct Compressor {
    att: EnvelopeDetector,
    rel: EnvelopeDetector,
    thresh_db: f64,
    ratio: f64,
    env_db: f64,
}

impl Default for Compressor {
    fn default() -> Self {
        Self {
            att: EnvelopeDetector::new(1.0, SAMPLE_RATE),
            rel: EnvelopeDetector::new(300.0, SAMPLE_RATE),
            thresh_db: 80.0,
            ratio: 0.1,
            env_db: DC_OFFSET,
        }
    }
}

impl Compressor {
    pub fn process(&mut self, in1: &mut f64, in2: &mut f64) {
        let link = in1.abs().max(in2.abs());
        let key = link.abs() + DC_OFFSET;
        let key_db = key.ln() * 8.685_889_638_065_037;
        let mut over_db = (key_db - self.thresh_db).max(0.0);
        over_db += DC_OFFSET;
        if over_db > self.env_db {
            self.att.run(over_db, &mut self.env_db);
        } else {
            self.rel.run(over_db, &mut self.env_db);
        }
        over_db = self.env_db - DC_OFFSET;
        let gr = (over_db * (self.ratio - 1.0) * 0.115_129_254_649_702_28).exp();
        *in1 *= gr;
        *in2 *= gr;
    }
}

// ---- radio effects -----------------------------------------------------------------------------

/// The radio voice is delayed by 50 ms (DELAY_SAMPLES = 48000 / 20).
const DELAY_SAMPLES: usize = 48000 / 20;

pub trait RadioEffect: Send {
    fn process(&mut self, buffer: &mut [f32]);
    fn set_error_level(&mut self, error_level: f32);
    /// Drops the delayed audio of the previous transmission.
    fn reset_if_new_transmission(&mut self, generation: u32);
}

#[derive(Debug, Clone)]
struct DelayLine {
    line: Vec<f32>,
    pos: usize,
    tracker: ResetTracker,
}

impl Default for DelayLine {
    fn default() -> Self {
        Self {
            line: vec![0.0; DELAY_SAMPLES],
            pos: 0,
            tracker: ResetTracker::default(),
        }
    }
}

impl DelayLine {
    fn delay(&mut self, input: f32) -> f32 {
        self.line[self.pos] = input;
        self.pos = (self.pos + 1) % DELAY_SAMPLES;
        self.line[self.pos]
    }
    fn reset_if(&mut self, generation: u32) {
        if self.tracker.should_reset(generation) {
            self.line.fill(0.0);
            self.pos = 0;
        }
    }
}

/// rand() with MSVC's RAND_MAX of 32767.
#[derive(Debug, Clone)]
pub struct Rng(u32);

impl Default for Rng {
    fn default() -> Self {
        let mut seed = [0u8; 4];
        let _ = getrandom::fill(&mut seed);
        Self(u32::from_le_bytes(seed) | 1)
    }
}

impl Rng {
    pub fn next(&mut self) -> i32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x >> 17) as i32 & 0x7fff
    }
}

const RAND_MAX: f32 = 32767.0;

#[derive(Debug, Clone)]
pub struct UnderWaterRadioEffect {
    filter: Filter,
    error_less_than: i32,
    delay: DelayLine,
    rng: Rng,
}

impl Default for UnderWaterRadioEffect {
    fn default() -> Self {
        Self {
            filter: Filter::new(Design::butterworth_band_pass(2, SAMPLE_RATE, 1000.0, 400.0), 1),
            error_less_than: 0,
            delay: DelayLine::default(),
            rng: Rng::default(),
        }
    }
}

impl RadioEffect for UnderWaterRadioEffect {
    fn process(&mut self, buffer: &mut [f32]) {
        for s in buffer.iter_mut() {
            if self.rng.next() < self.error_less_than {
                *s = 0.0;
            }
        }
        self.filter.process(0, buffer);
        for s in buffer.iter_mut() {
            *s *= 30.0;
        }
    }
    fn set_error_level(&mut self, error_level: f32) {
        self.error_less_than = (RAND_MAX * error_level) as i32;
    }
    fn reset_if_new_transmission(&mut self, generation: u32) {
        self.delay.reset_if(generation);
    }
}

/// SimpleRadioEffect with its filters: the SW, LR and airborne radios.
#[derive(Debug, Clone)]
pub struct SimpleRadioEffect {
    error_level: f32,
    phase: f32,
    hp: Filter,
    lp: Filter,
    delay: DelayLine,
}

impl SimpleRadioEffect {
    fn new(hp: (f64, f64), lp: (f64, f64)) -> Self {
        Self {
            error_level: 0.0,
            phase: 0.0,
            hp: Filter::new(Design::single(Biquad::rbj_high_pass(SAMPLE_RATE, hp.0, hp.1)), 1),
            lp: Filter::new(Design::single(Biquad::rbj_low_pass(SAMPLE_RATE, lp.0, lp.1)), 1),
            delay: DelayLine::default(),
        }
    }

    /// PersonalRadioEffect (SW).
    #[must_use]
    pub fn personal() -> Self {
        Self::new((900.0, 0.85), (3000.0, 2.0))
    }

    /// LongRangeRadioEffect (LR, also the vehicle intercom).
    #[must_use]
    pub fn long_range() -> Self {
        Self::new((520.0, 0.97), (1300.0, 1.0))
    }

    /// AirborneRadioEffect.
    #[must_use]
    pub fn airborne() -> Self {
        Self::new((1000.0, 1.0), (4000.0, 1.0))
    }

    fn calc_error_level(error_level: f32) -> f32 {
        const LEVELS: [f32; 13] = [
            0.0, 0.150_000_006, 0.300_000_012, 0.600_000_024, 0.899_999_976, 0.950_000_048,
            0.960_000_038, 0.970_000_029, 0.980_000_019, 0.995_000_005, 0.997_799_993,
            0.998_799_993, 0.99999,
        ];
        let part = ((error_level * 10.0).max(0.0) as usize).clamp(0, LEVELS.len() - 2);
        let from = LEVELS[part];
        let to = LEVELS[part + 1];
        from + (to - from) * (error_level - part as f32 / 10.0)
    }

    fn foldback(input: f32, threshold: f32) -> f32 {
        if threshold < 0.00001 {
            return 0.0;
        }
        if input > threshold || input < -threshold {
            ((input - threshold) % (threshold * 4.0)).abs().sub_abs(threshold * 2.0) - threshold
        } else {
            input
        }
    }

    fn ringmodulation(&mut self, input: f32, mix: f32) -> f32 {
        let multiple = input * (self.phase * std::f32::consts::FRAC_PI_2).sin();
        self.phase += 90.0 / SAMPLE_RATE as f32;
        if self.phase > 1.0 {
            self.phase = 0.0;
        }
        input * (1.0 - mix) + multiple * mix
    }
}

trait SubAbs {
    fn sub_abs(self, other: f32) -> f32;
}

impl SubAbs for f32 {
    /// fabs(self - other)
    fn sub_abs(self, other: f32) -> f32 {
        (self - other).abs()
    }
}

impl RadioEffect for SimpleRadioEffect {
    fn process(&mut self, buffer: &mut [f32]) {
        if buffer.is_empty() {
            return;
        }
        let acc: f64 = buffer.iter().map(|s| f64::from(s.abs())).sum();
        let avg = acc / buffer.len() as f64;
        let x = avg / 0.005;
        let threshold = (0.3 * f64::from(1.0 - self.error_level) * x) as f32;
        for s in buffer.iter_mut() {
            *s = Self::foldback(*s, threshold);
        }
        let mix = self.error_level;
        for i in 0..buffer.len() {
            let delayed = self.delay.delay(buffer[i] * 30.0);
            buffer[i] = self.ringmodulation(delayed, mix);
        }
        self.hp.process(0, buffer);
        self.lp.process(0, buffer);
    }
    fn set_error_level(&mut self, error_level: f32) {
        self.error_level = Self::calc_error_level(error_level);
    }
    fn reset_if_new_transmission(&mut self, generation: u32) {
        self.delay.reset_if(generation);
    }
}

// ---- interaural time difference (TFAR's Clunk wrapper) -----------------------------------------

/// The plugin ran clunk's Hrtf, whose KEMAR filtering is disabled upstream ("TODO: fix HRTF"):
/// what it does is delay the ear facing away from the source by the head's interaural time
/// difference. This reproduces that with a short delay line per ear.
#[derive(Debug, Clone)]
pub struct Itd {
    hist_l: Vec<f32>,
    hist_r: Vec<f32>,
    tracker: ResetTracker,
}

const ITD_BASE: usize = 40;

impl Default for Itd {
    fn default() -> Self {
        Self {
            hist_l: vec![0.0; ITD_BASE],
            hist_r: vec![0.0; ITD_BASE],
            tracker: ResetTracker::default(),
        }
    }
}

impl Itd {
    pub fn reset_if_new_transmission(&mut self, generation: u32) {
        if self.tracker.should_reset(generation) {
            self.hist_l.fill(0.0);
            self.hist_r.fill(0.0);
        }
    }

    /// clunk::Hrtf::idt_iit: the time difference in seconds for a position in the listener's
    /// frame (x right, y forward). Negative: the right ear hears first.
    fn idt(x: f32, y: f32) -> f32 {
        use std::f32::consts::{FRAC_PI_2, PI};
        let head_r = 0.093f32;
        let angle = FRAC_PI_2 - y.atan2(x);
        let mut idt_angle = angle % (2.0 * PI);
        if idt_angle < 0.0 {
            idt_angle += 2.0 * PI;
        }
        if (FRAC_PI_2..PI).contains(&idt_angle) {
            idt_angle = PI - idt_angle;
        } else if (PI..3.0 * FRAC_PI_2).contains(&idt_angle) {
            idt_angle = PI - idt_angle;
        } else if idt_angle >= 3.0 * FRAC_PI_2 {
            idt_angle -= PI * 2.0;
        }
        -head_r * (idt_angle + idt_angle.sin()) / 344.0
    }

    /// Clunk::process(samples, relativeDirection, viewAngle). Reads the left channel (as clunk
    /// did) and writes both ears.
    pub fn process(&mut self, buf: &mut super::buffer::StereoBuf, dir: [f32; 3], view_angle: f32) {
        let (x, y) = (dir[0], dir[1]);
        if x == 0.0 && y == 0.0 && dir[2] == 0.0 {
            return;
        }
        let (sn, cs) = view_angle.sin_cos();
        let x_ = x * cs - y * sn;
        let y_ = x * sn + y * cs;
        let offset = (Self::idt(x_, y_) * SAMPLE_RATE as f32) as i32;
        // The ear on the source's side is advanced by |offset| samples.
        let (adv_l, adv_r) = if offset > 0 {
            (offset as usize, 0)
        } else {
            (0, (-offset) as usize)
        };
        let delay_l = ITD_BASE - adv_l.min(ITD_BASE);
        let delay_r = ITD_BASE - adv_r.min(ITD_BASE);
        let input = buf.l.clone();
        let n = input.len();
        // history (last ITD_BASE samples) + input
        let mut ext = Vec::with_capacity(ITD_BASE + n);
        ext.extend_from_slice(&self.hist_l);
        ext.extend_from_slice(&input);
        for i in 0..n {
            buf.l[i] = ext[ITD_BASE + i - delay_l];
            buf.r[i] = ext[ITD_BASE + i - delay_r];
        }
        let keep = ext.len() - ITD_BASE;
        self.hist_l.copy_from_slice(&ext[keep..]);
        self.hist_r.copy_from_slice(&ext[keep..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_level_table() {
        assert!((SimpleRadioEffect::calc_error_level(0.0)).abs() < 1e-6);
        assert!((SimpleRadioEffect::calc_error_level(0.5) - 0.950_000_048).abs() < 1e-5);
        assert!(SimpleRadioEffect::calc_error_level(1.2) < 1.0);
    }

    #[test]
    fn source_on_the_right_reaches_the_right_ear_first() {
        assert!(Itd::idt(1.0, 0.0) < 0.0);
        assert!(Itd::idt(-1.0, 0.0) > 0.0);
        assert!(Itd::idt(0.0, 1.0).abs() < 1e-6);
    }

    #[test]
    fn radio_effect_is_finite() {
        let mut e = SimpleRadioEffect::personal();
        e.set_error_level(0.3);
        let mut b: Vec<f32> = (0..960).map(|i| 0.2 * (i as f32 * 0.05).sin()).collect();
        for _ in 0..10 {
            e.process(&mut b);
        }
        assert!(b.iter().all(|s| s.is_finite()));
    }

    #[test]
    fn compressor_limits_loud_input() {
        let mut c = Compressor::default();
        let (mut a, mut b) = (0.0, 0.0);
        for _ in 0..48000 {
            a = 30000.0;
            b = 30000.0;
            c.process(&mut a, &mut b);
        }
        assert!(a < 30000.0 && a > 9000.0, "{a}");
        let _ = b;
    }
}
