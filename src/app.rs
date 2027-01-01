use crate::model::{load_config, save_config, AppConfig, Folder, ThemeMode, MAX_GRID_STEP, MIN_GRID_STEP};
#[cfg(target_os = "windows")]
use crate::desktop_layer;
use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use uuid::Uuid;

pub struct DeskFoldersApp {
    config: AppConfig,
    new_folder_name: String,
    editing_folder_id: Option<Uuid>,
    editing_folder_name: String,
    applied_dark_mode: bool,
    bring_widgets_front: bool,
    status: String,
    geometry_dirty: bool,
    last_geometry_save: Instant,
}

impl DeskFoldersApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let (config, status) = match load_config() {
            Ok(config) => (config, "Готово".to_owned()),
            Err(error) => (AppConfig::default(), format!("Не удалось загрузить настройки: {error}")),
        };
        let dark = Self::resolve_dark_mode(config.theme);
        Self::set_visuals(&cc.egui_ctx, dark);
        Self {
            config,
            new_folder_name: String::new(),
            editing_folder_id: None,
            editing_folder_name: String::new(),
            applied_dark_mode: dark,
            bring_widgets_front: false,
            status,
            geometry_dirty: false,
            last_geometry_save: Instant::now(),
        }
    }

    fn resolve_dark_mode(theme: ThemeMode) -> bool {
        match theme {
            ThemeMode::Dark => true,
            ThemeMode::Light => false,
            ThemeMode::System => {
                #[cfg(target_os = "windows")]
                {
                    desktop_layer::read_windows_dark_theme().unwrap_or(true)
                }
                #[cfg(not(target_os = "windows"))]
                {
                    true
                }
            }
        }
    }

    fn set_visuals(ctx: &egui::Context, dark: bool) {
        if dark {
            ctx.set_visuals(egui::Visuals::dark());
        } else {
            ctx.set_visuals(egui::Visuals::light());
        }
    }

    fn sync_theme(&mut self, ctx: &egui::Context) -> bool {
        let dark = Self::resolve_dark_mode(self.config.theme);
        if dark != self.applied_dark_mode {
            Self::set_visuals(ctx, dark);
            self.applied_dark_mode = dark;
        }
        dark
    }

    fn persist(&mut self) -> bool {
        match save_config(&self.config) {
            Ok(()) => {
                self.status = "Сохранено".into();
                true
            }
            Err(error) => {
                self.status = format!("Ошибка сохранения: {error}");
                false
            }
        }
    }

    fn add_folder(&mut self) {
        let n = self.config.folders.len();
        let step = self.config.grid_step.clamp(MIN_GRID_STEP, MAX_GRID_STEP);
        let x = ((48.0 + (n as f32 % 4.0) * 240.0) / step).round() * step;
        let y = ((48.0 + (n as f32 / 4.0).floor() * 176.0) / step).round() * step;
        let name = if self.new_folder_name.trim().is_empty() {
            format!("Новая папка {}", n + 1)
        } else {
            self.new_folder_name.trim().to_owned()
        };
        self.config.folders.push(Folder::new(name, x, y));
        self.new_folder_name.clear();
        self.bring_widgets_front = true;
        let _ = self.persist();
    }

    fn launch(path: &std::path::Path) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        {
            desktop_layer::launch_path(path)
        }
        #[cfg(not(target_os = "windows"))]
        {
            std::process::Command::new("xdg-open")
                .arg(path)
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Не удалось открыть файл: {e}"))
        }
    }

    fn widget_frame(dark: bool, dragging_files: bool) -> Frame {
        let (fill, stroke) = if dark {
            let border = if dragging_files {
                Color32::from_rgb(165, 195, 255)
            } else {
                Color32::from_rgb(135, 123, 220)
            };
            (Color32::from_rgba_unmultiplied(35, 38, 88, 228), border)
        } else {
            let border = if dragging_files {
                Color32::from_rgb(76, 110, 245)
            } else {
                Color32::from_rgb(175, 178, 210)
            };
            (Color32::from_rgba_unmultiplied(245, 246, 252, 236), border)
        };
        Frame::NONE
            .fill(fill)
            .stroke(Stroke::new(if dragging_files { 2.0 } else { 1.2 }, stroke))
            .corner_radius(CornerRadius::same(18))
            .inner_margin(Margin::same(14))
    }

    fn desktop_widgets(&mut self, ctx: &egui::Context, dark: bool) {
        let text_primary = if dark { Color32::WHITE } else { Color32::from_rgb(28, 30, 48) };
        let text_muted = if dark { Color32::from_gray(200) } else { Color32::from_gray(95) };

        let mut geometry_updates = Vec::with_capacity(self.config.folders.len());
        let mut dropped_by_folder: Vec<(Uuid, Vec<PathBuf>)> = Vec::new();
        let mut remove_shortcuts: Vec<(Uuid, PathBuf)> = Vec::new();
        let mut launch_error = None;
        let mut widget_ids = Vec::with_capacity(self.config.folders.len());

        for folder in &self.config.folders {
            let widget_id = folder.id.to_string();
            let viewport_id = egui::ViewportId::from_hash_of(folder.id);
            let builder = egui::ViewportBuilder::default()
                .with_title(format!("DeskFoldersWidget-{widget_id}"))
                .with_position([folder.x, folder.y])
                .with_inner_size([folder.width, folder.height])
                .with_min_inner_size([160.0, 100.0])
                .with_resizable(true)
                .with_transparent(true)
                .with_decorations(false)
                .with_taskbar(false);

            let (rect, dropped, removed_shortcut) =
                ctx.show_viewport_immediate(viewport_id, builder, |widget_ctx, _class| {
                    let (outer_rect, inner_rect, dropped, hovering_files) =
                        widget_ctx.input(|input| {
                            let viewport = input.viewport();
                            let dropped = input
                                .raw
                                .dropped_files
                                .iter()
                                .filter_map(|file| file.path.clone())
                                .collect::<Vec<_>>();
                            (
                                viewport.outer_rect,
                                viewport.inner_rect,
                                dropped,
                                !input.raw.hovered_files.is_empty(),
                            )
                        });

                    let mut removed = None;
                    let is_empty = folder.shortcuts.is_empty() && folder.items.is_empty();
                    egui::CentralPanel::default()
                        .frame(Self::widget_frame(dark, hovering_files))
                        .show(widget_ctx, |ui| {
                            ui.vertical(|ui| {
                                // Pin drag handle on the right first so long titles truncate cleanly.
                                let header = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new("⋮⋮")
                                            .small()
                                            .color(text_muted),
                                    );
                                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                        ui.add(
                                            egui::Label::new(
                                                RichText::new(&folder.name)
                                                    .strong()
                                                    .size(17.0)
                                                    .color(text_primary),
                                            )
                                            .selectable(false)
                                            .truncate(),
                                        );
                                    });
                                });
                                let drag_area = ui.interact(
                                    header.response.rect,
                                    ui.id().with(("drag", folder.id)),
                                    Sense::drag(),
                                );
                                if drag_area.drag_started() {
                                    widget_ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                                }

                                if is_empty || hovering_files {
                                    ui.label(
                                        RichText::new(if hovering_files {
                                            "Отпустите, чтобы добавить"
                                        } else {
                                            "Перетащите .lnk, .exe или папку"
                                        })
                                        .weak()
                                        .small()
                                        .color(text_muted),
                                    );
                                }
                                ui.separator();

                                egui::ScrollArea::vertical()
                                    .id_salt(("scroll", folder.id))
                                    .show(ui, |ui| {
                                        if is_empty {
                                            ui.label(
                                                RichText::new("Папка пока пуста")
                                                    .weak()
                                                    .color(text_muted),
                                            );
                                        }
                                        for shortcut in &folder.shortcuts {
                                            let prefix = if shortcut.is_dir { "▸" } else { "▣" };
                                            // Lay out the remove button first so long names never push it off-screen.
                                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                                if ui
                                                    .small_button("×")
                                                    .on_hover_text("Убрать ярлык")
                                                    .clicked()
                                                {
                                                    removed = Some(shortcut.path.clone());
                                                }
                                                let btn = egui::Button::new(format!(
                                                    "{prefix}  {}",
                                                    shortcut.name
                                                ))
                                                .truncate();
                                                if ui
                                                    .add_sized([ui.available_width(), 22.0], btn)
                                                    .on_hover_text(shortcut.path.display().to_string())
                                                    .clicked()
                                                {
                                                    if let Err(error) = Self::launch(&shortcut.path) {
                                                        launch_error = Some(error);
                                                    }
                                                }
                                            });
                                        }
                                        for legacy_item in &folder.items {
                                            ui.label(
                                                RichText::new(format!("• {legacy_item}"))
                                                    .weak()
                                                    .color(text_muted),
                                            );
                                        }
                                    });
                            });
                        });
                    (outer_rect.zip(inner_rect), dropped, removed)
                });

            if let Some((outer, inner)) = rect {
                geometry_updates.push((
                    folder.id,
                    outer.min.x,
                    outer.min.y,
                    inner.width(),
                    inner.height(),
                ));
            }
            if !dropped.is_empty() {
                dropped_by_folder.push((folder.id, dropped));
            }
            if let Some(path) = removed_shortcut {
                remove_shortcuts.push((folder.id, path));
            }
            widget_ids.push(widget_id);
        }

        #[cfg(target_os = "windows")]
        {
            let all_handled = desktop_layer::sync_widget_windows(
                &widget_ids,
                self.config.keep_behind_windows,
                self.bring_widgets_front,
            );
            if self.bring_widgets_front && all_handled {
                self.bring_widgets_front = false;
            } else if self.bring_widgets_front {
                ctx.request_repaint_after(Duration::from_millis(260));
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            self.bring_widgets_front = false;
        }

        for (folder_id, paths) in dropped_by_folder {
            if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == folder_id) {
                let mut added_any = false;
                for path in paths {
                    if folder.add_shortcut(path) {
                        added_any = true;
                    }
                }
                if added_any {
                    self.geometry_dirty = true;
                }
            }
        }

        for (folder_id, path) in remove_shortcuts {
            if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == folder_id) {
                let before = folder.shortcuts.len();
                folder.shortcuts.retain(|s| s.path != path);
                if folder.shortcuts.len() != before {
                    self.geometry_dirty = true;
                }
            }
        }

        if let Some(error) = launch_error {
            self.status = error;
        }

        let mut changed = false;
        for (id, x, y, width, height) in geometry_updates {
            // Ignore minimized / invalid Windows coordinates (-32000, -32000).
            if !x.is_finite() || !y.is_finite() || x < -10_000.0 || y < -10_000.0 {
                continue;
            }
            if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                if (folder.x - x).abs() > 0.5
                    || (folder.y - y).abs() > 0.5
                    || (folder.width - width).abs() > 0.5
                    || (folder.height - height).abs() > 0.5
                {
                    folder.x = x;
                    folder.y = y;
                    folder.width = width.max(160.0);
                    folder.height = height.max(100.0);
                    changed = true;
                }
            }
        }
        if changed {
            self.geometry_dirty = true;
        }

        if self.geometry_dirty && self.last_geometry_save.elapsed() >= Duration::from_millis(700) {
            if self.persist() {
                self.geometry_dirty = false;
            }
            self.last_geometry_save = Instant::now();
        }
    }
}

