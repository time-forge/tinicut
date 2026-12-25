//! Direct manipulation in the player, as in desktop editors: click a picture to
//! select it, drag it to move, drag a corner (or scroll) to scale, drag the handle
//! under it to rotate, with snap guides to the frame's center and edges. Arrow
//! keys nudge (Shift: 10 px).
//!
//! Geometry is in output pixels (the project's frame); the helpers at the top
//! are pure so they can be tested. A box is the picture before rotation; the
//! rotation (degrees, clockwise) turns it around its center.

use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use tinicut_model::{Clip, Project, Rect as OutRect, TextClip};

use crate::app::StudioApp;
use crate::inspector::base_size;
use crate::theme::{self, icon};

/// Snap distance and handle sizes, in screen pixels.
const SNAP_PX: f32 = 6.0;
const HANDLE_PX: f32 = 9.0;
/// The rotate handle: its radius, and its distance from the box's edge.
const ROTATE_R: f32 = 11.0;
const ROTATE_GAP: f32 = 26.0;
/// Rotation snaps to multiples of 90° within this many degrees.
const SNAP_DEG: f64 = 4.0;
const MIN_SIZE: f64 = 8.0;

/// A box in output pixels (f64 so drags stay smooth before rounding).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxF {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl BoxF {
    fn from_rect(r: OutRect) -> Self {
        Self {
            x: r.x as f64,
            y: r.y as f64,
            w: r.width as f64,
            h: r.height as f64,
        }
    }

    fn to_rect(self) -> OutRect {
        OutRect {
            x: self.x.round() as i32,
            y: self.y.round() as i32,
            width: self.w.round() as i32,
            height: self.h.round() as i32,
        }
    }

    fn center(self) -> (f64, f64) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    /// Whether `p` is inside the box turned by `deg`.
    pub fn contains(self, p: (f64, f64), deg: f64) -> bool {
        let (px, py) = rotate_point(p, self.center(), -deg);
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }

    /// Corners turned by `deg`: top-left, top-right, bottom-right, bottom-left.
    pub fn corners(self, deg: f64) -> [(f64, f64); 4] {
        let c = self.center();
        let (r, b) = (self.x + self.w, self.y + self.h);
        [(self.x, self.y), (r, self.y), (r, b), (self.x, b)].map(|p| rotate_point(p, c, deg))
    }

    /// The upright box around the box turned by `deg`.
    pub fn bounds(self, deg: f64) -> Self {
        let pts = self.corners(deg);
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        for (x, y) in pts {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        Self {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }

    /// Same center, sizes times `factor` (never smaller than `MIN_SIZE`).
    pub fn scaled(self, factor: f64) -> Self {
        let f = factor.max(MIN_SIZE / self.w.min(self.h).max(1e-9));
        let (cx, cy) = self.center();
        let (w, h) = (self.w * f, self.h * f);
        Self {
            x: cx - w / 2.0,
            y: cy - h / 2.0,
            w,
            h,
        }
    }
}

/// `p` turned by `deg` around `c`; clockwise on screen (y grows downwards).
pub fn rotate_point((x, y): (f64, f64), (cx, cy): (f64, f64), deg: f64) -> (f64, f64) {
    let (sin, cos) = deg.to_radians().sin_cos();
    let (dx, dy) = (x - cx, y - cy);
    (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
}

/// An angle in degrees, brought into (-180, 180].
pub fn normalize_deg(deg: f64) -> f64 {
    let d = deg.rem_euclid(360.0);
    if d > 180.0 { d - 360.0 } else { d }
}

/// Snaps a rotation: to multiples of `step` when given (Shift), otherwise to the
/// nearest multiple of 90° within [`SNAP_DEG`]. Returns the angle and whether it
/// snapped to a right angle.
pub fn snap_angle(deg: f64, step: Option<f64>) -> (f64, bool) {
    let deg = normalize_deg(deg);
    if let Some(step) = step {
        return (normalize_deg((deg / step).round() * step), false);
    }
    let right = (deg / 90.0).round() * 90.0;
    if (deg - right).abs() <= SNAP_DEG {
        (normalize_deg(right), true)
    } else {
        (deg, false)
    }
}

/// Where a clip's picture sits, in output pixels.
pub fn clip_box(clip: &Clip, aspect: Option<f32>, out_w: i32, out_h: i32) -> Option<BoxF> {
    match clip {
        Clip::Video(m) | Clip::Image(m) => Some(match m.rect {
            Some(r) => BoxF::from_rect(r),
            None => {
                // No rect: GES fits the picture inside the frame, centered.
                let (w, h) = base_size(aspect, out_w, out_h);
                BoxF {
                    x: (out_w as f64 - w) / 2.0,
                    y: (out_h as f64 - h) / 2.0,
                    w,
                    h,
                }
            }
        }),
        Clip::Text(t) => Some(text_box(t, None, out_w, out_h)),
        Clip::Audio(_) => None,
    }
}

/// Measured text sizes: `(text, font family)` -> drawn width and height per unit of (font size × frame width), so
/// one measurement serves every size of the same words and font. Filled from the preview
/// (`StudioApp::measure_texts`).
pub type TextSizes = std::collections::HashMap<(String, String), (f64, f64)>;

/// Where the text overlay draws a title: its measured size (see [`TextSizes`]) or, before the preview has drawn
/// it, an estimate; centered on (x, y) and kept inside the frame as the overlay does.
pub fn text_box(t: &TextClip, measured: Option<(f64, f64)>, out_w: i32, out_h: i32) -> BoxF {
    let (out_w, out_h) = (out_w as f64, out_h as f64);
    let unit = t.font_size() * out_w;
    let (w, h) = match measured {
        Some((w, h)) => (w * unit, h * unit),
        None => {
            // The overlay scales the font with the frame width (as given at 640 px). Bold sans text measures about
            // 0.75 em per character and 1.45 em per line, outline and shadow included.
            let px = unit / 640.0;
            let lines: Vec<&str> = t.text.lines().collect();
            let chars = lines.iter().map(|l| l.chars().count()).max().unwrap_or(1).max(1);
            (chars as f64 * px * 0.75, lines.len().max(1) as f64 * px * 1.45)
        }
    };
    let x = (t.x * out_w - w / 2.0).min(out_w - w).max(0.0);
    let y = (t.y * out_h - h / 2.0).min(out_h - h).max(0.0);
    BoxF { x, y, w, h }
}

/// A clip's rotation in degrees (text and audio never turn).
pub fn clip_rotation(clip: &Clip) -> f64 {
    match clip {
        Clip::Video(m) | Clip::Image(m) => m.rotation.unwrap_or(0.0),
        _ => 0.0,
    }
}

/// Visible pictures at `time`, topmost first: `(layer, clip)`.
pub fn visible_at(project: &Project, time: f64) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    for (l, layer) in project.layers.iter().enumerate().rev() {
        if layer.hidden {
            continue;
        }
        for (c, clip) in layer.clips.iter().enumerate() {
            let (s, d) = clip.span();
            if !matches!(clip, Clip::Audio(_)) && time >= s && time < s + d {
                out.push((l, c));
            }
        }
    }
    out
}

/// Moves `b` so its left/center/right and top/middle/bottom snap to the frame's
/// edges and center lines within `threshold`. Returns the box and the guides hit
/// (`Some(x)` vertical line, `Some(y)` horizontal line).
pub fn snap(b: BoxF, out_w: f64, out_h: f64, threshold: f64) -> (BoxF, Option<f64>, Option<f64>) {
    let axis = |pos: f64, size: f64, full: f64| {
        let candidates = [(pos, 0.0), (pos + size / 2.0, full / 2.0), (pos + size, full)];
        candidates
            .iter()
            .map(|&(edge, line)| (line - edge, line))
            .filter(|(d, _)| d.abs() <= threshold)
            .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))
    };
    let mut out = b;
    let gx = axis(b.x, b.w, out_w).map(|(d, line)| {
        out.x += d;
        line
    });
    let gy = axis(b.y, b.h, out_h).map(|(d, line)| {
        out.y += d;
        line
    });
    (out, gx, gy)
}

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Move,
    /// Scaling around the center; distance from the center when the drag began.
    Scale {
        start_dist: f64,
        /// A title's font size when the drag began.
        start_font: f64,
    },
    /// Turning around the center: the pointer's angle and the clip's rotation
    /// when the drag began.
    Rotate {
        start_angle: f64,
        start_rotation: f64,
    },
}

