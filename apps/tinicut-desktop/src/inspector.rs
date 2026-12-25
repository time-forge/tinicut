//! Right-hand panel: properties of the selected clip, layer or project.
//!
//! Clips get tabs (Video / Audio / Effects ...), each a list of collapsible
//! sections with a reset button, built from the controls in `widgets`.

use eframe::egui::{self, RichText};
use tinicut_model::{Clip, ClipKind, MediaClip, Rect, TextClip};
use tinicut_store::ExportStatus;

use crate::app::StudioApp;
use crate::theme::{self, icon};
use crate::timeline_view::{fmt_time, kind_icon};
use crate::widgets::{Num, check, field_label, number, section, slider_row, switch, text_tabs};

/// (label, GStreamer bin description, is_audio)
pub const EFFECTS: &[(&str, &str, bool)] = &[
    ("Grayscale", "videobalance saturation=0", false),
    ("Brighter", "videobalance brightness=0.15", false),
    ("Contrast", "videobalance contrast=1.5", false),
    ("Vivid", "videobalance saturation=1.6", false),
    ("Sepia", "coloreffects preset=sepia", false),
    ("Flip H", "videoflip method=horizontal-flip", false),
    ("Flip V", "videoflip method=vertical-flip", false),
    ("Aging TV", "agingtv", false),
    ("Blur", "gaussianblur sigma=4", false),
    ("Echo", "audioecho delay=250000000 intensity=0.4 feedback=0.3", true),
];

/// Text colors offered as swatches (ARGB).
const SWATCHES: &[u32] = &[
    0xFFFFFFFF, 0xFF000000, 0xFFFFD54A, 0xFFFF5C5C, 0xFF1FD5E0, 0xFF4ADE80, 0xFFB388FF,
];

enum Action {
    Split,
    Delete,
    MoveLayer(bool),
    ExtractAudio,
}

/// Scale and center offset of a visual clip, relative to its fitted size.
///
/// `x` grows to the right and `y` grows upwards, in output pixels from the
/// frame center.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub scale_w: f64,
    pub scale_h: f64,
    pub x: f64,
    pub y: f64,
}

impl Transform {
    pub const IDENTITY: Self = Self {
        scale_w: 1.0,
        scale_h: 1.0,
        x: 0.0,
        y: 0.0,
    };
}

/// Size of the media when fitted inside the output frame, keeping its aspect.
pub fn base_size(aspect: Option<f32>, out_w: i32, out_h: i32) -> (f64, f64) {
    let (w, h) = (out_w as f64, out_h as f64);
    match aspect {
        Some(a) if a > 0.0 => {
            let a = a as f64;
            if w / h > a { (h * a, h) } else { (w, w / a) }
        }
        _ => (w, h),
    }
}

pub fn rect_to_transform(rect: Option<Rect>, base: (f64, f64), out_w: i32, out_h: i32) -> Transform {
    let Some(r) = rect else { return Transform::IDENTITY };
    let cx = r.x as f64 + r.width as f64 / 2.0;
    let cy = r.y as f64 + r.height as f64 / 2.0;
    Transform {
        scale_w: r.width as f64 / base.0,
        scale_h: r.height as f64 / base.1,
        x: cx - out_w as f64 / 2.0,
        y: out_h as f64 / 2.0 - cy,
    }
}

pub fn transform_to_rect(t: Transform, base: (f64, f64), out_w: i32, out_h: i32) -> Rect {
    let w = (base.0 * t.scale_w).max(2.0);
    let h = (base.1 * t.scale_h).max(2.0);
    let cx = out_w as f64 / 2.0 + t.x;
    let cy = out_h as f64 / 2.0 - t.y;
    Rect {
        x: (cx - w / 2.0).round() as i32,
        y: (cy - h / 2.0).round() as i32,
        width: w.round() as i32,
        height: h.round() as i32,
    }
}

fn header(ui: &mut egui::Ui, glyph: &str, title: &str, subtitle: Option<String>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(glyph).size(18.0).color(theme::ACCENT));
        ui.label(RichText::new(title).font(theme::heading(14.0)));
        if let Some(s) = subtitle {
            ui.add(egui::Label::new(RichText::new(s).small().color(theme::TEXT_DIM)).truncate());
        }
    });
    ui.add_space(6.0);
}

