//! 10-band real-time biquad peaking equalizer and interactive curve UI.
use crate::tap::AudioTap;
use rodio::Source;
use serde::{Deserialize, Serialize};
use std::{
    f32::consts::PI,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
    time::Duration,
};

pub const BANDS: [f32; 10] = [
    32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0,
];
pub const BAND_LABELS: [&str; 10] = [
    "32", "64", "125", "250", "500", "1k", "2k", "4k", "8k", "16k",
];

pub const PRESETS: [(&str, [f32; 10]); 8] = [
    ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Acoustic", [5.0, 5.0, 4.0, 1.0, 2.0, 2.0, 4.0, 4.0, 3.0, 2.0]),
    ("Bass Boost", [7.0, 6.0, 4.0, 1.5, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Classical", [4.5, 3.5, 2.5, 1.0, -1.0, -1.0, 0.0, 2.0, 3.5, 4.5]),
    ("Jazz", [4.0, 3.0, 1.5, 2.0, -1.5, -1.5, 0.0, 2.0, 3.5, 4.0]),
    ("Pop", [-1.5, 2.0, 4.5, 5.0, 3.0, -1.0, -1.5, -1.0, 1.5, 2.5]),
    ("Rock", [5.0, 4.0, 2.5, -1.0, -2.0, -1.0, 2.0, 4.0, 5.0, 5.5]),
    ("Vocal Boost", [-2.0, -1.5, 0.0, 2.5, 4.5, 5.0, 4.0, 2.0, 0.5, -1.0]),
];

#[derive(Serialize, Deserialize, Clone)]
pub struct EqPreset {
    pub name: String,
    pub gains: [f32; 10],
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct EqConfig {
    pub enabled: bool,
    pub active_profile: String,
    pub gains: [f32; 10],
    pub custom_presets: Vec<EqPreset>,
}

impl Default for EqConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            active_profile: "Flat".to_string(),
            gains: [0.0; 10],
            custom_presets: Vec::new(),
        }
    }
}

/// Lock-free shared EQ parameters read by the audio thread on every buffer/sample.
pub struct EqShared {
    enabled: AtomicBool,
    gains: [AtomicU32; 10],
}

impl EqShared {
    pub fn new(cfg: &EqConfig) -> Arc<Self> {
        let gains = std::array::from_fn(|i| AtomicU32::new(cfg.gains[i].to_bits()));
        Arc::new(Self {
            enabled: AtomicBool::new(cfg.enabled),
            gains,
        })
    }

    pub fn sync(&self, cfg: &EqConfig) {
        self.enabled.store(cfg.enabled, Ordering::Relaxed);
        for (i, &g) in cfg.gains.iter().enumerate() {
            self.gains[i].store(g.to_bits(), Ordering::Relaxed);
        }
    }

    fn read_enabled(&self) -> bool {
        self.enabled.load(Ordering::Relaxed)
    }

    fn read_gain(&self, band: usize) -> f32 {
        f32::from_bits(self.gains[band].load(Ordering::Relaxed))
    }
}

#[derive(Clone, Copy, Default)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: [f32; 8],
    z2: [f32; 8],
}

impl Biquad {
    fn set_peaking(&mut self, freq: f32, sample_rate: f32, gain_db: f32, q: f32) {
        if gain_db.abs() < 0.05 || freq >= sample_rate * 0.49 {
            self.b0 = 1.0;
            self.b1 = 0.0;
            self.b2 = 0.0;
            self.a1 = 0.0;
            self.a2 = 0.0;
            return;
        }
        let a = 10.0_f32.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * freq / sample_rate;
        let cos_w0 = w0.cos();
        let alpha = w0.sin() / (2.0 * q);

        let b0 = 1.0 + alpha * a;
        let b1 = -2.0 * cos_w0;
        let b2 = 1.0 - alpha * a;
        let a0 = 1.0 + alpha / a;
        let a1 = -2.0 * cos_w0;
        let a2 = 1.0 - alpha / a;

        let inv_a0 = 1.0 / a0;
        self.b0 = b0 * inv_a0;
        self.b1 = b1 * inv_a0;
        self.b2 = b2 * inv_a0;
        self.a1 = a1 * inv_a0;
        self.a2 = a2 * inv_a0;
    }

    #[inline]
    fn process(&mut self, ch: usize, x: f32) -> f32 {
        let c = ch.min(7);
        let y = self.b0 * x + self.z1[c];
        self.z1[c] = self.b1 * x - self.a1 * y + self.z2[c];
        self.z2[c] = self.b2 * x - self.a2 * y;
        y
    }

    fn reset(&mut self) {
        self.z1 = [0.0; 8];
        self.z2 = [0.0; 8];
    }
}

/// Rodio Source wrapper applying the 10-band biquad filter bank and tapping audio for FFT.
pub struct EqualizedSource<S> {
    inner: S,
    shared: Arc<EqShared>,
    tap: Arc<AudioTap>,
    tap_chunk: [f32; 256],
    tap_idx: usize,
    tap_acc: f32,
    filters: [Biquad; 10],
    cached_gains: [f32; 10],
    cached_headroom: f32,
    cached_sr: u32,
    ch_idx: usize,
    sample_counter: usize,
    was_enabled: bool,
}