#[derive(Clone, Copy)]
pub struct CanvasDrag {
    layer: usize,
    clip: usize,
    mode: Mode,
    start_pointer: (f64, f64),
    start_box: BoxF,
}

/// Screen <-> output pixel mapping for the player frame.
struct View {
    frame: Rect,
    scale: f32,
}

impl View {
    fn to_out(&self, p: Pos2) -> (f64, f64) {
        (
            ((p.x - self.frame.left()) / self.scale) as f64,
            ((p.y - self.frame.top()) / self.scale) as f64,
        )
    }

    fn pt(&self, (x, y): (f64, f64)) -> Pos2 {
        self.frame.min + Vec2::new(x as f32, y as f32) * self.scale
    }

    fn corners(&self, b: BoxF, deg: f64) -> [Pos2; 4] {
        b.corners(deg).map(|p| self.pt(p))
    }

    /// The rotate handle: under the box (turned with it), or above it when that
    /// would fall outside the frame, where it could not be grabbed.
    fn rotate_handle(&self, b: BoxF, deg: f64) -> Pos2 {
        let c = self.pt(b.center());
        let reach = b.h as f32 * self.scale / 2.0 + ROTATE_GAP;
        let (sin, cos) = (deg as f32).to_radians().sin_cos();
        let down = Vec2::new(-sin, cos) * reach;
        let below = c + down;
        if self.frame.shrink(ROTATE_R).contains(below) {
            below
        } else {
            c - down
        }
    }
}