fn tab_bar(ui: &mut egui::Ui, current: &mut usize, labels: &[&str]) {
    if *current >= labels.len() {
        *current = 0;
    }
    ui.add_space(2.0);
    text_tabs(ui, current, labels);
    ui.add_space(8.0);
    let r = ui.available_rect_before_wrap();
    ui.painter()
        .hline(r.x_range(), r.top(), egui::Stroke::new(1.0, theme::BORDER));
    ui.add_space(6.0);
}

/// `label  X [number]  Y [number]`, e.g. a position.
fn pair_row(ui: &mut egui::Ui, label: &str, a: (&str, &mut f64), b: (&str, &mut f64), opts: Num) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        field_label(ui, label);
        let w = ((ui.available_width() - 2.0 * 12.0 - 3.0 * ui.spacing().item_spacing.x) / 2.0).max(60.0);
        for (caption, value) in [a, b] {
            ui.label(RichText::new(caption).color(theme::TEXT_DIM));
            changed |= number(ui, (label, caption), value, opts.width(w)).changed();
        }
    });
    changed
}

impl StudioApp {
    pub fn inspector(&mut self, ui: &mut egui::Ui) {
        let valid_clip = self
            .selected
            .filter(|&(l, c)| self.project.layers.get(l).is_some_and(|layer| c < layer.clips.len()));
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if let Some((l, c)) = valid_clip {
                self.clip_inspector(ui, l, c);
            } else if let Some(l) = self.selected_layer.filter(|&l| l < self.project.layers.len()) {
                self.layer_inspector(ui, l);
            } else {
                self.project_inspector(ui);
            }
        });
    }

    fn project_inspector(&mut self, ui: &mut egui::Ui) {
        let mut tab = 0;
        tab_bar(ui, &mut tab, &["Project"]);
        let duration = self.project.duration();
        let clips: usize = self.project.layers.iter().map(|l| l.clips.len()).sum();
        let (layers, library) = (self.project.layers.len(), self.project.library.len());
        let out = &mut self.project.output;
        section(ui, "Format", false, |ui| {
            let mut w = out.width as f64;
            let mut h = out.height as f64;
            if pair_row(ui, "Size", ("W", &mut w), ("H", &mut h), Num::new(16.0..=7680.0, 2.0)) {
                out.width = (w as i32).max(16) & !1;
                out.height = (h as i32).max(16) & !1;
            }
            ui.horizontal(|ui| {
                field_label(ui, "Frame rate");
                let mut fps = out.fps as f64;
                if number(
                    ui,
                    "fps",
                    &mut fps,
                    Num::new(1.0..=120.0, 1.0).suffix(" fps").width(110.0),
                )
                .changed()
                {
                    out.fps = fps as i32;
                }
            });
        });
        section(ui, "Overview", false, |ui| {
            for (label, value) in [
                ("Duration", fmt_time(duration)),
                ("Tracks", layers.to_string()),
                ("Clips", clips.to_string()),
                ("Library", library.to_string()),
            ] {
                ui.horizontal(|ui| {
                    field_label(ui, label);
                    ui.label(value);
                });
            }
        });
        if self.project_id.is_some() {
            let now = chrono::Utc::now();
            section(ui, "Exports", false, |ui| {
                if self.exports.is_empty() {
                    ui.label(RichText::new("Nothing exported yet.").color(theme::TEXT_DIM));
                }
                for e in &self.exports {
                    let (glyph, color, status) = match e.status {
                        ExportStatus::Running => (icon::SPINNER, theme::ACCENT, "Exporting"),
                        ExportStatus::Done => (icon::CHECK_CIRCLE, theme::SUCCESS, "Done"),
                        ExportStatus::Failed => (icon::WARNING_CIRCLE, theme::DANGER, "Failed"),
                        ExportStatus::Cancelled => (icon::PROHIBIT, theme::TEXT_DIM, "Cancelled"),
                    };
                    let file = e.output_path.rsplit('/').next().unwrap_or(&e.output_path).to_string();
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(glyph).size(16.0).color(color));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add(egui::Label::new(file).truncate())
                                .on_hover_text(e.error.as_deref().unwrap_or(&e.output_path));
                            let took = e
                                .elapsed_ms()
                                .map(|ms| format!(" · {:.1}s", ms as f64 / 1000.0))
                                .unwrap_or_default();
                            let line = format!(
                                "{status} · {}×{} · {}{took}",
                                e.format.width,
                                e.format.height,
                                crate::home::ago(e.started_at, now)
                            );
                            ui.label(RichText::new(line).small().color(theme::TEXT_DIM));
                        });
                    });
                }
            });
        }
        section(ui, "Tips", false, |ui| {
            for tip in [
                format!("{}  Drag media from the left panel onto a track.", icon::HAND_GRABBING),
                format!("{}  Upper tracks are drawn on top.", icon::STACK),
                format!(
                    "{}  Clips on one track must not overlap, except crossfades.",
                    icon::ARROWS_LEFT_RIGHT
                ),
                format!("{}  Space plays, S splits, T adds text, ⌘Z undoes.", icon::KEYBOARD),
            ] {
                ui.label(RichText::new(tip).color(theme::TEXT_DIM));
            }
        });
    }

    fn layer_inspector(&mut self, ui: &mut egui::Ui, l: usize) {
        let mut tab = 0;
        tab_bar(ui, &mut tab, &["Track"]);
        let count = self.project.layers.len();
        let layer = &mut self.project.layers[l];
        section(ui, "Basic", false, |ui| {
            ui.horizontal(|ui| {
                field_label(ui, "Name");
                ui.add(egui::TextEdit::singleline(&mut layer.name).desired_width(f32::INFINITY));
            });
            ui.horizontal(|ui| {
                field_label(ui, "Order");
                ui.label(format!("{} of {count} from the top", count - l));
            });
            ui.horizontal(|ui| {
                field_label(ui, "Clips");
                ui.label(format!("{} · ends at {}", layer.clips.len(), fmt_time(layer.end())));
            });
        });
        section(ui, "Options", false, |ui| {
            for (label, value) in [
                ("Crossfade overlapping clips", &mut layer.auto_transition),
                ("Hide video", &mut layer.hidden),
                ("Mute audio", &mut layer.muted),
            ] {
                ui.horizontal(|ui| {
                    ui.label(label);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| switch(ui, value));
                });
                ui.add_space(4.0);
            }
        });
    }

    fn clip_inspector(&mut self, ui: &mut egui::Ui, l: usize, c: usize) {
        let max_len = self.max_clip_len(l, c);
        let (out_w, out_h) = (self.project.output.width, self.project.output.height);
        let kind = self.project.layers[l].clips[c].kind();
        let aspect = self.project.layers[l].clips[c].media().and_then(|m| {
            self.media.request(&m.path, kind);
            self.media.aspect(&m.path)
        });
        let base = base_size(aspect, out_w, out_h);
        let labels: &[&str] = match kind {
            ClipKind::Video => &["Video", "Audio", "Effects"],
            ClipKind::Image => &["Image", "Effects"],
            ClipKind::Audio => &["Audio", "Effects"],
            ClipKind::Text => &["Text"],
        };
        let mut tab = self.inspector_tab;
        tab_bar(ui, &mut tab, labels);
        self.inspector_tab = tab;
        let tab = labels[tab];

        let clip = &self.project.layers[l].clips[c];
        let file = clip
            .media()
            .and_then(|m| m.path.file_name())
            .map(|n| n.to_string_lossy().into_owned());
        let title = match clip {
            Clip::Text(t) => t.text.lines().next().unwrap_or_default().to_string(),
            _ => clip.label(),
        };
        header(ui, kind_icon(kind), &title, file.filter(|f| *f != title));

        let uniform = &mut self.uniform_scale;
        let clip = &mut self.project.layers[l].clips[c];
        match (tab, &mut *clip) {
            ("Effects", Clip::Video(m) | Clip::Image(m) | Clip::Audio(m)) => effects_tab(ui, m, kind),
            ("Audio", Clip::Video(m) | Clip::Audio(m)) => audio_tab(ui, m),
            ("Video" | "Image", Clip::Video(m) | Clip::Image(m)) => {
                transform_section(ui, m, base, (out_w, out_h), uniform);
                blend_section(ui, m);
            }
            (_, Clip::Text(t)) => text_tab(ui, t),
            _ => {}
        }
        if tab != "Effects" {
            timing_section(ui, clip, max_len);
        }

        let mut action = None;
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui
                .add(theme::tool_button(icon::SCISSORS, "Split"))
                .on_hover_text("Split at playhead (S)")
                .clicked()
            {
                action = Some(Action::Split);
            }
            if kind == ClipKind::Video
                && ui
                    .add(theme::tool_button(icon::WAVEFORM, "Extract audio"))
                    .on_hover_text("Put the video's sound on its own track and mute the video")
                    .clicked()
            {
                action = Some(Action::ExtractAudio);
            }
            if ui
                .add(theme::icon_button(icon::ARROW_UP))
                .on_hover_text("Move clip to the track above")
                .clicked()
            {
                action = Some(Action::MoveLayer(true));
            }
            if ui
                .add(theme::icon_button(icon::ARROW_DOWN))
                .on_hover_text("Move clip to the track below")
                .clicked()
            {
                action = Some(Action::MoveLayer(false));
            }
            let delete = egui::Button::new(RichText::new(format!("{}  Delete", icon::TRASH)).color(theme::DANGER))
                .frame_when_inactive(false);
            if ui.add(delete).on_hover_text("Delete clip (⌫)").clicked() {
                action = Some(Action::Delete);
            }
        });
        match action {
            Some(Action::Split) => self.split_selected(),
            Some(Action::Delete) => self.delete_selected(),
            Some(Action::MoveLayer(up)) => self.move_clip_layer(up),
            Some(Action::ExtractAudio) => self.extract_audio_selected(),
            None => {}
        }
    }
}

