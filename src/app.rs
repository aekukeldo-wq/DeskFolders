use crate::model::{load_config, save_config, AppConfig, Folder, Shortcut, ThemeMode};
#[cfg(target_os = "windows")]
use crate::desktop_layer;
use eframe::egui::{self, Align, Layout, RichText};
use std::{path::PathBuf, time::{Duration, Instant}};

pub struct DeskFoldersApp {
    config: AppConfig,
    new_folder_name: String,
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
        Self::apply_theme(&cc.egui_ctx, config.theme);
        Self { config, new_folder_name: String::new(), status, geometry_dirty: false, last_geometry_save: Instant::now() }
    }

    fn apply_theme(ctx: &egui::Context, theme: ThemeMode) {
        match theme {
            ThemeMode::Dark => ctx.set_visuals(egui::Visuals::dark()),
            ThemeMode::Light => ctx.set_visuals(egui::Visuals::light()),
            ThemeMode::System => ctx.set_visuals(if ctx.style().visuals.dark_mode { egui::Visuals::dark() } else { egui::Visuals::light() }),
        }
    }

    fn persist(&mut self) -> bool {
        match save_config(&self.config) {
            Ok(()) => { self.status = "Сохранено".into(); true }
            Err(error) => { self.status = format!("Ошибка сохранения: {error}"); false }
        }
    }

    fn add_folder(&mut self) {
        let n = self.config.folders.len();
        let step = self.config.grid_step.clamp(4.0, 128.0);
        let x = ((48.0 + (n as f32 % 4.0) * 220.0) / step).round() * step;
        let y = ((48.0 + (n as f32 / 4.0).floor() * 170.0) / step).round() * step;
        let name = if self.new_folder_name.trim().is_empty() { format!("Новая папка {}", n + 1) } else { self.new_folder_name.trim().to_owned() };
        self.config.folders.push(Folder::new(name, x, y));
        self.new_folder_name.clear();
        let _ = self.persist();
    }

    fn launch(path: &std::path::Path) -> Result<(), String> {
        #[cfg(target_os = "windows")]
        { desktop_layer::launch_path(path) }
        #[cfg(not(target_os = "windows"))]
        { std::process::Command::new("xdg-open").arg(path).spawn().map(|_| ()).map_err(|e| format!("Не удалось открыть файл: {e}")) }
    }

    fn desktop_widgets(&mut self, ctx: &egui::Context) {
        let mut geometry_updates = Vec::with_capacity(self.config.folders.len());
        let mut closed_ids = Vec::new();
        let mut dropped_by_folder: Vec<(uuid::Uuid, Vec<PathBuf>)> = Vec::new();
        let mut launch_error = None;
        let mut attach_targets = Vec::with_capacity(self.config.folders.len());

        // Borrow the existing folder list instead of cloning every folder and all its shortcuts every frame.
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
                .with_decorations(false);

            let (rect, close_requested, dropped) = ctx.show_viewport_immediate(viewport_id, builder, |widget_ctx, _class| {
                let (outer_rect, inner_rect, close_requested, dropped) = widget_ctx.input(|input| {
                    let viewport = input.viewport();
                    let dropped = input.raw.dropped_files.iter().filter_map(|file| file.path.clone()).collect::<Vec<_>>();
                    (viewport.outer_rect, viewport.inner_rect, viewport.close_requested(), dropped)
                });
                egui::CentralPanel::default()
                    .frame(egui::Frame::NONE.fill(egui::Color32::from_rgba_unmultiplied(35, 38, 88, 224))
                        .stroke(egui::Stroke::new(1.2_f32, egui::Color32::from_rgb(135, 123, 220)))
                        .corner_radius(egui::CornerRadius::same(22)).inner_margin(egui::Margin::same(16)))
                    .show(widget_ctx, |ui| {
                        ui.vertical(|ui| {
                            ui.heading(RichText::new(&folder.name).strong().size(19.0).color(egui::Color32::WHITE));
                            ui.label(RichText::new("Перетащите сюда ярлыки .lnk или файлы .exe").weak().small().color(egui::Color32::LIGHT_GRAY));
                            ui.separator();
                            if folder.shortcuts.is_empty() && folder.items.is_empty() {
                                ui.label(RichText::new("Папка пока пуста").weak().color(egui::Color32::from_gray(205)));
                            }
                            for shortcut in &folder.shortcuts {
                                if ui.button(format!("▣  {}", shortcut.name)).clicked() {
                                    if let Err(error) = Self::launch(&shortcut.path) { launch_error = Some(error); }
                                }
                            }
                            for legacy_item in &folder.items {
                                ui.label(RichText::new(format!("• {legacy_item}")).weak());
                            }
                        });
                    });
                (outer_rect.zip(inner_rect), close_requested, dropped)
            });

            if let Some((outer, inner)) = rect {
                geometry_updates.push((folder.id, outer.min.x, outer.min.y, inner.width(), inner.height()));
            }
            if !dropped.is_empty() { dropped_by_folder.push((folder.id, dropped)); }
            attach_targets.push((widget_id, folder.x, folder.y));
            if close_requested { closed_ids.push(folder.id); }
        }

        #[cfg(target_os = "windows")]
        desktop_layer::attach_windows(&attach_targets);

        for (folder_id, paths) in dropped_by_folder {
            if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == folder_id) {
                for path in paths {
                    if let Some(shortcut) = Shortcut::from_path(path) {
                        if !folder.shortcuts.iter().any(|existing| existing.path == shortcut.path) {
                            folder.shortcuts.push(shortcut);
                        }
                    }
                }
            }
            self.geometry_dirty = true;
        }
        if let Some(error) = launch_error { self.status = error; }

        let mut changed = false;
        for (id, x, y, width, height) in geometry_updates {
            if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                if (folder.x-x).abs()>0.5 || (folder.y-y).abs()>0.5 || (folder.width-width).abs()>0.5 || (folder.height-height).abs()>0.5 {
                    folder.x=x; folder.y=y; folder.width=width.max(160.0); folder.height=height.max(100.0); changed=true;
                }
            }
        }
        if !closed_ids.is_empty() {
            self.config.folders.retain(|f| !closed_ids.contains(&f.id));
            self.geometry_dirty = !self.persist();
        } else if changed { self.geometry_dirty = true; }

        if self.geometry_dirty && self.last_geometry_save.elapsed() >= Duration::from_millis(700) {
            if self.persist() { self.geometry_dirty = false; }
            self.last_geometry_save = Instant::now();
        }
    }
}

