//! The timeline panel: toolbar, ruler, layer rows, clips with thumbnails and
//! waveforms, dragging (move, trim either edge, across layers).

use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use tinicut_model::{Clip, ClipKind, Keep, MIN_CLIP};

use crate::app::StudioApp;
use crate::library::DragItem;
use crate::media::PEAKS_PER_SEC;
use crate::theme::{self, icon};
use crate::widgets;

const HEADER_W: f32 = 156.0;
const RULER_H: f32 = 26.0;
const ROW_H: f32 = 54.0;
const ROW_GAP: f32 = 4.0;
const LABEL_H: f32 = 17.0;
/// Snap distance in pixels.
const SNAP_PX: f32 = 8.0;

/// What a clip drag changes.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Grip {
    /// The body: moves the clip, also onto other tracks.
    Body,
    /// The left edge: trims the head (start and in-point move together).
    Head,
    /// The right edge: trims the tail.
    Tail,
}

#[derive(Clone, Copy)]
pub struct Drag {
    layer: usize,
    clip: usize,
    grip: Grip,
    /// Clip start (body, head) or end (tail) when the drag began.
    orig: f64,
    pointer_x: f32,
}

pub fn fmt_time(t: f64) -> String {
    let t = t.max(0.0);
    format!("{:02}:{:05.2}", (t / 60.0).floor() as u32, t % 60.0)
}

/// Ruler label: `mm:ss`, with tenths when ticks are closer than a second.
fn fmt_ruler(t: f64, fine: bool) -> String {
    let m = (t / 60.0).floor() as u32;
    if fine {
        format!("{m:02}:{:04.1}", t % 60.0)
    } else {
        format!("{m:02}:{:02}", (t % 60.0).round() as u32)
    }
}

pub fn kind_icon(kind: ClipKind) -> &'static str {
    match kind {
        ClipKind::Video => icon::FILM_STRIP,
        ClipKind::Image => icon::IMAGE,
        ClipKind::Audio => icon::MUSIC_NOTES,
        ClipKind::Text => icon::TEXT_T,
    }
}

pub fn clip_color(kind: ClipKind) -> Color32 {
    match kind {
        ClipKind::Video => theme::CLIP_VIDEO,
        ClipKind::Image => theme::CLIP_IMAGE,
        ClipKind::Audio => theme::CLIP_AUDIO,
        ClipKind::Text => theme::CLIP_TEXT,
    }
}

