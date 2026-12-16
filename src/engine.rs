//! UI-free playback engine: rodio sink + pitch-preserving stretch. No egui/rust-glass types here.
use crate::equalizer::{EqConfig, EqShared, EqualizedSource};
use crate::stretch::{SpeedShared, StretchSource};
use crate::tap::AudioTap;
use rodio::{Decoder, OutputStream, OutputStreamBuilder, Sink, Source};
use std::{
    fs::File,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

pub struct Engine {
    _stream: Option<OutputStream>,
    stream_mixer: Option<rodio::mixer::Mixer>,
    sink: Option<Sink>,
    speed: Arc<SpeedShared>,
    /// Live equalizer parameters; call `eq.sync(&cfg)` after changing the config.
    pub eq: Arc<EqShared>,
    /// Samples after EQ, read by the visualizer.
    pub tap: Arc<AudioTap>,
    pos_us: Arc<AtomicU64>,
    pub total: Option<f32>,
    pub path: Option<PathBuf>,
    pub volume: f32,
    pub speed_value: f32,
}

impl Engine {
    pub fn new(eq: &EqConfig) -> Self {
        let stream = OutputStreamBuilder::open_default_stream().ok();
        let stream_mixer = stream.as_ref().map(|s| s.mixer().clone());
        Self {
            _stream: stream,
            stream_mixer,
            sink: None,
            speed: SpeedShared::new(1.0),
            eq: EqShared::new(eq),
            tap: AudioTap::new(),
            pos_us: Arc::new(AtomicU64::new(0)),
            total: None,
            path: None,
            volume: 1.0,
            speed_value: 1.0,
        }
    }

    pub fn has_output(&self) -> bool {
        self.stream_mixer.is_some()
    }

    /// Opens a file paused at `start` seconds.
    pub fn open(&mut self, path: &Path, start: f32, autoplay: bool) -> Result<(), String> {
        let mixer = self.stream_mixer.as_ref().ok_or("No audio output device.")?;
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        let decoder = File::open(path)
            .map_err(|e| e.to_string())
            .and_then(|f| Decoder::try_from(f).map_err(|e| e.to_string()))?;
        self.total = decoder.total_duration().map(|d| d.as_secs_f32());
        let sink = Sink::connect_new(mixer);
        sink.pause();
        self.speed.set(self.speed_value);
        sink.set_volume(self.volume);
        self.pos_us = Arc::new(AtomicU64::new(0));
        let stretched = StretchSource::new(decoder, Arc::clone(&self.speed), Arc::clone(&self.pos_us));
        sink.append(EqualizedSource::new(stretched, Arc::clone(&self.eq), Arc::clone(&self.tap)));
        if start > 0.0 && sink.try_seek(Duration::from_secs_f32(start)).is_ok() {
            self.pos_us.store((start * 1e6) as u64, Ordering::Relaxed);
        }
        if autoplay {
            sink.play();
        }
        self.path = Some(path.to_path_buf());
        self.sink = Some(sink);
        Ok(())
    }

    pub fn loaded(&self) -> bool {
        self.sink.is_some()
    }

    /// Source-time position in seconds.
    pub fn pos(&self) -> f32 {
        self.sink.as_ref().map_or(0.0, |_| self.pos_us.load(Ordering::Relaxed) as f32 / 1e6)
    }

    pub fn is_playing(&self) -> bool {
        self.sink.as_ref().is_some_and(|s| !s.is_paused() && !s.empty())
    }

    pub fn finished(&self) -> bool {
        self.sink.as_ref().is_some_and(|s| s.empty())
    }

    pub fn is_paused(&self) -> bool {
        self.sink.as_ref().is_none_or(|s| s.is_paused())
    }

    pub fn play(&self) {
        if let Some(s) = &self.sink {
            s.play();
        }
    }

    pub fn pause(&self) {
        if let Some(s) = &self.sink {
            s.pause();
        }
    }

    pub fn stop(&mut self) {
        if let Some(s) = self.sink.take() {
            s.stop();
        }
        self.path = None;
    }

    /// Seeks to an absolute position in the file (no clamping; the session owns chapter bounds).
    pub fn seek(&self, secs: f32) {
        if let Some(s) = &self.sink {
            let secs = secs.max(0.0);
            if s.try_seek(Duration::from_secs_f32(secs)).is_ok() {
                self.pos_us.store((secs * 1e6) as u64, Ordering::Relaxed);
            }
        }
    }

    pub fn set_speed(&mut self, v: f32) {
        self.speed_value = v;
        self.speed.set(v);
    }

    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        if let Some(s) = &self.sink {
            s.set_volume(self.volume);
        }
    }
}
