//! Editor-style controls: number field with stepper, thin slider, switch,
//! check box, collapsible section with reset, tab bars.

use std::hash::Hash;
use std::ops::RangeInclusive;

use eframe::egui::{
    self, Color32, CornerRadius, FontId, Pos2, Rect, Response, RichText, Sense, Stroke, StrokeKind, Ui, Vec2,
};

use crate::theme::{self, icon};

pub const ROW_H: f32 = 26.0;
pub const LABEL_W: f32 = 78.0;

/// Options for [`number`].
#[derive(Clone, Copy)]
pub struct Num {
    pub step: f64,
    pub min: f64,
    pub max: f64,
    pub decimals: usize,
    pub suffix: &'static str,
    pub width: f32,
}

impl Num {
    pub fn new(range: RangeInclusive<f64>, step: f64) -> Self {
        Self {
            step,
            min: *range.start(),
            max: *range.end(),
            decimals: 0,
            suffix: "",
            width: 84.0,
        }
    }
    pub fn decimals(mut self, d: usize) -> Self {
        self.decimals = d;
        self
    }
    pub fn suffix(mut self, s: &'static str) -> Self {
        self.suffix = s;
        self
    }
    pub fn width(mut self, w: f32) -> Self {
        self.width = w;
        self
    }
    fn format(&self, v: f64) -> String {
        format!("{:.*}{}", self.decimals, v, self.suffix)
    }
}

/// Parses user input like "12.5", "12.5 s" or "50%".
pub fn parse_number(text: &str) -> Option<f64> {
    let cleaned: String = text
        .trim()
        .chars()
        .take_while(|c| c.is_ascii_digit() || matches!(c, '.' | '-' | '+' | ','))
        .collect();
    cleaned.replace(',', ".").parse().ok()
}

/// Number field: type a value, or use the ▲ ▼ stepper on its right.
pub fn number(ui: &mut Ui, id_salt: impl Hash + std::fmt::Debug, value: &mut f64, opts: Num) -> Response {
    let id = ui.make_persistent_id(id_salt);
    let edit_id = id.with("edit");
    let (rect, _) = ui.allocate_exact_size(Vec2::new(opts.width, ROW_H), Sense::hover());
    let stepper_w = 16.0;
    let text_rect = Rect::from_min_max(rect.min, Pos2::new(rect.right() - stepper_w, rect.bottom()));
    let up_rect = Rect::from_min_max(
        Pos2::new(rect.right() - stepper_w, rect.top()),
        Pos2::new(rect.right(), rect.center().y),
    );
    let down_rect = Rect::from_min_max(Pos2::new(rect.right() - stepper_w, rect.center().y), rect.max);

    // The background is filled in after the text field knows its state, but
    // must be drawn below it.
    let bg = ui.painter().add(egui::Shape::Noop);
    let editing = ui.memory(|m| m.has_focus(edit_id));
    let mut text = if editing {
        ui.data_mut(|d| d.get_temp::<String>(id))
            .unwrap_or_else(|| opts.format(*value))
    } else {
        opts.format(*value)
    };
    let edit = egui::TextEdit::singleline(&mut text)
        .id(edit_id)
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::symmetric(8, 0))
        .align(egui::Align2::LEFT_CENTER)
        .font(FontId::proportional(13.0));
    let edit_resp = ui.put(text_rect, edit);
    let mut changed = false;
    if edit_resp.changed() {
        ui.data_mut(|d| d.insert_temp(id, text.clone()));
    }
    if edit_resp.lost_focus() {
        if let Some(v) = parse_number(&text) {
            let v = v.clamp(opts.min, opts.max);
            if (v - *value).abs() > f64::EPSILON {
                *value = v;
                changed = true;
            }
        }
        ui.data_mut(|d| d.remove::<String>(id));
    }

    let up = ui.interact(up_rect, id.with("up"), Sense::click());
    let down = ui.interact(down_rect, id.with("down"), Sense::click());
    if up.clicked() {
        *value = (*value + opts.step).clamp(opts.min, opts.max);
        changed = true;
    }
    if down.clicked() {
        *value = (*value - opts.step).clamp(opts.min, opts.max);
        changed = true;
    }

    let painter = ui.painter();
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let border = if focused {
        theme::ACCENT
    } else if edit_resp.hovered() || up.hovered() || down.hovered() {
        theme::SURFACE_HI
    } else {
        theme::BORDER
    };
    painter.set(
        bg,
        egui::epaint::RectShape::new(
            rect,
            CornerRadius::same(4),
            theme::BG,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        ),
    );
    painter.line_segment(
        [
            Pos2::new(up_rect.left(), rect.top() + 4.0),
            Pos2::new(up_rect.left(), rect.bottom() - 4.0),
        ],
        Stroke::new(1.0, theme::BORDER),
    );
    for (r, resp, glyph) in [(up_rect, &up, icon::CARET_UP), (down_rect, &down, icon::CARET_DOWN)] {
        if resp.hovered() {
            painter.rect_filled(r.shrink(1.0), CornerRadius::same(2), theme::SURFACE_HI);
        }
        let color = if resp.hovered() {
            Color32::WHITE
        } else {
            theme::TEXT_DIM
        };
        painter.text(
            r.center(),
            egui::Align2::CENTER_CENTER,
            glyph,
            FontId::proportional(10.0),
            color,
        );
    }

    let mut resp = edit_resp.union(up).union(down);
    if changed {
        resp.mark_changed();
    }
    resp
}

