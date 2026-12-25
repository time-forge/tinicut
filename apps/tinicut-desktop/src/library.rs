//! Left panel: media library (import, cards, drag to timeline), audio list,
//! text presets and effect cards.

use std::path::PathBuf;

use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use tinicut_model::{ClipKind, kind_for_path};

use crate::app::StudioApp;
use crate::inspector::EFFECTS;
use crate::theme::{self, icon};
use crate::timeline_view::{fmt_time, kind_icon};
use crate::widgets;

/// What can be dragged from the library onto the timeline.
#[derive(Clone, Debug)]
pub enum DragItem {
    Media(PathBuf),
    Text(usize),
}

pub struct TextPreset {
    pub name: &'static str,
    pub text: &'static str,
    pub font: &'static str,
    /// ARGB
    pub color: u32,
    pub y: f64,
}

pub const TEXT_PRESETS: &[TextPreset] = &[
    TextPreset {
        name: "Default",
        text: "Default text",
        font: "Sans Bold 40",
        color: 0xFFFF_FFFF,
        y: 0.5,
    },
    TextPreset {
        name: "Title",
        text: "Big Title",
        font: "Sans Bold 72",
        color: 0xFFFF_FFFF,
        y: 0.2,
    },
    TextPreset {
        name: "Subtitle",
        text: "Subtitle text",
        font: "Sans 32",
        color: 0xFFFF_FFFF,
        y: 0.88,
    },
    TextPreset {
        name: "Highlight",
        text: "Highlight",
        font: "Sans Bold 56",
        color: 0xFFFF_D84A,
        y: 0.5,
    },
    TextPreset {
        name: "Accent",
        text: "Accent",
        font: "Sans Bold 48",
        color: 0xFF1F_D5E0,
        y: 0.5,
    },
    TextPreset {
        name: "Warm",
        text: "Warm title",
        font: "Serif Bold 56",
        color: 0xFFFF_8A5C,
        y: 0.3,
    },
];

