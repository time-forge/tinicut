//! The Export dialog: pick the size and quality to render at, then where to save. The settings picker is shared
//! with the dialog that asks the user about an agent's export.

use eframe::egui::{self, CornerRadius, FontId, RichText, Sense, Stroke, Vec2};
use tinicut_model::{Output, Quality, Resolution};

use crate::app::StudioApp;
use crate::export::EXPORT_EXTENSION;
use crate::theme;
use crate::widgets;

/// What an export renders at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ExportSettings {
    pub resolution: Resolution,
    pub quality: Quality,
}

impl ExportSettings {
    /// Video bitrate (kbit/s) for a project of this `output`.
    pub fn video_kbps(&self, output: &Output) -> u32 {
        let (width, height) = self.resolution.size(output);
        self.quality.video_kbps(width, height, output.fps)
    }
}

/// About how big the file gets: `"About 36 MB · 12 Mbit/s"` (the sound adds a little).
pub fn estimate(settings: &ExportSettings, output: &Output, seconds: f64) -> String {
    let kbps = settings.video_kbps(output);
    let megabytes = f64::from(kbps) * seconds / 8.0 / 1000.0;
    let size = if megabytes >= 1000.0 {
        format!("{:.1} GB", megabytes / 1000.0)
    } else {
        format!("{} MB", megabytes.ceil().max(1.0))
    };
    format!("About {size} · {} Mbit/s", f64::from(kbps) / 1000.0)
}

/// Resolution rows, quality choice and the size estimate. Returns whether anything changed.
pub fn settings_picker(ui: &mut egui::Ui, settings: &mut ExportSettings, output: &Output, seconds: f64) -> bool {
    let before = *settings;
    resolution_picker(ui, &mut settings.resolution, output);
    ui.add_space(10.0);
    ui.label(RichText::new("Quality").small().color(theme::TEXT_DIM));
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let width = (ui.available_width() - 6.0) / 2.0;
        for q in Quality::ALL {
            let selected = settings.quality == q;
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, q.label()));
            choice_background(ui, rect, selected, resp.hovered());
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                q.label(),
                theme::heading(13.0),
                if selected { theme::ACCENT } else { theme::TEXT },
            );
            if resp.clicked() {
                settings.quality = q;
            }
        }
    });
    ui.add_space(6.0);
    ui.label(
        RichText::new(estimate(settings, output, seconds))
            .small()
            .color(theme::TEXT_DIM),
    );
    *settings != before
}

/// The look of a choice: accent outline when selected, a soft fill on hover.
fn choice_background(ui: &egui::Ui, rect: egui::Rect, selected: bool, hovered: bool) {
    if selected {
        ui.painter().rect(
            rect,
            CornerRadius::same(7),
            theme::ACCENT_DARK,
            Stroke::new(1.0, theme::ACCENT),
            egui::StrokeKind::Inside,
        );
    } else if hovered {
        ui.painter().rect_filled(rect, CornerRadius::same(7), theme::SURFACE);
    }
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
}

/// The sizes worth offering for a project of this `output`: its own, then each preset that differs from it and
/// fits the frame limit.
pub fn offered(output: &Output) -> Vec<Resolution> {
    let own = (output.width, output.height);
    Resolution::ALL
        .into_iter()
        .filter(|r| *r == Resolution::Project || (r.fits(output) && r.size(output) != own))
        .collect()
}

/// One row per offered size: a dot, the name and the pixel size.
fn resolution_picker(ui: &mut egui::Ui, choice: &mut Resolution, output: &Output) {
    ui.label(RichText::new("Resolution").small().color(theme::TEXT_DIM));
    ui.spacing_mut().item_spacing.y = 4.0;
    for r in offered(output) {
        let selected = *choice == r;
        let (w, h) = r.size(output);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 34.0), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, selected, r.label()));
        choice_background(ui, rect, selected, resp.hovered());
        let painter = ui.painter();
        let dot = rect.left_center() + Vec2::new(16.0, 0.0);
        painter.circle_stroke(
            dot,
            6.0,
            Stroke::new(1.5, if selected { theme::ACCENT } else { theme::TEXT_DIM }),
        );
        if selected {
            painter.circle_filled(dot, 3.0, theme::ACCENT);
        }
        painter.text(
            rect.left_center() + Vec2::new(32.0, 0.0),
            egui::Align2::LEFT_CENTER,
            r.label(),
            theme::heading(13.0),
            theme::TEXT,
        );
        painter.text(
            rect.right_center() - Vec2::new(12.0, 0.0),
            egui::Align2::RIGHT_CENTER,
            format!("{w} × {h}"),
            FontId::monospace(12.0),
            theme::TEXT_DIM,
        );
        if resp.clicked() {
            *choice = r;
        }
    }
    let (w, h) = choice.size(output);
    if w * h > output.width * output.height {
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Larger than the project: it takes longer to render, and media smaller than this is enlarged.",
            )
            .small()
            .color(theme::TEXT_DIM),
        );
    }
}

impl StudioApp {
    /// The Export button's dialog, while `export_setup` holds the settings being chosen.
    pub fn export_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut choice) = self.export_setup else { return };
        let output = self.project.output.clone();
        let seconds = self.project.duration();
        let mut pick_file = false;
        let mut cancel = false;
        let modal = egui::Modal::new(egui::Id::unique("export-setup"))
            .frame(theme::dialog_frame())
            .show(ctx, |ui| {
                ui.set_width(400.0);
                ui.label(RichText::new("Export video").font(theme::heading(15.0)));
                ui.label(
                    RichText::new(format!("MP4 (H.264 + AAC) · {} fps", output.fps))
                        .small()
                        .color(theme::TEXT_DIM),
                );
                ui.add_space(12.0);
                settings_picker(ui, &mut choice, &output, seconds);
                (pick_file, cancel) = widgets::dialog_buttons(ui, "Export…", "Cancel");
            });
        self.export_setup = Some(choice);
        if cancel || modal.should_close() {
            self.export_setup = None;
            return;
        }
        if pick_file {
            let name = format!("{}.{EXPORT_EXTENSION}", self.project_name);
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("MP4", &[EXPORT_EXTENSION])
                .set_file_name(name)
                .save_file()
            {
                self.export_setup = None;
                self.start_export_to(path, choice);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(width: i32, height: i32) -> Output {
        Output {
            width,
            height,
            ..tinicut_model::Project::default().output
        }
    }

    #[test]
    fn the_estimate_reads_size_and_bitrate() {
        let hd = output(1920, 1080);
        let standard = ExportSettings::default();
        assert_eq!(estimate(&standard, &hd, 30.0), "About 45 MB · 12 Mbit/s");
        let uhd_high = ExportSettings {
            resolution: Resolution::Uhd,
            quality: Quality::High,
        };
        assert_eq!(estimate(&uhd_high, &hd, 600.0), "About 5.4 GB · 72 Mbit/s");
    }

    #[test]
    fn the_projects_own_size_is_offered_once() {
        assert_eq!(
            offered(&output(1920, 1080)),
            [Resolution::Project, Resolution::Hd, Resolution::Qhd, Resolution::Uhd],
            "1080p is the project's size"
        );
        assert_eq!(
            offered(&output(7680, 720)),
            [Resolution::Project],
            "nothing bigger fits"
        );
    }
}
