//! The plugin's editor, in egui, styled in the UI language shared with
//! Adelie and rackhopper (see [`theme`]).
//!
//! ```text
//! +------------------------------------------------+
//! | WADDLE 2                                (header)|
//! +------------------------------------------------+
//! |  envelope display (one cycle, with playhead)   |
//! |                                                |
//! |  [exp] [lin] [log] [sine]    ( 1/1 1/2 1/4 1/8)|
//! |  +--------+  +------------+  +--------+        |
//! |  | ATTACK |  |  ENVELOPE  |  |RECOVERY|        |
//! |  | Sh Time|  | Depth Curve|  | Sh Time|        |
//! |  +--------+  +------------+  +--------+        |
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

pub const WIDTH: u32 = 560;
pub const HEIGHT: u32 = 400;

const HEADER_HEIGHT: f32 = 44.0;
const MARGIN: f32 = 16.0;
const GAP: f32 = 12.0;
const DISPLAY_HEIGHT: f32 = 130.0;
const ROW_HEIGHT: f32 = 40.0;
const RATE_WIDTH: f32 = 200.0;
const SIDE_PANEL_WIDTH: f32 = 150.0;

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
        attack_shape: plain(P::AttackShape),
        recovery_shape: plain(P::RecoveryShape),
        attack_time: plain(P::AttackTime),
        recovery_time: plain(P::RecoveryTime),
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

fn draw(ui: &mut Ui, state: &PluginContext<Waddle2Params>) {
    theme::install_fonts(ui.ctx());
    let full = ui.max_rect();
    ui.painter().rect_filled(full, 0.0, theme::BG);

    // Header strip.
    let header = Rect::from_min_size(full.min, vec2(full.width(), HEADER_HEIGHT));
    ui.painter().rect_filled(header, 0.0, theme::HEADER_BG);
    ui.painter().text(
        pos2(header.left() + MARGIN, header.center().y),
        Align2::LEFT_CENTER,
        "WADDLE 2",
        theme::font(ui.ctx(), 18.0, Weight::Bold),
        theme::HEADER_TEXT,
    );

    let content = Rect::from_min_max(
        pos2(full.left() + MARGIN, header.bottom() + MARGIN),
        pos2(full.right() - MARGIN, full.bottom() - MARGIN),
    );

    // Envelope display.
    let display = Rect::from_min_size(content.min, vec2(content.width(), DISPLAY_HEIGHT));
    let (env, depth) = envelope(state);
    let playhead = playhead(state);
    widgets::envelope_display(ui, display, &env, depth, playhead);
    if playhead.is_some() {
        // Keep the playhead moving while the host plays.
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(16));
    }

    // Shape buttons and rate.
    let row = Rect::from_min_size(
        pos2(content.left(), display.bottom() + GAP),
        vec2(content.width(), ROW_HEIGHT),
    );
    let shapes = Rect::from_min_max(row.min, pos2(row.right() - RATE_WIDTH - GAP * 2.0, row.bottom()));
    widgets::shape_buttons(ui, state, P::Shape, shapes);
    let rate = Rect::from_min_max(
        pos2(row.right() - RATE_WIDTH, row.top() + 4.0),
        pos2(row.right(), row.bottom() - 4.0),
    );
    widgets::segmented(ui, state, P::Rate, Rate::variant_names(), rate);

    // Attack, envelope and recovery panels.
    let panels = Rect::from_min_max(pos2(content.left(), row.bottom() + GAP), content.max);
    let attack = Rect::from_min_size(panels.min, vec2(SIDE_PANEL_WIDTH, panels.height()));
    let recovery = Rect::from_min_max(
        pos2(panels.right() - SIDE_PANEL_WIDTH, panels.top()),
        panels.max,
    );
    let middle = Rect::from_min_max(
        pos2(attack.right() + GAP, panels.top()),
        pos2(recovery.left() - GAP, panels.bottom()),
    );
    knob_panel(ui, state, attack, "Attack", [(P::AttackShape, "Shape"), (P::AttackTime, "Time")]);
    knob_panel(ui, state, middle, "Envelope", [(P::Depth, "Depth"), (P::Curve, "Curve")]);
    knob_panel(
        ui,
        state,
        recovery,
        "Recovery",
        [(P::RecoveryShape, "Shape"), (P::RecoveryTime, "Time")],
    );
}

/// A titled panel with two knobs side by side under its title.
fn knob_panel(
    ui: &mut Ui,
    state: &PluginContext<Waddle2Params>,
    rect: Rect,
    title: &str,
    knobs: [(P, &str); 2],
) {
    widgets::panel(ui, rect, title);
    let body = Rect::from_min_max(
        pos2(rect.left() + 4.0, rect.top() + theme::PANEL_TITLE_HEIGHT),
        pos2(rect.right() - 4.0, rect.bottom() - 4.0),
    );
    let cell_width = body.width() / 2.0;
    for (i, (id, label)) in knobs.into_iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let cell = Rect::from_min_size(
            body.min + vec2(cell_width * i as f32, 0.0),
            vec2(cell_width, body.height()),
        );
        widgets::knob(ui, state, id, label, cell);
    }
}