impl StudioApp {
    pub fn timeline_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        self.timeline_toolbar(ui);
        ui.add_space(2.0);
        egui::ScrollArea::both()
            .auto_shrink([false, false])
            .show(ui, |ui| self.timeline_canvas(ui));
    }

    fn timeline_toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let can_undo = self.can_undo();
            if ui
                .add_enabled(can_undo, theme::icon_button(icon::ARROW_COUNTER_CLOCKWISE))
                .on_hover_text("Undo (⌘Z)")
                .clicked()
            {
                self.undo();
            }
            let can_redo = self.can_redo();
            if ui
                .add_enabled(can_redo, theme::icon_button(icon::ARROW_CLOCKWISE))
                .on_hover_text("Redo (⇧⌘Z)")
                .clicked()
            {
                self.redo();
            }
            ui.add(egui::Separator::default().vertical().spacing(12.0));
            let has_clip = self.selected.is_some();
            if ui
                .add_enabled(has_clip, theme::icon_button(icon::SCISSORS))
                .on_hover_text("Split at playhead (S)")
                .clicked()
            {
                self.split_selected();
            }
            if ui
                .add_enabled(has_clip, theme::icon_button(icon::TRASH))
                .on_hover_text("Delete clip (⌫)")
                .clicked()
            {
                self.delete_selected();
            }
            if ui
                .add_enabled(has_clip, theme::icon_button(icon::ARROW_LINE_LEFT))
                .on_hover_text("Delete left of the playhead (Q)")
                .clicked()
            {
                self.cut_selected(Keep::Right);
            }
            if ui
                .add_enabled(has_clip, theme::icon_button(icon::ARROW_LINE_RIGHT))
                .on_hover_text("Delete right of the playhead (W)")
                .clicked()
            {
                self.cut_selected(Keep::Left);
            }
            if ui
                .add_enabled(has_clip, theme::icon_button(icon::ARROWS_IN_LINE_HORIZONTAL))
                .on_hover_text("Delete and close the gap (⇧⌘D)")
                .clicked()
            {
                self.ripple_delete_selected();
            }
            let is_video = self
                .selected
                .and_then(|(l, c)| self.project.layers.get(l)?.clips.get(c))
                .is_some_and(|c| c.kind() == ClipKind::Video);
            if ui
                .add_enabled(is_video, theme::icon_button(icon::WAVEFORM))
                .on_hover_text("Extract audio: put the video's sound on its own track")
                .clicked()
            {
                self.extract_audio_selected();
            }
            ui.add(egui::Separator::default().vertical().spacing(12.0));
            if ui
                .add_enabled(has_clip, theme::icon_button(icon::ARROW_LINE_UP))
                .on_hover_text("Move clip to the track above")
                .clicked()
            {
                self.move_clip_layer(true);
            }
            if ui
                .add_enabled(has_clip, theme::icon_button(icon::ARROW_LINE_DOWN))
                .on_hover_text("Move clip to the track below")
                .clicked()
            {
                self.move_clip_layer(false);
            }
            ui.add(egui::Separator::default().vertical().spacing(12.0));
            if ui
                .add(theme::icon_button(icon::PLUS))
                .on_hover_text("Add a track")
                .clicked()
            {
                self.add_layer();
            }

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.add_space(6.0);
                if ui
                    .add(theme::icon_button(icon::MAGNIFYING_GLASS_PLUS))
                    .on_hover_text("Zoom in")
                    .clicked()
                {
                    self.zoom = (self.zoom * 1.25).min(300.0);
                }
                // Logarithmic zoom on the custom slider.
                let mut z = (self.zoom as f64).ln();
                if widgets::slider(ui, &mut z, 10f64.ln()..=300f64.ln(), 110.0).changed() {
                    self.zoom = z.exp() as f32;
                }
                if ui
                    .add(theme::icon_button(icon::MAGNIFYING_GLASS_MINUS))
                    .on_hover_text("Zoom out")
                    .clicked()
                {
                    self.zoom = (self.zoom / 1.25).max(10.0);
                }
                ui.add(egui::Separator::default().vertical().spacing(12.0));
                let magnet = egui::RichText::new(icon::MAGNET).size(16.0).color(if self.snap {
                    theme::ACCENT
                } else {
                    theme::TEXT_DIM
                });
                if ui
                    .add(
                        egui::Button::new(magnet)
                            .frame_when_inactive(false)
                            .min_size(Vec2::new(28.0, 26.0)),
                    )
                    .on_hover_text("Snap to clip edges and the playhead")
                    .clicked()
                {
                    self.snap = !self.snap;
                }
                ui.add_space(4.0);
                ui.label(egui::RichText::new(icon::INFO).color(theme::TEXT_DIM))
                    .on_hover_text(
                        "Space: play / pause\nS or ⌘B: split at playhead\nQ / W: delete left / right of the playhead\n\
                     ⌫: delete clip\n⇧⌘D: delete and close the gap\n⌘Z / ⇧⌘Z: undo / redo\n\
                     Drag a clip to move it (also onto another track), drag either edge to trim.\n\
                     Right-click a clip for more (extract audio, …).\n\
                     Drag media or text from the left panel onto a track, or drop files from Finder.",
                    );
            });
        });
    }

    fn timeline_canvas(&mut self, ui: &mut egui::Ui) {
        let n = self.project.layers.len();
        let duration = self.project.duration();
        let width = HEADER_W + ((duration + 10.0) as f32 * self.zoom).max(ui.available_width() - HEADER_W);
        let height = RULER_H + (n.max(1) as f32) * ROW_H + 12.0;
        let (canvas, canvas_resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click());
        let painter = ui.painter_at(canvas);
        let visible = ui.clip_rect();
        let origin_x = canvas.left() + HEADER_W;
        let zoom = self.zoom;
        let x_of = |t: f64| origin_x + t as f32 * zoom;
        let t_of = |x: f32| ((x - origin_x) / zoom).max(0.0) as f64;
        let row_top = |layer: usize| canvas.top() + RULER_H + (n - 1 - layer) as f32 * ROW_H;

        painter.rect_filled(canvas, 0.0, theme::BG);
        for layer in 0..n {
            let r = Rect::from_min_size(
                Pos2::new(origin_x, row_top(layer) + ROW_GAP / 2.0),
                Vec2::new(width, ROW_H - ROW_GAP),
            );
            let fill = if self.selected_layer == Some(layer) {
                Color32::from_rgb(0x1E, 0x22, 0x26)
            } else {
                Color32::from_rgb(0x17, 0x17, 0x1B)
            };
            painter.rect_filled(r, 0.0, fill);
        }
        if n == 0 {
            painter.text(
                Pos2::new(origin_x + 20.0, canvas.top() + RULER_H + ROW_H / 2.0),
                egui::Align2::LEFT_CENTER,
                format!("{}  Add media or drop files here", icon::FILE_PLUS),
                FontId::proportional(14.0),
                theme::TEXT_DIM,
            );
        }

        // Empty-area click: select the layer under the pointer, deselect the clip.
        if canvas_resp.clicked()
            && let Some(pos) = canvas_resp.interact_pointer_pos()
            && pos.y > canvas.top() + RULER_H
        {
            let row = ((pos.y - canvas.top() - RULER_H) / ROW_H) as usize;
            self.selected_layer = (row < n).then(|| n - 1 - row);
            self.selected = None;
        }

        // Clips.
        let snap_targets = self.snap_targets();
        for layer in 0..n {
            for ci in 0..self.project.layers[layer].clips.len() {
                let (start, dur) = self.project.layers[layer].clips[ci].span();
                let y = row_top(layer) + ROW_GAP / 2.0;
                let rect = Rect::from_min_max(
                    Pos2::new(x_of(start), y + 2.0),
                    Pos2::new(x_of(start + dur), y + ROW_H - ROW_GAP - 2.0),
                );
                if rect.intersects(visible) {
                    self.paint_clip(ui, &painter, layer, ci, rect);
                }

                let body = ui.interact(rect, ui.scope_id().with(("clip", layer, ci)), Sense::click_and_drag());
                // Edge grips: 8 px, or a third of a short clip so the body stays grabbable.
                let grip_w = 8f32.min(rect.width() / 3.0);
                let head_rect = Rect::from_min_max(rect.min, Pos2::new(rect.left() + grip_w, rect.bottom()));
                let tail_rect = Rect::from_min_max(Pos2::new(rect.right() - grip_w, rect.top()), rect.max);
                let head = ui.interact(head_rect, ui.scope_id().with(("head", layer, ci)), Sense::drag());
                let tail = ui.interact(tail_rect, ui.scope_id().with(("edge", layer, ci)), Sense::drag());
                if head.hovered() || head.dragged() || tail.hovered() || tail.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
                } else if body.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }

                if body.clicked()
                    || body.secondary_clicked()
                    || body.drag_started()
                    || head.drag_started()
                    || tail.drag_started()
                {
                    self.selected = Some((layer, ci));
                    self.selected_layer = Some(layer);
                }
                body.context_menu(|ui| self.clip_menu(ui, layer, ci));
                for (resp, grip) in [(&body, Grip::Body), (&head, Grip::Head), (&tail, Grip::Tail)] {
                    // From where the button went down, not where egui noticed the drag.
                    if resp.drag_started()
                        && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos())
                    {
                        let orig = if grip == Grip::Tail { start + dur } else { start };
                        self.drag = Some(Drag {
                            layer,
                            clip: ci,
                            grip,
                            orig,
                            pointer_x: p.x,
                        });
                    }
                }
            }
        }

        // Apply an active drag.
        if let Some(drag) = self.drag {
            let pointer = ui.ctx().pointer_latest_pos();
            if !ui.ctx().input(|i| i.pointer.primary_down()) {
                self.drag = None;
            } else if let Some(p) = pointer {
                let raw = (drag.orig + ((p.x - drag.pointer_x) / zoom) as f64).max(0.0);
                let targets: Vec<f64> = if !self.snap {
                    Vec::new()
                } else {
                    snap_targets
                        .iter()
                        .filter(|(l, c, _)| !(*l == drag.layer && *c == drag.clip))
                        .map(|(_, _, t)| *t)
                        .chain([0.0, self.playhead])
                        .collect()
                };
                let mut drag = drag;
                // Moving (not trimming) follows the pointer onto other layers.
                let row = ((p.y - canvas.top() - RULER_H) / ROW_H).floor();
                if drag.grip == Grip::Body && row >= 0.0 && (row as usize) < n {
                    let target = n - 1 - row as usize;
                    if target != drag.layer {
                        drag = self.move_dragged_clip(drag, target);
                    }
                }
                ui.ctx().set_cursor_icon(if drag.grip == Grip::Body {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::ResizeHorizontal
                });
                self.apply_drag(drag, raw, &targets);
            }
        }

        // Hidden tracks are dimmed.
        for (layer, track) in self.project.layers.iter().enumerate().take(n) {
            if track.hidden {
                let r = Rect::from_min_size(Pos2::new(origin_x, row_top(layer)), Vec2::new(width, ROW_H));
                painter.rect_filled(r, 0.0, Color32::from_black_alpha(140));
            }
        }

        // Items dragged from the library: ghost while hovering, add on release.
        if let Some(item) = egui::DragAndDrop::payload::<DragItem>(ui.ctx())
            && let Some(p) = ui.ctx().pointer_latest_pos()
            && canvas.contains(p)
            && visible.contains(p)
            && p.x > visible.left() + HEADER_W
        {
            let start = t_of(p.x);
            let row = ((p.y - canvas.top() - RULER_H) / ROW_H).floor();
            let layer = (row >= 0.0 && (row as usize) < n).then(|| n - 1 - row as usize);
            let (kind, len) = match &*item {
                DragItem::Media(path) => {
                    let kind = tinicut_model::kind_for_path(path).unwrap_or(ClipKind::Video);
                    let len = match kind {
                        ClipKind::Image => 5.0,
                        _ => self.media.duration(path).unwrap_or(5.0),
                    };
                    (kind, len)
                }
                DragItem::Text(_) => (ClipKind::Text, 3.0),
            };
            let free = layer.is_some_and(|l| self.project.layers[l].is_free(start, start + len));
            let top = match layer {
                Some(l) => row_top(l),
                None => canvas.top() + RULER_H + (n.max(1) as f32 - 1.0) * ROW_H,
            };
            let ghost = Rect::from_min_size(
                Pos2::new(x_of(start), top + ROW_GAP / 2.0 + 2.0),
                Vec2::new(len as f32 * zoom, ROW_H - ROW_GAP - 4.0),
            );
            let color = if free { theme::ACCENT } else { theme::TEXT_DIM };
            painter.rect_filled(ghost, CornerRadius::same(6), clip_color(kind).linear_multiply(0.6));
            painter.rect_stroke(
                ghost,
                CornerRadius::same(6),
                Stroke::new(1.5, color),
                StrokeKind::Inside,
            );
            let hint = if free {
                "Drop here".to_string()
            } else {
                "Goes to a new track".to_string()
            };
            painter.text(
                ghost.left_center() + Vec2::new(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                format!("{}  {hint}", kind_icon(kind)),
                FontId::proportional(12.0),
                Color32::WHITE,
            );
            ui.ctx().set_cursor_icon(egui::CursorIcon::Copy);
            if ui.input(|i| i.pointer.any_released()) {
                egui::DragAndDrop::clear_payload(ui.ctx());
                match &*item {
                    DragItem::Media(path) => {
                        if let Err(e) = self.add_media_at(path.clone(), start, layer) {
                            self.error = Some(format!("{e:#}"));
                        }
                    }
                    DragItem::Text(preset) => self.add_text_preset_at(*preset, start, layer),
                }
            }
        }

        // Ruler.
        let ruler = Rect::from_min_size(canvas.min, Vec2::new(width, RULER_H));
        painter.rect_filled(ruler, 0.0, theme::PANEL);
        painter.line_segment(
            [ruler.left_bottom(), ruler.right_bottom()],
            Stroke::new(1.0, theme::BORDER),
        );
        let step = [0.5, 1.0, 2.0, 5.0, 10.0, 30.0, 60.0]
            .into_iter()
            .find(|s| *s as f32 * zoom >= 70.0)
            .unwrap_or(120.0);
        let minor = step / 5.0;
        let mut t = 0.0;
        let mut i = 0;
        while x_of(t) < canvas.right() {
            let x = x_of(t);
            if x >= visible.left() - 60.0 && x <= visible.right() {
                let major = i % 5 == 0;
                let h = if major { 8.0 } else { 4.0 };
                painter.line_segment(
                    [Pos2::new(x, ruler.bottom() - h), Pos2::new(x, ruler.bottom())],
                    Stroke::new(1.0, theme::TEXT_DIM.linear_multiply(if major { 0.9 } else { 0.4 })),
                );
                if major {
                    painter.text(
                        Pos2::new(x + 4.0, ruler.top() + 4.0),
                        egui::Align2::LEFT_TOP,
                        fmt_ruler(t, step < 1.0),
                        FontId::monospace(10.5),
                        theme::TEXT_DIM,
                    );
                }
            }
            i += 1;
            t = i as f64 * minor;
        }
        let ruler_resp = ui.interact(
            Rect::from_min_max(Pos2::new(origin_x, ruler.top()), ruler.right_bottom()),
            ui.scope_id().with("ruler"),
            Sense::click_and_drag(),
        );
        if ruler_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if (ruler_resp.clicked() || ruler_resp.dragged())
            && let Some(p) = ruler_resp.interact_pointer_pos()
        {
            self.seek(t_of(p.x));
        }

        // Playhead.
        let px = x_of(self.playhead);
        painter.line_segment(
            [Pos2::new(px, ruler.top() + 6.0), Pos2::new(px, canvas.bottom())],
            Stroke::new(1.5, Color32::WHITE),
        );
        painter.add(egui::Shape::convex_polygon(
            vec![
                Pos2::new(px - 6.0, ruler.top() + 2.0),
                Pos2::new(px + 6.0, ruler.top() + 2.0),
                Pos2::new(px + 6.0, ruler.top() + 10.0),
                Pos2::new(px, ruler.top() + 16.0),
                Pos2::new(px - 6.0, ruler.top() + 10.0),
            ],
            Color32::WHITE,
            Stroke::NONE,
        ));

        self.layer_headers(ui, canvas, &row_top);
    }

    /// Draws one clip: color, thumbnails / waveform, label pill, outline, trim handles.
    fn paint_clip(&mut self, ui: &egui::Ui, painter: &egui::Painter, layer: usize, ci: usize, rect: Rect) {
        let clip = self.project.layers[layer].clips[ci].clone();
        let kind = clip.kind();
        let (start, dur) = clip.span();
        let selected = self.selected == Some((layer, ci));
        let radius = CornerRadius::same(6);
        let inner = painter.with_clip_rect(rect.intersect(painter.clip_rect()));

        painter.rect_filled(rect, radius, clip_color(kind));

        let media = clip.media();
        if let Some(m) = media {
            self.media.request(&m.path, kind);
        }
        let inpoint = media
            .map(|m| if kind == ClipKind::Image { 0.0 } else { m.inpoint })
            .unwrap_or(0.0);

        // Thumbnails tiled across the clip, each showing the frame at its position.
        if let Some(m) = media
            && matches!(kind, ClipKind::Video | ClipKind::Image)
            && let Some(thumbs) = self.media.thumbs(ui.ctx(), &m.path)
        {
            let strip = Rect::from_min_max(
                rect.min,
                Pos2::new(
                    rect.right(),
                    rect.bottom() - if kind == ClipKind::Video { 12.0 } else { 0.0 },
                ),
            );
            let size = thumbs[0].1.resolution_vec2();
            let tile_w = (size.x / size.y * strip.height()).max(8.0);
            let visible = painter.clip_rect();
            let mut x = strip.left();
            while x < strip.right() {
                if x + tile_w >= visible.left() && x <= visible.right() {
                    let t = inpoint + ((x + tile_w / 2.0 - rect.left()) / self.zoom) as f64;
                    let idx = thumbs.partition_point(|(time, _)| *time <= t).saturating_sub(1);
                    let tile = Rect::from_min_size(Pos2::new(x, strip.top()), Vec2::new(tile_w, strip.height()));
                    inner.image(
                        thumbs[idx].1.id(),
                        tile,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
                x += tile_w;
            }
        } else if let Some(m) = media
            && kind != ClipKind::Audio
            && self.media.is_pending(&m.path)
        {
            inner.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "…",
                FontId::proportional(14.0),
                theme::TEXT_DIM,
            );
        }

        // Waveform: full height for audio, a strip under video thumbnails.
        if let Some(m) = media
            && matches!(kind, ClipKind::Audio | ClipKind::Video)
            && let Some(peaks) = self.media.peaks(&m.path)
        {
            let area = if kind == ClipKind::Audio {
                Rect::from_min_max(Pos2::new(rect.left(), rect.top() + LABEL_H), rect.max)
            } else {
                Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 12.0), rect.max)
            };
            inner.rect_filled(
                area,
                0.0,
                Color32::from_black_alpha(if kind == ClipKind::Audio { 40 } else { 150 }),
            );
            let gain = m.volume.unwrap_or(1.0).clamp(0.0, 1.5) as f32;
            let visible = painter.clip_rect();
            let (x0, x1) = (area.left().max(visible.left()), area.right().min(visible.right()));
            let mut x = x0;
            while x < x1 {
                let t0 = inpoint + ((x - rect.left()) / self.zoom) as f64;
                let t1 = t0 + (2.0 / self.zoom) as f64;
                let (i0, i1) = (
                    (t0 * PEAKS_PER_SEC) as usize,
                    ((t1 * PEAKS_PER_SEC).ceil() as usize).max((t0 * PEAKS_PER_SEC) as usize + 1),
                );
                let peak = peaks
                    .get(i0..i1.min(peaks.len()))
                    .map(|s| s.iter().copied().fold(0.0f32, f32::max))
                    .unwrap_or(0.0);
                let h = (peak * gain).min(1.0) * (area.height() - 2.0);
                if h > 0.5 {
                    let cy = if kind == ClipKind::Audio {
                        area.center().y
                    } else {
                        area.bottom() - 1.0 - h / 2.0
                    };
                    inner.line_segment(
                        [Pos2::new(x, cy - h / 2.0), Pos2::new(x, cy + h / 2.0)],
                        Stroke::new(1.5, theme::WAVE.linear_multiply(0.9)),
                    );
                }
                x += 2.0;
            }
        }

        if let Clip::Text(t) = &clip {
            inner.text(
                rect.left_center() + Vec2::new(10.0, 6.0),
                egui::Align2::LEFT_CENTER,
                t.text.replace('\n', " "),
                theme::heading(14.0),
                Color32::WHITE,
            );
        }

        // Label pill: icon, name, duration.
        let label = match &clip {
            Clip::Text(_) => "Text".to_string(),
            _ => clip.label(),
        };
        let text = format!("{} {}   {:.1}s", kind_icon(kind), label, dur);
        let galley = painter.layout_no_wrap(text, FontId::proportional(11.0), Color32::WHITE);
        let pill = Rect::from_min_size(rect.min + Vec2::new(4.0, 3.0), galley.size() + Vec2::new(10.0, 2.0));
        if pill.width() < rect.width() - 6.0 {
            inner.rect_filled(pill, CornerRadius::same(4), Color32::from_black_alpha(150));
            inner.galley(pill.min + Vec2::new(5.0, 1.0), galley, Color32::WHITE);
        }
        if let Some(m) = media
            && let Some(alpha) = m.alpha.filter(|a| *a < 0.999)
        {
            inner.text(
                rect.right_top() + Vec2::new(-6.0, 4.0),
                egui::Align2::RIGHT_TOP,
                format!("{:.0}%", alpha * 100.0),
                FontId::proportional(10.5),
                Color32::from_white_alpha(200),
            );
        }

        // Outline: red when it overlaps another clip (only crossfades may), white when selected.
        let l = &self.project.layers[layer];
        let overlaps = !l.auto_transition
            && l.clips.iter().enumerate().any(|(j, other)| {
                let (s, d) = other.span();
                j != ci && start < s + d - 1e-6 && s < start + dur - 1e-6
            });
        let stroke = if overlaps {
            Stroke::new(2.0, theme::DANGER)
        } else if selected {
            Stroke::new(2.0, Color32::WHITE)
        } else {
            Stroke::new(1.0, Color32::from_black_alpha(160))
        };
        painter.rect_stroke(rect, radius, stroke, StrokeKind::Inside);
        if selected && rect.width() > 24.0 {
            for x in [rect.left() + 3.0, rect.right() - 7.0] {
                let handle = Rect::from_min_size(Pos2::new(x, rect.center().y - 9.0), Vec2::new(4.0, 18.0));
                painter.rect_filled(handle, CornerRadius::same(2), Color32::WHITE);
            }
        }
    }

    /// Layer headers stay pinned to the left edge of the visible area.
    fn layer_headers(&mut self, ui: &mut egui::Ui, canvas: Rect, row_top: &dyn Fn(usize) -> f32) {
        let left = ui.clip_rect().left().max(canvas.left());
        ui.painter().rect_filled(
            Rect::from_min_size(Pos2::new(left, canvas.top()), Vec2::new(HEADER_W, RULER_H)),
            0.0,
            theme::PANEL,
        );
        let n = self.project.layers.len();
        let mut action: Option<(usize, &str)> = None;
        for layer in 0..n {
            let r = Rect::from_min_size(Pos2::new(left, row_top(layer)), Vec2::new(HEADER_W, ROW_H));
            let fill = if self.selected_layer == Some(layer) {
                theme::SURFACE_HI
            } else {
                theme::PANEL
            };
            ui.painter().rect_filled(r, 0.0, fill);
            ui.painter()
                .line_segment([r.right_top(), r.right_bottom()], Stroke::new(1.0, theme::BORDER));
            ui.painter()
                .line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, theme::BG));
            if self.selected_layer == Some(layer) {
                ui.painter()
                    .rect_filled(Rect::from_min_size(r.min, Vec2::new(3.0, ROW_H)), 0.0, theme::ACCENT);
            }
            ui.scope_builder(egui::UiBuilder::new().max_rect(r.shrink2(Vec2::new(10.0, 6.0))), |ui| {
                let l = &mut self.project.layers[layer];
                let kind = l.clips.first().map(Clip::kind);
                let name = if l.name.is_empty() {
                    format!("Layer {}", layer + 1)
                } else {
                    l.name.clone()
                };
                let title = format!("{}  {name}", kind.map_or(icon::STACK, kind_icon));
                if ui
                    .add(
                        egui::Label::new(egui::RichText::new(title).font(theme::heading(12.5)))
                            .truncate()
                            .sense(Sense::click()),
                    )
                    .clicked()
                {
                    action = Some((layer, "select"));
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let toggle = |ui: &mut egui::Ui, glyph: &str, on: bool, tip: &str| {
                        let text = egui::RichText::new(glyph.to_string()).size(14.5).color(if on {
                            theme::TEXT
                        } else {
                            theme::DANGER
                        });
                        ui.add(
                            egui::Button::new(text)
                                .frame_when_inactive(false)
                                .min_size(Vec2::new(26.0, 22.0)),
                        )
                        .on_hover_text(tip)
                        .clicked()
                    };
                    if toggle(
                        ui,
                        if l.hidden { icon::EYE_SLASH } else { icon::EYE },
                        !l.hidden,
                        "Show / hide video",
                    ) {
                        l.hidden = !l.hidden;
                    }
                    if toggle(
                        ui,
                        if l.muted {
                            icon::SPEAKER_SLASH
                        } else {
                            icon::SPEAKER_HIGH
                        },
                        !l.muted,
                        "Mute / unmute audio",
                    ) {
                        l.muted = !l.muted;
                    }
                    let fade = egui::RichText::new(icon::ARROWS_LEFT_RIGHT.to_string())
                        .size(14.5)
                        .color(if l.auto_transition {
                            theme::ACCENT
                        } else {
                            theme::TEXT_DIM
                        });
                    if ui
                        .add(
                            egui::Button::new(fade)
                                .frame_when_inactive(false)
                                .min_size(Vec2::new(26.0, 22.0)),
                        )
                        .on_hover_text("Crossfade overlapping clips")
                        .clicked()
                    {
                        l.auto_transition = !l.auto_transition;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.menu_button(egui::RichText::new(icon::DOTS_THREE).size(16.0), |ui| {
                            if ui.button(format!("{}  Move track up", icon::ARROW_UP)).clicked() {
                                action = Some((layer, "up"));
                            }
                            if ui.button(format!("{}  Move track down", icon::ARROW_DOWN)).clicked() {
                                action = Some((layer, "down"));
                            }
                            ui.separator();
                            if ui
                                .button(
                                    egui::RichText::new(format!("{}  Delete track", icon::TRASH)).color(theme::DANGER),
                                )
                                .clicked()
                            {
                                action = Some((layer, "delete"));
                            }
                        });
                    });
                });
            });
        }
        match action {
            Some((l, "select")) => {
                self.selected_layer = Some(l);
                self.selected = None;
            }
            Some((l, "up")) => self.move_layer(l, l + 1),
            Some((l, "down")) if l > 0 => self.move_layer(l, l - 1),
            Some((l, "delete")) => self.delete_layer(l),
            _ => {}
        }
    }

    /// Start and end of every clip: `(layer, clip, time)`.
    fn snap_targets(&self) -> Vec<(usize, usize, f64)> {
        let mut out = Vec::new();
        for (l, layer) in self.project.layers.iter().enumerate() {
            for (c, clip) in layer.clips.iter().enumerate() {
                let (s, d) = clip.span();
                out.push((l, c, s));
                out.push((l, c, s + d));
            }
        }
        out
    }

    /// Moves the dragged clip to another layer and keeps it selected.
    fn move_dragged_clip(&mut self, drag: Drag, target: usize) -> Drag {
        let clip = self.project.layers[drag.layer].clips.remove(drag.clip);
        let clips = &mut self.project.layers[target].clips;
        clips.push(clip);
        let moved = Drag {
            layer: target,
            clip: clips.len() - 1,
            ..drag
        };
        self.drag = Some(moved);
        self.selected = Some((moved.layer, moved.clip));
        self.selected_layer = Some(moved.layer);
        moved
    }

    fn apply_drag(&mut self, drag: Drag, raw: f64, targets: &[f64]) {
        let threshold = (SNAP_PX / self.zoom) as f64;
        let snap = |t: f64| {
            targets
                .iter()
                .map(|&s| (s, (s - t).abs()))
                .filter(|(_, d)| *d <= threshold)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(s, _)| s)
        };
        // Only the tail is bounded by the media's length (the head by its in-point).
        let max_len = match drag.grip {
            Grip::Tail => self.max_clip_len(drag.layer, drag.clip),
            Grip::Head | Grip::Body => None,
        };
        let Some(clip) = self
            .project
            .layers
            .get_mut(drag.layer)
            .and_then(|l| l.clips.get_mut(drag.clip))
        else {
            return;
        };
        let (start, dur) = clip.span();
        match drag.grip {
            Grip::Tail => {
                let end = snap(raw).unwrap_or(raw);
                let mut new_dur = (end - start).max(MIN_CLIP);
                if let Some(max) = max_len {
                    new_dur = new_dur.min(max);
                }
                clip.set_duration(new_dur);
            }
            Grip::Head => {
                clip.trim_start(snap(raw).unwrap_or(raw));
            }
            Grip::Body => {
                // Snap either edge of the moved clip.
                let new_start = match (snap(raw), snap(raw + dur)) {
                    (Some(s), _) => s,
                    (None, Some(e)) => e - dur,
                    _ => raw,
                };
                clip.set_start(new_start.max(0.0));
            }
        }
    }

    /// Right-click menu on a clip.
    fn clip_menu(&mut self, ui: &mut egui::Ui, layer: usize, clip: usize) {
        self.selected = Some((layer, clip));
        self.selected_layer = Some(layer);
        let is_video = self.project.layers[layer].clips[clip].kind() == ClipKind::Video;
        let item = |ui: &mut egui::Ui, glyph: &str, label: &str, keys: &str| {
            ui.add(egui::Button::new(format!("{glyph}  {label}")).shortcut_text(keys))
                .clicked()
        };
        if item(ui, icon::SCISSORS, "Split", "⌘B") {
            self.split_selected();
        }
        if item(ui, icon::ARROW_LINE_LEFT, "Delete left", "Q") {
            self.cut_selected(Keep::Right);
        }
        if item(ui, icon::ARROW_LINE_RIGHT, "Delete right", "W") {
            self.cut_selected(Keep::Left);
        }
        if is_video {
            ui.separator();
            if item(ui, icon::WAVEFORM, "Extract audio", "") {
                self.extract_audio_selected();
            }
        }
        ui.separator();
        if item(ui, icon::ARROWS_IN_LINE_HORIZONTAL, "Delete and close gap", "⇧⌘D") {
            self.ripple_delete_selected();
        }
        if item(ui, icon::TRASH, "Delete", "⌫") {
            self.delete_selected();
        }
    }

    /// For video/audio clips: media length minus in-point.
    pub fn max_clip_len(&mut self, layer: usize, clip: usize) -> Option<f64> {
        let c = self.project.layers.get(layer)?.clips.get(clip)?;
        let (Clip::Video(m) | Clip::Audio(m)) = c else {
            return None;
        };
        let (path, inpoint) = (m.path.clone(), m.inpoint);
        let len = *self
            .media_lengths
            .entry(path.clone())
            .or_insert_with(|| tinicut_engine::timeline::probe_duration(&path).ok().flatten());
        len.map(|l| (l - inpoint).max(0.1))
    }
}