impl eframe::App for DeskFoldersApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        egui::Rgba::TRANSPARENT.to_array()
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dark = self.sync_theme(ctx);

        egui::TopBottomPanel::top("topbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("DeskFolders");
                ui.label(RichText::new("ПАПКИ РАБОЧЕГО СТОЛА").weak().small());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Сохранить").clicked() {
                        let _ = self.persist();
                    }
                    if ui.button("Показать папки").clicked() {
                        self.bring_widgets_front = true;
                    }
                    ui.label(RichText::new(&self.status).weak().small());
                });
            });
        });

        egui::SidePanel::left("settings")
            .resizable(false)
            .exact_width(270.0)
            .show(ctx, |ui| {
                ui.add_space(12.0);
                ui.label(RichText::new("РАБОЧИЙ СТОЛ").weak().small().strong());
                ui.heading("Мои папки");
                ui.label("Папки отображаются поверх рабочего стола и не занимают панель задач.");
                ui.add_space(18.0);
                ui.label("Создать папку");
                let enter_pressed = ui
                    .text_edit_singleline(&mut self.new_folder_name)
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter_pressed
                    || ui
                        .add_sized([ui.available_width(), 38.0], egui::Button::new("＋  Создать папку"))
                        .clicked()
                {
                    self.add_folder();
                }
                ui.add_space(22.0);
                ui.separator();
                ui.label(RichText::new("ОФОРМЛЕНИЕ").weak().small().strong());
                let mut theme = self.config.theme;
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(match theme {
                        ThemeMode::Light => "Светлая",
                        ThemeMode::Dark => "Тёмная",
                        ThemeMode::System => "Системная",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut theme, ThemeMode::System, "Системная");
                        ui.selectable_value(&mut theme, ThemeMode::Light, "Светлая");
                        ui.selectable_value(&mut theme, ThemeMode::Dark, "Тёмная");
                    });
                if theme != self.config.theme {
                    self.config.theme = theme;
                    self.sync_theme(ctx);
                    let _ = self.persist();
                }
                ui.add_space(10.0);
                if ui
                    .checkbox(
                        &mut self.config.keep_behind_windows,
                        "Держать папки позади окон",
                    )
                    .changed()
                {
                    let _ = self.persist();
                }
                ui.add_space(14.0);
                ui.label("Сетка размещения новых папок");
                let mut step = self.config.grid_step.clamp(MIN_GRID_STEP, MAX_GRID_STEP);
                ui.add(
                    egui::Slider::new(&mut step, MIN_GRID_STEP..=MAX_GRID_STEP)
                        .step_by(1.0)
                        .suffix(" px"),
                );
                if (step - self.config.grid_step).abs() > f32::EPSILON {
                    self.config.grid_step = step;
                    let _ = self.persist();
                }
                ui.add_space(18.0);
                ui.separator();
                ui.label(RichText::new("ОТКРЫТЫЕ ПАПКИ").weak().small().strong());
                for folder in &self.config.folders {
                    ui.label(format!("▦  {}", folder.name));
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(
                        RichText::new(concat!("DeskFolders • ", env!("CARGO_PKG_VERSION")))
                            .weak()
                            .small(),
                    );
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Папки рабочего стола");
            ui.label("Перетаскивайте ярлыки (.lnk), приложения (.exe) и папки в виджеты на рабочем столе.");
            ui.add_space(12.0);
            ui.label(format!("Активных папок: {}", self.config.folders.len()));
            ui.add_space(8.0);

            let mut remove_id = None;
            let mut commit_rename: Option<(Uuid, String)> = None;
            let mut cancel_rename = false;
            let mut start_rename: Option<(Uuid, String)> = None;

            for folder in &self.config.folders {
                ui.horizontal(|ui| {
                    ui.label("▦");
                    if self.editing_folder_id == Some(folder.id) {
                        let resp = ui.text_edit_singleline(&mut self.editing_folder_name);
                        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.small_button("ОК").clicked() || enter {
                            let new_name = self.editing_folder_name.trim().to_owned();
                            if !new_name.is_empty() {
                                commit_rename = Some((folder.id, new_name));
                            } else {
                                cancel_rename = true;
                            }
                        }
                        if ui.small_button("Отмена").clicked() {
                            cancel_rename = true;
                        }
                    } else {
                        ui.label(RichText::new(&folder.name).strong());
                        ui.label(RichText::new(format!("Ярлыков: {}", folder.shortcuts.len())).weak());
                        if ui.small_button("Переименовать").clicked() {
                            start_rename = Some((folder.id, folder.name.clone()));
                        }
                        if ui.small_button("Удалить").clicked() {
                            remove_id = Some(folder.id);
                        }
                    }
                });
            }

            if let Some((id, name)) = start_rename {
                self.editing_folder_id = Some(id);
                self.editing_folder_name = name;
            }
            if let Some((id, new_name)) = commit_rename {
                if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                    folder.name = new_name;
                    let _ = self.persist();
                }
                self.editing_folder_id = None;
                self.editing_folder_name.clear();
            }
            if cancel_rename {
                self.editing_folder_id = None;
                self.editing_folder_name.clear();
            }
            if let Some(id) = remove_id {
                self.config.folders.retain(|f| f.id != id);
                if self.editing_folder_id == Some(id) {
                    self.editing_folder_id = None;
                    self.editing_folder_name.clear();
                }
                let _ = self.persist();
            }
        });

        self.desktop_widgets(ctx, dark);
    }
}
