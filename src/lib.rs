//! Waddle 2: a tempo-synced volume shaper.
//!
//! Each cycle (1/1 to 1/8 note, locked to the host's beat grid) the
//! signal dips, then opens again along an adjustable envelope. The
//! envelope itself lives in [`dsp`]; this file holds the parameters,
//! the audio loop and the editor.

pub mod dsp;

use truce::prelude::*;
use truce_gui_types::layout::{GridLayout, dropdown, knob, section};

use dsp::{Envelope, Rate, Shape, cycle_phase};

// Parameter ids are hashes of the field names: renaming a field breaks
// saved automation and sessions, so field names are fixed from here on.
// Display names and order can change freely.
#[derive(Params)]
pub struct Waddle2Params {
    #[param(name = "Depth", range = "linear(0, 1)", unit = "%", default = 1.0)]
    pub depth: FloatParam,

    #[param(name = "Rate", default = 2)] // 1/4
    pub rate: EnumParam<Rate>,

    #[param(name = "Shape", default = 0)] // Exponential
    pub shape: EnumParam<Shape>,

    #[param(name = "Curve", range = "linear(0, 1)", default = 0.5)]
    pub curve: FloatParam,

    #[param(name = "Attack Shape", range = "linear(0, 1)", default = 0.3)]
    pub attack_shape: FloatParam,

    #[param(name = "Attack Time", range = "linear(0.01, 0.25)", unit = "%", default = 0.05)]
    pub attack_time: FloatParam,

    #[param(name = "Recovery Shape", range = "linear(0, 1)", default = 0.3)]
    pub recovery_shape: FloatParam,

    #[param(name = "Recovery Time", range = "linear(0.01, 0.25)", unit = "%", default = 0.05)]
    pub recovery_time: FloatParam,
}

use Waddle2ParamsParamId as P;

impl Waddle2Params {
    /// The envelope settings as they stand.
    fn envelope(&self) -> Envelope {
        Envelope {
            shape: self.shape.value(),
            curve: self.curve.read(),
            attack_shape: self.attack_shape.read(),
            recovery_shape: self.recovery_shape.read(),
            attack_time: self.attack_time.read(),
            recovery_time: self.recovery_time.read(),
        }
    }
}

/// Time the applied gain takes to follow the envelope. Rounds off sharp
/// corners (Sine at full curve, a jump in the host position) so they
/// don't click.
const GAIN_SMOOTHING_SECONDS: f64 = 0.005;

/// Per-instance DSP state (`type DspState = Self`).
pub struct Waddle2 {
    sample_rate: f64,
    /// Gain applied to the last sample, carried between blocks.
    gain: f32,
    /// Fraction of the distance to the target gain covered per sample.
    smoothing: f32,
}

impl Default for Waddle2 {
    fn default() -> Self {
        let sample_rate = 44_100.0;
        Waddle2 {
            sample_rate,
            gain: 1.0,
            smoothing: smoothing_per_sample(sample_rate),
        }
    }
}

/// Per-sample step for a one-pole smoother reaching its target in about
/// `GAIN_SMOOTHING_SECONDS`. Same response as the JUCE version, which
/// re-aimed a 5 ms linear ramp every sample.
#[allow(clippy::cast_possible_truncation)] // a small ratio, fine in f32
fn smoothing_per_sample(sample_rate: f64) -> f32 {
    let samples = (GAIN_SMOOTHING_SECONDS * sample_rate).round().max(1.0);
    (1.0 / samples) as f32
}

impl PluginLogic for Waddle2 {
    type Params = Waddle2Params;
    type DspState = Self;

    fn reset(state: &mut Self, _params: &Waddle2Params, config: &AudioConfig) {
        state.sample_rate = config.sample_rate;
        state.smoothing = smoothing_per_sample(config.sample_rate);
        state.gain = 1.0;
    }

