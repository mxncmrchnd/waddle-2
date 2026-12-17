//! Waddle's envelope: the gain curve applied over one cycle.
//!
//! Pure functions, with no plugin state, so the audio thread and the
//! editor's envelope display compute exactly the same shape.
//!
//! One cycle, by phase `0..1`:
//!
//! ```text
//!  1.0 |                      _____
//!      |                   _/      \_
//!  0.5 |_                _/          \_   <- starts and ends at 0.5,
//!      | \_           __/                 so cycles join without a step
//!  0.0 |   \_________/
//!      +---------------------------------
//!       attack     release      recovery
//! ```
//!
//! - **Attack** dips from 0.5 to fully closed (0).
//! - **Release** opens from 0 to 1 along the chosen shape.
//! - **Recovery** eases from 1 back to 0.5.
//!
//! Ported from the original JUCE Waddle
//! (<https://github.com/mxncmrchnd/waddle>, `src/PluginProcessor.cpp`).

use truce::prelude::*;

/// Cycle length, as a note value.
#[derive(ParamEnum)]
pub enum Rate {
    #[name = "1/1"]
    Whole,
    #[name = "1/2"]
    Half,
    #[name = "1/4"]
    Quarter,
    #[name = "1/8"]
    Eighth,
}

impl Rate {
    /// Quarter-note beats in one cycle.
    #[must_use]
    pub fn beats_per_cycle(self) -> f64 {
        match self {
            Rate::Whole => 4.0,
            Rate::Half => 2.0,
            Rate::Quarter => 1.0,
            Rate::Eighth => 0.5,
        }
    }
}

/// Shape of the release segment.
#[derive(ParamEnum)]
pub enum Shape {
    Exponential,
    Linear,
    Logarithmic,
    Sine,
}

/// The release curve: maps `p` in `0..=1` to a gain in `0..=1`, with
/// `shape_gain(0) == 0` and `shape_gain(1) == 1` for every shape and curve.
/// `curve` (`0..=1`) sets how strongly the shape bends.
#[must_use]
pub fn shape_gain(p: f32, curve: f32, shape: Shape) -> f32 {
    match shape {
        // Slow start, fast finish (convex).
        Shape::Exponential => {
            let exponent = 1.0 + curve * 4.0; // 1 to 5
            p.powf(exponent)
        }
        Shape::Linear => p,
        // Fast start, slow finish (concave). The base starts at 2, as
        // ln(1) = 0 would divide by zero.
        Shape::Logarithmic => {
            let base = 2.0 + curve * 48.0;
            (1.0 + p * (base - 1.0)).ln() / base.ln()
        }
        // S-curve: curve 0 is almost straight, curve 1 almost a step.
        Shape::Sine => {
            let sharpness = 1.0 + curve * 19.0; // 1 to 20
            let lo = logistic(-0.5 * sharpness);
            let hi = logistic(0.5 * sharpness);
            (logistic((p - 0.5) * sharpness) - lo) / (hi - lo)
        }
    }
}

