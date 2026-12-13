//! Pitch-preserving playback speed: a streaming WSOLA time-stretcher as a rodio Source.
//! Speed is read from a shared atomic every hop, so it can change smoothly while playing.
use rodio::Source;
use std::{
    f32::consts::PI,
    sync::{
        atomic::{AtomicU32, AtomicU64, Ordering},
        Arc,
    },
    time::Duration,
};

/// Playback speed shared between the UI and the audio thread (f32 bits).
pub struct SpeedShared(AtomicU32);

impl SpeedShared {
    pub fn new(speed: f32) -> Arc<Self> {
        Arc::new(Self(AtomicU32::new(speed.to_bits())))
    }
    pub fn set(&self, speed: f32) {
        self.0.store(speed.to_bits(), Ordering::Relaxed);
    }
    fn get(&self) -> f32 {
        f32::from_bits(self.0.load(Ordering::Relaxed)).clamp(0.5, 4.0)
    }
}

pub struct StretchSource<S: Source<Item = f32>> {
    inner: S,
    speed: Arc<SpeedShared>,
    pos_us: Arc<AtomicU64>, // source-time position in microseconds, for the UI
    ch: usize,
    sr: u32,
    n: usize,     // window length in frames
    hs: usize,    // synthesis hop (n / 2)
    delta: usize, // search tolerance in frames
    hann: Vec<f32>,
    inbuf: Vec<f32>, // interleaved input frames
    mono: Vec<f32>,  // mono mix of inbuf, for correlation
    in_base: i64,    // absolute frame index of inbuf[0]
    eof: bool,
    ola: Vec<f32>,
    out: Vec<f32>,
    out_pos: usize,
    nom: f64,      // nominal analysis position (absolute frames)
    prev_sel: i64, // previously selected analysis position
    first: bool,
    tail_done: bool, // the final overlap-add tail has been flushed
}

impl<S: Source<Item = f32>> StretchSource<S> {
    pub fn new(inner: S, speed: Arc<SpeedShared>, pos_us: Arc<AtomicU64>) -> Self {
        let ch = inner.channels().max(1) as usize;
        let sr = inner.sample_rate().max(8000);
        let n = ((sr as f32 * 0.030) as usize) & !1;
        let hann = (0..n).map(|j| 0.5 * (1.0 - (2.0 * PI * j as f32 / n as f32).cos())).collect();
        Self {
            inner, speed, pos_us, ch, sr, n, hs: n / 2, delta: (sr as f32 * 0.012) as usize, hann,
            inbuf: Vec::new(), mono: Vec::new(), in_base: 0, eof: false,
            ola: vec![0.0; n * ch], out: Vec::new(), out_pos: 0,
            nom: 0.0, prev_sel: 0, first: true, tail_done: false,
        }
    }

    fn in_end(&self) -> i64 {
        self.in_base + self.mono.len() as i64
    }

    fn fill_to(&mut self, end: i64) {
        while !self.eof && self.in_end() < end {
            let start = self.inbuf.len();
            for _ in 0..self.ch {
                match self.inner.next() {
                    Some(s) => self.inbuf.push(s),
                    None => {
                        self.eof = true;
                        break;
                    }
                }
            }
            if self.inbuf.len() - start < self.ch {
                self.inbuf.truncate(start);
                break;
            }
            let m: f32 = self.inbuf[start..].iter().sum::<f32>() / self.ch as f32;
            self.mono.push(m);
        }
    }

    #[inline]
    fn mono_at(&self, i: i64) -> f32 {
        let k = i - self.in_base;
        if k < 0 { 0.0 } else { self.mono.get(k as usize).copied().unwrap_or(0.0) }
    }

    fn score(&self, cand: i64, ref_start: i64, len: usize) -> f32 {
        let (mut dot, mut en) = (0.0_f32, 1e-6_f32);
        for j in (0..len).step_by(2) {
            let x = self.mono_at(cand + j as i64);
            dot += x * self.mono_at(ref_start + j as i64);
            en += x * x;
        }
        dot / en.sqrt()
    }

