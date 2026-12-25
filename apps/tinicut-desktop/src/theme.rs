//! Dark look: palette, Inter font, Phosphor icons, widget style.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Vec2,
};
use eframe::epaint::text::{FontTweak, VariationCoords};

pub use egui_phosphor::regular as icon;

pub const BG: Color32 = Color32::from_rgb(0x12, 0x12, 0x15);
pub const PANEL: Color32 = Color32::from_rgb(0x1B, 0x1B, 0x1F);
pub const SURFACE: Color32 = Color32::from_rgb(0x24, 0x24, 0x2A);
pub const SURFACE_HI: Color32 = Color32::from_rgb(0x2E, 0x2E, 0x35);
pub const BORDER: Color32 = Color32::from_rgb(0x30, 0x30, 0x37);
pub const TEXT: Color32 = Color32::from_rgb(0xE8, 0xE8, 0xEC);
pub const TEXT_DIM: Color32 = Color32::from_rgb(0x8C, 0x8C, 0x96);
pub const ACCENT: Color32 = Color32::from_rgb(0x1F, 0xD5, 0xE0);
pub const ACCENT_DARK: Color32 = Color32::from_rgb(0x0B, 0x2E, 0x33);
pub const DANGER: Color32 = Color32::from_rgb(0xFF, 0x5C, 0x5C);
pub const SUCCESS: Color32 = Color32::from_rgb(0x4A, 0xDE, 0x80);

pub const CLIP_VIDEO: Color32 = Color32::from_rgb(0x24, 0x4A, 0x6E);
pub const CLIP_IMAGE: Color32 = Color32::from_rgb(0x4E, 0x3A, 0x7A);
pub const CLIP_AUDIO: Color32 = Color32::from_rgb(0x17, 0x4D, 0x3E);
pub const CLIP_TEXT: Color32 = Color32::from_rgb(0x7A, 0x4E, 0x1C);
pub const WAVE: Color32 = Color32::from_rgb(0x5E, 0xE6, 0xB4);

/// Font family for headings and emphasis (Inter at weight 600).
pub fn semibold() -> FontFamily {
    FontFamily::Name("semibold".into())
}

pub fn heading(size: f32) -> FontId {
    FontId::new(size, semibold())
}

pub fn install(ctx: &egui::Context) {
    install_fonts(ctx);
    ctx.set_visuals(visuals());
    ctx.global_style_mut(|style| {
        style.text_styles = [
            (TextStyle::Small, FontId::proportional(11.0)),
            (TextStyle::Body, FontId::proportional(13.5)),
            (TextStyle::Button, FontId::proportional(13.5)),
            (TextStyle::Heading, heading(16.0)),
            (TextStyle::Monospace, FontId::monospace(12.5)),
        ]
        .into();
        let s = &mut style.spacing;
        s.item_spacing = Vec2::new(8.0, 7.0);
        s.button_padding = Vec2::new(10.0, 5.0);
        s.interact_size.y = 26.0;
        s.slider_width = 150.0;
        s.combo_width = 120.0;
    });
}