impl eframe::App for DeskFoldersApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("topbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("DeskFolders");
                ui.label(RichText::new("ПАПКИ РАБОЧЕГО СТОЛА").weak().small());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Сохранить").clicked() { let _ = self.persist(); }
                    ui.label(RichText::new(&self.status).weak().small());
                });
            });
        });
        egui::SidePanel::left("settings").resizable(false).exact_width(270.0).show(ctx, |ui| {
            ui.add_space(12.0);
            ui.label(RichText::new("РАБОЧИЙ СТОЛ").weak().small().strong());
            ui.heading("Мои папки");
            ui.label("Папки размещаются непосредственно на рабочем столе.");
            ui.add_space(18.0);
            ui.label("Создать папку");
            ui.text_edit_singleline(&mut self.new_folder_name);
            if ui.add_sized([ui.available_width(), 38.0], egui::Button::new("＋  Создать папку")).clicked() { self.add_folder(); }
            ui.add_space(22.0);
            ui.separator();
            ui.label(RichText::new("ОФОРМЛЕНИЕ").weak().small().strong());
            let mut theme = self.config.theme;
            egui::ComboBox::from_id_salt("theme").selected_text(match theme { ThemeMode::Light=>"Светлая", ThemeMode::Dark=>"Тёмная", ThemeMode::System=>"Системная" }).show_ui(ui, |ui| {
                ui.selectable_value(&mut theme, ThemeMode::System, "Системная");
                ui.selectable_value(&mut theme, ThemeMode::Light, "Светлая");
                ui.selectable_value(&mut theme, ThemeMode::Dark, "Тёмная");
            });
            if theme != self.config.theme { self.config.theme=theme; Self::apply_theme(ctx,theme); let _=self.persist(); }
            ui.add_space(14.0);
            ui.label("Сетка размещения новых папок");
            let mut step=self.config.grid_step.clamp(8.0,32.0);
            ui.add(egui::Slider::new(&mut step,8.0..=32.0).step_by(1.0).suffix(" px"));
            if (step-self.config.grid_step).abs()>f32::EPSILON { self.config.grid_step=step; let _=self.persist(); }
            ui.add_space(18.0);
            ui.separator();
            ui.label(RichText::new("ОТКРЫТЫЕ ПАПКИ").weak().small().strong());
            for folder in &self.config.folders { ui.label(format!("▦  {}",folder.name)); }
            ui.with_layout(Layout::bottom_up(Align::Min), |ui| { ui.label(RichText::new(concat!("DeskFolders • ",env!("CARGO_PKG_VERSION"))).weak().small()); });
        });
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Папки рабочего стола");
            ui.label("Перетаскивайте ярлыки Windows (.lnk) и приложения (.exe) в папки на рабочем столе.");
            ui.add_space(12.0);
            ui.label(format!("Активных папок: {}",self.config.folders.len()));
            let mut remove_id=None;
            for folder in &self.config.folders {
                ui.horizontal(|ui| {
                    ui.label("▦");
                    ui.label(RichText::new(&folder.name).strong());
                    ui.label(RichText::new(format!("Ярлыков: {}",folder.shortcuts.len())).weak());
                    if ui.small_button("Удалить").clicked() { remove_id=Some(folder.id); }
                });
            }
            if let Some(id)=remove_id { self.config.folders.retain(|f|f.id!=id); let _=self.persist(); }
        });
        self.desktop_widgets(ctx);
    }
}
