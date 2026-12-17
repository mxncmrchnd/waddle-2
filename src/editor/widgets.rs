//! Controls drawn in the UI language, ported from Adelie's look-and-feel
//! (`AdelieLookAndFeel`, `Controls`, `WaveButton`, `Style`).
//!
//! Each control paints itself inside a rectangle its caller lays out, like
//! a JUCE component's bounds, and talks to its parameter through
//! `PluginContext`: `begin_edit` / `set_param` / `end_edit`, so hosts
//! record automation gestures properly.

use std::f32::consts::PI;

use egui::{Align2, Color32, Pos2, Rect, Response, Sense, Shape as EguiShape, Stroke, Ui, vec2};
use truce::prelude::*;

use super::theme::{self, Weight};
use crate::dsp::{self, Envelope, Shape};

// --- Parameters -------------------------------------------------------------

/// What parameter `id` is: its range, default and unit.
fn param_info<P: Params>(state: &PluginContext<P>, id: u32) -> Option<ParamInfo> {
    state.params().param_infos().into_iter().find(|i| i.id == id)
}

fn set_normalized<P: Params>(state: &PluginContext<P>, id: u32, normalized: f64) {
    state.begin_edit(id);
    state.set_param(id, normalized);
    state.end_edit(id);
}

/// Set a choice parameter to the option at `index`, as one gesture.
fn set_index<P: Params>(state: &PluginContext<P>, id: u32, index: usize) {
    if let Some(info) = param_info(state, id) {
        #[allow(clippy::cast_precision_loss)] // a handful of options
        set_normalized(state, id, info.range.normalize(index as f64));
    }
}

/// The option a choice parameter is set to.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // small, non-negative index
fn index_of<P: Params>(state: &PluginContext<P>, id: u32) -> usize {
    state.get_param_plain(id).round().max(0.0) as usize
}

// --- Drawing helpers --------------------------------------------------------

/// Text with extra letter spacing (Adelie's `withExtraKerningFactor`).
fn spaced_text(
    ui: &Ui,
    pos: Pos2,
    anchor: Align2,
    text: &str,
    font: egui::FontId,
    color: Color32,
    spacing: f32,
) {
    let mut job = egui::text::LayoutJob::default();
    job.append(
        text,
        0.0,
        egui::TextFormat {
            font_id: font,
            color,
            extra_letter_spacing: spacing,
            ..Default::default()
        },
    );
    let galley = ui.painter().layout_job(job);
    let rect = anchor.anchor_size(pos, galley.size());
    ui.painter().galley(rect.min, galley, color);
}

/// Points along a circle arc. Angles are measured clockwise from the top,
/// as JUCE's rotary sliders do.
fn arc(center: Pos2, radius: f32, from: f32, to: f32) -> Vec<Pos2> {
    let segments = 48;
    (0..=segments)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let a = from + (to - from) * (i as f32 / segments as f32);
            center + vec2(a.sin(), -a.cos()) * radius
        })
        .collect()
}

/// A polyline with round ends, like JUCE's rounded `PathStrokeType`.
fn rounded_line(ui: &Ui, points: Vec<Pos2>, width: f32, color: Color32) {
    if let (Some(&first), Some(&last)) = (points.first(), points.last()) {
        ui.painter().add(EguiShape::line(points, Stroke::new(width, color)));
        ui.painter().circle_filled(first, width * 0.5, color);
        ui.painter().circle_filled(last, width * 0.5, color);
    }
}

// --- Panel ------------------------------------------------------------------