/// Thin track with a round white knob.
pub fn slider(ui: &mut Ui, value: &mut f64, range: RangeInclusive<f64>, width: f32) -> Response {
    let (min, max) = (*range.start(), *range.end());
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(width.max(40.0), ROW_H), Sense::click_and_drag());
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width() - 14.0, 3.0));
    if (resp.dragged() || resp.clicked())
        && let Some(p) = resp.interact_pointer_pos()
    {
        let t = ((p.x - track.left()) / track.width()).clamp(0.0, 1.0) as f64;
        let v = min + t * (max - min);
        if (v - *value).abs() > f64::EPSILON {
            *value = v;
            resp.mark_changed();
        }
    }
    let t = if max > min {
        ((*value - min) / (max - min)).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let knob_x = track.left() + t * track.width();
    let painter = ui.painter();
    painter.rect_filled(track, CornerRadius::same(2), theme::SURFACE_HI);
    painter.rect_filled(
        Rect::from_min_max(track.min, Pos2::new(knob_x, track.bottom())),
        CornerRadius::same(2),
        theme::TEXT,
    );
    let active = resp.hovered() || resp.dragged();
    let r = if active { 7.5 } else { 6.5 };
    let center = Pos2::new(knob_x, track.center().y);
    painter.circle_filled(center + Vec2::new(0.0, 1.0), r + 1.0, Color32::from_black_alpha(90));
    painter.circle_filled(center, r, Color32::WHITE);
    if resp.dragged() {
        painter.circle_stroke(center, r + 3.0, Stroke::new(2.0, theme::ACCENT.linear_multiply(0.5)));
    }
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp
}

/// `label  [slider ........]  [number ▲▼]` on one row. Returns true when changed.
pub fn slider_row(ui: &mut Ui, label: &str, value: &mut f64, range: RangeInclusive<f64>, opts: Num) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        field_label(ui, label);
        let width = ui.available_width() - opts.width - ui.spacing().item_spacing.x;
        changed |= slider(ui, value, range.clone(), width).changed();
        changed |= number(ui, (label, "num"), value, opts).changed();
    });
    changed
}

/// Fixed-width dim label at the start of a row.
pub fn field_label(ui: &mut Ui, text: &str) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(LABEL_W, ROW_H), Sense::hover());
    ui.painter().text(
        rect.left_center(),
        egui::Align2::LEFT_CENTER,
        text,
        FontId::proportional(13.0),
        theme::TEXT_DIM,
    );
}