impl<S: Source<Item = f32>> EqualizedSource<S> {
    pub fn new(inner: S, shared: Arc<EqShared>, tap: Arc<AudioTap>) -> Self {
        let sr = inner.sample_rate().max(8000);
        let mut filters = [Biquad::default(); 10];
        let mut cached_gains = [0.0; 10];
        for i in 0..10 {
            let g = shared.read_gain(i);
            cached_gains[i] = g;
            filters[i].set_peaking(BANDS[i], sr as f32, g, 1.41);
        }
        let max_boost = cached_gains.iter().copied().fold(0.0_f32, f32::max);
        let cached_headroom = if max_boost > 0.5 {
            10.0_f32.powf((-max_boost * 0.45) / 20.0)
        } else {
            1.0
        };
        Self {
            inner,
            was_enabled: shared.read_enabled(),
            shared,
            tap,
            tap_chunk: [0.0; 256],
            tap_idx: 0,
            tap_acc: 0.0,
            filters,
            cached_gains,
            cached_headroom,
            cached_sr: sr,
            ch_idx: 0,
            sample_counter: 0,
        }
    }

    fn refresh_filters(&mut self) {
        let sr = self.inner.sample_rate().max(8000);
        let sr_changed = sr != self.cached_sr;
        if sr_changed {
            self.cached_sr = sr;
        }
        let mut any_changed = false;
        for i in 0..10 {
            let g = self.shared.read_gain(i);
            if sr_changed || (g - self.cached_gains[i]).abs() > 0.01 {
                self.cached_gains[i] = g;
                self.filters[i].set_peaking(BANDS[i], sr as f32, g, 1.41);
                any_changed = true;
            }
        }
        if any_changed {
            let max_boost = self.cached_gains.iter().copied().fold(0.0_f32, f32::max);
            self.cached_headroom = if max_boost > 0.5 {
                10.0_f32.powf((-max_boost * 0.45) / 20.0)
            } else {
                1.0
            };
        }
    }
}

impl<S: Source<Item = f32>> Iterator for EqualizedSource<S> {
    type Item = f32;

    fn next(&mut self) -> Option<f32> {
        let mut sample = self.inner.next()?;
        let channels = self.inner.channels().max(1) as usize;
        let ch = self.ch_idx;
        self.ch_idx = (self.ch_idx + 1) % channels;

        if self.sample_counter == 0 {
            self.refresh_filters();
        }
        self.sample_counter = (self.sample_counter + 1) % 256;

        let enabled = self.shared.read_enabled();
        let out = if !enabled {
            if self.was_enabled {
                for f in &mut self.filters {
                    f.reset();
                }
                self.was_enabled = false;
            }
            sample
        } else {
            self.was_enabled = true;
            sample *= self.cached_headroom;
            for f in &mut self.filters {
                sample = f.process(ch, sample);
            }
            sample.clamp(-1.0, 1.0)
        };

        // Mix all channels down to mono for the visualizer ring buffer in 256-sample chunks
        self.tap_acc += out;
        if ch + 1 == channels {
            self.tap_chunk[self.tap_idx] = self.tap_acc / channels as f32;
            self.tap_acc = 0.0;
            self.tap_idx += 1;
            if self.tap_idx >= 256 {
                self.tap.push_chunk(&self.tap_chunk);
                self.tap_idx = 0;
            }
        }

        Some(out)
    }
}

impl<S: Source<Item = f32>> Source for EqualizedSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }
    fn channels(&self) -> u16 {
        self.inner.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        for f in &mut self.filters {
            f.reset();
        }
        self.ch_idx = 0;
        self.tap_idx = 0;
        self.tap_acc = 0.0;
        self.inner.try_seek(pos)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;

    fn tone(freq: f32) -> Vec<f32> {
        (0..44100).map(|i| (2.0 * PI * freq * i as f32 / 44100.0).sin() * 0.5).collect()
    }

    fn rms(v: &[f32]) -> f32 {
        // Skip the first 0.1 s so filter start-up doesn't skew the measurement.
        let v = &v[4410..];
        (v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32).sqrt()
    }

    fn run(cfg: &EqConfig, input: Vec<f32>) -> Vec<f32> {
        let src = SamplesBuffer::new(1, 44100, input);
        EqualizedSource::new(src, EqShared::new(cfg), AudioTap::new()).collect()
    }

    #[test]
    fn disabled_eq_is_transparent() {
        let input = tone(1000.0);
        let cfg = EqConfig { enabled: false, gains: [6.0; 10], ..EqConfig::default() };
        let out = run(&cfg, input.clone());
        assert!((rms(&out) / rms(&input) - 1.0).abs() < 0.001);
    }

    #[test]
    fn boosting_a_band_raises_that_frequency_more_than_a_distant_one() {
        let mut gains = [0.0; 10];
        gains[5] = 6.0; // 1 kHz
        let cfg = EqConfig { enabled: true, gains, ..EqConfig::default() };
        let at_band = rms(&run(&cfg, tone(1000.0))) / rms(&tone(1000.0));
        let far_away = rms(&run(&cfg, tone(8000.0))) / rms(&tone(8000.0));
        // The boosted band comes out louder than the untouched one, which is only trimmed by the
        // anti-clipping headroom.
        assert!(at_band > far_away * 1.5, "at_band={at_band} far_away={far_away}");
        assert!(at_band > 1.2, "at_band={at_band}");
    }
}