fn transform_section(
    ui: &mut egui::Ui,
    m: &mut MediaClip,
    base: (f64, f64),
    (out_w, out_h): (i32, i32),
    uniform: &mut bool,
) {
    let before = rect_to_transform(m.rect, base, out_w, out_h);
    let mut t = before;
    let mut rotation = m.rotation.unwrap_or(0.0);
    let pct = Num::new(1.0..=500.0, 1.0).suffix("%");
    let s = section(ui, "Transform", true, |ui| {
        if *uniform {
            let mut scale = t.scale_w * 100.0;
            if slider_row(ui, "Scale", &mut scale, 1.0..=400.0, pct) {
                let ratio = if t.scale_w > 0.0 { t.scale_h / t.scale_w } else { 1.0 };
                t.scale_w = scale / 100.0;
                t.scale_h = t.scale_w * ratio;
            }
        } else {
            let (mut sw, mut sh) = (t.scale_w * 100.0, t.scale_h * 100.0);
            if slider_row(ui, "Scale W", &mut sw, 1.0..=400.0, pct) {
                t.scale_w = sw / 100.0;
            }
            if slider_row(ui, "Scale H", &mut sh, 1.0..=400.0, pct) {
                t.scale_h = sh / 100.0;
            }
        }
        ui.horizontal(|ui| {
            field_label(ui, "");
            switch(ui, uniform);
            ui.label("Uniform scale");
        });
        ui.add_space(4.0);
        let (w, h) = (out_w as f64, out_h as f64);
        let limit = 2.0 * w.max(h);
        pair_row(
            ui,
            "Position",
            ("X", &mut t.x),
            ("Y", &mut t.y),
            Num::new(-limit..=limit, 1.0),
        );
        if slider_row(
            ui,
            "Rotation",
            &mut rotation,
            -180.0..=180.0,
            Num::new(-180.0..=180.0, 1.0).suffix("°"),
        ) {
            m.rotation = Some(rotation);
        }
        ui.horizontal(|ui| {
            field_label(ui, "Align");
            let (half_w, half_h) = (base.0 * t.scale_w / 2.0, base.1 * t.scale_h / 2.0);
            let aligns = [
                (icon::ALIGN_LEFT, "Left", Some(half_w - w / 2.0), None),
                (icon::ALIGN_CENTER_HORIZONTAL, "Center horizontally", Some(0.0), None),
                (icon::ALIGN_RIGHT, "Right", Some(w / 2.0 - half_w), None),
                (icon::ALIGN_TOP, "Top", None, Some(h / 2.0 - half_h)),
                (icon::ALIGN_CENTER_VERTICAL, "Center vertically", None, Some(0.0)),
                (icon::ALIGN_BOTTOM, "Bottom", None, Some(half_h - h / 2.0)),
            ];
            for (glyph, tip, x, y) in aligns {
                if ui.add(theme::icon_button(glyph)).on_hover_text(tip).clicked() {
                    if let Some(x) = x {
                        t.x = x;
                    }
                    if let Some(y) = y {
                        t.y = y;
                    }
                }
            }
        });
    });
    if s.reset {
        m.rect = None;
        m.rotation = None;
    } else if t != before {
        m.rect = Some(transform_to_rect(t, base, out_w, out_h));
    }
}