fn logistic(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// Second half of an S-curve, normalised to go from 0 to 1 as `t` does.
/// A higher `amount` gives a softer curve.
fn ease_out(t: f32, amount: f32) -> f32 {
    let sharpness = 1.0 + (1.0 - amount) * 19.0;
    let hi = logistic(0.5 * sharpness);
    (logistic(t * 0.5 * sharpness) - 0.5) / (hi - 0.5)
}

/// First half of an S-curve, normalised to go from 0 to 1 as `t` does.
/// A higher `amount` gives a softer curve.
fn ease_in(t: f32, amount: f32) -> f32 {
    let sharpness = 1.0 + (1.0 - amount) * 19.0;
    let lo = logistic(-0.5 * sharpness);
    (logistic((t - 1.0) * 0.5 * sharpness) - lo) / (0.5 - lo)
}

/// Everything that sets the envelope's shape, read from the parameters.
#[derive(Clone, Copy)]
pub struct Envelope {
    pub shape: Shape,
    /// Bend of the release shape, `0..=1`.
    pub curve: f32,
    /// Softness of the attack dip, `0..=1`.
    pub attack_shape: f32,
    /// Softness of the recovery, `0..=1`.
    pub recovery_shape: f32,
    /// Attack length, as a fraction of the cycle.
    pub attack_time: f32,
    /// Recovery length, as a fraction of the cycle.
    pub recovery_time: f32,
}

/// The release segment never gets shorter than this fraction of the cycle.
const MIN_RELEASE: f32 = 0.01;

impl Envelope {
    /// How open the gate is at `phase` (`0..1` through the cycle):
    /// 0 is fully closed, 1 fully open.
    #[must_use]
    pub fn openness(&self, phase: f32) -> f32 {
        let mut attack = self.attack_time;
        let mut recovery = self.recovery_time;
        let mut release = 1.0 - attack - recovery;
        // Defensive: if attack and recovery fill the cycle, scale them
        // down so the release keeps a usable width.
        if release < MIN_RELEASE {
            let scale = (1.0 - MIN_RELEASE) / (attack + recovery);
            attack *= scale;
            recovery *= scale;
            release = MIN_RELEASE;
        }

        if phase < attack {
            let t = phase / attack;
            0.5 * (1.0 - ease_out(t, self.attack_shape))
        } else if phase < attack + release {
            let t = (phase - attack) / release;
            shape_gain(t, self.curve, self.shape)
        } else {
            let t = (phase - attack - release) / recovery;
            1.0 - 0.5 * ease_in(t, self.recovery_shape)
        }
    }

    /// The gain at `phase` once `depth` (`0..=1`) is applied: depth 0
    /// leaves the signal alone, depth 1 applies the full envelope.
    #[must_use]
    pub fn gain(&self, phase: f32, depth: f32) -> f32 {
        1.0 - depth * (1.0 - self.openness(phase))
    }
}

/// Position in the cycle (`0..1`) at a host beat position. Works for
/// negative positions too (pre-roll), where `%` would go negative.
#[must_use]
#[allow(clippy::cast_possible_truncation)] // phase is in 0..1, exact enough in f32
pub fn cycle_phase(beats: f64, beats_per_cycle: f64) -> f32 {
    (beats.rem_euclid(beats_per_cycle) / beats_per_cycle) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHAPES: [Shape; 4] = [
        Shape::Exponential,
        Shape::Linear,
        Shape::Logarithmic,
        Shape::Sine,
    ];
    const CURVES: [f32; 3] = [0.0, 0.5, 1.0];
    const EPS: f32 = 1e-4;

    fn envelope(shape: Shape) -> Envelope {
        Envelope {
            shape,
            curve: 0.5,
            attack_shape: 0.3,
            recovery_shape: 0.3,
            attack_time: 0.05,
            recovery_time: 0.05,
        }
    }

    #[test]
    fn shapes_run_from_closed_to_open() {
        for shape in SHAPES {
            for curve in CURVES {
                assert!(shape_gain(0.0, curve, shape).abs() < EPS);
                assert!((shape_gain(1.0, curve, shape) - 1.0).abs() < EPS);
            }
        }
    }

    #[test]
    fn shapes_never_go_backwards() {
        for shape in SHAPES {
            for curve in CURVES {
                let mut previous = 0.0;
                for i in 0..=100 {
                    let g = shape_gain(i as f32 / 100.0, curve, shape);
                    assert!(g >= previous - EPS, "shape dips at {i}");
                    previous = g;
                }
            }
        }
    }

    #[test]
    fn segments_meet_without_steps() {
        for shape in SHAPES {
            let env = envelope(shape);
            // Cycle starts and ends half open, so cycles join cleanly.
            assert!((env.openness(0.0) - 0.5).abs() < EPS);
            assert!((env.openness(1.0 - 1e-6) - 0.5).abs() < 1e-3);
            // Attack ends closed, release ends open.
            assert!(env.openness(0.05).abs() < EPS);
            assert!((env.openness(0.95) - 1.0).abs() < EPS);
        }
    }

    #[test]
    fn openness_stays_in_range() {
        for shape in SHAPES {
            let env = envelope(shape);
            for i in 0..1000 {
                let o = env.openness(i as f32 / 1000.0);
                assert!((-EPS..=1.0 + EPS).contains(&o), "{o} at {i}");
            }
        }
    }

    #[test]
    fn zero_depth_leaves_signal_alone() {
        let env = envelope(Shape::Exponential);
        for i in 0..100 {
            assert!((env.gain(i as f32 / 100.0, 0.0) - 1.0).abs() < EPS);
        }
    }

    #[test]
    fn cycle_phase_wraps_and_handles_pre_roll() {
        assert!((cycle_phase(0.0, 1.0)).abs() < EPS);
        assert!((cycle_phase(2.25, 1.0) - 0.25).abs() < EPS);
        assert!((cycle_phase(5.0, 4.0) - 0.25).abs() < EPS);
        // Pre-roll: a quarter beat before 0 is three quarters through the cycle.
        assert!((cycle_phase(-0.25, 1.0) - 0.75).abs() < EPS);
    }

    #[test]
    fn rates_in_beats() {
        assert!((Rate::Whole.beats_per_cycle() - 4.0).abs() < 1e-9);
        assert!((Rate::Eighth.beats_per_cycle() - 0.5).abs() < 1e-9);
    }
}