#[cfg(test)]
mod tests {
    use tinicut_model::{Layer, MediaClip, TextClip};

    use super::*;

    #[test]
    fn dragging_moves_a_clip_to_another_layer() {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        for name in ["a", "b"] {
            let mut layer = Layer::new(name);
            layer.clips.push(Clip::Text(TextClip::new(name, 0.0, 2.0)));
            app.project.layers.push(layer);
        }
        let drag = Drag {
            layer: 0,
            clip: 0,
            grip: Grip::Body,
            orig: 0.0,
            pointer_x: 0.0,
        };
        let moved = app.move_dragged_clip(drag, 1);
        assert_eq!((moved.layer, moved.clip), (1, 1));
        assert!(app.project.layers[0].clips.is_empty());
        assert_eq!(app.project.layers[1].clips.len(), 2);
        assert_eq!(app.selected, Some((1, 1)));

        // Then the horizontal part of the drag applies to the moved clip.
        app.apply_drag(moved, 4.0, &[]);
        assert_eq!(app.project.layers[1].clips[1].span(), (4.0, 2.0));
        app.project.validate().unwrap();
    }

    #[test]
    fn dragging_the_left_edge_trims_the_head() {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        let mut layer = Layer::new("music");
        let mut song = MediaClip::new("/song.mp3".into(), 2.0, 6.0);
        song.inpoint = 1.0;
        layer.clips.push(Clip::Audio(song));
        app.project.layers.push(layer);
        let drag = Drag {
            layer: 0,
            clip: 0,
            grip: Grip::Head,
            orig: 2.0,
            pointer_x: 0.0,
        };
        let media = |app: &StudioApp| {
            let c = &app.project.layers[0].clips[0];
            (c.span(), c.media().unwrap().inpoint)
        };
        // In by 1.5 s: same end (8 s), the file plays from 2.5 s.
        app.apply_drag(drag, 3.5, &[]);
        assert_eq!(media(&app), ((3.5, 4.5), 2.5));
        // Snaps to the playhead within reach.
        app.apply_drag(drag, 4.02, &[4.0]);
        assert_eq!(media(&app), ((4.0, 4.0), 3.0));
        // Out past the file's start: stops where the file begins (1 s on the timeline).
        app.apply_drag(drag, 0.0, &[]);
        assert_eq!(media(&app), ((1.0, 7.0), 0.0));
    }

