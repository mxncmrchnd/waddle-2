//! The plugin's editor, in egui, styled in the UI language shared with
//! Adelie and rackhopper (see [`theme`]).
//!
//! ```text
//! +------------------------------------------------+
//! | WADDLE 2                                (header)|
//! +------------------------------------------------+
//! | Depth  +--------------------------------+ [exp]|
//! |  ( )   | envelope display (one cycle,   | [lin]|
//! | Curve  | with playhead and the Duration | [log]|
//! |  ( )   | handle)                        | [sin]|
//! |        +--------------------------------+      |
//! |           ( 1/1 | 1/2 | 1/4 | 1/8 )            |
//! +------------------------------------------------+
//! ```
//!
//! Laid out by hand, like a JUCE `resized()`: each control gets a rectangle
//! and paints itself in it.

pub mod theme;
mod widgets;

use egui::{Align2, Rect, Ui, pos2, vec2};
use truce::prelude::*;
use truce_egui::EguiEditor;

use crate::dsp::{Envelope, Rate, Shape, cycle_phase};
use crate::{P, Waddle2Params};
use theme::Weight;

pub const WIDTH: u32 = 480;
/// Header, margin, main row, gap, rate, margin.
pub const HEIGHT: u32 = 44 + 16 + 180 + 12 + 32 + 16;

const HEADER_HEIGHT: f32 = 44.0;
/// Logo size and the gap after it, as in rackhopper's top bar.
const LOGO_SIZE: f32 = 36.0;
const LOGO_GAP: f32 = 12.0;
const MARGIN: f32 = 16.0;
const GAP: f32 = 12.0;
/// Knobs, display and shape buttons.
const MAIN_HEIGHT: f32 = 180.0;
const KNOBS_WIDTH: f32 = 64.0;
const SHAPES_WIDTH: f32 = 60.0;
const RATE_WIDTH: f32 = 220.0;
const RATE_HEIGHT: f32 = 32.0;

/// Build the editor.
pub fn create(params: Arc<Waddle2Params>) -> Box<dyn Editor> {
    Box::new(
        EguiEditor::new(params, (WIDTH, HEIGHT), draw)
            .with_visuals(theme::visuals())
            .with_font(theme::INTER_REGULAR),
    )
}

/// The envelope as the parameters stand, and the depth.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // option indices
fn envelope(state: &PluginContext<Waddle2Params>) -> (Envelope, f32) {
    let plain = |id: P| state.get_param_plain(id);
    let envelope = Envelope {
        shape: Shape::from_index(plain(P::Shape).round().max(0.0) as usize),
        curve: plain(P::Curve),
        duration: plain(P::Duration),
    };
    (envelope, plain(P::Depth))
}

/// Where the host's playhead is in the cycle, while it plays.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // option index
fn playhead(state: &PluginContext<Waddle2Params>) -> Option<f32> {
    let transport = state.transport().filter(|t| t.playing && t.tempo > 0.0)?;
    let rate = Rate::from_index(state.get_param_plain(P::Rate).round().max(0.0) as usize);
    Some(cycle_phase(transport.position_beats, rate.beats_per_cycle()))
}

/// How long the waveform takes to fade out once the host stops.
const TRACE_FADE_SECONDS: f64 = 0.5;

/// Where the playhead last was, and when it stopped (egui time).
#[derive(Clone, Copy)]
struct TraceMemory {
    head: f32,
    stopped_at: Option<f64>,
}