fn blend_section(ui: &mut egui::Ui, m: &mut MediaClip) {
    let mut alpha = m.alpha.unwrap_or(1.0) * 100.0;
    let s = section(ui, "Blend", true, |ui| {
        if slider_row(
            ui,
            "Opacity",
            &mut alpha,
            0.0..=100.0,
            Num::new(0.0..=100.0, 1.0).suffix("%"),
        ) {
            m.alpha = Some(alpha / 100.0);
        }
    });
    if s.reset {
        m.alpha = None;
    }
}

fn audio_tab(ui: &mut egui::Ui, m: &mut MediaClip) {
    let mut volume = m.volume.unwrap_or(1.0) * 100.0;
    let s = section(ui, "Basic", true, |ui| {
        if slider_row(
            ui,
            "Volume",
            &mut volume,
            0.0..=200.0,
            Num::new(0.0..=200.0, 1.0).suffix("%"),
        ) {
            m.volume = Some(volume / 100.0);
        }
        ui.horizontal(|ui| {
            field_label(ui, "");
            let mut muted = volume <= 0.05;
            if switch(ui, &mut muted).changed() {
                m.volume = Some(if muted { 0.0 } else { 1.0 });
            }
            let glyph = if muted { icon::SPEAKER_SLASH } else { icon::SPEAKER_HIGH };
            ui.label(format!("{glyph}  Mute"));
        });
    });
    if s.reset {
        m.volume = None;
    }
}

