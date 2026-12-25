//! The start screen: create or import a project, and the project list from
//! the database (cover, name, format, duration, last edit), with a trash.

use chrono::{DateTime, Utc};
use eframe::egui::{self, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2};
use tinicut_model::kind_for_path;
use tinicut_store::requests::{ListProjectsQuery, RenameProjectRequest};
use tinicut_store::{Project, StudioService};
use uuid::Uuid;

use crate::app::StudioApp;
use crate::library::grid;
use crate::storage::Storage;
use crate::theme::{self, icon};
use crate::timeline_view::fmt_time;
use crate::widgets;

#[derive(Default)]
pub struct Home {
    /// Showing the trash instead of the regular list.
    pub trashed: bool,
    /// Showing the Settings page instead of a list.
    pub settings: bool,
    pub search: String,
    pub projects: Vec<Project>,
    /// Rename dialog: project and the name being typed.
    renaming: Option<(Uuid, String)>,
    /// "Delete forever?" dialog.
    deleting: Option<Project>,
}

impl Home {
    /// Reloads the list for the current view and search.
    pub fn refresh(&mut self, storage: Option<&Storage>, error: &mut Option<String>) {
        let Some(store) = storage else { return };
        let query = ListProjectsQuery {
            trashed: self.trashed,
            search: Some(self.search.clone()),
            ..Default::default()
        };
        match store.block(store.svc().list_projects(query)) {
            Ok(list) => self.projects = list,
            Err(e) => *error = Some(format!("{e:#}")),
        }
    }
}

enum Action {
    Open(Uuid),
    Create,
    Import,
    /// Open the rename dialog.
    AskRename(Uuid, String),
    Rename(Uuid, String),
    Duplicate(Uuid),
    /// Open the "delete forever?" dialog.
    AskDelete(Project),
    Trash(Uuid),
    Restore(Uuid),
    Delete(Uuid),
    View(bool),
    Search,
    Settings,
}

/// "just now", "5 min ago", "3 h ago", "2 days ago", then the date.
pub fn ago(t: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let s = (now - t).num_seconds().max(0);
    match s {
        0..60 => "just now".into(),
        60..3600 => format!("{} min ago", s / 60),
        3600..86_400 => format!("{} h ago", s / 3600),
        86_400..172_800 => "yesterday".into(),
        172_800..604_800 => format!("{} days ago", s / 86_400),
        _ => t.format("%b %-d, %Y").to_string(),
    }
}