/// iOS-style switch.
pub fn switch(ui: &mut Ui, on: &mut bool) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(Vec2::new(34.0, 18.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let t = ui.ctx().animate_bool_responsive(resp.id, *on);
    let painter = ui.painter();
    let fill = theme::SURFACE_HI.lerp_to_gamma(theme::ACCENT, t);
    painter.rect_filled(rect, CornerRadius::same(9), fill);
    let x = egui::lerp((rect.left() + 9.0)..=(rect.right() - 9.0), t);
    painter.circle_filled(Pos2::new(x, rect.center().y), 7.0, Color32::WHITE);
    resp
}

/// Square check box with a label.
pub fn check(ui: &mut Ui, on: &mut bool, label: impl Into<String>) -> Response {
    let label = label.into();
    let galley = ui
        .painter()
        .layout_no_wrap(label, FontId::proportional(13.5), theme::TEXT);
    let size = Vec2::new(16.0 + 10.0 + galley.size().x, ROW_H);
    let (rect, mut resp) = ui.allocate_exact_size(size, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let boxr = Rect::from_center_size(Pos2::new(rect.left() + 8.0, rect.center().y), Vec2::splat(16.0));
    let painter = ui.painter();
    if *on {
        painter.rect_filled(boxr, CornerRadius::same(4), theme::ACCENT);
        painter.text(
            boxr.center(),
            egui::Align2::CENTER_CENTER,
            icon::CHECK,
            FontId::proportional(12.0),
            Color32::from_rgb(0x06, 0x1A, 0x1C),
        );
    } else {
        let stroke = if resp.hovered() { theme::TEXT_DIM } else { theme::BORDER };
        painter.rect(
            boxr,
            CornerRadius::same(4),
            theme::BG,
            Stroke::new(1.5, stroke),
            StrokeKind::Inside,
        );
    }
    painter.galley(
        Pos2::new(boxr.right() + 10.0, rect.center().y - galley.size().y / 2.0),
        galley,
        theme::TEXT,
    );
    resp
}

pub struct Section {
    pub reset: bool,
}

/// Collapsible section: `▾ Title ........ ↺`, then the body, then a divider.
pub fn section(ui: &mut Ui, title: &str, resettable: bool, add: impl FnOnce(&mut Ui)) -> Section {
    let id = ui.make_persistent_id(("section", title));
    let mut open = ui.data_mut(|d| *d.get_persisted_mut_or(id, true));
    let mut reset = false;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        let caret = if open { icon::CARET_DOWN } else { icon::CARET_RIGHT };
        let header = egui::Button::new(RichText::new(format!("{title}  {caret}")).font(theme::heading(13.5)))
            .frame_when_inactive(false);
        if ui.add(header).clicked() {
            open = !open;
            ui.data_mut(|d| d.insert_persisted(id, open));
        }
        if resettable {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                reset = ui
                    .add(theme::icon_button(icon::ARROW_COUNTER_CLOCKWISE))
                    .on_hover_text("Reset")
                    .clicked();
            });
        }
    });
    if open {
        ui.add_space(2.0);
        add(ui);
    }
    ui.add_space(8.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().line_segment(
        [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
        Stroke::new(1.0, theme::BORDER),
    );
    ui.add_space(4.0);
    Section { reset }
}

/// Text tabs; the active one is accent-colored. Returns true when changed.
pub fn text_tabs(ui: &mut Ui, current: &mut usize, labels: &[&str]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        for (i, label) in labels.iter().enumerate() {
            let active = *current == i;
            let color = if active { theme::ACCENT } else { theme::TEXT };
            let resp = ui.add(
                egui::Label::new(RichText::new(*label).font(theme::heading(14.0)).color(color)).sense(Sense::click()),
            );
            if active {
                let r = resp.rect;
                ui.painter().line_segment(
                    [
                        Pos2::new(r.left(), r.bottom() + 6.0),
                        Pos2::new(r.right(), r.bottom() + 6.0),
                    ],
                    Stroke::new(2.0, theme::ACCENT),
                );
            }
            if resp.clicked() && !active {
                *current = i;
                changed = true;
            }
            if resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    });
    changed
}

