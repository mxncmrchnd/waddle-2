//! The UI language shared with Adelie and rackhopper: palette, fonts and
//! sizes. Colours always come from here, never written inline.
//!
//! Palette taken from the rockhopper penguin: slate dark backgrounds, white
//! text, the lemon-yellow crest as the accent, the red eye used sparingly.
//! Values match Adelie's `Palette::dark()` and rackhopper's CSS variables.

use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, FontTweak};

// --- Palette ----------------------------------------------------------------

/// Window background, knob body, displays.
pub const BG: Color32 = Color32::from_rgb(0x13, 0x17, 0x1c);
/// Panels, buttons.
pub const SURFACE: Color32 = Color32::from_rgb(0x1c, 0x22, 0x29);
/// Panel and button borders, knob track.
pub const BORDER: Color32 = Color32::from_rgb(0x2e, 0x37, 0x41);
/// Main text, knob pointer.
pub const TEXT: Color32 = Color32::from_rgb(0xee, 0xf1, 0xf4);
/// Labels, values, panel titles.
pub const TEXT_MUTED: Color32 = Color32::from_rgb(0x98, 0xa3, 0xaf);
/// Value arcs, selected and on states, hover and focus.
pub const ACCENT: Color32 = Color32::from_rgb(0xf2, 0xd2, 0x30);
/// Text and lines drawn on an accent fill.
pub const ON_ACCENT: Color32 = Color32::from_rgb(0x13, 0x17, 0x1c);
/// Top strip, dark so the white logo reads on it.
pub const HEADER_BG: Color32 = Color32::from_rgb(0x0b, 0x0e, 0x12);
/// Text on the top strip.
pub const HEADER_TEXT: Color32 = Color32::from_rgb(0xee, 0xf1, 0xf4);

// --- Sizes ------------------------------------------------------------------

/// Every knob is drawn at this size.
pub const KNOB_SIZE: f32 = 48.0;
pub const DISPLAY_RADIUS: f32 = 4.0;
pub const BUTTON_RADIUS: f32 = 6.0;

// --- Fonts ------------------------------------------------------------------

/// Inter, the 18 pt static cuts (the optical size drawn for small text).
/// SIL Open Font License, see `assets/fonts/OFL.txt`.
pub const INTER_REGULAR: &[u8] = include_bytes!("../../assets/fonts/InterRegular.ttf");
const INTER_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/InterSemiBold.ttf");
const INTER_BOLD: &[u8] = include_bytes!("../../assets/fonts/InterBold.ttf");

#[derive(Clone, Copy)]
#[allow(dead_code)] // SemiBold: for buttons, as in Adelie, once the editor has them
pub enum Weight {
    Regular,
    SemiBold,
    Bold,
}

const SEMIBOLD_FAMILY: &str = "inter-semibold";
const BOLD_FAMILY: &str = "inter-bold";

/// Inter at `size` points in `weight`.
///
/// Falls back to Regular until [`install_fonts`] has taken effect, since
/// egui panics on a font family it doesn't know yet.
#[must_use]
pub fn font(ctx: &egui::Context, size: f32, weight: Weight) -> FontId {
    let family = match weight {
        Weight::Regular => FontFamily::Proportional,
        _ if !fonts_ready(ctx) => FontFamily::Proportional,
        Weight::SemiBold => FontFamily::Name(SEMIBOLD_FAMILY.into()),
        Weight::Bold => FontFamily::Name(BOLD_FAMILY.into()),
    };
    FontId::new(size, family)
}

/// Id under which the pass that installed the fonts is remembered.
fn fonts_id() -> egui::Id {
    egui::Id::unique("waddle2-fonts-installed-at-pass")
}

/// Fonts set during a pass are only used from the next pass on.
fn fonts_ready(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<u64>(fonts_id()))
        .is_some_and(|pass| ctx.cumulative_pass_nr() > pass)
}

/// Load Inter in its three weights, once per egui context.
///
/// Truce's `with_font` only loads one font. Its Noto Music symbol fallback
/// is kept, tweaked as Truce does so its glyphs sit with the text.
pub fn install_fonts(ctx: &egui::Context) {
    if ctx.data(|d| d.get_temp::<u64>(fonts_id())).is_some() {
        return;
    }
    let mut fonts = FontDefinitions::default();
    let mut add = |name: &str, data: FontData| {
        fonts.font_data.insert(name.to_owned(), Arc::new(data));
    };
    add("inter-regular", FontData::from_static(INTER_REGULAR));
    add(SEMIBOLD_FAMILY, FontData::from_static(INTER_SEMIBOLD));
    add(BOLD_FAMILY, FontData::from_static(INTER_BOLD));
    add(
        "noto-music",
        FontData::from_static(truce_font::NOTO_MUSIC).tweak(FontTweak {
            scale: 1.4,
            y_offset_factor: -0.2,
            ..Default::default()
        }),
    );
    let family = |primary: &str| vec![primary.to_owned(), "noto-music".to_owned()];
    fonts.families.insert(FontFamily::Proportional, family("inter-regular"));
    fonts.families.insert(FontFamily::Monospace, family("inter-regular"));
    fonts.families.insert(FontFamily::Name(SEMIBOLD_FAMILY.into()), family(SEMIBOLD_FAMILY));
    fonts.families.insert(FontFamily::Name(BOLD_FAMILY.into()), family(BOLD_FAMILY));
    ctx.set_fonts(fonts);

    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| d.insert_temp(fonts_id(), pass));
    // Redo this pass with all three weights, so not even the first frame
    // shows the Regular fallback.
    ctx.request_discard("waddle2: fonts installed");
}

// --- Logo -------------------------------------------------------------------

/// The penguin logo, white on transparent (rackhopper's, downsized to
/// 144 px so it stays sharp at 36 pt up to 4x scaling).
const LOGO_PNG: &[u8] = include_bytes!("../../assets/images/logo.png");

/// The logo as a texture, decoded and uploaded once per egui context.
/// `None` if the PNG can't be decoded, so the header just goes without.
pub fn logo(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique("waddle2-logo");
    if let Some(texture) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(texture);
    }
    let image = decode_png(LOGO_PNG)?;
    let texture = ctx.load_texture("waddle2-logo", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

/// Decode an 8-bit RGBA PNG (what `assets/images/` holds) into an egui
/// image. Other pixel formats give `None`.
fn decode_png(bytes: &[u8]) -> Option<egui::ColorImage> {
    let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buf = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buf).ok()?;
    if info.color_type != png::ColorType::Rgba {
        return None;
    }
    let size = [info.width as usize, info.height as usize];
    Some(egui::ColorImage::from_rgba_unmultiplied(size, &buf[..info.buffer_size()]))
}

// --- egui visuals -----------------------------------------------------------

/// egui's own widgets (tooltips, text) in the palette.
#[must_use]
pub fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = SURFACE;
    v.window_stroke = egui::Stroke::new(1.0, BORDER);
    v.extreme_bg_color = BG;
    v.faint_bg_color = SURFACE;
    v.override_text_color = Some(TEXT);
    v.selection.bg_fill = ACCENT.gamma_multiply(0.35);
    v.selection.stroke = egui::Stroke::new(1.0, ACCENT);
    v.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, BORDER);
    v.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, TEXT_MUTED);
    v
}