impl StudioApp {
    pub fn home_screen(&mut self, ui: &mut egui::Ui) {
        let Some(mut home) = self.home.take() else { return };
        let mut actions = Vec::new();

        egui::Panel::top("home-top")
            .frame(
                egui::Frame::new()
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(16, 10)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon::FILM_SLATE).size(22.0).color(theme::ACCENT));
                    ui.label(RichText::new("TiniCut").font(theme::heading(16.0)));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let search = egui::TextEdit::singleline(&mut home.search)
                            .hint_text(format!("{}  Search projects", icon::MAGNIFYING_GLASS))
                            .desired_width(240.0)
                            .margin(egui::Margin::symmetric(10, 6));
                        if ui.add(search).changed() {
                            actions.push(Action::Search);
                        }
                        ui.add_space(8.0);
                        self.agent_button(ui);
                    });
                });
            });

        egui::Panel::left("home-nav")
            .exact_size(210.0)
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::same(12)),
            )
            .show(ui, |ui| {
                for (glyph, label, trashed) in [(icon::SQUARES_FOUR, "Projects", false), (icon::TRASH, "Trash", true)] {
                    let active = !home.settings && home.trashed == trashed;
                    if nav_item(ui, glyph, label, active).clicked() && !active {
                        actions.push(Action::View(trashed));
                    }
                }
                if nav_item(ui, icon::GEAR_SIX, "Settings", home.settings).clicked() && !home.settings {
                    actions.push(Action::Settings);
                }
                ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
                    if let Some(store) = &self.storage {
                        ui.add(
                            egui::Label::new(
                                RichText::new(store.path.display().to_string())
                                    .small()
                                    .color(theme::TEXT_DIM),
                            )
                            .truncate(),
                        )
                        .on_hover_text(store.path.display().to_string());
                        ui.label(
                            RichText::new(format!("{}  SQLite library", icon::DATABASE))
                                .small()
                                .color(theme::TEXT_DIM),
                        );
                    }
                });
            });

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(egui::Margin::same(24)))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                    if home.settings {
                        self.settings_page(ui);
                        return;
                    }
                    if !home.trashed {
                        start_cards(ui, &mut actions);
                        ui.add_space(28.0);
                    }
                    let title = if home.trashed { "Trash" } else { "Projects" };
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(title).font(theme::heading(17.0)));
                        ui.label(RichText::new(home.projects.len().to_string()).color(theme::TEXT_DIM));
                    });
                    if home.trashed {
                        ui.label(
                            RichText::new(
                                "Projects here can be restored, or deleted for good with their export history.",
                            )
                            .color(theme::TEXT_DIM),
                        );
                    }
                    ui.add_space(12.0);
                    if home.projects.is_empty() {
                        let text = match (home.trashed, home.search.trim().is_empty()) {
                            (true, _) => "The trash is empty.",
                            (false, true) => "No projects yet: create one above.",
                            (false, false) => "No project matches the search.",
                        };
                        ui.add_space(30.0);
                        ui.vertical_centered(|ui| ui.label(RichText::new(text).color(theme::TEXT_DIM)));
                        return;
                    }
                    let (cols, w) = grid(ui.available_width(), 210.0, 18.0);
                    let now = Utc::now();
                    for row in home.projects.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 18.0;
                            for project in row {
                                self.project_card(ui, project, w, now, home.trashed, &mut actions);
                            }
                        });
                        ui.add_space(18.0);
                    }
                });
            });

        // Dialogs.
        if let Some((id, name)) = &mut home.renaming {
            let mut close = false;
            let modal = egui::Modal::new(ui.make_persistent_id("rename"))
                .frame(theme::dialog_frame())
                .show(ui.ctx(), |ui| {
                    ui.set_width(320.0);
                    ui.label(RichText::new("Rename project").font(theme::heading(15.0)));
                    ui.add_space(8.0);
                    let edit = ui.add(
                        egui::TextEdit::singleline(name)
                            .desired_width(f32::INFINITY)
                            .margin(egui::Margin::same(8)),
                    );
                    edit.request_focus();
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.add(theme::primary_button("Rename")).clicked() || enter {
                            actions.push(Action::Rename(*id, name.clone()));
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            if close || modal.should_close() {
                home.renaming = None;
            }
        }
        if let Some(project) = &home.deleting {
            let mut close = false;
            let modal = egui::Modal::new(ui.make_persistent_id("delete"))
                .frame(theme::dialog_frame())
                .show(ui.ctx(), |ui| {
                    ui.set_width(340.0);
                    ui.label(RichText::new("Delete forever?").font(theme::heading(15.0)));
                    ui.add_space(6.0);
                    ui.label(format!(
                        "“{}” and its export history will be deleted. Media files stay on disk.",
                        project.name
                    ));
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        let delete =
                            egui::Button::new(RichText::new("Delete").color(Color32::WHITE)).fill(theme::DANGER);
                        if ui.add(delete).clicked() {
                            actions.push(Action::Delete(project.id));
                            close = true;
                        }
                        if ui.button("Cancel").clicked() {
                            close = true;
                        }
                    });
                });
            if close || modal.should_close() {
                home.deleting = None;
            }
        }

        // Apply what was clicked.
        let mut reload = false;
        for action in actions {
            let Some(store) = &self.storage else { break };
            let svc: &dyn StudioService = store.svc();
            let result = match action {
                Action::Open(id) => {
                    self.home = Some(home);
                    self.open_stored(id);
                    return;
                }
                Action::Create => {
                    self.home = Some(home);
                    self.create_project();
                    return;
                }
                Action::Import => {
                    if let Some(path) = rfd::FileDialog::new().add_filter("Project", &["json"]).pick_file() {
                        self.home = Some(home);
                        self.import_project_file(path);
                        return;
                    }
                    Ok(())
                }
                Action::AskRename(id, name) => {
                    home.renaming = Some((id, name));
                    continue;
                }
                Action::AskDelete(project) => {
                    home.deleting = Some(project);
                    continue;
                }
                Action::Rename(id, name) => store
                    .block(svc.rename_project(id, RenameProjectRequest { name }))
                    .map(drop),
                Action::Duplicate(id) => store.block(svc.duplicate_project(id)).map(drop),
                Action::Trash(id) => store.block(svc.trash_project(id)).map(drop),
                Action::Restore(id) => store.block(svc.restore_project(id)).map(drop),
                Action::Delete(id) => store.block(svc.delete_project(id)),
                Action::View(trashed) => {
                    home.trashed = trashed;
                    home.settings = false;
                    Ok(())
                }
                Action::Settings => {
                    home.settings = true;
                    continue;
                }
                Action::Search => Ok(()),
            };
            if let Err(e) = result {
                self.error = Some(format!("{e:#}"));
            }
            reload = true;
        }
        if reload {
            home.refresh(self.storage.as_ref(), &mut self.error);
        }
        self.home = Some(home);
    }

    /// App settings. Today: the AI agent connection.
    fn settings_page(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Settings").font(theme::heading(17.0)));
        ui.add_space(16.0);
        egui::Frame::new()
            .fill(theme::PANEL)
            .corner_radius(CornerRadius::same(8))
            .inner_margin(egui::Margin::same(16))
            .show(ui, |ui| {
                ui.set_max_width(520.0);
                self.agent_panel(ui);
            });
    }

    fn project_card(
        &mut self,
        ui: &mut egui::Ui,
        project: &Project,
        width: f32,
        now: DateTime<Utc>,
        trashed: bool,
        actions: &mut Vec<Action>,
    ) {
        let thumb_h = (width * 9.0 / 16.0).round();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, thumb_h + 48.0), Sense::click());
        let thumb = Rect::from_min_size(rect.min, Vec2::new(width, thumb_h));
        let painter = ui.painter();
        painter.rect_filled(thumb, CornerRadius::same(8), theme::SURFACE);

        let cover = project.cover_path.as_deref().map(std::path::Path::new);
        let mut drawn = false;
        if let Some(path) = cover
            && let Some(kind) = kind_for_path(path)
        {
            self.media.request(path, kind);
            if let Some(thumbs) = self.media.thumbs(ui.ctx(), path) {
                let tex = &thumbs[0].1;
                let size = tex.resolution_vec2();
                let (ta, ra) = (size.x / size.y, thumb.width() / thumb.height());
                let uv = if ta > ra {
                    let w = ra / ta;
                    Rect::from_min_max(Pos2::new((1.0 - w) / 2.0, 0.0), Pos2::new((1.0 + w) / 2.0, 1.0))
                } else {
                    let h = ta / ra;
                    Rect::from_min_max(Pos2::new(0.0, (1.0 - h) / 2.0), Pos2::new(1.0, (1.0 + h) / 2.0))
                };
                let tint = if trashed {
                    Color32::from_gray(110)
                } else {
                    Color32::WHITE
                };
                egui::Image::new((tex.id(), thumb.size()))
                    .uv(uv)
                    .tint(tint)
                    .corner_radius(CornerRadius::same(8))
                    .paint_at(ui, thumb);
                drawn = true;
            }
        }
        let painter = ui.painter();
        if !drawn {
            painter.text(
                thumb.center(),
                egui::Align2::CENTER_CENTER,
                icon::FILM_STRIP,
                FontId::proportional(30.0),
                theme::TEXT_DIM,
            );
        }
        let f = project.format;
        widgets::badge(
            painter,
            thumb.left_top() + Vec2::new(8.0, 8.0),
            egui::Align2::LEFT_TOP,
            &format!("{}×{}", f.width, f.height),
        );
        if project.duration_ms > 0 {
            let duration = fmt_time(project.duration_ms as f64 / 1000.0);
            widgets::badge(
                painter,
                thumb.right_bottom() - Vec2::new(8.0, 8.0),
                egui::Align2::RIGHT_BOTTOM,
                &duration,
            );
        }

        let hovered = resp.hovered() || resp.context_menu_opened();
        if hovered {
            painter.rect_stroke(
                thumb,
                CornerRadius::same(8),
                Stroke::new(2.0, theme::ACCENT),
                StrokeKind::Inside,
            );
        }
        let name_pos = Pos2::new(rect.left() + 2.0, thumb.bottom() + 8.0);
        let name = painter.layout(project.name.clone(), theme::heading(13.5), theme::TEXT, width - 34.0);
        let name_h = name.rows.first().map_or(16.0, |r| r.rect().height());
        painter
            .with_clip_rect(Rect::from_min_size(name_pos, Vec2::new(width - 34.0, name_h)))
            .galley(name_pos, name, theme::TEXT);
        let when = if let Some(t) = project.trashed_at {
            format!("Trashed {}", ago(t, now))
        } else {
            format!("Edited {}", ago(project.updated_at, now))
        };
        painter.text(
            name_pos + Vec2::new(0.0, 21.0),
            egui::Align2::LEFT_TOP,
            when,
            FontId::proportional(12.0),
            theme::TEXT_DIM,
        );

        // "…" menu, also on right-click.
        let dots_rect = Rect::from_min_size(Pos2::new(rect.right() - 28.0, thumb.bottom() + 6.0), Vec2::splat(26.0));
        let dots = ui.put(
            dots_rect,
            egui::Button::new(RichText::new(icon::DOTS_THREE).size(16.0)).frame_when_inactive(false),
        );
        let menu = |ui: &mut egui::Ui, actions: &mut Vec<Action>| {
            if trashed {
                if ui
                    .button(format!("{}  Restore", icon::ARROW_COUNTER_CLOCKWISE))
                    .clicked()
                {
                    actions.push(Action::Restore(project.id));
                }
                if ui
                    .button(RichText::new(format!("{}  Delete forever", icon::TRASH)).color(theme::DANGER))
                    .clicked()
                {
                    actions.push(Action::AskDelete(project.clone()));
                }
            } else {
                if ui.button(format!("{}  Open", icon::FOLDER_OPEN)).clicked() {
                    actions.push(Action::Open(project.id));
                }
                if ui.button(format!("{}  Rename", icon::PENCIL_SIMPLE)).clicked() {
                    actions.push(Action::AskRename(project.id, project.name.clone()));
                }
                if ui.button(format!("{}  Duplicate", icon::COPY)).clicked() {
                    actions.push(Action::Duplicate(project.id));
                }
                ui.separator();
                if ui
                    .button(RichText::new(format!("{}  Move to trash", icon::TRASH)).color(theme::DANGER))
                    .clicked()
                {
                    actions.push(Action::Trash(project.id));
                }
            }
        };
        egui::Popup::menu(&dots).show(|ui| menu(ui, actions));
        resp.context_menu(|ui| menu(ui, actions));
        if resp.clicked() && !trashed {
            actions.push(Action::Open(project.id));
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    }
}