/// Surface fill, 1 px border, radius 8, with its title in the top-left
/// corner (14 pt bold, uppercase, letter-spaced, muted).
pub fn panel(ui: &Ui, rect: Rect, title: &str) {
    let painter = ui.painter();
    painter.rect_filled(rect, theme::PANEL_RADIUS, theme::SURFACE);
    painter.rect_stroke(
        rect.shrink(0.5),
        theme::PANEL_RADIUS,
        Stroke::new(1.0, theme::BORDER),
        egui::StrokeKind::Inside,
    );
    if !title.is_empty() {
        spaced_text(
            ui,
            rect.left_top() + vec2(12.0, 6.0 + 9.0),
            Align2::LEFT_CENTER,
            &title.to_uppercase(),
            theme::font(ui.ctx(), 13.0, Weight::Bold),
            theme::TEXT_MUTED,
            1.0,
        );
    }
}

// --- Knob -------------------------------------------------------------------

/// 270° arc, with the gap at the bottom.
const KNOB_START: f32 = -0.75 * PI;
const KNOB_END: f32 = 0.75 * PI;
const LABEL_HEIGHT: f32 = 17.0;
const LABEL_GAP: f32 = 2.0;
const VALUE_HEIGHT: f32 = 16.0;
/// Height a knob with its label and value needs.
pub const KNOB_CELL_HEIGHT: f32 = LABEL_HEIGHT + LABEL_GAP + theme::KNOB_SIZE + VALUE_HEIGHT;

/// A knob with its label above and its value below, centred in `rect`.
///
/// Vertical drag, 150 px for the full range, Shift for fine (x10).
/// Double-click returns to the default.
pub fn knob<P: Params>(
    ui: &mut Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    label: &str,
    rect: Rect,
) -> Response {
    let id = id.into();
    let cell = Rect::from_center_size(rect.center(), vec2(rect.width(), KNOB_CELL_HEIGHT));
    let label_rect = Rect::from_min_size(cell.min, vec2(cell.width(), LABEL_HEIGHT));
    let knob_rect = Rect::from_center_size(
        egui::pos2(
            cell.center().x,
            label_rect.bottom() + LABEL_GAP + theme::KNOB_SIZE * 0.5,
        ),
        vec2(theme::KNOB_SIZE, theme::KNOB_SIZE),
    );

    let response = ui.interact(knob_rect, ui.scope_id().with(("knob", id)), Sense::click_and_drag());
    let mut value = state.get_param(id);

    // Dragging accumulates in egui's memory rather than re-reading the
    // parameter, which the host may round or lag behind the pointer.
    let drag_id = response.id.with("drag");
    if response.drag_started() {
        state.begin_edit(id);
        ui.memory_mut(|m| m.data.insert_temp(drag_id, value));
    }
    if response.dragged() {
        let pixels_for_full_range = if ui.input(|i| i.modifiers.shift) { 1500.0 } else { 150.0 };
        let start = ui.memory(|m| m.data.get_temp::<f32>(drag_id)).unwrap_or(value);
        let next = (start - response.drag_delta().y / pixels_for_full_range).clamp(0.0, 1.0);
        ui.memory_mut(|m| m.data.insert_temp(drag_id, next));
        if (next - value).abs() > 1e-6 {
            value = next;
            state.set_param(id, f64::from(value));
        }
    }
    if response.drag_stopped() {
        state.end_edit(id);
        ui.memory_mut(|m| m.data.remove_temp::<f32>(drag_id));
    }
    if response.double_clicked()
        && let Some(info) = param_info(state, id)
    {
        let default = info.range.normalize(info.default_plain);
        set_normalized(state, id, default);
        #[allow(clippy::cast_possible_truncation)] // normalized, in 0..=1
        {
            value = default as f32;
        }
    }

    if ui.is_rect_visible(cell) {
        let active = response.hovered() || response.dragged();
        // Designed at 40x40, scaled to the knob size.
        let scale = theme::KNOB_SIZE / 40.0;
        let center = knob_rect.center();
        let arc_radius = 16.0 * scale;
        let stroke = 3.0 * scale;
        let angle = KNOB_START + value * (KNOB_END - KNOB_START);

        // Track, then the value arc in the accent.
        rounded_line(ui, arc(center, arc_radius, KNOB_START, KNOB_END), stroke, theme::BORDER);
        if angle - KNOB_START > 0.001 {
            rounded_line(ui, arc(center, arc_radius, KNOB_START, angle), stroke, theme::ACCENT);
        }
        // Body, outlined in the accent while hovered or dragged.
        let body_radius = 11.0 * scale;
        let painter = ui.painter();
        painter.circle_filled(center, body_radius, theme::BG);
        painter.circle_stroke(
            center,
            body_radius,
            Stroke::new(1.0, if active { theme::ACCENT } else { theme::BORDER }),
        );
        // Pointer.
        let direction = vec2(angle.sin(), -angle.cos());
        rounded_line(
            ui,
            vec![center + direction * 4.0 * scale, center + direction * 10.0 * scale],
            2.0 * scale,
            theme::TEXT,
        );

        painter.text(
            label_rect.center(),
            Align2::CENTER_CENTER,
            label,
            theme::font(ui.ctx(), 13.0, Weight::Regular),
            theme::TEXT_MUTED,
        );
        painter.text(
            egui::pos2(cell.center().x, knob_rect.bottom() + VALUE_HEIGHT * 0.5),
            Align2::CENTER_CENTER,
            state.format_param(id),
            theme::font(ui.ctx(), 12.0, Weight::Regular),
            if active { theme::TEXT } else { theme::TEXT_MUTED },
        );
    }
    response
}