impl StudioApp {
    fn aspect_of(&self, clip: &Clip) -> Option<f32> {
        clip.media().and_then(|m| self.media.aspect(&m.path))
    }

    fn clip_at(&self, (l, c): (usize, usize)) -> Option<&Clip> {
        self.project.layers.get(l)?.clips.get(c)
    }

    fn box_of(&self, id: (usize, usize)) -> Option<BoxF> {
        let clip = self.clip_at(id)?;
        let (out_w, out_h) = (self.project.output.width, self.project.output.height);
        if let Clip::Text(t) = clip {
            let measured = self.text_sizes.get(&(t.text.clone(), t.font_family().to_string()));
            return Some(text_box(t, measured.copied(), out_w, out_h));
        }
        clip_box(
            clip,
            self.aspect_of(clip),
            self.project.output.width,
            self.project.output.height,
        )
    }

    fn rotation_of(&self, id: (usize, usize)) -> f64 {
        self.clip_at(id).map_or(0.0, clip_rotation)
    }

    /// Pictures scale and turn; titles scale (their font size) but do not turn.
    fn is_picture(&self, id: (usize, usize)) -> bool {
        matches!(self.clip_at(id), Some(Clip::Video(_) | Clip::Image(_)))
    }

    fn is_scalable(&self, id: (usize, usize)) -> bool {
        matches!(self.clip_at(id), Some(Clip::Video(_) | Clip::Image(_) | Clip::Text(_)))
    }

    /// A title's font size (0 for anything else).
    fn font_size_of(&self, id: (usize, usize)) -> f64 {
        match self.clip_at(id) {
            Some(Clip::Text(t)) => t.font_size(),
            _ => 0.0,
        }
    }

    /// Scales a clip around its center: a picture's box, or a title's font from `start_font`.
    fn scale_clip(&mut self, (l, c): (usize, usize), start_box: BoxF, start_font: f64, factor: f64) {
        match &mut self.project.layers[l].clips[c] {
            Clip::Text(t) => t.set_font_size(start_font * factor),
            _ => self.set_box((l, c), start_box.scaled(factor)),
        }
    }

    /// Writes a new box back into the clip: a rect for pictures, a position for text.
    fn set_box(&mut self, (l, c): (usize, usize), b: BoxF) {
        let (w, h) = (self.project.output.width as f64, self.project.output.height as f64);
        match &mut self.project.layers[l].clips[c] {
            Clip::Video(m) | Clip::Image(m) => m.rect = Some(b.to_rect()),
            Clip::Text(t) => {
                let (cx, cy) = b.center();
                t.x = (cx / w).clamp(0.0, 1.0);
                t.y = (cy / h).clamp(0.0, 1.0);
            }
            Clip::Audio(_) => {}
        }
    }

    fn set_rotation(&mut self, (l, c): (usize, usize), deg: f64) {
        if let Clip::Video(m) | Clip::Image(m) = &mut self.project.layers[l].clips[c] {
            m.rotation = Some(deg);
        }
    }

