use crate::model::{
    load_config, save_config, AppConfig, Folder, Shortcut, ThemeMode, COMPACT_HEIGHT,
    COMPACT_WIDTH, MAX_GRID_STEP, MIN_GRID_STEP,
};
#[cfg(target_os = "windows")]
use crate::desktop_layer;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Pos2, Rect, RichText,
    Sense, Stroke, StrokeKind, Vec2,
};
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
    pending_resize_ids: Vec<Uuid>,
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
            pending_resize_ids: Vec::new(),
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
        let x = ((48.0 + (n as f32 % 5.0) * 168.0) / step).round() * step;
        let y = ((48.0 + (n as f32 / 5.0).floor() * 192.0) / step).round() * step;
        let name = if self.new_folder_name.trim().is_empty() {
            format!("Папка {}", n + 1)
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

    fn tile_accent(name: &str) -> Color32 {
        const PALETTE: &[Color32] = &[
            Color32::from_rgb(38, 86, 178),   // Steam / blue
            Color32::from_rgb(108, 72, 214),  // Indigo / violet
            Color32::from_rgb(204, 48, 64),   // Riot / crimson
            Color32::from_rgb(24, 148, 176),  // Teal
            Color32::from_rgb(42, 168, 92),   // Emerald
            Color32::from_rgb(228, 126, 36),  // Amber / Blender
            Color32::from_rgb(44, 52, 82),    // Deep slate / Epic
            Color32::from_rgb(86, 102, 224),  // Discord blurple
        ];
        let mut hash: usize = 5381;
        for b in name.bytes() {
            hash = hash.wrapping_mul(33).wrapping_add(b as usize);
        }
        PALETTE[hash % PALETTE.len()]
    }

    fn monogram(name: &str) -> String {
        let words: Vec<&str> = name
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .collect();
        if words.len() >= 2 {
            let a = words[0].chars().next().unwrap_or('?');
            let b = words[1].chars().next().unwrap_or('?');
            format!("{}{}", a.to_uppercase(), b.to_uppercase())
        } else {
            let mut chars = name.chars().filter(|c| c.is_alphanumeric());
            let first = chars.next().unwrap_or('?');
            let second = chars.next();
            match second {
                Some(s) => format!("{}{}", first.to_uppercase(), s.to_lowercase()),
                None => first.to_uppercase().to_string(),
            }
        }
    }

    fn paint_app_tile(
        painter: &egui::Painter,
        rect: Rect,
        shortcut: &Shortcut,
        radius: u8,
        hovered: bool,
    ) {
        let bg = Self::tile_accent(&shortcut.name);
        let cr = CornerRadius::same(radius);
        painter.rect_filled(rect, cr, bg);

        let highlight = Rect::from_min_max(
            rect.min,
            Pos2::new(rect.max.x, rect.min.y + rect.height() * 0.45),
        );
        painter.rect_filled(
            highlight,
            CornerRadius {
                nw: radius,
                ne: radius,
                sw: 0,
                se: 0,
            },
            Color32::from_rgba_unmultiplied(255, 255, 255, if hovered { 38 } else { 20 }),
        );

        let border_alpha = if hovered { 190 } else { 65 };
        painter.rect_stroke(
            rect,
            cr,
            Stroke::new(
                if hovered { 1.5 } else { 0.8 },
                Color32::from_rgba_unmultiplied(255, 255, 255, border_alpha),
            ),
            StrokeKind::Inside,
        );

        if shortcut.is_dir {
            let w = rect.width() * 0.56;
            let h = rect.height() * 0.40;
            let cx = rect.center().x;
            let cy = rect.center().y + rect.height() * 0.03;
            let body = Rect::from_center_size(Pos2::new(cx, cy), Vec2::new(w, h));
            let tab = Rect::from_min_size(
                Pos2::new(body.min.x, body.min.y - h * 0.22),
                Vec2::new(w * 0.44, h * 0.30),
            );
            painter.rect_filled(
                tab,
                CornerRadius::same(2),
                Color32::from_rgba_unmultiplied(255, 255, 255, 220),
            );
            painter.rect_filled(body, CornerRadius::same(3), Color32::WHITE);
        } else {
            let label = Self::monogram(&shortcut.name);
            let font_size = (rect.height() * 0.38).clamp(11.0, 22.0);
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                label,
                FontId::proportional(font_size),
                Color32::WHITE,
            );
        }
    }

    fn paint_close_icon(painter: &egui::Painter, rect: Rect, color: Color32) {
        let pad = rect.width() * 0.28;
        let p1 = Pos2::new(rect.min.x + pad, rect.min.y + pad);
        let p2 = Pos2::new(rect.max.x - pad, rect.max.y - pad);
        let p3 = Pos2::new(rect.max.x - pad, rect.min.y + pad);
        let p4 = Pos2::new(rect.min.x + pad, rect.max.y - pad);
        let stroke = Stroke::new(1.8, color);
        painter.line_segment([p1, p2], stroke);
        painter.line_segment([p3, p4], stroke);
    }

    /// Solid RGB fills because real whole-window transparency is applied at the OS level
    /// via WS_EX_LAYERED + SetLayeredWindowAttributes (no blending over a black OpenGL buffer).
    fn card_colors(dark: bool, hovering_files: bool) -> (Color32, Stroke) {
        if dark {
            let fill = Color32::from_rgb(32, 34, 66);
            let border = if hovering_files {
                Stroke::new(2.2, Color32::from_rgb(155, 135, 255))
            } else {
                Stroke::new(1.2, Color32::from_rgb(82, 86, 136))
            };
            (fill, border)
        } else {
            let fill = Color32::from_rgb(236, 239, 250);
            let border = if hovering_files {
                Stroke::new(2.2, Color32::from_rgb(104, 84, 235))
            } else {
                Stroke::new(1.2, Color32::from_rgb(190, 196, 222))
            };
            (fill, border)
        }
    }

    fn short_label(name: &str, max_chars: usize) -> String {
        let mut chars = name.chars();
        let collected: String = chars.by_ref().take(max_chars).collect();
        if chars.next().is_some() {
            format!("{collected}…")
        } else {
            collected
        }
    }

    fn desktop_widgets(&mut self, ctx: &egui::Context, dark: bool) {
        let text_primary = if dark {
            Color32::from_rgb(245, 247, 255)
        } else {
            Color32::from_rgb(28, 30, 48)
        };
        let text_muted = if dark {
            Color32::from_rgb(176, 182, 214)
        } else {
            Color32::from_rgb(86, 92, 122)
        };
        let slot_bg = if dark {
            Color32::from_rgb(48, 52, 92)
        } else {
            Color32::from_rgb(212, 218, 238)
        };
        let corner_r = self.config.corner_radius.clamp(8, 36);

        let mut geometry_updates = Vec::with_capacity(self.config.folders.len());
        let mut dropped_by_folder: Vec<(Uuid, Vec<PathBuf>)> = Vec::new();
        let mut remove_shortcuts: Vec<(Uuid, PathBuf)> = Vec::new();
        let mut toggle_expand: Option<Uuid> = None;
        let mut launch_error = None;
        let mut widget_ids = Vec::with_capacity(self.config.folders.len());
        let pending_resizes = std::mem::take(&mut self.pending_resize_ids);

        for folder in &self.config.folders {
            let force_resize = pending_resizes.contains(&folder.id);
            let widget_id = folder.id.to_string();
            let viewport_id = egui::ViewportId::from_hash_of(folder.id);
            let target_size = if folder.expanded {
                [folder.width.max(280.0), folder.height.max(150.0)]
            } else {
                [COMPACT_WIDTH, COMPACT_HEIGHT]
            };
            let min_size = if folder.expanded {
                [260.0, 140.0]
            } else {
                [COMPACT_WIDTH, COMPACT_HEIGHT]
            };

            let builder = egui::ViewportBuilder::default()
                .with_title(format!("DeskFoldersWidget-{widget_id}"))
                .with_position([folder.x, folder.y])
                .with_inner_size(target_size)
                .with_min_inner_size(min_size)
                .with_resizable(folder.expanded)
                .with_decorations(false)
                .with_taskbar(false);

            let (rect, dropped, removed_shortcut, toggled) =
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

                    let (fill, stroke) = Self::card_colors(dark, hovering_files);
                    let mut removed = None;
                    let mut should_toggle = false;

                    egui::CentralPanel::default()
                        .frame(Frame::NONE.fill(fill))
                        .show(widget_ctx, |ui| {
                            let full_rect = ui.available_rect_before_wrap();
                            let cr = CornerRadius::same(corner_r);
                            // Draw crisp inner border matching the OS-level SetWindowRgn rounded corner.
                            ui.painter().rect_stroke(full_rect, cr, stroke, StrokeKind::Inside);

                            if !folder.expanded {
                                // Compact Android-style rounded square with 2x2 icons and title inside bottom.
                                let pad_x = 14.0;
                                let pad_top = 14.0;
                                let label_area_h = 30.0;
                                let grid_side = (full_rect.width() - pad_x * 2.0)
                                    .min(full_rect.height() - pad_top - label_area_h)
                                    .max(60.0);
                                let grid_origin = Pos2::new(
                                    full_rect.center().x - grid_side * 0.5,
                                    full_rect.min.y + pad_top,
                                );
                                let gap = 8.0;
                                let tile_side = (grid_side - gap) * 0.5;
                                let painter = ui.painter();

                                for idx in 0..4 {
                                    let col = (idx % 2) as f32;
                                    let row = (idx / 2) as f32;
                                    let tile_rect = Rect::from_min_size(
                                        Pos2::new(
                                            grid_origin.x + col * (tile_side + gap),
                                            grid_origin.y + row * (tile_side + gap),
                                        ),
                                        Vec2::splat(tile_side),
                                    );
                                    if let Some(shortcut) = folder.shortcuts.get(idx) {
                                        Self::paint_app_tile(painter, tile_rect, shortcut, 11, false);
                                    } else {
                                        painter.rect_filled(
                                            tile_rect,
                                            CornerRadius::same(11),
                                            slot_bg,
                                        );
                                    }
                                }

                                let label_pos = Pos2::new(
                                    full_rect.center().x,
                                    full_rect.max.y - 16.0,
                                );
                                let title_text = if hovering_files {
                                    "Отпустите…".to_owned()
                                } else {
                                    Self::short_label(&folder.name, 14)
                                };
                                painter.text(
                                    label_pos,
                                    Align2::CENTER_CENTER,
                                    title_text,
                                    FontId::proportional(13.5),
                                    text_primary,
                                );

                                let resp = ui.interact(
                                    full_rect,
                                    ui.id().with(("compact_card", folder.id)),
                                    Sense::click_and_drag(),
                                );
                                if resp.drag_started() {
                                    widget_ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                                } else if resp.clicked() {
                                    should_toggle = true;
                                }
                            } else {
                                // Expanded Android-style folder panel with FIXED 34px header height.
                                let content_rect = full_rect.shrink2(Vec2::new(20.0, 14.0));
                                let mut child_ui =
                                    ui.new_child(egui::UiBuilder::new().max_rect(content_rect));

                                child_ui.vertical(|ui| {
                                    // Fixed-height header so it NEVER swallows the icon grid below!
                                    let header_w = ui.available_width();
                                    let header_resp = ui.allocate_ui_with_layout(
                                        Vec2::new(header_w, 34.0),
                                        Layout::right_to_left(Align::Center),
                                        |ui| {
                                            let (close_rect, close_resp) =
                                                ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                                            let close_color = if close_resp.hovered() {
                                                text_primary
                                            } else {
                                                text_muted
                                            };
                                            if close_resp.hovered() {
                                                let hover_bg = if dark {
                                                    Color32::from_rgba_unmultiplied(255, 255, 255, 32)
                                                } else {
                                                    Color32::from_rgba_unmultiplied(0, 0, 0, 22)
                                                };
                                                ui.painter().circle_filled(
                                                    close_rect.center(),
                                                    13.0,
                                                    hover_bg,
                                                );
                                            }
                                            Self::paint_close_icon(
                                                ui.painter(),
                                                close_rect,
                                                close_color,
                                            );
                                            if close_resp.clicked() {
                                                should_toggle = true;
                                            }
                                            ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                                                ui.add(
                                                    egui::Label::new(
                                                        RichText::new(&folder.name)
                                                            .strong()
                                                            .size(19.0)
                                                            .color(text_primary),
                                                    )
                                                    .selectable(false)
                                                    .truncate(),
                                                );
                                            });
                                        },
                                    );
                                    let drag_area = ui.interact(
                                        Rect::from_min_max(
                                            header_resp.response.rect.min,
                                            Pos2::new(
                                                (header_resp.response.rect.max.x - 32.0)
                                                    .max(header_resp.response.rect.min.x),
                                                header_resp.response.rect.max.y,
                                            ),
                                        ),
                                        ui.id().with(("exp_drag", folder.id)),
                                        Sense::drag(),
                                    );
                                    if drag_area.drag_started() {
                                        widget_ctx.send_viewport_cmd(egui::ViewportCommand::StartDrag);
                                    }

                                    ui.add_space(10.0);

                                    if folder.shortcuts.is_empty() || hovering_files {
                                        let msg = if hovering_files {
                                            "Отпустите, чтобы добавить ярлык"
                                        } else {
                                            "Перетащите сюда ярлыки .lnk, .exe или папки"
                                        };
                                        ui.label(RichText::new(msg).small().color(text_muted));
                                        ui.add_space(6.0);
                                    }

                                    egui::ScrollArea::vertical()
                                        .id_salt(("exp_scroll", folder.id))
                                        .show(ui, |ui| {
                                            let tile_size = 58.0_f32;
                                            let cell_w = 88.0_f32;
                                            let avail_w = ui.available_width().max(cell_w);
                                            let cols = ((avail_w / cell_w).floor() as usize).max(1);

                                            for row in folder.shortcuts.chunks(cols) {
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 8.0;
                                                    for shortcut in row {
                                                        let (cell_rect, cell_resp) =
                                                            ui.allocate_exact_size(
                                                                Vec2::new(cell_w, tile_size + 28.0),
                                                                Sense::click(),
                                                            );
                                                        let icon_rect = Rect::from_center_size(
                                                            Pos2::new(
                                                                cell_rect.center().x,
                                                                cell_rect.min.y + tile_size * 0.5,
                                                            ),
                                                            Vec2::splat(tile_size),
                                                        );
                                                        Self::paint_app_tile(
                                                            ui.painter(),
                                                            icon_rect,
                                                            shortcut,
                                                            15,
                                                            cell_resp.hovered(),
                                                        );
                                                        ui.painter().text(
                                                            Pos2::new(
                                                                cell_rect.center().x,
                                                                icon_rect.max.y + 13.0,
                                                            ),
                                                            Align2::CENTER_CENTER,
                                                            Self::short_label(&shortcut.name, 12),
                                                            FontId::proportional(12.0),
                                                            text_primary,
                                                        );
                                                        let cell_resp = cell_resp.on_hover_text(
                                                            format!(
                                                                "{}\n(ПКМ — убрать)",
                                                                shortcut.path.display()
                                                            ),
                                                        );
                                                        if cell_resp.clicked() {
                                                            if let Err(error) =
                                                                Self::launch(&shortcut.path)
                                                            {
                                                                launch_error = Some(error);
                                                            }
                                                        }
                                                        cell_resp.context_menu(|ui| {
                                                            if ui.button("Убрать из папки").clicked()
                                                            {
                                                                removed =
                                                                    Some(shortcut.path.clone());
                                                                ui.close_menu();
                                                            }
                                                        });
                                                    }
                                                });
                                                ui.add_space(6.0);
                                            }
                                        });
                                });
                            }
                        });

                    if should_toggle || force_resize {
                        let next_size = if should_toggle {
                            if folder.expanded {
                                Vec2::new(COMPACT_WIDTH, COMPACT_HEIGHT)
                            } else {
                                Vec2::new(folder.width.max(280.0), folder.height.max(150.0))
                            }
                        } else if folder.expanded {
                            Vec2::new(folder.width.max(280.0), folder.height.max(150.0))
                        } else {
                            Vec2::new(COMPACT_WIDTH, COMPACT_HEIGHT)
                        };
                        widget_ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(next_size));
                    }

                    (outer_rect.zip(inner_rect), dropped, removed, should_toggle)
                });

            if let Some((outer, inner)) = rect {
                geometry_updates.push((
                    folder.id,
                    outer.min.x,
                    outer.min.y,
                    inner.width(),
                    inner.height(),
                    folder.expanded,
                ));
            }
            if !dropped.is_empty() {
                dropped_by_folder.push((folder.id, dropped));
            }
            if let Some(path) = removed_shortcut {
                remove_shortcuts.push((folder.id, path));
            }
            if toggled {
                toggle_expand = Some(folder.id);
            }
            widget_ids.push(widget_id);
        }

        if let Some(id) = toggle_expand {
            if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                folder.expanded = !folder.expanded;
                let _ = self.persist();
            }
        }

        #[cfg(target_os = "windows")]
        {
            let all_handled = desktop_layer::sync_widget_windows(
                &widget_ids,
                self.config.keep_behind_windows,
                self.bring_widgets_front,
                self.config.widget_opacity.clamp(110, 250),
                corner_r,
            );
            if self.bring_widgets_front && all_handled {
                self.bring_widgets_front = false;
            } else if self.bring_widgets_front {
                ctx.request_repaint_after(Duration::from_millis(220));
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
        for (id, x, y, width, height, was_expanded) in geometry_updates {
            // Ignore minimized / invalid Windows coordinates (-32000, -32000).
            if !x.is_finite() || !y.is_finite() || x < -10_000.0 || y < -10_000.0 {
                continue;
            }
            if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                if (folder.x - x).abs() > 0.5 || (folder.y - y).abs() > 0.5 {
                    folder.x = x;
                    folder.y = y;
                    changed = true;
                }
                if was_expanded
                    && ((folder.width - width).abs() > 1.0 || (folder.height - height).abs() > 1.0)
                {
                    folder.width = width.max(260.0);
                    folder.height = height.max(140.0);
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
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dark = self.sync_theme(ctx);

        egui::TopBottomPanel::top("topbar").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.heading("DeskFolders");
                ui.label(RichText::new("ПАПКИ КАК НА ANDROID").weak().small());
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
                ui.label("Нажми на папку, чтобы раскрыть её, или перетащи за неё, чтобы сдвинуть.");
                ui.add_space(16.0);
                ui.label("Создать папку");
                let enter_pressed = ui
                    .text_edit_singleline(&mut self.new_folder_name)
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if enter_pressed
                    || ui
                        .add_sized([ui.available_width(), 38.0], egui::Button::new("+  Создать папку"))
                        .clicked()
                {
                    self.add_folder();
                }
                ui.add_space(18.0);
                ui.separator();
                ui.label(RichText::new("СТИЛЬ ВИДЖЕТОВ").weak().small().strong());
                let mut theme = self.config.theme;
                egui::ComboBox::from_id_salt("theme")
                    .selected_text(match theme {
                        ThemeMode::Light => "Светлая",
                        ThemeMode::Dark => "Тёмная",
                        ThemeMode::System => "Системная",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut theme, ThemeMode::Dark, "Тёмная");
                        ui.selectable_value(&mut theme, ThemeMode::Light, "Светлая");
                        ui.selectable_value(&mut theme, ThemeMode::System, "Системная");
                    });
                if theme != self.config.theme {
                    self.config.theme = theme;
                    self.sync_theme(ctx);
                    let _ = self.persist();
                }
                ui.add_space(10.0);
                ui.label("Непрозрачность");
                let mut opacity = self.config.widget_opacity;
                ui.add(egui::Slider::new(&mut opacity, 110..=250));
                if opacity != self.config.widget_opacity {
                    self.config.widget_opacity = opacity;
                    self.geometry_dirty = true;
                }
                ui.add_space(8.0);
                ui.label("Скругление углов");
                let mut radius = self.config.corner_radius;
                ui.add(egui::Slider::new(&mut radius, 8..=36).suffix(" px"));
                if radius != self.config.corner_radius {
                    self.config.corner_radius = radius;
                    self.geometry_dirty = true;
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
                ui.add_space(10.0);
                ui.label("Сетка размещения");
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
            ui.label("Перетаскивайте ярлыки (.lnk), приложения (.exe) и папки прямо на виджет. ПКМ по иконке — убрать.");
            ui.add_space(12.0);
            ui.label(format!("Активных папок: {}", self.config.folders.len()));
            ui.add_space(8.0);

            let mut remove_id = None;
            let mut toggle_id = None;
            let mut commit_rename: Option<(Uuid, String)> = None;
            let mut cancel_rename = false;
            let mut start_rename: Option<(Uuid, String)> = None;

            for folder in &self.config.folders {
                ui.horizontal(|ui| {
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
                        ui.label(RichText::new(format!("({})", folder.shortcuts.len())).weak());
                        if ui
                            .small_button(if folder.expanded { "Свернуть" } else { "Раскрыть" })
                            .clicked()
                        {
                            toggle_id = Some(folder.id);
                        }
                        if ui.small_button("Переименовать").clicked() {
                            start_rename = Some((folder.id, folder.name.clone()));
                        }
                        if ui.small_button("Удалить").clicked() {
                            remove_id = Some(folder.id);
                        }
                    }
                });
            }

            if let Some(id) = toggle_id {
                if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                    folder.expanded = !folder.expanded;
                    self.pending_resize_ids.push(id);
                    let _ = self.persist();
                }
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