fn nav_item(ui: &mut egui::Ui, glyph: &str, label: &str, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 36.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, label));
    let painter = ui.painter();
    if active {
        painter.rect_filled(rect, CornerRadius::same(6), theme::SURFACE_HI);
    } else if resp.hovered() {
        painter.rect_filled(rect, CornerRadius::same(6), theme::SURFACE);
    }
    let color = if active { theme::ACCENT } else { theme::TEXT };
    painter.text(
        rect.left_center() + Vec2::new(12.0, 0.0),
        egui::Align2::LEFT_CENTER,
        glyph,
        FontId::proportional(17.0),
        color,
    );
    painter.text(
        rect.left_center() + Vec2::new(38.0, 0.0),
        egui::Align2::LEFT_CENTER,
        label,
        theme::heading(13.5),
        color,
    );
    resp
}

/// "Create project" and "Import project file".
fn start_cards(ui: &mut egui::Ui, actions: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 18.0;
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(420.0, 128.0), Sense::click());
        let fill = if resp.hovered() {
            Color32::from_rgb(0x10, 0x3C, 0x42)
        } else {
            theme::ACCENT_DARK
        };
        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(10),
            fill,
            Stroke::new(1.0, theme::ACCENT.linear_multiply(0.5)),
            StrokeKind::Inside,
        );
        let circle = rect.left_center() + Vec2::new(56.0, 0.0);
        painter.circle_filled(circle, 26.0, theme::ACCENT);
        painter.text(
            circle,
            egui::Align2::CENTER_CENTER,
            icon::PLUS,
            FontId::proportional(24.0),
            Color32::from_rgb(0x06, 0x1A, 0x1C),
        );
        painter.text(
            rect.left_center() + Vec2::new(100.0, -11.0),
            egui::Align2::LEFT_CENTER,
            "Create project",
            theme::heading(18.0),
            Color32::WHITE,
        );
        painter.text(
            rect.left_center() + Vec2::new(100.0, 14.0),
            egui::Align2::LEFT_CENTER,
            "Start from an empty timeline",
            FontId::proportional(13.0),
            theme::TEXT_DIM,
        );
        if resp.clicked() {
            actions.push(Action::Create);
        }

        let (rect, resp) = ui.allocate_exact_size(Vec2::new(240.0, 128.0), Sense::click());
        let fill = if resp.hovered() {
            theme::SURFACE_HI
        } else {
            theme::SURFACE
        };
        let painter = ui.painter();
        painter.rect(
            rect,
            CornerRadius::same(10),
            fill,
            Stroke::new(1.0, theme::BORDER),
            StrokeKind::Inside,
        );
        painter.text(
            rect.center() - Vec2::new(0.0, 16.0),
            egui::Align2::CENTER_CENTER,
            icon::FOLDER_OPEN,
            FontId::proportional(26.0),
            theme::TEXT,
        );
        painter.text(
            rect.center() + Vec2::new(0.0, 20.0),
            egui::Align2::CENTER_CENTER,
            "Import project file",
            theme::heading(13.5),
            theme::TEXT,
        );
        if resp.clicked() {
            actions.push(Action::Import);
        }
        if resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
    });
}

