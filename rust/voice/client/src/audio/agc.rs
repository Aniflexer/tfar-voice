//! Automatic gain control: brings quiet and loud microphones to a similar speech level.
//!
//! Runs on our own microphone after noise suppression and before encoding. It tracks the level
//! of speech only (not silence or background noise, which it would otherwise turn up), changes
//! the gain slowly so it doesn't pump within a sentence, and never lets a peak clip.

use super::activation::level_db;

/// AGC settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AgcConfig {
    pub enabled: bool,
    /// Speech level to aim for, dBFS (RMS).
    pub target_db: f32,
    /// Most it may boost a quiet microphone, dB.
    pub max_gain_db: f32,
}

impl Default for AgcConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            target_db: -20.0,
            max_gain_db: 15.0,
        }
    }
}

/// Most it turns down a loud microphone, dB (the limiter handles anything sharper).
pub const MIN_GAIN_DB: f32 = -10.0;
/// How fast the gain rises and falls, dB per second: rising slowly keeps it from boosting the
/// noise between words, falling faster stops a loud speaker sooner.
const RISE_DB_PER_SEC: f32 = 8.0;
const FALL_DB_PER_SEC: f32 = 30.0;
/// Time constant of the speech level estimate, ms: long enough to average over syllables.
const LEVEL_TIME_MS: f32 = 400.0;
/// Highest peak after the gain (-1 dBFS).
const PEAK_LIMIT: f32 = 0.89;

#[derive(Debug, Clone)]
pub struct Agc {
    config: AgcConfig,
    /// Smoothed speech level, dBFS; `None` until the first speech frame.
    speech_db: Option<f32>,
    /// Gain the level estimate asks for, dB.
    gain_db: f32,
    /// Linear gain applied at the end of the last frame, to ramp from.
    applied: f32,
}

impl Agc {
    #[must_use]
    pub fn new(config: AgcConfig) -> Self {
        Self {
            config,
            speech_db: None,
            gain_db: 0.0,
            applied: 1.0,
        }
    }

    pub fn set_config(&mut self, config: AgcConfig) {
        self.config = config;
        self.gain_db = self.gain_db.clamp(MIN_GAIN_DB, self.max_gain_db());
    }

    #[must_use]
    pub fn config(&self) -> AgcConfig {
        self.config
    }

    /// The gain being applied, dB (0 while off).
    #[must_use]
    pub fn gain_db(&self) -> f32 {
        if self.config.enabled {
            20.0 * self.applied.log10()
        } else {
            0.0
        }
    }

    fn max_gain_db(&self) -> f32 {
        self.config.max_gain_db.max(0.0)
    }

    /// Applies the gain to one frame in place. `speech`: whether the frame is speech, so its
    /// level should steer the gain; other frames keep the current gain.
    pub fn process(&mut self, frame: &mut [f32], speech: bool, frame_ms: u32) {
        if !self.config.enabled || frame.is_empty() {
            self.applied = 1.0;
            return;
        }
        let ms = frame_ms.max(1) as f32;
        if speech {
            let level = level_db(frame);
            let alpha = 1.0 - (-ms / LEVEL_TIME_MS).exp();
            let estimate = match self.speech_db {
                Some(db) => db + alpha * (level - db),
                None => level,
            };
            self.speech_db = Some(estimate);
            let want = (self.config.target_db - estimate).clamp(MIN_GAIN_DB, self.max_gain_db());
            let step = if want > self.gain_db {
                RISE_DB_PER_SEC * ms / 1000.0
            } else {
                FALL_DB_PER_SEC * ms / 1000.0
            };
            self.gain_db += (want - self.gain_db).clamp(-step, step);
        }
        let peak = frame.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        // The most this frame can take without clipping: applies from the first sample.
        let limit = if peak > 0.0 {
            PEAK_LIMIT / peak
        } else {
            f32::MAX
        };
        let target = 10f32.powf(self.gain_db / 20.0).min(limit);
        // Ramp across the frame from the last gain, so changes don't click.
        let n = frame.len() as f32;
        let from = self.applied;
        for (i, s) in frame.iter_mut().enumerate() {
            let g = (from + (target - from) * (i + 1) as f32 / n).min(limit);
            *s *= g;
        }
        self.applied = target;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: usize = 960;

    fn tone(amplitude: f32) -> Vec<f32> {
        (0..FRAME)
            .map(|i| amplitude * (i as f32 * 0.05).sin())
            .collect()
    }

    /// Level of `amplitude` speech after `frames` frames of it.
    fn settle(agc: &mut Agc, amplitude: f32, frames: usize) -> f32 {
        let mut out = Vec::new();
        for _ in 0..frames {
            out = tone(amplitude);
            agc.process(&mut out, true, 20);
        }
        level_db(&out)
    }

    #[test]
    fn brings_quiet_speech_up_to_the_target() {
        let mut agc = Agc::new(AgcConfig::default());
        // -35 dBFS speech, 15 dB below the target: within the default maximum gain.
        let quiet = 10f32.powf(-32.0 / 20.0);
        assert!((level_db(&tone(quiet)) + 35.0).abs() < 0.5);
        let level = settle(&mut agc, quiet, 250);
        assert!((level + 20.0).abs() < 1.0, "{level}");
    }

    #[test]
    fn brings_loud_speech_down() {
        let mut agc = Agc::new(AgcConfig::default());
        let level = settle(&mut agc, 10f32.powf(-9.0 / 20.0), 100);
        assert!((level + 20.0).abs() < 1.0, "{level}");
    }

    #[test]
    fn boost_is_capped() {
        let mut agc = Agc::new(AgcConfig {
            max_gain_db: 6.0,
            ..AgcConfig::default()
        });
        let quiet = 10f32.powf(-47.0 / 20.0); // -50 dBFS
        let before = level_db(&tone(quiet));
        let after = settle(&mut agc, quiet, 250);
        assert!((after - before - 6.0).abs() < 0.5, "{before} → {after}");
    }

    #[test]
    fn silence_and_noise_do_not_raise_the_gain() {
        let mut agc = Agc::new(AgcConfig::default());
        for _ in 0..250 {
            let mut noise = tone(0.001);
            agc.process(&mut noise, false, 20);
        }
        assert!(agc.gain_db().abs() < 0.01, "{}", agc.gain_db());
    }

    #[test]
    fn rises_slowly() {
        let mut agc = Agc::new(AgcConfig::default());
        // Half a second of quiet speech: no more than 8 dB/s.
        settle(&mut agc, 10f32.powf(-40.0 / 20.0), 25);
        assert!(agc.gain_db() <= 4.0 + 0.1, "{}", agc.gain_db());
        assert!(agc.gain_db() > 3.0, "{}", agc.gain_db());
    }

    #[test]
    fn never_clips() {
        let mut agc = Agc::new(AgcConfig::default());
        settle(&mut agc, 10f32.powf(-40.0 / 20.0), 250);
        // A sudden shout at full scale.
        let mut shout = tone(1.0);
        agc.process(&mut shout, true, 20);
        let peak = shout.iter().fold(0.0f32, |m, s| m.max(s.abs()));
        assert!(peak <= PEAK_LIMIT + 1e-4, "{peak}");
    }

    #[test]
    fn off_leaves_audio_alone() {
        let mut agc = Agc::new(AgcConfig {
            enabled: false,
            ..AgcConfig::default()
        });
        let mut frame = tone(0.01);
        agc.process(&mut frame, true, 20);
        assert_eq!(frame, tone(0.01));
    }
}
