//! Ring buffer the audio thread writes into and the visualizer reads from.
use std::sync::{Arc, Mutex};

pub const FFT_SIZE: usize = 1024;

/// Thread-safe audio sample ring buffer written by the audio thread in 256-sample chunks.
pub struct AudioTap {
    buf: Mutex<Vec<f32>>,
}

impl AudioTap {
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            buf: Mutex::new(vec![0.0; FFT_SIZE]),
        })
    }

    pub fn push_chunk(&self, chunk: &[f32]) {
        if let Ok(mut b) = self.buf.try_lock() {
            let n = chunk.len().min(FFT_SIZE);
            b.rotate_left(n);
            let start = FFT_SIZE - n;
            b[start..].copy_from_slice(&chunk[..n]);
        }
    }

    pub fn snapshot(&self, out: &mut [f32; FFT_SIZE]) {
        if let Ok(b) = self.buf.lock() {
            out.copy_from_slice(&b);
        }
    }
}