#[cfg(test)]
mod tests {
    use chrono::{Duration, TimeZone};
    use egui_kittest::kittest::Queryable;

    use super::*;

    fn home_harness() -> egui_kittest::Harness<'static, StudioApp> {
        let mut app = StudioApp::with_context(egui::Context::default(), None);
        let dir = std::env::temp_dir().join(format!("tinicut-test-{}", Uuid::now_v7()));
        app.storage = Some(Storage::open(&dir.join("studio.db")).unwrap());
        app.go_home();
        egui_kittest::Harness::builder()
            .with_size(Vec2::new(1200.0, 800.0))
            .with_context_setup(crate::theme::install)
            .build_ui_state(|ui, app: &mut StudioApp| app.home_screen(ui), app)
    }

    /// Agents need the server before a project is open (to list or create one), so home offers it too.
    #[test]
    fn the_agent_can_be_turned_on_from_home() {
        let mut harness = home_harness();
        harness.step();
        assert!(
            harness.query_by_label_contains("Agent").is_some(),
            "Agent button in the top bar"
        );

        harness.get_by_label_contains("Settings").click();
        harness.run();
        assert!(harness.state().home.as_ref().unwrap().settings);
        assert!(
            harness.query_by_label("Connect to AI agent").is_some(),
            "the Agent section"
        );

        harness.get_by_label_contains("Projects").click();
        harness.run();
        assert!(!harness.state().home.as_ref().unwrap().settings, "back to the list");
    }

    #[test]
    fn ago_reads_naturally() {
        let now = Utc.with_ymd_and_hms(2026, 12, 24, 12, 0, 0).unwrap();
        assert_eq!(ago(now - Duration::seconds(20), now), "just now");
        assert_eq!(ago(now - Duration::minutes(5), now), "5 min ago");
        assert_eq!(ago(now - Duration::hours(3), now), "3 h ago");
        assert_eq!(ago(now - Duration::hours(30), now), "yesterday");
        assert_eq!(ago(now - Duration::days(4), now), "4 days ago");
        assert_eq!(ago(now - Duration::days(40), now), "Nov 14, 2026");
    }
}
