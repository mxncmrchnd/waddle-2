//! The input level across one cycle, shared between the audio thread and
//! the editor for the waveform behind the envelope.
//!
//! The cycle is split into [`BINS`] slices. The audio thread stores the
//! input's peak in each slice as the playhead crosses it; the editor reads
//! them back and fades each slice by how far behind the playhead it is.
//! Atomics only: the audio thread never locks or allocates here.

use std::sync::atomic::{AtomicU32, Ordering};

/// Slices per cycle.
pub const BINS: usize = 256;

/// Peak input level per slice of the cycle (`f32` bits in atomics).
pub struct Scope {
    peaks: [AtomicU32; BINS],
}

impl Default for Scope {
    fn default() -> Self {
        Scope {
            peaks: std::array::from_fn(|_| AtomicU32::new(0)),
        }
    }
}

impl Scope {
    /// Record `peak` for slice `bin`. Audio thread.
    pub fn store(&self, bin: usize, peak: f32) {
        if let Some(slot) = self.peaks.get(bin) {
            slot.store(peak.to_bits(), Ordering::Relaxed);
        }
    }

    /// The last peak recorded for slice `bin`. Editor.
    #[must_use]
    pub fn peak(&self, bin: usize) -> f32 {
        self.peaks
            .get(bin)
            .map_or(0.0, |slot| f32::from_bits(slot.load(Ordering::Relaxed)))
    }
}

/// The slice holding `phase` (`0..1` through the cycle).
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)]
pub fn bin_at(phase: f32) -> usize {
    ((phase * BINS as f32) as usize).min(BINS - 1)
}

/// Accumulates the peak of the slice the playhead is in, and stores it
/// in the [`Scope`] when the playhead moves on. Lives in the DSP state.
#[derive(Default)]
pub struct ScopeWriter {
    /// Slice being accumulated, if the transport is running.
    bin: Option<usize>,
    peak: f32,
}

impl ScopeWriter {
    /// Add one input sample level (already absolute, across channels)
    /// at `phase`.
    pub fn push(&mut self, scope: &Scope, phase: f32, level: f32) {
        let bin = bin_at(phase);
        if self.bin != Some(bin) {
            self.flush(scope);
            self.bin = Some(bin);
            self.peak = 0.0;
        }
        self.peak = self.peak.max(level);
    }

    /// Store the slice in progress, so the editor sees it before the
    /// playhead leaves it. Call at the end of each block.
    pub fn flush(&self, scope: &Scope) {
        if let Some(bin) = self.bin {
            scope.store(bin, self.peak);
        }
    }

    /// Forget the slice in progress (transport stopped).
    pub fn stop(&mut self) {
        self.bin = None;
        self.peak = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writer_stores_each_slice_peak() {
        let scope = Scope::default();
        let mut writer = ScopeWriter::default();
        let slice = 1.0 / BINS as f32;
        writer.push(&scope, 0.0, 0.2);
        writer.push(&scope, slice * 0.5, 0.7);
        writer.push(&scope, slice * 1.5, 0.1); // moves on: slice 0 stored
        assert!((scope.peak(0) - 0.7).abs() < 1e-6);
        writer.flush(&scope);
        assert!((scope.peak(1) - 0.1).abs() < 1e-6);
    }

    #[test]
    fn bins_cover_the_cycle() {
        assert_eq!(bin_at(0.0), 0);
        assert_eq!(bin_at(0.999_999), BINS - 1);
        assert_eq!(bin_at(1.0), BINS - 1);
    }
}