fn install_fonts(ctx: &egui::Context) {
    const INTER: &[u8] = include_bytes!("../fonts/Inter-Variable.ttf");
    let mut fonts = FontDefinitions::default();

    let weighted = |weight: f32| {
        let mut data = FontData::from_static(INTER);
        data.tweak = FontTweak {
            coords: VariationCoords::new([("wght", weight)]),
            ..Default::default()
        };
        data
    };
    fonts.font_data.insert("inter".into(), weighted(430.0).into());
    fonts.font_data.insert("inter-semibold".into(), weighted(600.0).into());

    // Inter first; egui's default fonts stay as fallbacks (symbols, emoji).
    let fallback = fonts
        .families
        .get(&FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    fonts
        .families
        .get_mut(&FontFamily::Proportional)
        .unwrap()
        .insert(0, "inter".into());
    let mut bold = vec!["inter-semibold".to_string()];
    bold.extend(fallback);
    fonts.families.insert(semibold(), bold);

    // Icons as a fallback font. Inter ships without its Private Use Area glyphs
    // (see fonts/README.md), so the Phosphor codepoints fall through to it.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    fonts.families.get_mut(&semibold()).unwrap().push("phosphor".into());
    ctx.set_fonts(fonts);
}

fn visuals() -> egui::Visuals {
    let mut v = egui::Visuals::dark();
    v.panel_fill = PANEL;
    v.window_fill = SURFACE;
    v.extreme_bg_color = BG;
    v.faint_bg_color = SURFACE;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = ACCENT.linear_multiply(0.35);
    v.selection.stroke = Stroke::new(1.0, ACCENT);
    v.window_stroke = Stroke::new(1.0, BORDER);
    v.window_corner_radius = CornerRadius::same(10);
    v.menu_corner_radius = CornerRadius::same(8);
    v.slider_trailing_fill = true;

    let radius = CornerRadius::same(6);
    let w = &mut v.widgets;
    w.noninteractive.bg_fill = PANEL;
    w.noninteractive.weak_bg_fill = PANEL;
    w.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    w.noninteractive.fg_stroke = Stroke::new(1.0, TEXT_DIM);
    w.noninteractive.corner_radius = radius;

    w.inactive.bg_fill = SURFACE;
    w.inactive.weak_bg_fill = SURFACE;
    w.inactive.bg_stroke = Stroke::NONE;
    w.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    w.inactive.corner_radius = radius;

    w.hovered.bg_fill = SURFACE_HI;
    w.hovered.weak_bg_fill = SURFACE_HI;
    w.hovered.bg_stroke = Stroke::new(1.0, BORDER);
    w.hovered.fg_stroke = Stroke::new(1.0, Color32::WHITE);
    w.hovered.corner_radius = radius;
    w.hovered.expansion = 0.0;

    w.active.bg_fill = ACCENT_DARK;
    w.active.weak_bg_fill = ACCENT_DARK;
    w.active.bg_stroke = Stroke::new(1.0, ACCENT);
    w.active.fg_stroke = Stroke::new(1.0, ACCENT);
    w.active.corner_radius = radius;
    w.active.expansion = 0.0;

    w.open.bg_fill = SURFACE_HI;
    w.open.weak_bg_fill = SURFACE_HI;
    w.open.corner_radius = radius;
    v
}

/// Frame of every dialog: the panels' colour, a thin border and a soft shadow, so it sits on the app's look.
pub fn dialog_frame() -> egui::Frame {
    egui::Frame::new()
        .fill(PANEL)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(egui::Margin::same(20))
        .shadow(egui::Shadow {
            offset: [0, 10],
            blur: 30,
            spread: 0,
            color: Color32::from_black_alpha(120),
        })
}

/// The second choice next to a [`primary_button`] (Cancel, Don't add), the same height.
pub fn secondary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(text.into()).font(heading(13.5)))
        .fill(SURFACE)
        .corner_radius(CornerRadius::same(7))
        .min_size(Vec2::new(0.0, 30.0))
}

/// Filled accent button (primary action, e.g. Export).
pub fn primary_button(text: impl Into<String>) -> egui::Button<'static> {
    egui::Button::new(
        egui::RichText::new(text.into())
            .font(heading(13.5))
            .color(Color32::from_rgb(0x06, 0x1A, 0x1C)),
    )
    .fill(ACCENT)
    .corner_radius(CornerRadius::same(7))
    .min_size(Vec2::new(0.0, 30.0))
}

/// Borderless icon button with a hover background.
pub fn icon_button(glyph: &str) -> egui::Button<'static> {
    egui::Button::new(egui::RichText::new(glyph.to_string()).size(17.0))
        .frame_when_inactive(false)
        .min_size(Vec2::splat(30.0))
}

/// Icon + label button without a resting background.
pub fn tool_button(glyph: &str, label: &str) -> egui::Button<'static> {
    egui::Button::new(format!("{glyph}  {label}")).frame_when_inactive(false)
}