/// The waveform to draw: while the host plays, fully visible up to the
/// playhead; once it stops, frozen where the playhead was and fading out
/// over [`TRACE_FADE_SECONDS`]. `None` once faded, or before any playback.
fn trace<'a>(
    ui: &Ui,
    state: &'a PluginContext<Waddle2Params>,
    playhead: Option<f32>,
) -> Option<widgets::Trace<'a>> {
    let id = egui::Id::unique("waddle2-trace");
    let now = ui.input(|i| i.time);
    let memory = match playhead {
        Some(head) => TraceMemory { head, stopped_at: None },
        None => {
            let last = ui.memory(|m| m.data.get_temp::<TraceMemory>(id))?;
            TraceMemory {
                stopped_at: Some(last.stopped_at.unwrap_or(now)),
                ..last
            }
        }
    };
    ui.memory_mut(|m| m.data.insert_temp(id, memory));

    #[allow(clippy::cast_possible_truncation)] // a fraction of a second
    let opacity = memory
        .stopped_at
        .map_or(1.0, |t| (1.0 - (now - t) / TRACE_FADE_SECONDS) as f32);
    (opacity > 0.0).then(|| widgets::Trace {
        scope: &state.params().scope,
        head: memory.head,
        opacity,
    })
}

fn draw(ui: &mut Ui, state: &PluginContext<Waddle2Params>) {
    theme::install_fonts(ui.ctx());
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, theme::BG);

    // Header strip: logo, then the name (as rackhopper's top bar).
    let header = Rect::from_min_size(full.min, vec2(full.width(), HEADER_HEIGHT));
    ui.painter().rect_filled(header, 0.0, theme::HEADER_BG);
    let logo = Rect::from_min_size(
        pos2(header.left() + MARGIN, header.center().y - LOGO_SIZE * 0.5),
        vec2(LOGO_SIZE, LOGO_SIZE),
    );
    let mut title_left = header.left() + MARGIN;
    if let Some(texture) = theme::logo(ui.ctx()) {
        ui.painter().image(
            texture.id(),
            logo,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        title_left = logo.right() + LOGO_GAP;
    }
    ui.painter().text(
        pos2(title_left, header.center().y),
        Align2::LEFT_CENTER,
        "WADDLE 2",
        theme::font(ui.ctx(), 18.0, Weight::Bold),
        theme::HEADER_TEXT,
    );

    let content = Rect::from_min_max(
        pos2(full.left() + MARGIN, header.bottom() + MARGIN),
        pos2(full.right() - MARGIN, full.bottom() - MARGIN),
    );

    // Main row: knobs, envelope display, shape buttons.
    let main = Rect::from_min_size(content.min, vec2(content.width(), MAIN_HEIGHT));
    let knobs = Rect::from_min_size(main.min, vec2(KNOBS_WIDTH, main.height()));
    let knob_height = knobs.height() / 2.0;
    for (i, (id, label)) in [(P::Depth, "Depth"), (P::Curve, "Curve")].into_iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let cell = Rect::from_min_size(
            knobs.min + vec2(0.0, knob_height * i as f32),
            vec2(knobs.width(), knob_height),
        );
        widgets::knob(ui, state, id, label, cell);
    }

    let display = Rect::from_min_max(
        pos2(knobs.right() + GAP, main.top()),
        pos2(main.right() - SHAPES_WIDTH - GAP, main.bottom()),
    );
    let (env, depth) = envelope(state);
    let playhead = playhead(state);
    let trace = trace(ui, state, playhead);
    widgets::envelope_display(ui, display, &env, depth, playhead, trace.as_ref());
    widgets::duration_handle(ui, state, P::Duration, display, &env);
    if trace.is_some() {
        // Keep the playhead and the waveform moving while the host
        // plays, and the waveform fading for a moment after it stops.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
    }
    let shapes = Rect::from_min_max(pos2(main.right() - SHAPES_WIDTH, main.top()), main.max);
    widgets::shape_buttons(ui, state, P::Shape, shapes);

    // Rate, centred on the window under the main row.
    let rate = Rect::from_center_size(
        pos2(full.center().x, main.bottom() + GAP + RATE_HEIGHT * 0.5),
        vec2(RATE_WIDTH, RATE_HEIGHT),
    );
    widgets::segmented(ui, state, P::Rate, Rate::variant_names(), rate);
}
