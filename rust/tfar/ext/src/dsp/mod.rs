//! TFAR's audio processing, ported from the TeamSpeak plugin.
//!
//! Samples are kept as f32 in 16 bit scale (-32768..32767), as the plugin worked on 16 bit
//! samples: every constant (compressor threshold, radio gains) keeps its meaning.

pub mod buffer;
pub mod effects;
pub mod filter;
pub mod spatial;

pub const SAMPLE_RATE: f64 = 48000.0;