    /// Handles selection, dragging, scaling, rotating and nudging over the player frame.
    pub fn canvas(&mut self, ui: &mut egui::Ui, frame: Rect) {
        let (out_w, out_h) = (self.project.output.width as f64, self.project.output.height as f64);
        let view = View {
            frame,
            scale: frame.width() / out_w as f32,
        };
        let resp = ui.interact(frame, ui.scope_id().with("canvas"), Sense::click_and_drag());
        let pointer = resp.hover_pos().or(resp.interact_pointer_pos());
        let visible = visible_at(&self.project, self.playhead);
        let selected = self.selected.filter(|s| visible.contains(s));

        // Which handle of the selected picture is under the pointer.
        let handle_at = |app: &Self, p: Pos2| -> Option<Handle> {
            let id = selected.filter(|&id| app.is_scalable(id))?;
            let (b, deg) = (app.box_of(id)?, app.rotation_of(id));
            if app.is_picture(id) && view.rotate_handle(b, deg).distance(p) <= ROTATE_R + 2.0 {
                return Some(Handle::Rotate);
            }
            view.corners(b, deg)
                .iter()
                .position(|c| c.distance(p) <= HANDLE_PX)
                .map(Handle::Corner)
        };
        let topmost_at = |app: &Self, p: Pos2| {
            visible.iter().copied().find(|&id| {
                app.box_of(id)
                    .is_some_and(|b| b.contains(view.to_out(p), app.rotation_of(id)))
            })
        };

        // Start a drag.
        // Measured from where the button went down: egui reports the drag only after the
        // pointer has moved a few pixels.
        if resp.drag_started()
            && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(resp.interact_pointer_pos())
        {
            let start_pointer = view.to_out(p);
            let target = match handle_at(self, p) {
                Some(handle) => selected.map(|id| (id, Some(handle))),
                None => topmost_at(self, p).map(|id| (id, None)),
            };
            if let Some((id, handle)) = target
                && let Some(start_box) = self.box_of(id)
            {
                let (cx, cy) = start_box.center();
                let (dx, dy) = (start_pointer.0 - cx, start_pointer.1 - cy);
                let mode = match handle {
                    Some(Handle::Corner(_)) => Mode::Scale {
                        start_dist: dx.hypot(dy).max(1.0),
                        start_font: self.font_size_of(id),
                    },
                    Some(Handle::Rotate) => Mode::Rotate {
                        start_angle: dy.atan2(dx),
                        start_rotation: self.rotation_of(id),
                    },
                    None => Mode::Move,
                };
                self.canvas_drag = Some(CanvasDrag {
                    layer: id.0,
                    clip: id.1,
                    mode,
                    start_pointer,
                    start_box,
                });
                self.select_clip(id);
            }
        }

        // Click: select the topmost picture, or clear the selection.
        if resp.clicked()
            && let Some(p) = resp.interact_pointer_pos()
            && handle_at(self, p).is_none()
        {
            match topmost_at(self, p) {
                Some(id) => self.select_clip(id),
                None => self.selected = None,
            }
        }

        // Apply the drag.
        let mut guides = Guides::default();
        if let Some(drag) = self.canvas_drag {
            let id = (drag.layer, drag.clip);
            if !resp.dragged() || self.clip_at(id).is_none() {
                self.canvas_drag = None;
            } else if let Some(p) = resp.interact_pointer_pos() {
                let now = view.to_out(p);
                let (free, shift) = ui.input(|i| (i.modifiers.alt, i.modifiers.shift));
                let (cx, cy) = drag.start_box.center();
                match drag.mode {
                    Mode::Move => {
                        let moved = BoxF {
                            x: drag.start_box.x + now.0 - drag.start_pointer.0,
                            y: drag.start_box.y + now.1 - drag.start_pointer.1,
                            ..drag.start_box
                        };
                        // Snap what is seen: the upright box around the turned picture.
                        let b = if free {
                            moved
                        } else {
                            let bounds = moved.bounds(self.rotation_of(id));
                            let threshold = (SNAP_PX / view.scale) as f64;
                            let (snapped, gx, gy) = snap(bounds, out_w, out_h, threshold);
                            (guides.x, guides.y) = (gx, gy);
                            BoxF {
                                x: moved.x + snapped.x - bounds.x,
                                y: moved.y + snapped.y - bounds.y,
                                ..moved
                            }
                        };
                        self.set_box(id, b);
                    }
                    Mode::Scale { start_dist, start_font } => {
                        let factor = (now.0 - cx).hypot(now.1 - cy) / start_dist;
                        self.scale_clip(id, drag.start_box, start_font, factor);
                    }
                    Mode::Rotate {
                        start_angle,
                        start_rotation,
                    } => {
                        let turned = (now.1 - cy).atan2(now.0 - cx) - start_angle;
                        let raw = start_rotation + turned.to_degrees();
                        let (deg, right) = if free {
                            (normalize_deg(raw), false)
                        } else {
                            snap_angle(raw, shift.then_some(15.0))
                        };
                        guides.right_angle = right;
                        self.set_rotation(id, deg);
                    }
                }
            }
        }

        // Scroll (or pinch) over the selected picture or title zooms it.
        if let (Some(id), Some(p)) = (selected, pointer)
            && self.canvas_drag.is_none()
            && self.is_scalable(id)
            && let Some(b) = self.box_of(id)
            && b.contains(view.to_out(p), self.rotation_of(id))
        {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            let factor = zoom as f64 * (scroll as f64 * 0.002).exp();
            if (factor - 1.0).abs() > 1e-4 {
                self.scale_clip(id, b, self.font_size_of(id), factor);
            }
        }

        // Arrow keys nudge the selected picture.
        if let Some(id) = selected
            && !ui.ctx().egui_wants_keyboard_input()
            && let Some(b) = self.box_of(id)
        {
            let (dx, dy, step) = ui.input(|i| {
                let k = |key| i.key_pressed(key) as i32 as f64;
                let step = if i.modifiers.shift { 10.0 } else { 1.0 };
                (
                    k(egui::Key::ArrowRight) - k(egui::Key::ArrowLeft),
                    k(egui::Key::ArrowDown) - k(egui::Key::ArrowUp),
                    step,
                )
            });
            if dx != 0.0 || dy != 0.0 {
                self.set_box(
                    id,
                    BoxF {
                        x: b.x + dx * step,
                        y: b.y + dy * step,
                        ..b
                    },
                );
            }
        }

        let hovered = pointer.and_then(|p| handle_at(self, p));
        self.paint_canvas(ui, &view, pointer, hovered, guides);
    }