    #[allow(clippy::cast_precision_loss)] // sample index within one block
    fn process(
        state: &mut Self,
        params: &Waddle2Params,
        buffer: &mut AudioBuffer,
        _events: &EventList,
        context: &mut ProcessContext,
    ) -> ProcessStatus {
        let transport = context.transport;
        // The envelope only runs while the host plays. Stopped (or with
        // no tempo), the gain glides back to 1 and the signal passes
        // through untouched.
        let synced = transport.playing && transport.tempo > 0.0;
        let beats_per_sample = transport.tempo / 60.0 / state.sample_rate;
        let beats_per_cycle = params.rate.value().beats_per_cycle();
        let envelope = params.envelope();
        let depth = params.depth.read();

        let mut gain = state.gain;
        for i in 0..buffer.num_samples() {
            let target = if synced {
                let beats = transport.position_beats + i as f64 * beats_per_sample;
                envelope.gain(cycle_phase(beats, beats_per_cycle), depth)
            } else {
                1.0
            };
            gain += (target - gain) * state.smoothing;

            for ch in 0..buffer.channels() {
                let (inp, out) = buffer.io(ch);
                out[i] = inp[i] * gain;
            }
        }
        state.gain = gain;

        ProcessStatus::Normal
    }

    // Basic editor, to try the DSP. To be replaced by a Vizia editor.
    fn editor(params: Arc<Waddle2Params>) -> Box<dyn Editor> {
        truce_gui::default_editor(
            params,
            GridLayout::build(vec![
                section(
                    "ENVELOPE",
                    vec![
                        knob(P::Depth, "Depth"),
                        dropdown(P::Rate, "Rate"),
                        dropdown(P::Shape, "Shape"),
                        knob(P::Curve, "Curve"),
                    ],
                ),
                section(
                    "ATTACK",
                    vec![
                        knob(P::AttackShape, "Shape"),
                        knob(P::AttackTime, "Time"),
                    ],
                ),
                section(
                    "RECOVERY",
                    vec![
                        knob(P::RecoveryShape, "Shape"),
                        knob(P::RecoveryTime, "Time"),
                    ],
                ),
            ])
            .with_cols(4)
            .with_title("WADDLE 2"),
        )
    }
}

truce::plugin! {
    logic: Waddle2,
    params: Waddle2Params,
}

// Installs the real-time allocation checker under `--features rt-paranoid`
// (a no-op otherwise).
truce::enable_rt_paranoid!();

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use truce_test::{InputSource, assertions, driver};

    /// Mean absolute level of `samples`.
    #[allow(clippy::cast_precision_loss)]
    fn level(samples: &[f32]) -> f32 {
        samples.iter().map(|s| s.abs()).sum::<f32>() / samples.len() as f32
    }

    #[test]
    fn passes_through_when_stopped() {
        let result = driver!(Plugin)
            .duration(Duration::from_millis(100))
            .input(InputSource::Constant(0.5))
            .playing(false)
            .run();
        assertions::assert_no_nans(&result);
        let out = &result.output[0];
        assert!((level(&out[out.len() - 100..]) - 0.5).abs() < 1e-3);
    }

    #[test]
    fn shapes_the_signal_while_playing() {
        // 120 BPM, 1/4 rate: one cycle is 0.5 s. Two cycles at 48 kHz.
        let result = driver!(Plugin)
            .sample_rate(48_000.0)
            .duration(Duration::from_millis(1000))
            .input(InputSource::Constant(0.5))
            .bpm(120.0)
            .playing(true)
            .run();
        assertions::assert_no_nans(&result);
        let out = &result.output[0];
        let quietest = out.iter().fold(f32::MAX, |m, s| m.min(s.abs()));
        let loudest = out.iter().fold(0.0_f32, |m, s| m.max(s.abs()));
        // Full depth closes the gate almost completely, then reopens it.
        assert!(quietest < 0.05, "quietest {quietest}");
        assert!(loudest > 0.45, "loudest {loudest}");
    }

    #[test]
    fn process_is_allocation_free() {
        use truce_test::assert_no_audio_alloc;
        assert_no_audio_alloc(|| {
            driver!(Plugin)
                .duration(Duration::from_millis(40))
                .input(InputSource::Constant(0.25))
                .bpm(128.0)
                .playing(true)
                .run()
        });
    }

    #[test]
    fn valid_info() {
        truce_test::assert_valid_info::<Plugin>();
    }

    #[test]
    fn param_defaults_match() {
        truce_test::assert_param_defaults_match::<Plugin>();
    }

    #[test]
    fn no_duplicate_param_ids() {
        truce_test::assert_no_duplicate_param_ids::<Plugin>();
    }

    #[test]
    fn state_round_trips() {
        truce_test::assert_state_round_trip::<Plugin>();
    }

    #[test]
    fn has_editor() {
        truce_test::assert_has_editor::<Plugin>();
    }
}