    /// Produces the next hop of output. Returns false at end of stream.
    fn produce(&mut self) -> bool {
        let (n, hs, ch) = (self.n, self.hs, self.ch);
        let speed = self.speed.get();
        let nom = if self.first { self.nom } else { self.nom + hs as f64 * speed as f64 };
        let nom_i = nom as i64;
        let delta = if (speed - 1.0).abs() < 0.005 { 0 } else { self.delta as i64 };
        self.fill_to(nom_i + delta + n as i64 + 1);
        if self.eof && nom_i >= self.in_end() {
            if self.tail_done {
                return false;
            }
            // Flush the overlap-add tail once so the last ~15 ms isn't clipped.
            self.tail_done = true;
            self.out.clear();
            self.out.extend_from_slice(&self.ola[..hs * ch]);
            self.out_pos = 0;
            return true;
        }
        let mut sel = nom_i;
        if !self.first && delta > 0 {
            let ref_start = self.prev_sel + hs as i64;
            let lo = (nom_i - delta).max(self.in_base);
            let hi = nom_i + delta;
            let (mut best, mut best_s) = (nom_i.max(lo), f32::MIN);
            let mut c = lo;
            while c <= hi {
                let s = self.score(c, ref_start, hs);
                if s > best_s { best_s = s; best = c; }
                c += 2;
            }
            for c in [best - 1, best + 1] {
                if c >= lo && c <= hi {
                    let s = self.score(c, ref_start, hs);
                    if s > best_s { best_s = s; best = c; }
                }
            }
            sel = best;
        }
        for j in 0..n {
            let k = sel + j as i64 - self.in_base;
            if k < 0 || k as usize >= self.mono.len() { break; }
            let w = self.hann[j];
            for c in 0..ch {
                self.ola[j * ch + c] += w * self.inbuf[k as usize * ch + c];
            }
        }
        self.out.clear();
        self.out.extend_from_slice(&self.ola[..hs * ch]);
        self.out_pos = 0;
        self.ola.copy_within(hs * ch.., 0);
        let len = self.ola.len();
        self.ola[len - hs * ch..].iter_mut().for_each(|v| *v = 0.0);
        self.prev_sel = sel;
        self.nom = nom;
        self.first = false;
        self.pos_us.store((sel.max(0) as f64 / self.sr as f64 * 1e6) as u64, Ordering::Relaxed);
        // drop input we no longer need
        let keep_from = (nom as i64 - self.delta as i64 - 2).min(sel).max(self.in_base);
        let drop = (keep_from - self.in_base) as usize;
        if drop > 4096 {
            self.inbuf.drain(..drop * ch);
            self.mono.drain(..drop);
            self.in_base += drop as i64;
        }
        true
    }
}

impl<S: Source<Item = f32>> Iterator for StretchSource<S> {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.out_pos >= self.out.len() && !self.produce() {
            return None;
        }
        let v = self.out[self.out_pos];
        self.out_pos += 1;
        Some(v)
    }
}

impl<S: Source<Item = f32>> Source for StretchSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        self.inner.channels()
    }
    fn sample_rate(&self) -> u32 {
        self.inner.sample_rate()
    }
    fn total_duration(&self) -> Option<Duration> {
        None
    }
    fn try_seek(&mut self, pos: Duration) -> Result<(), rodio::source::SeekError> {
        self.inner.try_seek(pos)?;
        let frame = (pos.as_secs_f64() * self.sr as f64) as i64;
        self.inbuf.clear();
        self.mono.clear();
        self.in_base = frame;
        self.eof = false;
        self.ola.iter_mut().for_each(|v| *v = 0.0);
        self.out.clear();
        self.out_pos = 0;
        self.nom = frame as f64;
        self.prev_sel = frame;
        self.first = true;
        self.tail_done = false;
        self.pos_us.store((pos.as_secs_f64() * 1e6) as u64, Ordering::Relaxed);
        Ok(())
    }
}