fn effects_tab(ui: &mut egui::Ui, m: &mut MediaClip, kind: ClipKind) {
    let s = section(ui, "Effects", true, |ui| {
        for (name, desc, audio) in EFFECTS {
            let fits = match kind {
                ClipKind::Audio => *audio,
                ClipKind::Image => !*audio,
                _ => true,
            };
            if !fits {
                continue;
            }
            let mut on = m.effects.iter().any(|e| e == desc);
            ui.horizontal(|ui| {
                if check(ui, &mut on, *name).changed() {
                    if on {
                        m.effects.push(desc.to_string());
                    } else {
                        m.effects.retain(|e| e != desc);
                    }
                }
                let glyph = if *audio { icon::WAVEFORM } else { icon::SPARKLE };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(RichText::new(glyph).color(theme::TEXT_DIM));
                });
            });
        }
        // Custom effects typed into the project file.
        let custom: Vec<String> = m
            .effects
            .iter()
            .filter(|e| !EFFECTS.iter().any(|(_, d, _)| d == *e))
            .cloned()
            .collect();
        for e in custom {
            ui.horizontal(|ui| {
                if ui.add(theme::icon_button(icon::X)).clicked() {
                    m.effects.retain(|x| *x != e);
                }
                ui.label(RichText::new(e).monospace().color(theme::TEXT_DIM));
            });
        }
    });
    if s.reset {
        m.effects.clear();
    }
}

fn text_tab(ui: &mut egui::Ui, t: &mut TextClip) {
    section(ui, "Basic", false, |ui| {
        ui.add(
            egui::TextEdit::multiline(&mut t.text)
                .desired_rows(3)
                .desired_width(f32::INFINITY)
                .margin(egui::Margin::same(8)),
        );
        ui.add_space(6.0);
        let (family, size) = split_font(&t.font);
        let mut family = family.to_string();
        let mut size = size as f64;
        let mut changed = false;
        ui.horizontal(|ui| {
            field_label(ui, "Font");
            changed |= ui
                .add(egui::TextEdit::singleline(&mut family).desired_width(f32::INFINITY))
                .changed();
        });
        changed |= slider_row(ui, "Size", &mut size, 6.0..=200.0, Num::new(6.0..=300.0, 1.0));
        if changed {
            t.font = format!("{} {}", family.trim(), size.round() as u32);
        }
        ui.horizontal(|ui| {
            field_label(ui, "Color");
            for &c in SWATCHES {
                let (rect, resp) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
                let [r, g, b, a] = argb_to_rgba(c);
                ui.painter().rect_filled(
                    rect,
                    egui::CornerRadius::same(4),
                    egui::Color32::from_rgba_unmultiplied(r, g, b, a),
                );
                let stroke = if t.color == c {
                    egui::Stroke::new(2.0, theme::ACCENT)
                } else {
                    egui::Stroke::new(1.0, theme::BORDER)
                };
                ui.painter().rect_stroke(
                    rect.expand(1.5),
                    egui::CornerRadius::same(5),
                    stroke,
                    egui::StrokeKind::Inside,
                );
                if resp.clicked() {
                    t.color = c;
                }
            }
            let mut rgba = argb_to_rgba(t.color);
            if ui.color_edit_button_srgba_unmultiplied(&mut rgba).changed() {
                t.color = rgba_to_argb(rgba);
            }
        });
    });
    let s = section(ui, "Position", true, |ui| {
        let pct = Num::new(0.0..=100.0, 1.0).suffix("%");
        let (mut x, mut y) = (t.x * 100.0, t.y * 100.0);
        if slider_row(ui, "X", &mut x, 0.0..=100.0, pct) {
            t.x = x / 100.0;
        }
        if slider_row(ui, "Y", &mut y, 0.0..=100.0, pct) {
            t.y = y / 100.0;
        }
        ui.horizontal(|ui| {
            field_label(ui, "Preset");
            for (glyph, tip, y) in [
                (icon::ALIGN_TOP, "Top", 0.1),
                (icon::ALIGN_CENTER_VERTICAL, "Center", 0.5),
                (icon::ALIGN_BOTTOM, "Bottom", 0.9),
            ] {
                let on = (t.x - 0.5).abs() < 1e-6 && (t.y - y).abs() < 1e-6;
                if ui
                    .add(theme::icon_button(glyph).selected(on))
                    .on_hover_text(tip)
                    .clicked()
                {
                    t.x = 0.5;
                    t.y = y;
                }
            }
        });
    });
    if s.reset {
        t.x = 0.5;
        t.y = 0.5;
    }
}