fn argb(c: u32) -> Color32 {
    let [a, r, g, b] = c.to_be_bytes();
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Lays out `count` cards in columns at least `min_w` wide; returns (columns, card width).
pub fn grid(avail: f32, min_w: f32, gap: f32) -> (usize, f32) {
    let cols = (((avail + gap) / (min_w + gap)).floor() as usize).max(1);
    (cols, (avail - gap * (cols - 1) as f32) / cols as f32)
}

impl StudioApp {
    pub fn library_panel(&mut self, ui: &mut egui::Ui) {
        widgets::category_tabs(
            ui,
            &mut self.left_tab,
            &[
                (icon::FILM_STRIP, "Media"),
                (icon::MUSIC_NOTES, "Audio"),
                (icon::TEXT_T, "Text"),
                (icon::SPARKLE, "Effects"),
            ],
        );
        ui.add_space(4.0);
        let r = ui.available_rect_before_wrap();
        ui.painter()
            .line_segment([r.left_top(), r.right_top()], Stroke::new(1.0, theme::BORDER));
        ui.add_space(8.0);
        match self.left_tab {
            0 => self.media_tab(ui, false),
            1 => self.media_tab(ui, true),
            2 => self.text_tab(ui),
            _ => self.effects_tab(ui),
        }
    }

    fn import_dialog(&mut self) {
        if let Some(paths) = rfd::FileDialog::new()
            .add_filter(
                "Media",
                &[
                    "mp4", "mov", "m4v", "mkv", "webm", "avi", "png", "jpg", "jpeg", "webp", "bmp", "mp3", "wav",
                    "m4a", "aac", "flac", "ogg", "opus",
                ],
            )
            .pick_files()
        {
            for p in paths {
                self.project.add_to_library(p);
            }
        }
    }

    fn media_tab(&mut self, ui: &mut egui::Ui, audio_only: bool) {
        ui.horizontal(|ui| {
            let import = egui::Button::new(RichText::new(format!("{}  Import", icon::PLUS)).font(theme::heading(13.0)))
                .fill(theme::SURFACE_HI)
                .corner_radius(CornerRadius::same(6));
            if ui.add(import).on_hover_text("Add files to the library").clicked() {
                self.import_dialog();
            }
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(format!("{}  Search media", icon::MAGNIFYING_GLASS))
                    .desired_width(f32::INFINITY),
            );
        });
        ui.add_space(6.0);

        let query = self.search.to_lowercase();
        let items: Vec<PathBuf> = self
            .project
            .library
            .iter()
            .filter(|p| {
                let kind = kind_for_path(p);
                (!audio_only || kind == Some(ClipKind::Audio))
                    && (query.is_empty()
                        || p.file_name()
                            .is_some_and(|n| n.to_string_lossy().to_lowercase().contains(&query)))
            })
            .cloned()
            .collect();
        if items.is_empty() {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new(icon::FOLDER_OPEN).size(32.0).color(theme::TEXT_DIM));
                ui.label(RichText::new("Import files or drop them here").color(theme::TEXT_DIM));
            });
            return;
        }

        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            if audio_only {
                for path in items {
                    self.audio_row(ui, path);
                }
                return;
            }
            let gap = 10.0;
            let (cols, card_w) = grid(ui.available_width(), 104.0, gap);
            for row in items.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for path in row {
                        self.media_card(ui, path.clone(), card_w);
                    }
                });
                ui.add_space(6.0);
            }
        });
    }

    fn media_card(&mut self, ui: &mut egui::Ui, path: PathBuf, width: f32) {
        let kind = kind_for_path(&path).unwrap_or(ClipKind::Video);
        self.media.request(&path, kind);
        let thumb_h = width * 9.0 / 16.0;
        let id = ui.make_persistent_id(("card", &path));
        let item = DragItem::Media(path.clone());
        let resp = ui
            .dnd_drag_source(id, item, |ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::new(width, thumb_h + 22.0), Sense::hover());
                self.paint_card(ui, &path, kind, rect, thumb_h);
            })
            .response;
        let resp = resp.interact(Sense::click());
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        // "+" adds at the playhead; double-click too.
        let plus = Rect::from_min_size(
            resp.rect.min + Vec2::new(width - 26.0, thumb_h - 26.0),
            Vec2::splat(22.0),
        );
        let plus_hit = resp.hovered() && ui.ctx().pointer_hover_pos().is_some_and(|p| plus.contains(p));
        if resp.hovered() {
            let painter = ui.painter();
            painter.circle_filled(
                plus.center(),
                11.0,
                if plus_hit {
                    theme::ACCENT
                } else {
                    Color32::from_black_alpha(190)
                },
            );
            painter.text(
                plus.center(),
                egui::Align2::CENTER_CENTER,
                icon::PLUS,
                FontId::proportional(13.0),
                if plus_hit { Color32::BLACK } else { Color32::WHITE },
            );
        }
        if (resp.clicked() && plus_hit) || resp.double_clicked() {
            self.add_media_files(vec![path.clone()]);
        }
        resp.context_menu(|ui| {
            if ui.button(format!("{}  Add at playhead", icon::PLUS)).clicked() {
                self.add_media_files(vec![path.clone()]);
                ui.close();
            }
            if ui.button(format!("{}  Remove from library", icon::TRASH)).clicked() {
                self.project.library.retain(|p| *p != path);
                ui.close();
            }
        });
    }

    fn paint_card(&mut self, ui: &egui::Ui, path: &std::path::Path, kind: ClipKind, rect: Rect, thumb_h: f32) {
        let thumb_rect = Rect::from_min_size(rect.min, Vec2::new(rect.width(), thumb_h));
        let painter = ui.painter();
        let missing = !path.exists() || self.media.is_failed(path);
        painter.rect_filled(
            thumb_rect,
            CornerRadius::same(6),
            if missing {
                Color32::from_rgb(0x5A, 0x14, 0x18)
            } else {
                theme::SURFACE
            },
        );
        if missing {
            painter.text(
                thumb_rect.center(),
                egui::Align2::CENTER_CENTER,
                "Media lost",
                FontId::proportional(12.0),
                Color32::WHITE,
            );
        } else if let Some(thumbs) = self.media.thumbs(ui.ctx(), path) {
            // Cover-fit the first frame.
            let tex = &thumbs[0].1;
            let size = tex.resolution_vec2();
            let (ta, ra) = (size.x / size.y, thumb_rect.width() / thumb_rect.height());
            let uv = if ta > ra {
                let w = ra / ta;
                Rect::from_min_max(Pos2::new((1.0 - w) / 2.0, 0.0), Pos2::new((1.0 + w) / 2.0, 1.0))
            } else {
                let h = ta / ra;
                Rect::from_min_max(Pos2::new(0.0, (1.0 - h) / 2.0), Pos2::new(1.0, (1.0 + h) / 2.0))
            };
            egui::Image::new((tex.id(), thumb_rect.size()))
                .uv(uv)
                .corner_radius(CornerRadius::same(6))
                .paint_at(ui, thumb_rect);
        } else if kind == ClipKind::Audio {
            painter.rect_filled(thumb_rect, CornerRadius::same(6), theme::CLIP_AUDIO);
            if let Some(peaks) = self.media.peaks(path) {
                let n = 40;
                let w = thumb_rect.width() / n as f32;
                for i in 0..n {
                    let p = peaks.get(i * peaks.len() / n).copied().unwrap_or(0.0);
                    let x = thumb_rect.left() + (i as f32 + 0.5) * w;
                    let h = p * thumb_rect.height() * 0.7;
                    painter.line_segment(
                        [
                            Pos2::new(x, thumb_rect.center().y - h / 2.0),
                            Pos2::new(x, thumb_rect.center().y + h / 2.0),
                        ],
                        Stroke::new(w * 0.6, theme::WAVE),
                    );
                }
            } else {
                painter.text(
                    thumb_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    icon::MUSIC_NOTES,
                    FontId::proportional(26.0),
                    theme::WAVE,
                );
            }
        } else {
            painter.text(
                thumb_rect.center(),
                egui::Align2::CENTER_CENTER,
                kind_icon(kind),
                FontId::proportional(24.0),
                theme::TEXT_DIM,
            );
        }
        if self.project.is_used(path) {
            widgets::badge(
                painter,
                thumb_rect.left_top() + Vec2::new(5.0, 5.0),
                egui::Align2::LEFT_TOP,
                "Added",
            );
        }
        if let Some(d) = self.media.duration(path) {
            widgets::badge(
                painter,
                thumb_rect.right_top() + Vec2::new(-5.0, 5.0),
                egui::Align2::RIGHT_TOP,
                &fmt_time(d)[..5],
            );
        }
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let name_rect = Rect::from_min_max(Pos2::new(rect.left() + 2.0, thumb_rect.bottom() + 3.0), rect.max);
        let galley = painter.layout(name, FontId::proportional(11.5), theme::TEXT_DIM, name_rect.width());
        painter
            .with_clip_rect(name_rect)
            .galley(name_rect.min, galley, theme::TEXT_DIM);
    }

    fn audio_row(&mut self, ui: &mut egui::Ui, path: PathBuf) {
        self.media.request(&path, ClipKind::Audio);
        let id = ui.make_persistent_id(("audio", &path));
        let resp = ui
            .dnd_drag_source(id, DragItem::Media(path.clone()), |ui| {
                let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 46.0), Sense::hover());
                let painter = ui.painter();
                painter.rect_filled(
                    rect,
                    CornerRadius::same(6),
                    if resp.hovered() {
                        theme::SURFACE_HI
                    } else {
                        theme::SURFACE
                    },
                );
                let icon_rect = Rect::from_min_size(rect.min + Vec2::new(6.0, 6.0), Vec2::splat(34.0));
                painter.rect_filled(icon_rect, CornerRadius::same(5), theme::CLIP_AUDIO);
                painter.text(
                    icon_rect.center(),
                    egui::Align2::CENTER_CENTER,
                    icon::MUSIC_NOTES,
                    FontId::proportional(17.0),
                    theme::WAVE,
                );
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                painter.text(
                    Pos2::new(icon_rect.right() + 10.0, rect.top() + 14.0),
                    egui::Align2::LEFT_CENTER,
                    name,
                    FontId::proportional(13.0),
                    theme::TEXT,
                );
                let sub = self.media.duration(&path).map(fmt_time).unwrap_or_else(|| "…".into());
                painter.text(
                    Pos2::new(icon_rect.right() + 10.0, rect.top() + 32.0),
                    egui::Align2::LEFT_CENTER,
                    sub,
                    FontId::proportional(11.0),
                    theme::TEXT_DIM,
                );
                if self.project.is_used(&path) {
                    widgets::badge(
                        painter,
                        rect.right_center() + Vec2::new(-8.0, 0.0),
                        egui::Align2::RIGHT_CENTER,
                        "Added",
                    );
                }
            })
            .response
            .interact(Sense::click());
        if resp.double_clicked() {
            self.add_media_files(vec![path]);
        }
        ui.add_space(4.0);
    }

    fn text_tab(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Click to add at the playhead, or drag onto the timeline")
                .small()
                .color(theme::TEXT_DIM),
        );
        ui.add_space(6.0);
        let gap = 10.0;
        let (cols, card_w) = grid(ui.available_width(), 120.0, gap);
        let indices: Vec<usize> = (0..TEXT_PRESETS.len()).collect();
        for row in indices.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &i in row {
                    let preset = &TEXT_PRESETS[i];
                    let id = ui.make_persistent_id(("text-preset", i));
                    let resp = ui
                        .dnd_drag_source(id, DragItem::Text(i), |ui| {
                            let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, card_w * 0.56), Sense::hover());
                            let painter = ui.painter();
                            painter.rect_filled(
                                rect,
                                CornerRadius::same(6),
                                if resp.hovered() {
                                    theme::SURFACE_HI
                                } else {
                                    theme::SURFACE
                                },
                            );
                            let size = if preset.font.contains("72") { 22.0 } else { 17.0 };
                            painter.text(
                                rect.center() - Vec2::new(0.0, 6.0),
                                egui::Align2::CENTER_CENTER,
                                preset.name,
                                theme::heading(size),
                                argb(preset.color),
                            );
                            painter.text(
                                rect.center_bottom() - Vec2::new(0.0, 12.0),
                                egui::Align2::CENTER_CENTER,
                                preset.font,
                                FontId::proportional(10.5),
                                theme::TEXT_DIM,
                            );
                        })
                        .response
                        .interact(Sense::click());
                    if resp.clicked() {
                        let at = self.playhead;
                        self.add_text_preset_at(i, at, None);
                    }
                }
            });
            ui.add_space(6.0);
        }
    }

    fn effects_tab(&mut self, ui: &mut egui::Ui) {
        let target = self.selected.filter(|&(l, c)| {
            self.project
                .layers
                .get(l)
                .and_then(|layer| layer.clips.get(c))
                .is_some_and(|clip| clip.media().is_some())
        });
        let hint = if target.is_some() {
            "Click to toggle on the selected clip"
        } else {
            "Select a video, image or audio clip first"
        };
        ui.label(RichText::new(hint).small().color(theme::TEXT_DIM));
        ui.add_space(6.0);
        let gap = 10.0;
        let (cols, card_w) = grid(ui.available_width(), 104.0, gap);
        let indices: Vec<usize> = (0..EFFECTS.len()).collect();
        for row in indices.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for &i in row {
                    let (name, desc, audio) = EFFECTS[i];
                    let on = target.is_some_and(|(l, c)| {
                        self.project.layers[l].clips[c]
                            .media()
                            .is_some_and(|m| m.effects.iter().any(|e| e == desc))
                    });
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(card_w, 64.0), Sense::click());
                    let painter = ui.painter();
                    let fill = if on {
                        theme::ACCENT_DARK
                    } else if resp.hovered() {
                        theme::SURFACE_HI
                    } else {
                        theme::SURFACE
                    };
                    painter.rect_filled(rect, CornerRadius::same(6), fill);
                    if on {
                        painter.rect_stroke(
                            rect,
                            CornerRadius::same(6),
                            Stroke::new(1.5, theme::ACCENT),
                            StrokeKind::Inside,
                        );
                    }
                    let glyph = if audio { icon::WAVEFORM } else { icon::MAGIC_WAND };
                    painter.text(
                        rect.center() - Vec2::new(0.0, 10.0),
                        egui::Align2::CENTER_CENTER,
                        glyph,
                        FontId::proportional(20.0),
                        if on { theme::ACCENT } else { theme::TEXT_DIM },
                    );
                    painter.text(
                        rect.center() + Vec2::new(0.0, 16.0),
                        egui::Align2::CENTER_CENTER,
                        name,
                        FontId::proportional(12.0),
                        theme::TEXT,
                    );
                    if resp.clicked()
                        && let Some((l, c)) = target
                        && let Some(m) = self.project.layers[l].clips[c].media_mut()
                    {
                        if on {
                            m.effects.retain(|e| e != desc);
                        } else {
                            m.effects.push(desc.to_string());
                        }
                    }
                }
            });
            ui.add_space(6.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_fits_columns() {
        let (cols, w) = grid(340.0, 104.0, 10.0);
        assert_eq!(cols, 3);
        assert!((w - 320.0 / 3.0).abs() < 1e-3);
        assert_eq!(grid(80.0, 104.0, 10.0).0, 1);
    }
}