/// Icon-over-label category tabs (left panel).
pub fn category_tabs(ui: &mut Ui, current: &mut usize, items: &[(&str, &str)]) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        for (i, (glyph, label)) in items.iter().enumerate() {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(62.0, 48.0), Sense::click());
            let active = *current == i;
            if resp.clicked() {
                *current = i;
            }
            let painter = ui.painter();
            if active {
                painter.rect_filled(rect, CornerRadius::same(6), theme::ACCENT_DARK);
            } else if resp.hovered() {
                painter.rect_filled(rect, CornerRadius::same(6), theme::SURFACE);
            }
            let color = if active {
                theme::ACCENT
            } else if resp.hovered() {
                Color32::WHITE
            } else {
                theme::TEXT
            };
            painter.text(
                rect.center() - Vec2::new(0.0, 8.0),
                egui::Align2::CENTER_CENTER,
                *glyph,
                FontId::proportional(19.0),
                color,
            );
            painter.text(
                rect.center() + Vec2::new(0.0, 13.0),
                egui::Align2::CENTER_CENTER,
                *label,
                FontId::proportional(11.5),
                color,
            );
        }
    });
}

/// Small rounded label drawn over thumbnails.
pub fn badge(painter: &egui::Painter, pos: Pos2, align: egui::Align2, text: &str) {
    let galley = painter.layout_no_wrap(text.to_string(), FontId::proportional(10.5), Color32::WHITE);
    let size = galley.size() + Vec2::new(8.0, 2.0);
    let rect = align.anchor_size(pos, size);
    painter.rect_filled(rect, CornerRadius::same(3), Color32::from_black_alpha(170));
    painter.galley(rect.min + Vec2::new(4.0, 1.0), galley, Color32::WHITE);
}

/// A sunken box (the app's background colour) for a list inside a dialog.
pub fn well(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .fill(theme::BG)
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

/// The dialog's two buttons, on the right: the main one last. Returns which was clicked.
pub fn dialog_buttons(ui: &mut egui::Ui, yes: &str, no: &str) -> (bool, bool) {
    ui.add_space(16.0);
    let row = Vec2::new(ui.available_width(), 30.0);
    ui.allocate_ui_with_layout(row, egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let yes = ui.add(theme::primary_button(yes)).clicked();
        let no = ui.add(theme::secondary_button(no)).clicked();
        (yes, no)
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_numbers_with_units() {
        assert_eq!(parse_number("12.5"), Some(12.5));
        assert_eq!(parse_number(" 50% "), Some(50.0));
        assert_eq!(parse_number("3,25 s"), Some(3.25));
        assert_eq!(parse_number("-40"), Some(-40.0));
        assert_eq!(parse_number("abc"), None);
    }

    #[test]
    fn stepper_and_typing_change_the_value() {
        let ctx = egui::Context::default();
        let mut value = 10.0;
        let opts = Num::new(0.0..=20.0, 5.0);
        // A frame to lay out the field, then click ▲ twice (clamped at 20).
        let run = |ctx: &egui::Context, value: &mut f64, input: egui::RawInput| {
            let mut rect = Rect::NOTHING;
            let mut output = ctx.run_ui(input, |ui| {
                egui::CentralPanel::default().show(ui, |ui| {
                    let r = number(ui, "n", value, opts);
                    rect = r.rect;
                });
            });
            output.textures_delta.clear();
            rect
        };
        let rect = run(&ctx, &mut value, egui::RawInput::default());
        let up = Pos2::new(rect.right() - 8.0, rect.top() + 6.0);
        for _ in 0..3 {
            let press = |pressed| egui::Event::PointerButton {
                pos: up,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            run(
                &ctx,
                &mut value,
                egui::RawInput {
                    events: vec![egui::Event::PointerMoved(up), press(true)],
                    ..Default::default()
                },
            );
            run(
                &ctx,
                &mut value,
                egui::RawInput {
                    events: vec![press(false)],
                    ..Default::default()
                },
            );
        }
        assert_eq!(value, 20.0);
    }
}
