use crate::model::{load_config, save_config, AppConfig, Folder, ThemeMode};
use eframe::egui::{self, Align, Layout, RichText};
use std::time::{Duration, Instant};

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
            Ok(config) => (config, "Ready".to_owned()),
            Err(error) => (AppConfig::default(), format!("Settings not loaded: {error}")),
        };
        Self::apply_theme(&cc.egui_ctx, config.theme);
        Self {
            config,
            new_folder_name: String::new(),
            status,
            geometry_dirty: false,
            last_geometry_save: Instant::now(),
        }
    }

    fn apply_theme(ctx: &egui::Context, theme: ThemeMode) {
        match theme {
            ThemeMode::Dark => ctx.set_visuals(egui::Visuals::dark()),
            ThemeMode::Light => ctx.set_visuals(egui::Visuals::light()),
            ThemeMode::System => {
                ctx.set_visuals(if ctx.style().visuals.dark_mode {
                    egui::Visuals::dark()
                } else {
                    egui::Visuals::light()
                });
            }
        }
    }

    fn persist(&mut self) {
        match save_config(&self.config) {
            Ok(()) => self.status = "Saved".into(),
            Err(error) => self.status = format!("Save failed: {error}"),
        }
    }

    fn add_folder(&mut self) {
        let n = self.config.folders.len();
        let step = self.config.grid_step.clamp(4.0, 128.0);
        let x = ((48.0 + (n as f32 % 4.0) * 220.0) / step).round() * step;
        let y = ((48.0 + (n as f32 / 4.0).floor() * 170.0) / step).round() * step;
        let name = if self.new_folder_name.trim().is_empty() {
            format!("New folder {}", n + 1)
        } else {
            self.new_folder_name.trim().to_owned()
        };
        self.config.folders.push(Folder::new(name, x, y));
        self.new_folder_name.clear();
        self.persist();
    }

    fn desktop_widgets(&mut self, ctx: &egui::Context) {
        let mut geometry_updates = Vec::new();
        let mut closed_ids = Vec::new();

        for folder in self.config.folders.clone() {
            let viewport_id = egui::ViewportId::from_hash_of(folder.id);
            let builder = egui::ViewportBuilder::default()
                .with_title(folder.name.clone())
                .with_position([folder.x, folder.y])
                .with_inner_size([folder.width, folder.height])
                .with_min_inner_size([160.0, 100.0])
                .with_resizable(true)
                .with_transparent(true)
                .with_decorations(true)
                .with_window_level(egui::WindowLevel::AlwaysOnTop);

            let (rect, close_requested) =
                ctx.show_viewport_immediate(viewport_id, builder, |widget_ctx, _class| {
                    let (outer_rect, inner_rect, close_requested) = widget_ctx.input(|input| {
                        let viewport = input.viewport();
                        (viewport.outer_rect, viewport.inner_rect, viewport.close_requested())
                    });

                    egui::CentralPanel::default()
                        .frame(egui::Frame::window(&widget_ctx.style()).inner_margin(12.0))
                        .show(widget_ctx, |ui| {
                            ui.vertical(|ui| {
                                ui.heading(RichText::new(&folder.name).strong().size(17.0));
                                ui.separator();
                                if folder.items.is_empty() {
                                    ui.label(RichText::new("No shortcuts yet").weak());
                                } else {
                                    for item in &folder.items {
                                        ui.horizontal(|ui| {
                                            ui.label("▢");
                                            ui.label(item);
                                        });
                                    }
                                }
                            });
                        });

                    (outer_rect.zip(inner_rect), close_requested)
                });

            if let Some((outer, inner)) = rect {
                geometry_updates.push((folder.id, outer.min.x, outer.min.y, inner.width(), inner.height()));
            }
            if close_requested {
                closed_ids.push(folder.id);
            }
        }

        let mut changed = false;
        for (id, x, y, width, height) in geometry_updates {
            if let Some(folder) = self.config.folders.iter_mut().find(|folder| folder.id == id) {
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

        if !closed_ids.is_empty() {
            self.config.folders.retain(|folder| !closed_ids.contains(&folder.id));
            self.persist();
            self.geometry_dirty = false;
        } else if changed {
            self.geometry_dirty = true;
        }

        if self.geometry_dirty && self.last_geometry_save.elapsed() >= Duration::from_millis(700) {
            self.persist();
            self.geometry_dirty = false;
            self.last_geometry_save = Instant::now();
        }
    }
}

impl eframe::App for DeskFoldersApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("topbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("DeskFolders");
                ui.label(RichText::new("DESKTOP FOLDERS").weak().small());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Save").clicked() {
                        self.persist();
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
                ui.label(RichText::new("DESKTOP").weak().small().strong());
                ui.heading("Your folders");
                ui.label("Folders open in separate always-on-top windows.");
                ui.add_space(18.0);
                ui.label("Create folder");
                ui.text_edit_singleline(&mut self.new_folder_name);
                if ui.add_sized([ui.available_width(), 38.0], egui::Button::new("＋  Add folder")).clicked() {
                    self.add_folder();
                }

                ui.add_space(22.0);
                ui.separator();
                ui.label(RichText::new("APPEARANCE").weak().small().strong());
                let mut theme = self.config.theme;
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(match theme {
                        ThemeMode::Light => "Light",
                        ThemeMode::Dark => "Dark",
                        ThemeMode::System => "System",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut theme, ThemeMode::System, "System");
                        ui.selectable_value(&mut theme, ThemeMode::Light, "Light");
                        ui.selectable_value(&mut theme, ThemeMode::Dark, "Dark");
                    });
                if theme != self.config.theme {
                    self.config.theme = theme;
                    Self::apply_theme(ctx, theme);
                    self.persist();
                }

                ui.add_space(14.0);
                ui.label("New folder placement grid");
                let mut step = self.config.grid_step.clamp(8.0, 32.0);
                ui.add(egui::Slider::new(&mut step, 8.0..=32.0).step_by(1.0).suffix(" px"));
                if (step - self.config.grid_step).abs() > f32::EPSILON {
                    self.config.grid_step = step;
                    self.persist();
                }

                ui.add_space(18.0);
                ui.separator();
                ui.label(RichText::new("OPEN WIDGETS").weak().small().strong());
                for folder in &self.config.folders {
                    ui.label(format!("▦  {}", folder.name));
                }
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(RichText::new(concat!("DeskFolders • ", env!("CARGO_PKG_VERSION"))).weak().small());
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("Desktop widgets");
            ui.label("Folder windows stay above normal application windows.");
            ui.add_space(12.0);
            ui.label(format!("{} active folder widgets", self.config.folders.len()));
            ui.add_space(8.0);
            let mut remove_id = None;
            for folder in &self.config.folders {
                ui.horizontal(|ui| {
                    ui.label("▦");
                    ui.label(RichText::new(&folder.name).strong());
                    ui.label(RichText::new(format!("{} items", folder.items.len())).weak());
                    if ui.small_button("Delete").clicked() {
                        remove_id = Some(folder.id);
                    }
                });
            }
            if let Some(id) = remove_id {
                self.config.folders.retain(|folder| folder.id != id);
                self.persist();
            }
        });

        self.desktop_widgets(ctx);
    }
}
