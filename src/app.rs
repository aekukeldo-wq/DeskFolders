use crate::model::{load_config, save_config, AppConfig, Folder, ThemeMode};
use eframe::egui::{self, Align, Color32, Layout, RichText, Sense, Vec2};

pub struct DeskFoldersApp {
    config: AppConfig,
    selected: Option<uuid::Uuid>,
    new_folder_name: String,
    status: String,
}

impl DeskFoldersApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let config = load_config();
        Self::apply_theme(&cc.egui_ctx, config.theme);
        Self {
            config,
            selected: None,
            new_folder_name: String::new(),
            status: "Ready".into(),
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

    fn snap_to(step: f32, value: f32) -> f32 {
        let step = step.max(4.0);
        (value / step).round() * step
    }

    fn persist(&mut self) {
        save_config(&self.config);
        self.status = "Saved".into();
    }

    fn add_folder(&mut self) {
        let n = self.config.folders.len();
        let step = self.config.grid_step;
        self.config.folders.push(Folder::new(
            if self.new_folder_name.trim().is_empty() {
                format!("New folder {}", n + 1)
            } else {
                self.new_folder_name.trim().to_owned()
            },
            Self::snap_to(step, 48.0 + (n as f32 % 4.0) * 192.0),
            Self::snap_to(step, 48.0 + (n as f32 / 4.0).floor() * 144.0),
        ));
        self.new_folder_name.clear();
        self.persist();
    }

    fn folder_card(&mut self, ui: &mut egui::Ui, index: usize) {
        let id = self.config.folders[index].id;
        let selected = self.selected == Some(id);
        let step = self.config.grid_step;
        let folder = &mut self.config.folders[index];

        let frame = egui::Frame::group(ui.style())
            .fill(if selected {
                ui.visuals().selection.bg_fill
            } else {
                ui.visuals().faint_bg_color
            })
            .stroke(egui::Stroke::new(
                1.0_f32,
                ui.visuals().widgets.noninteractive.bg_stroke.color,
            ))
            .corner_radius(16.0)
            .inner_margin(14.0);

        let response = frame
            .show(ui, |ui| {
                ui.set_min_width(150.0);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("▦").size(22.0).strong());
                    ui.label(RichText::new(&folder.name).strong().size(15.0));
                });
                ui.add_space(8.0);
                let count = folder.items.len();
                ui.label(RichText::new(format!("{count} items")).weak().size(12.0));
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    for item in folder.items.iter().take(4) {
                        ui.label(RichText::new(item.chars().take(12).collect::<String>()).size(10.0));
                    }
                });
            })
            .response
            .interact(Sense::click_and_drag());

        if response.clicked() {
            self.selected = Some(id);
        }
        if response.dragged() {
            let delta = response.drag_delta();
            folder.x = Self::snap_to(step, (folder.x + delta.x).max(0.0));
            folder.y = Self::snap_to(step, (folder.y + delta.y).max(0.0));
        }
    }
}

impl eframe::App for DeskFoldersApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        egui::TopBottomPanel::top("topbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("DeskFolders");
                ui.label(RichText::new("DESKTOP ORGANIZER").weak().small());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Save").clicked() {
                        self.persist();
                    }
                    ui.label(RichText::new(&self.status).weak().small());
                });
            });
        });

        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(250.0)
            .show(ctx, |ui| {
                ui.add_space(12.0);
                ui.label(RichText::new("WORKSPACE").weak().small().strong());
                ui.add_space(8.0);
                ui.label(RichText::new("Folders").size(20.0).strong());
                ui.label("Manage your desktop groups");
                ui.add_space(18.0);
                ui.label("Create folder");
                ui.text_edit_singleline(&mut self.new_folder_name);
                if ui
                    .add_sized(
                        [ui.available_width(), 38.0],
                        egui::Button::new("＋  Add folder"),
                    )
                    .clicked()
                {
                    self.add_folder();
                }
                ui.add_space(24.0);
                ui.separator();
                ui.label(RichText::new("APPEARANCE").weak().small().strong());
                ui.add_space(8.0);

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

                ui.add_space(16.0);
                ui.label("Desktop grid");
                let mut step = self.config.grid_step;
                ui.add(egui::Slider::new(&mut step, 8.0..=32.0).step_by(1.0).suffix(" px"));
                if (step - self.config.grid_step).abs() > f32::EPSILON {
                    self.config.grid_step = step;
                    self.persist();
                }
                ui.add_space(8.0);
                ui.label(RichText::new("Positions snap to the invisible grid.").weak().small());
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(RichText::new("v0.1.0 • Early foundation").weak().small());
                });
            });

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("Desktop layout");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{} folders", self.config.folders.len())).weak());
                });
            });
            ui.label(
                RichText::new("Arrange your groups on the canvas. Dragging snaps to the grid.")
                    .weak(),
            );
            ui.add_space(14.0);

            egui::Frame::canvas(ui.style())
                .corner_radius(18.0)
                .show(ui, |ui| {
                    let available = ui.available_size();
                    let (rect, _) = ui.allocate_exact_size(
                        Vec2::new(available.x.max(300.0), available.y.max(420.0)),
                        Sense::hover(),
                    );
                    let painter = ui.painter_at(rect);
                    let step = self.config.grid_step;
                    let grid = Color32::from_gray(if ui.visuals().dark_mode { 55 } else { 210 });

                    let mut x = rect.left();
                    while x < rect.right() {
                        painter.line_segment(
                            [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
                            egui::Stroke::new(0.5_f32, grid),
                        );
                        x += step;
                    }

                    let mut y = rect.top();
                    while y < rect.bottom() {
                        painter.line_segment(
                            [egui::pos2(rect.left(), y), egui::pos2(rect.right(), y)],
                            egui::Stroke::new(0.5_f32, grid),
                        );
                        y += step;
                    }

                    ui.allocate_ui_at_rect(rect, |ui| {
                        ui.set_clip_rect(rect);
                        ui.with_layout(Layout::top_down(Align::Min), |ui| {
                            ui.add_space(8.0);
                            for i in 0..self.config.folders.len() {
                                self.folder_card(ui, i);
                                ui.add_space(8.0);
                            }
                        });
                    });
                });

            let mut delete_selected = false;
            let mut name_changed = false;
            if let Some(id) = self.selected {
                if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.label("Selected:");
                        name_changed = ui.text_edit_singleline(&mut folder.name).changed();
                        delete_selected = ui.button("Delete").clicked();
                    });
                }
            }

            if delete_selected {
                if let Some(id) = self.selected {
                    self.config.folders.retain(|folder| folder.id != id);
                }
                self.selected = None;
                self.persist();
            } else if name_changed {
                self.persist();
            }
        });
    }
}