    /// The real shortcut keys on a selected clip: W, Q, then ⌘B.
    #[test]
    fn q_and_w_cut_at_the_playhead() {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        let mut layer = Layer::new("music");
        layer
            .clips
            .push(Clip::Audio(MediaClip::new("/song.mp3".into(), 0.0, 10.0)));
        app.project.layers.push(layer);
        app.selected = Some((0, 0));
        let mut harness =
            egui_kittest::Harness::new_ui_state(|ui, app: &mut StudioApp| app.shortcuts(&ui.ctx().clone()), app);
        let span = |h: &egui_kittest::Harness<'_, StudioApp>| h.state().project.layers[0].clips[0].span();

        harness.state_mut().playhead = 8.0;
        harness.key_press(egui::Key::W);
        harness.step();
        assert_eq!(span(&harness), (0.0, 8.0), "W drops the right part");

        harness.state_mut().playhead = 2.0;
        harness.key_press(egui::Key::Q);
        harness.step();
        assert_eq!(span(&harness), (2.0, 6.0), "Q drops the left part, the rest stays");
        assert_eq!(harness.state().project.layers[0].clips[0].media().unwrap().inpoint, 2.0);

        harness.state_mut().playhead = 5.0;
        harness.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
        harness.step();
        let spans: Vec<_> = harness.state().project.layers[0].clips.iter().map(Clip::span).collect();
        assert_eq!(spans, [(2.0, 3.0), (5.0, 3.0)], "⌘B splits");
    }
}