// --- Segmented control ------------------------------------------------------

/// Pill-shaped segmented control for a choice parameter: one segment per
/// option, the selected one an accent pill with dark text.
pub fn segmented<P: Params>(
    ui: &mut Ui,
    state: &PluginContext<P>,
    id: impl Into<u32>,
    labels: &[&str],
    rect: Rect,
) {
    let id = id.into();
    let selected = index_of(state, id);
    let outline = rect.shrink(0.5);
    let inner = outline.shrink(2.0);
    #[allow(clippy::cast_precision_loss)] // a handful of segments
    let segment_width = inner.width() / labels.len() as f32;

    ui.painter().rect_stroke(
        outline,
        outline.height() * 0.5,
        Stroke::new(1.0, theme::BORDER),
        egui::StrokeKind::Inside,
    );
    for (i, label) in labels.iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let segment = Rect::from_min_size(
            inner.min + vec2(segment_width * i as f32, 0.0),
            vec2(segment_width, inner.height()),
        );
        let response = ui.interact(segment, ui.scope_id().with(("segment", id, i)), Sense::click());
        if response.clicked() && i != selected {
            set_index(state, id, i);
        }
        let on = i == selected;
        if on {
            ui.painter().rect_filled(segment, segment.height() * 0.5, theme::ACCENT);
        }
        let color = if on {
            theme::ON_ACCENT
        } else if response.hovered() {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };
        spaced_text(
            ui,
            segment.center(),
            Align2::CENTER_CENTER,
            label,
            theme::font(ui.ctx(), 12.0, Weight::Bold),
            color,
            0.6,
        );
    }
}

// --- Shape buttons ----------------------------------------------------------