    fn select_clip(&mut self, (l, c): (usize, usize)) {
        if self.selected != Some((l, c)) {
            self.inspector_tab = 0;
        }
        self.selected = Some((l, c));
        self.selected_layer = Some(l);
    }

    fn paint_canvas(&self, ui: &egui::Ui, view: &View, pointer: Option<Pos2>, hovered: Option<Handle>, guides: Guides) {
        let painter = ui.painter().with_clip_rect(view.frame.expand(ROTATE_R + 2.0));
        let visible = visible_at(&self.project, self.playhead);
        let selected = self.selected.filter(|s| visible.contains(s));

        // Hover outline on other pictures.
        if self.canvas_drag.is_none()
            && let Some(p) = pointer
            && let Some(id) = visible.iter().copied().find(|&id| {
                self.box_of(id)
                    .is_some_and(|b| b.contains(view.to_out(p), self.rotation_of(id)))
            })
            && Some(id) != selected
            && let Some(b) = self.box_of(id)
        {
            let pts = view.corners(b, self.rotation_of(id)).to_vec();
            painter.add(Shape::closed_line(
                pts,
                Stroke::new(1.0, Color32::from_white_alpha(140)),
            ));
        }

        // Snap guides across the frame.
        let guide = Stroke::new(1.0, theme::ACCENT);
        if let Some(x) = guides.x {
            let sx = view.frame.left() + x as f32 * view.scale;
            painter.add(Shape::dashed_line(
                &[Pos2::new(sx, view.frame.top()), Pos2::new(sx, view.frame.bottom())],
                guide,
                6.0,
                4.0,
            ));
        }
        if let Some(y) = guides.y {
            let sy = view.frame.top() + y as f32 * view.scale;
            painter.add(Shape::dashed_line(
                &[Pos2::new(view.frame.left(), sy), Pos2::new(view.frame.right(), sy)],
                guide,
                6.0,
                4.0,
            ));
        }

        // Selection box and handles.
        let Some(id) = selected else { return };
        let Some(b) = self.box_of(id) else { return };
        let deg = self.rotation_of(id);
        let corners = view.corners(b, deg);
        let center = view.pt(b.center());
        if guides.right_angle {
            // Upright again: a guide through the center along the box's axis.
            let (sin, cos) = (deg as f32).to_radians().sin_cos();
            let reach = view.frame.width().max(view.frame.height());
            for dir in [Vec2::new(cos, sin), Vec2::new(-sin, cos)] {
                painter.add(Shape::dashed_line(
                    &[center - dir * reach, center + dir * reach],
                    guide,
                    6.0,
                    4.0,
                ));
            }
        }
        painter.add(Shape::closed_line(
            corners.to_vec(),
            Stroke::new(3.0, Color32::from_black_alpha(90)),
        ));
        painter.add(Shape::closed_line(corners.to_vec(), Stroke::new(1.5, Color32::WHITE)));
        let picture = self.is_picture(id);
        let handle = view.rotate_handle(b, deg);
        if self.is_scalable(id) {
            for c in corners {
                painter.circle(c, 5.5, Color32::WHITE, Stroke::new(1.0, Color32::from_black_alpha(120)));
            }
        }
        if picture {
            let rotating = matches!(self.canvas_drag.map(|d| d.mode), Some(Mode::Rotate { .. }));
            let fill = if rotating || hovered == Some(Handle::Rotate) {
                theme::ACCENT
            } else {
                Color32::WHITE
            };
            painter.circle(handle, ROTATE_R, fill, Stroke::new(1.0, Color32::from_black_alpha(120)));
            painter.text(
                handle,
                egui::Align2::CENTER_CENTER,
                icon::ARROW_CLOCKWISE,
                FontId::proportional(13.0),
                Color32::from_gray(30),
            );
        }

        // Cursor and a live readout while dragging.
        let corner_cursor = |i: usize| {
            let v = corners[i] - center;
            if v.x * v.y > 0.0 {
                egui::CursorIcon::ResizeNwSe
            } else {
                egui::CursorIcon::ResizeNeSw
            }
        };
        let inside = pointer.is_some_and(|p| b.contains(view.to_out(p), deg));
        let cursor = match (self.canvas_drag.map(|d| d.mode), hovered) {
            (Some(Mode::Scale { .. }), _) => {
                let p = pointer.unwrap_or(center);
                Some(if (p.x - center.x) * (p.y - center.y) > 0.0 {
                    egui::CursorIcon::ResizeNwSe
                } else {
                    egui::CursorIcon::ResizeNeSw
                })
            }
            (Some(Mode::Rotate { .. }), _) => Some(egui::CursorIcon::Grabbing),
            (Some(Mode::Move), _) => Some(egui::CursorIcon::Grabbing),
            (None, Some(Handle::Rotate)) => Some(egui::CursorIcon::PointingHand),
            (None, Some(Handle::Corner(i))) => Some(corner_cursor(i)),
            (None, None) if inside => Some(egui::CursorIcon::Grab),
            _ => None,
        };
        if let Some(c) = cursor {
            ui.ctx().set_cursor_icon(c);
        }
        if let Some(drag) = self.canvas_drag {
            let (w, h) = (self.project.output.width as f64, self.project.output.height as f64);
            let (cx, cy) = b.center();
            let text = match drag.mode {
                Mode::Move => format!("X {:.0}   Y {:.0}", cx - w / 2.0, h / 2.0 - cy),
                Mode::Scale { .. } => format!("{:.0} × {:.0}", b.w, b.h),
                Mode::Rotate { .. } => format!("{deg:.0}°"),
            };
            let bottom = corners.iter().map(|c| c.y).fold(f32::MIN, f32::max);
            let bottom = if picture {
                bottom.max(handle.y + ROTATE_R)
            } else {
                bottom
            };
            let galley = painter.layout_no_wrap(text, FontId::proportional(11.5), Color32::WHITE);
            let pill = Rect::from_center_size(Pos2::new(center.x, bottom + 16.0), galley.size() + Vec2::new(12.0, 4.0));
            painter.rect_filled(pill, CornerRadius::same(4), Color32::from_black_alpha(190));
            painter.galley(pill.min + Vec2::new(6.0, 2.0), galley, Color32::WHITE);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Handle {
    /// A corner: 0 top-left, 1 top-right, 2 bottom-right, 3 bottom-left.
    Corner(usize),
    Rotate,
}

/// What to draw for the current drag's snapping.
#[derive(Clone, Copy, Default)]
struct Guides {
    /// Vertical line at this x (output px).
    x: Option<f64>,
    /// Horizontal line at this y (output px).
    y: Option<f64>,
    /// The rotation snapped to a right angle.
    right_angle: bool,
}

#[cfg(test)]
mod tests {
    use tinicut_model::{Layer, MediaClip};

    use super::*;

    #[test]
    fn default_box_fits_and_centers() {
        let clip = Clip::Image(MediaClip::new("/a.png".into(), 0.0, 5.0));
        let b = clip_box(&clip, Some(1.0), 1280, 720).unwrap();
        assert_eq!(
            b,
            BoxF {
                x: 280.0,
                y: 0.0,
                w: 720.0,
                h: 720.0
            }
        );
    }

    #[test]
    fn scaling_keeps_the_center() {
        let b = BoxF {
            x: 100.0,
            y: 100.0,
            w: 200.0,
            h: 100.0,
        }
        .scaled(0.5);
        assert_eq!(
            b,
            BoxF {
                x: 150.0,
                y: 125.0,
                w: 100.0,
                h: 50.0
            }
        );
        let tiny = BoxF {
            x: 0.0,
            y: 0.0,
            w: 100.0,
            h: 50.0,
        }
        .scaled(0.001);
        assert!(tiny.h >= MIN_SIZE - 1e-9, "never collapses");
    }

    #[test]
    fn snaps_to_center_and_edges() {
        // Center 3 px off the frame center -> snapped, vertical guide at 640.
        let (b, gx, gy) = snap(
            BoxF {
                x: 543.0,
                y: 300.0,
                w: 200.0,
                h: 100.0,
            },
            1280.0,
            720.0,
            6.0,
        );
        assert_eq!((b.x, gx, gy), (540.0, Some(640.0), None));
        // Right edge 4 px from the frame's right edge, bottom 2 px from the bottom.
        let (b, gx, gy) = snap(
            BoxF {
                x: 1076.0,
                y: 618.0,
                w: 200.0,
                h: 100.0,
            },
            1280.0,
            720.0,
            6.0,
        );
        assert_eq!((b.x, b.y, gx, gy), (1080.0, 620.0, Some(1280.0), Some(720.0)));
        // Far from everything: unchanged.
        let free = BoxF {
            x: 300.0,
            y: 200.0,
            w: 100.0,
            h: 100.0,
        };
        assert_eq!(snap(free, 1280.0, 720.0, 6.0), (free, None, None));
    }

    #[test]
    fn topmost_visible_first_and_hidden_skipped() {
        let mut p = Project::default();
        let mut bottom = Layer::new("bottom");
        bottom
            .clips
            .push(Clip::Video(MediaClip::new("/v.mp4".into(), 0.0, 10.0)));
        let mut top = Layer::new("top");
        top.clips.push(Clip::Text(TextClip::new("hi", 2.0, 3.0)));
        let mut hidden = Layer::new("hidden");
        hidden.hidden = true;
        hidden
            .clips
            .push(Clip::Image(MediaClip::new("/i.png".into(), 0.0, 10.0)));
        p.layers = vec![bottom, top, hidden];
        assert_eq!(visible_at(&p, 3.0), [(1, 0), (0, 0)]);
        assert_eq!(visible_at(&p, 6.0), [(0, 0)]);
    }

    #[test]
    fn text_box_is_centered_on_its_position() {
        let mut t = TextClip::new("Hello", 0.0, 3.0);
        t.font = "Sans 32".into();
        (t.x, t.y) = (0.5, 0.5);
        let b = clip_box(&Clip::Text(t), None, 1280, 720).unwrap();
        assert!((b.center().0 - 640.0).abs() < 1e-6 && (b.center().1 - 360.0).abs() < 1e-6);
    }

    #[test]
    fn a_measured_text_box_grows_with_the_font() {
        let mut t = TextClip::new("Baby Shark", 0.0, 3.0);
        t.font = "Sans Bold 40".into();
        // Drawn 600 x 118 at size 40 on a 1280 px frame.
        let measured = Some((600.0 / (40.0 * 1280.0), 118.0 / (40.0 * 1280.0)));
        let b = text_box(&t, measured, 1280, 720);
        assert!(
            close((b.w, b.h), (600.0, 118.0)) && close(b.center(), (640.0, 360.0)),
            "{b:?}"
        );
        t.set_font_size(80.0);
        let b = text_box(&t, measured, 1280, 720);
        assert!(close((b.w, b.h), (1200.0, 236.0)), "{b:?}");
        // Wider than the frame: the overlay keeps it inside on the left.
        t.set_font_size(120.0);
        assert_eq!(text_box(&t, measured, 1280, 720).x, 0.0);
    }

    /// The app with one title "Baby Shark" (Sans Bold 40) in the middle of a 1280x720 frame, drawn 400 x 100.
    fn app_with_title() -> StudioApp {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        let mut layer = Layer::new("title");
        let mut t = TextClip::new("Baby Shark", 0.0, 5.0);
        t.font = "Sans Bold 40".into();
        layer.clips.push(Clip::Text(t));
        app.project.layers.push(layer);
        app.text_sizes.insert(
            ("Baby Shark".into(), "Sans Bold".into()),
            (400.0 / (40.0 * 1280.0), 100.0 / (40.0 * 1280.0)),
        );
        app.playhead = 1.0;
        app.selected = Some((0, 0));
        app
    }

    fn font_size(h: &egui_kittest::Harness<'_, StudioApp>) -> f64 {
        match &h.state().project.layers[0].clips[0] {
            Clip::Text(t) => t.font_size(),
            _ => unreachable!(),
        }
    }

    /// Real pointer input: a title scales from its corner like a picture, by changing its font size.
    #[test]
    fn dragging_a_title_corner_changes_its_size() {
        let frame = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(640.0, 360.0));
        let mut harness = harness(frame, app_with_title());
        harness.step();
        // Half size: center (330, 190), box 200 x 50 on screen, bottom-right corner (430, 215).
        let (center, corner) = (Pos2::new(330.0, 190.0), Pos2::new(430.0, 215.0));
        let to = center + (corner - center) * 2.0;
        harness.drag_at(corner);
        harness.step();
        for t in [0.25, 0.5, 0.75, 1.0] {
            harness.hover_at(corner + (to - corner) * t);
            harness.step();
        }
        harness.drop_at(to);
        harness.step();
        assert!(
            (font_size(&harness) - 80.0).abs() < 0.5,
            "twice as far, twice the size: {}",
            font_size(&harness)
        );
        let Clip::Text(t) = &harness.state().project.layers[0].clips[0] else {
            unreachable!()
        };
        assert!(close((t.x, t.y), (0.5, 0.5)), "it stays centered");
    }

    #[test]
    fn scrolling_over_a_title_zooms_it() {
        let frame = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(640.0, 360.0));
        let mut harness = harness(frame, app_with_title());
        harness.hover_at(Pos2::new(330.0, 190.0));
        harness.step();
        harness.event(egui::Event::Zoom(1.5));
        harness.step();
        assert!((font_size(&harness) - 60.0).abs() < 0.5, "{}", font_size(&harness));
    }

    /// Real pointer input through egui: drag the body to move, a corner to scale.
    #[test]
    fn dragging_in_the_player_moves_and_scales() {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        let mut layer = Layer::new("logo");
        let mut logo = MediaClip::new("/logo.png".into(), 0.0, 5.0);
        logo.rect = Some(OutRect {
            x: 0,
            y: 0,
            width: 320,
            height: 180,
        });
        layer.clips.push(Clip::Image(logo));
        app.project.layers.push(layer);
        app.playhead = 1.0;

        // The player frame shows 1280x720 at half size.
        let frame = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(640.0, 360.0));
        let mut harness = harness(frame, app);
        let rect = |h: &egui_kittest::Harness<'_, StudioApp>| match &h.state().project.layers[0].clips[0] {
            Clip::Image(m) => m.rect.unwrap(),
            _ => unreachable!(),
        };
        let drag = |h: &mut egui_kittest::Harness<'_, StudioApp>, from: Pos2, to: Pos2| {
            h.drag_at(from);
            h.step();
            for t in [0.25, 0.5, 0.75, 1.0] {
                h.hover_at(from + (to - from) * t);
                h.step();
            }
            h.drop_at(to);
            h.step();
            h.step();
        };

        // Box center on screen: (10 + 80, 10 + 45). Move right 100 screen px = 200 output px.
        drag(&mut harness, Pos2::new(90.0, 55.0), Pos2::new(190.0, 55.0));
        assert_eq!(harness.state().selected, Some((0, 0)), "dragging selects");
        assert_eq!(
            rect(&harness),
            OutRect {
                x: 200,
                y: 0,
                width: 320,
                height: 180
            }
        );

        // Bottom-right corner on screen: (10 + 260, 10 + 90). Dragging it away from the
        // center doubles the distance -> twice the size around the same center.
        let center = Pos2::new(10.0 + 180.0, 10.0 + 45.0);
        let corner = Pos2::new(270.0, 100.0);
        drag(&mut harness, corner, center + (corner - center) * 2.0);
        assert_eq!(
            rect(&harness),
            OutRect {
                x: 40,
                y: -90,
                width: 640,
                height: 360
            }
        );
    }

    /// The canvas alone in a test harness, with the app's fonts (for the icons).
    fn harness<'a>(frame: Rect, app: StudioApp) -> egui_kittest::Harness<'a, StudioApp> {
        egui_kittest::Harness::builder()
            .with_context_setup(crate::theme::install)
            .build_ui_state(move |ui, app: &mut StudioApp| app.canvas(ui, frame), app)
    }

    fn close(a: (f64, f64), b: (f64, f64)) -> bool {
        (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9
    }

    #[test]
    fn rotation_is_clockwise_on_screen() {
        // y grows downwards: a point right of the center ends up below it.
        assert!(close(rotate_point((10.0, 0.0), (0.0, 0.0), 90.0), (0.0, 10.0)));
        let b = BoxF {
            x: 0.0,
            y: 0.0,
            w: 200.0,
            h: 100.0,
        };
        // Turned 90°: the bounds are 100 wide and 200 tall, same center.
        let r = b.bounds(90.0);
        assert!(close((r.w, r.h), (100.0, 200.0)) && close(r.center(), b.center()));
        // A point past the right end is outside upright, inside once turned.
        assert!(!b.contains((100.0, 140.0), 0.0));
        assert!(b.contains((100.0, 140.0), 90.0));
    }

    #[test]
    fn angles_snap_to_right_angles_or_steps() {
        assert_eq!(normalize_deg(270.0), -90.0);
        assert_eq!(normalize_deg(-180.0), 180.0);
        assert_eq!(snap_angle(92.5, None), (90.0, true));
        assert_eq!(snap_angle(80.0, None), (80.0, false));
        assert_eq!(snap_angle(178.0, None), (180.0, true));
        assert_eq!(snap_angle(37.0, Some(15.0)), (30.0, false));
    }

    /// Real pointer input: drag the handle under the logo around its center.
    #[test]
    fn dragging_the_handle_rotates() {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        let mut layer = Layer::new("logo");
        let mut logo = MediaClip::new("/logo.png".into(), 0.0, 5.0);
        logo.rect = Some(OutRect {
            x: 480,
            y: 270,
            width: 320,
            height: 180,
        });
        layer.clips.push(Clip::Image(logo));
        app.project.layers.push(layer);
        app.playhead = 1.0;
        app.selected = Some((0, 0));

        // Half size: the logo's center is at (10 + 320, 10 + 180) on screen, its
        // bottom edge 45 px below, and the handle ROTATE_GAP further.
        let frame = Rect::from_min_size(Pos2::new(10.0, 10.0), Vec2::new(640.0, 360.0));
        let mut harness = harness(frame, app);
        harness.step();
        let center = Pos2::new(330.0, 190.0);
        let handle = center + Vec2::new(0.0, 45.0 + ROTATE_GAP);
        let rotation = |h: &egui_kittest::Harness<'_, StudioApp>| match &h.state().project.layers[0].clips[0] {
            Clip::Image(m) => m.rotation,
            _ => unreachable!(),
        };
        let mut turn = |to_angle_deg: f32| {
            let reach = 45.0 + ROTATE_GAP;
            harness.drag_at(handle);
            harness.step();
            // Sweep from straight down (90°) to the target, along the circle.
            for i in 1..=8 {
                let a = (90.0 + (to_angle_deg - 90.0) * i as f32 / 8.0).to_radians();
                harness.hover_at(center + Vec2::new(a.cos(), a.sin()) * reach);
                harness.step();
            }
            let a = to_angle_deg.to_radians();
            harness.drop_at(center + Vec2::new(a.cos(), a.sin()) * reach);
            harness.step();
            harness.step();
        };
        // Down -> left is clockwise on screen: +90°, the box itself unchanged.
        turn(181.0);
        assert_eq!(rotation(&harness), Some(90.0), "snapped to the right angle");
        assert_eq!(
            harness.state().project.layers[0].clips[0]
                .media()
                .unwrap()
                .rect
                .unwrap()
                .width,
            320
        );
    }
}