fn timing_section(ui: &mut egui::Ui, clip: &mut Clip, max_len: Option<f64>) {
    let secs = |max: f64| Num::new(0.0..=max, 0.1).decimals(2).suffix(" s").width(120.0);
    section(ui, "Timing", false, |ui| {
        let (mut start, mut duration) = clip.span();
        ui.horizontal(|ui| {
            field_label(ui, "Start");
            if number(ui, "start", &mut start, secs(36_000.0)).changed() {
                clip.set_start(start);
            }
        });
        ui.horizontal(|ui| {
            field_label(ui, "Duration");
            let opts = Num {
                min: 0.1,
                ..secs(max_len.unwrap_or(36_000.0))
            };
            if number(ui, "duration", &mut duration, opts).changed() {
                clip.set_duration(duration);
            }
        });
        if let Clip::Video(m) | Clip::Audio(m) = clip {
            ui.horizontal(|ui| {
                field_label(ui, "Trim start");
                number(ui, "inpoint", &mut m.inpoint, secs(36_000.0))
                    .on_hover_text("Skip this much of the source media");
            });
        }
    });
}

/// "Sans Bold 40" -> ("Sans Bold", 40)
fn split_font(font: &str) -> (&str, u32) {
    match font.rsplit_once(' ') {
        Some((family, size)) if size.parse::<u32>().is_ok() => (family, size.parse().unwrap()),
        _ => (font, 40),
    }
}

fn argb_to_rgba(c: u32) -> [u8; 4] {
    let [a, r, g, b] = c.to_be_bytes();
    [r, g, b, a]
}

fn rgba_to_argb([r, g, b, a]: [u8; 4]) -> u32 {
    u32::from_be_bytes([a, r, g, b])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offered_effect_passes_the_engine_check() {
        for (name, desc, _) in EFFECTS {
            tinicut_engine::effects::check(desc).unwrap_or_else(|e| panic!("{name}: {e:#}"));
        }
    }

    #[test]
    fn base_size_fits_aspect_inside_the_frame() {
        let close = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3;
        assert!(close(base_size(None, 1280, 720), (1280.0, 720.0)));
        assert!(close(base_size(Some(16.0 / 9.0), 1280, 720), (1280.0, 720.0)));
        assert!(close(base_size(Some(1.0), 1280, 720), (720.0, 720.0)));
        assert!(close(base_size(Some(2.0), 1000, 1000), (1000.0, 500.0)));
    }

    #[test]
    fn transform_round_trips_through_rect() {
        let base = (1280.0, 720.0);
        assert_eq!(rect_to_transform(None, base, 1280, 720), Transform::IDENTITY);
        let full = transform_to_rect(Transform::IDENTITY, base, 1280, 720);
        assert_eq!(
            full,
            Rect {
                x: 0,
                y: 0,
                width: 1280,
                height: 720
            }
        );

        let pip = Rect {
            x: 940,
            y: 20,
            width: 320,
            height: 180,
        };
        let t = rect_to_transform(Some(pip), base, 1280, 720);
        assert!((t.scale_w - 0.25).abs() < 1e-9 && (t.scale_h - 0.25).abs() < 1e-9);
        assert_eq!((t.x, t.y), (460.0, 250.0));
        assert_eq!(transform_to_rect(t, base, 1280, 720), pip);
    }
}