/// One button per release shape, each drawing its curve. Like Adelie's wave
/// buttons: selected is an accent fill with a dark line; otherwise a
/// surface with a muted line, outlined in the accent on hover.
pub fn shape_buttons<P: Params>(ui: &mut Ui, state: &PluginContext<P>, id: impl Into<u32>, rect: Rect) {
    let id = id.into();
    let selected = index_of(state, id);
    let count = Shape::variant_count();
    let gap = 8.0;
    #[allow(clippy::cast_precision_loss)]
    let width = (rect.width() - gap * (count - 1) as f32) / count as f32;

    for (i, name) in Shape::variant_names().iter().enumerate() {
        #[allow(clippy::cast_precision_loss)]
        let button = Rect::from_min_size(
            rect.min + vec2((width + gap) * i as f32, 0.0),
            vec2(width, rect.height()),
        );
        let response = ui
            .interact(button, ui.scope_id().with(("shape", i)), Sense::click())
            .on_hover_text(*name);
        if response.clicked() && i != selected {
            set_index(state, id, i);
        }

        let on = i == selected;
        let hovered = response.hovered();
        let body = button.shrink(1.5);
        let painter = ui.painter();
        painter.rect_filled(
            body,
            theme::BUTTON_RADIUS,
            if on { theme::ACCENT } else { theme::SURFACE },
        );
        if !on {
            painter.rect_stroke(
                body,
                theme::BUTTON_RADIUS,
                Stroke::new(1.5, if hovered { theme::ACCENT } else { theme::BORDER }),
                egui::StrokeKind::Inside,
            );
        }
        let line = if on {
            theme::ON_ACCENT
        } else if hovered {
            theme::TEXT
        } else {
            theme::TEXT_MUTED
        };
        // The release curve at a middle bend, bottom-left to top-right.
        let area = body.shrink2(vec2(10.0, 8.0));
        let shape = Shape::from_index(i);
        let points = (0..=40)
            .map(|s| {
                #[allow(clippy::cast_precision_loss)]
                let p = s as f32 / 40.0;
                let g = dsp::shape_gain(p, 0.5, shape);
                egui::pos2(area.left() + p * area.width(), area.bottom() - g * area.height())
            })
            .collect();
        painter.add(EguiShape::line(points, Stroke::new(1.5, line)));
    }
}

// --- Envelope display -------------------------------------------------------

/// One cycle of the envelope, with `depth` applied: the curve in the
/// accent over a faint accent fill fading downwards. `playhead`, when the
/// host plays, marks where in the cycle the audio is.
pub fn envelope_display(ui: &Ui, rect: Rect, envelope: &Envelope, depth: f32, playhead: Option<f32>) {
    let painter = ui.painter();
    painter.rect_filled(rect, theme::DISPLAY_RADIUS, theme::BG);
    painter.rect_stroke(
        rect.shrink(0.5),
        theme::DISPLAY_RADIUS,
        Stroke::new(1.0, theme::BORDER),
        egui::StrokeKind::Inside,
    );

    let area = rect.shrink2(vec2(2.0, 8.0));
    let steps = area.width().max(2.0).round();
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a few hundred pixels
    let steps_n = steps as usize;
    let curve: Vec<Pos2> = (0..=steps_n)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let phase = (i as f32 / steps).min(0.9999);
            let gain = envelope.gain(phase, depth);
            egui::pos2(area.left() + phase * area.width(), area.bottom() - gain * area.height())
        })
        .collect();

    // Fill: one vertical strip per step, its top coloured by its height so
    // the accent fades from 25 % at the top of the display to nothing.
    let mut mesh = egui::Mesh::default();
    let fade = |y: f32| {
        let t = ((area.bottom() - y) / area.height()).clamp(0.0, 1.0);
        theme::ACCENT.gamma_multiply(0.25 * t)
    };
    for (i, p) in curve.iter().enumerate() {
        let base = egui::pos2(p.x, area.bottom());
        mesh.colored_vertex(*p, fade(p.y));
        mesh.colored_vertex(base, Color32::TRANSPARENT);
        if i > 0 {
            #[allow(clippy::cast_possible_truncation)] // a few hundred vertices
            let v = (i * 2) as u32;
            mesh.add_triangle(v - 2, v - 1, v);
            mesh.add_triangle(v - 1, v + 1, v);
        }
    }
    painter.add(mesh);
    painter.add(EguiShape::line(curve, Stroke::new(1.5, theme::ACCENT)));

    if let Some(phase) = playhead {
        let x = area.left() + phase * area.width();
        painter.line_segment(
            [egui::pos2(x, rect.top() + 1.0), egui::pos2(x, rect.bottom() - 1.0)],
            Stroke::new(1.0, theme::TEXT_MUTED.gamma_multiply(0.6)),
        );
    }
}
