use crate::model::{
    load_config, save_config, snap_to_grid, AppConfig, Folder, Shortcut, ThemeMode,
    COMPACT_HEIGHT, COMPACT_WIDTH, MAX_GRID_STEP, MIN_GRID_STEP,
};
#[cfg(target_os = "windows")]
use crate::desktop_layer;
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, Sense, Stroke, StrokeKind, TextureHandle, Vec2,
};
use std::{
    collections::HashMap,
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
    /// Cached real Windows icons extracted from .exe/.lnk/folders.
    icon_cache: HashMap<PathBuf, Option<TextureHandle>>,
    /// Tracks when each folder last moved, so snap-to-grid runs smoothly AFTER drag ends (zero jitter).
    last_moved_at: HashMap<Uuid, Instant>,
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
            icon_cache: HashMap::new(),
            last_moved_at: HashMap::new(),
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
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        let (surface, surface_hover, border, primary, on_primary, text_main, text_dim) = if dark {
            (
                Color32::from_rgb(28, 28, 32),
                Color32::from_rgb(40, 40, 46),
                Color32::from_rgb(56, 56, 62),
                Color32::from_rgb(245, 245, 247),
                Color32::from_rgb(15, 15, 18),
                Color32::from_rgb(245, 245, 247),
                Color32::from_rgb(152, 152, 160),
            )
        } else {
            (
                Color32::from_rgb(240, 240, 244),
                Color32::from_rgb(230, 230, 236),
                Color32::from_rgb(212, 212, 220),
                Color32::from_rgb(18, 18, 22),
                Color32::from_rgb(255, 255, 255),
                Color32::from_rgb(18, 18, 22),
                Color32::from_rgb(110, 110, 120),
            )
        };
        visuals.override_text_color = Some(text_main);
        visuals.weak_text_color = Some(text_dim);
        visuals.selection.bg_fill = primary;
        visuals.selection.stroke = Stroke::new(1.0, on_primary);
        visuals.widgets.noninteractive.bg_fill = surface;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, border);
        visuals.widgets.inactive.bg_fill = surface;
        visuals.widgets.inactive.weak_bg_fill = surface;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, border);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
        visuals.widgets.hovered.bg_fill = surface_hover;
        visuals.widgets.hovered.weak_bg_fill = surface_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, text_dim);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
        visuals.widgets.active.bg_fill = primary;
        visuals.widgets.active.weak_bg_fill = primary;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, primary);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, on_primary);
        visuals.widgets.active.corner_radius = CornerRadius::same(8);
        visuals.widgets.open.bg_fill = surface_hover;
        visuals.widgets.open.corner_radius = CornerRadius::same(8);
        ctx.set_visuals(visuals);
    }

    fn sync_theme(&mut self, ctx: &egui::Context) -> bool {
        let dark = Self::resolve_dark_mode(self.config.theme);
        if dark != self.applied_dark_mode {
            Self::set_visuals(ctx, dark);
            self.applied_dark_mode = dark;
        }
        dark
    }

    fn get_or_load_icon(
        icon_cache: &mut HashMap<PathBuf, Option<TextureHandle>>,
        ctx: &egui::Context,
        path: &PathBuf,
    ) -> Option<egui::TextureId> {
        if let Some(entry) = icon_cache.get(path) {
            return entry.as_ref().map(TextureHandle::id);
        }
        #[cfg(target_os = "windows")]
        let loaded = desktop_layer::extract_icon_rgba(path).map(|(w, h, rgba)| {
            let image = egui::ColorImage::from_rgba_unmultiplied([w, h], &rgba);
            ctx.load_texture(
                format!("icon:{}", path.display()),
                image,
                egui::TextureOptions::LINEAR,
            )
        });
        #[cfg(not(target_os = "windows"))]
        let loaded: Option<TextureHandle> = {
            let _ = ctx;
            None
        };
        let id = loaded.as_ref().map(TextureHandle::id);
        icon_cache.insert(path.clone(), loaded);
        id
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
        let step = self.config.grid_step;
        let x = snap_to_grid(48.0 + (n as f32 % 5.0) * 168.0, step);
        let y = snap_to_grid(48.0 + (n as f32 / 5.0).floor() * 192.0, step);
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
            Color32::from_rgb(48, 48, 54),
            Color32::from_rgb(64, 64, 72),
            Color32::from_rgb(36, 36, 40),
            Color32::from_rgb(76, 76, 86),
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

    fn snap_rect(rect: Rect) -> Rect {
        Rect::from_min_max(
            Pos2::new(rect.min.x.round(), rect.min.y.round()),
            Pos2::new(rect.max.x.round(), rect.max.y.round()),
        )
    }

    fn paint_app_tile(
        painter: &egui::Painter,
        raw_rect: Rect,
        shortcut: &Shortcut,
        icon_tex: Option<egui::TextureId>,
        radius: u8,
        hovered: bool,
    ) {
        let rect = Self::snap_rect(raw_rect);
        let cr = CornerRadius::same(radius);

        if let Some(tex_id) = icon_tex {
            // Crisp hover halo behind the real app icon.
            if hovered {
                painter.rect_filled(
                    rect.expand(3.0),
                    CornerRadius::same(radius.saturating_add(2)),
                    Color32::from_rgba_unmultiplied(160, 160, 170, 48),
                );
            }
            let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
            painter.image(tex_id, rect, uv, Color32::WHITE);
            return;
        }

        // Fallback vector tile when OS icon isn't available.
        let bg = Self::tile_accent(&shortcut.name);
        painter.rect_filled(rect, cr, bg);
        painter.rect_stroke(
            rect,
            cr,
            Stroke::new(
                if hovered { 1.5 } else { 0.8 },
                Color32::from_rgba_unmultiplied(255, 255, 255, if hovered { 190 } else { 65 }),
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
            painter.rect_filled(tab, CornerRadius::same(2), Color32::WHITE);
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

    fn card_colors(dark: bool, hovering_files: bool) -> (Color32, Stroke) {
        if dark {
            let fill = Color32::from_rgb(24, 24, 27);
            let border = if hovering_files {
                Stroke::new(2.0, Color32::from_rgb(245, 245, 247))
            } else {
                Stroke::new(1.0, Color32::from_rgb(62, 62, 68))
            };
            (fill, border)
        } else {
            let fill = Color32::from_rgb(245, 245, 247);
            let border = if hovering_files {
                Stroke::new(2.0, Color32::from_rgb(24, 24, 27))
            } else {
                Stroke::new(1.0, Color32::from_rgb(212, 212, 218))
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
            Color32::from_rgb(26, 28, 46)
        };
        let text_muted = if dark {
            Color32::from_rgb(176, 182, 214)
        } else {
            Color32::from_rgb(92, 98, 128)
        };
        let slot_bg = if dark {
            Color32::from_rgb(42, 42, 48)
        } else {
            Color32::from_rgb(226, 226, 232)
        };
        let corner_r = self.config.corner_radius.clamp(8, 36);
        let grid_step = self.config.grid_step.clamp(MIN_GRID_STEP, MAX_GRID_STEP);

        // Preload real icons once using the root context (fast HashMap lookup every frame after).
        let mut shortcut_icons: HashMap<PathBuf, Option<egui::TextureId>> = HashMap::new();
        for folder in &self.config.folders {
            for shortcut in &folder.shortcuts {
                if !shortcut_icons.contains_key(&shortcut.path) {
                    let tex = Self::get_or_load_icon(&mut self.icon_cache, ctx, &shortcut.path);
                    shortcut_icons.insert(shortcut.path.clone(), tex);
                }
            }
        }

        let mut geometry_updates = Vec::with_capacity(self.config.folders.len());
        let mut dropped_by_folder: Vec<(Uuid, Vec<PathBuf>)> = Vec::new();
        let mut remove_shortcuts: Vec<(Uuid, PathBuf)> = Vec::new();
        let mut toggle_expand: Option<Uuid> = None;
        let mut launch_error = None;
        let mut widget_ids = Vec::with_capacity(self.config.folders.len());
        let pending_resizes = std::mem::take(&mut self.pending_resize_ids);
        let now = Instant::now();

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

            // Snap to grid cleanly AFTER the user stops dragging (avoids jitter during drag).
            let should_snap_now = self
                .last_moved_at
                .get(&folder.id)
                .is_some_and(|t| now.duration_since(*t) >= Duration::from_millis(220));
            let snapped_pos = if should_snap_now {
                let sx = snap_to_grid(folder.x, grid_step);
                let sy = snap_to_grid(folder.y, grid_step);
                if (sx - folder.x).abs() > 0.5 || (sy - folder.y).abs() > 0.5 {
                    Some(Pos2::new(sx, sy))
                } else {
                    None
                }
            } else {
                None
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
                    if let Some(pos) = snapped_pos {
                        widget_ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(pos));
                    }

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
                            let full_rect = Self::snap_rect(ui.available_rect_before_wrap());
                            let cr = CornerRadius::same(corner_r);
                            ui.painter().rect_stroke(full_rect, cr, stroke, StrokeKind::Inside);

                            if !folder.expanded {
                                // Compact Android-style rounded square with 2x2 DIRECT-LAUNCH icons!
                                let pad_x = 14.0;
                                let pad_top = 14.0;
                                let label_area_h = 30.0;
                                let grid_side = (full_rect.width() - pad_x * 2.0)
                                    .min(full_rect.height() - pad_top - label_area_h)
                                    .max(60.0);
                                let grid_origin = Pos2::new(
                                    (full_rect.center().x - grid_side * 0.5).round(),
                                    (full_rect.min.y + pad_top).round(),
                                );
                                let gap = 8.0;
                                let tile_side = ((grid_side - gap) * 0.5).round();
                                // Register background click/drag BEFORE icons so icons always win hit-testing.
                                let bg_resp = ui.interact(
                                    full_rect,
                                    ui.id().with(("compact_bg", folder.id)),
                                    Sense::click_and_drag(),
                                );
                                let mut icon_clicked = false;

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
                                        let tile_resp = ui.interact(
                                            tile_rect,
                                            ui.id().with(("compact_icon", folder.id, idx)),
                                            Sense::click_and_drag(),
                                        );
                                        let tex = shortcut_icons
                                            .get(&shortcut.path)
                                            .copied()
                                            .flatten();
                                        Self::paint_app_tile(
                                            ui.painter(),
                                            tile_rect,
                                            shortcut,
                                            tex,
                                            10,
                                            tile_resp.hovered(),
                                        );
                                        let tile_resp = tile_resp.on_hover_text(format!(
                                            "{}\n(ПКМ — убрать)",
                                            shortcut.name
                                        ));
                                        if tile_resp.drag_started() {
                                            widget_ctx.send_viewport_cmd(
                                                egui::ViewportCommand::StartDrag,
                                            );
                                        } else if tile_resp.clicked() {
                                            // ONE CLICK launches the app directly without expanding!
                                            icon_clicked = true;
                                            if let Err(error) = Self::launch(&shortcut.path) {
                                                launch_error = Some(error);
                                            }
                                        }
                                        tile_resp.context_menu(|ui| {
                                            if ui.button("Убрать из папки").clicked() {
                                                removed = Some(shortcut.path.clone());
                                                ui.close_menu();
                                            }
                                        });
                                    } else {
                                        ui.painter().rect_filled(
                                            tile_rect,
                                            CornerRadius::same(10),
                                            slot_bg,
                                        );
                                    }
                                }

                                let label_pos = Pos2::new(
                                    full_rect.center().x.round(),
                                    (full_rect.max.y - 16.0).round(),
                                );
                                let title_text = if hovering_files {
                                    "Отпустите…".to_owned()
                                } else {
                                    Self::short_label(&folder.name, 14)
                                };
                                ui.painter().text(
                                    label_pos,
                                    Align2::CENTER_CENTER,
                                    title_text,
                                    FontId::proportional(13.5),
                                    text_primary,
                                );

                                if !icon_clicked {
                                    if bg_resp.drag_started() {
                                        widget_ctx
                                            .send_viewport_cmd(egui::ViewportCommand::StartDrag);
                                    } else if bg_resp.clicked() {
                                        should_toggle = true;
                                    }
                                }
                            } else {
                                // Expanded panel with fixed 34px header.
                                let content_rect = full_rect.shrink2(Vec2::new(20.0, 14.0));
                                let mut child_ui =
                                    ui.new_child(egui::UiBuilder::new().max_rect(content_rect));

                                child_ui.vertical(|ui| {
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
                                        widget_ctx
                                            .send_viewport_cmd(egui::ViewportCommand::StartDrag);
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
                                            let tile_size = 56.0_f32;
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
                                                                cell_rect.center().x.round(),
                                                                (cell_rect.min.y + tile_size * 0.5)
                                                                    .round(),
                                                            ),
                                                            Vec2::splat(tile_size),
                                                        );
                                                        let tex = shortcut_icons
                                                            .get(&shortcut.path)
                                                            .copied()
                                                            .flatten();
                                                        Self::paint_app_tile(
                                                            ui.painter(),
                                                            icon_rect,
                                                            shortcut,
                                                            tex,
                                                            14,
                                                            cell_resp.hovered(),
                                                        );
                                                        ui.painter().text(
                                                            Pos2::new(
                                                                cell_rect.center().x.round(),
                                                                (icon_rect.max.y + 13.0).round(),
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
                    snapped_pos.is_some(),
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
                self.config.window_alpha(),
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
        for (id, x, y, width, height, was_expanded, did_snap) in geometry_updates {
            if !x.is_finite() || !y.is_finite() || x < -10_000.0 || y < -10_000.0 {
                continue;
            }
            if did_snap {
                self.last_moved_at.remove(&id);
                if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                    folder.x = snap_to_grid(folder.x, grid_step);
                    folder.y = snap_to_grid(folder.y, grid_step);
                    changed = true;
                }
                continue;
            }
            if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                if (folder.x - x).abs() > 1.0 || (folder.y - y).abs() > 1.0 {
                    folder.x = x;
                    folder.y = y;
                    self.last_moved_at.insert(id, now);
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
        if !self.last_moved_at.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(240));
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

        let (canvas_bg, surface_bg, card_bg, border, text_main, text_dim, primary_bg, primary_fg, slot_bg) =
            if dark {
                (
                    Color32::from_rgb(13, 13, 15),
                    Color32::from_rgb(20, 20, 23),
                    Color32::from_rgb(24, 24, 28),
                    Color32::from_rgb(44, 44, 50),
                    Color32::from_rgb(245, 245, 247),
                    Color32::from_rgb(142, 142, 150),
                    Color32::from_rgb(245, 245, 247),
                    Color32::from_rgb(13, 13, 15),
                    Color32::from_rgb(40, 40, 46),
                )
            } else {
                (
                    Color32::from_rgb(245, 245, 247),
                    Color32::from_rgb(252, 252, 253),
                    Color32::from_rgb(255, 255, 255),
                    Color32::from_rgb(224, 224, 230),
                    Color32::from_rgb(18, 18, 22),
                    Color32::from_rgb(112, 112, 122),
                    Color32::from_rgb(18, 18, 22),
                    Color32::from_rgb(255, 255, 255),
                    Color32::from_rgb(232, 232, 238),
                )
            };

        // Preload real icons for the live mini previews inside the manager grid.
        let mut preview_icons: HashMap<PathBuf, Option<egui::TextureId>> = HashMap::new();
        for folder in &self.config.folders {
            for shortcut in folder.shortcuts.iter().take(4) {
                if !preview_icons.contains_key(&shortcut.path) {
                    let tex = Self::get_or_load_icon(&mut self.icon_cache, ctx, &shortcut.path);
                    preview_icons.insert(shortcut.path.clone(), tex);
                }
            }
        }

        // Left Apple-style Sidebar
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(284.0)
            .frame(
                Frame::NONE
                    .fill(surface_bg)
                    .inner_margin(Margin::symmetric(20, 22))
                    .stroke(Stroke::new(1.0, border)),
            )
            .show(ctx, |ui| {
                // Brand header
                ui.horizontal(|ui| {
                    ui.label(RichText::new("DeskFolders").strong().size(20.0).color(text_main));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        Frame::NONE
                            .fill(slot_bg)
                            .corner_radius(CornerRadius::same(6))
                            .inner_margin(Margin::symmetric(7, 2))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                                        .size(11.0)
                                        .color(text_dim),
                                );
                            });
                    });
                });
                ui.add_space(20.0);

                // New folder input + primary monochrome CTA
                ui.label(RichText::new("Новая папка").size(12.0).color(text_dim));
                ui.add_space(6.0);
                let enter_pressed = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.new_folder_name)
                            .hint_text("Игры, Работа, Учёба…")
                            .margin(Margin::symmetric(10, 8))
                            .desired_width(f32::INFINITY),
                    )
                    .lost_focus()
                    && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.add_space(8.0);
                let create_btn = egui::Button::new(
                    RichText::new("+  Создать папку").color(primary_fg).strong(),
                )
                .fill(primary_bg)
                .corner_radius(CornerRadius::same(10));
                if enter_pressed
                    || ui
                        .add_sized([ui.available_width(), 38.0], create_btn)
                        .clicked()
                {
                    self.add_folder();
                }

                ui.add_space(24.0);

                // Segmented theme control (macOS / iOS style)
                ui.label(RichText::new("ОФОРМЛЕНИЕ").size(11.0).strong().color(text_dim));
                ui.add_space(8.0);
                let mut theme = self.config.theme;
                Frame::NONE
                    .fill(slot_bg)
                    .corner_radius(CornerRadius::same(10))
                    .inner_margin(Margin::same(3))
                    .show(ui, |ui| {
                        let seg_w = (ui.available_width() - 4.0) / 3.0;
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (mode, label) in [
                                (ThemeMode::Dark, "Тёмная"),
                                (ThemeMode::Light, "Светлая"),
                                (ThemeMode::System, "Авто"),
                            ] {
                                let selected = theme == mode;
                                let btn = egui::Button::new(
                                    RichText::new(label)
                                        .size(12.5)
                                        .color(if selected { text_main } else { text_dim }),
                                )
                                .fill(if selected { card_bg } else { Color32::TRANSPARENT })
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(7));
                                if ui.add_sized([seg_w, 28.0], btn).clicked() {
                                    theme = mode;
                                }
                            }
                        });
                    });
                if theme != self.config.theme {
                    self.config.theme = theme;
                    self.sync_theme(ctx);
                    let _ = self.persist();
                }

                ui.add_space(16.0);

                // Grouped settings card
                ui.label(RichText::new("ПАРАМЕТРЫ ВИДЖЕТОВ").size(11.0).strong().color(text_dim));
                ui.add_space(8.0);
                Frame::NONE
                    .fill(card_bg)
                    .stroke(Stroke::new(1.0, border))
                    .corner_radius(CornerRadius::same(12))
                    .inner_margin(Margin::symmetric(14, 12))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Прозрачность").size(13.0).color(text_main));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{}%", self.config.transparency_pct))
                                        .size(12.5)
                                        .color(text_dim),
                                );
                            });
                        });
                        let mut transparency = self.config.transparency_pct;
                        ui.add(egui::Slider::new(&mut transparency, 0..=100).show_value(false));
                        if transparency != self.config.transparency_pct {
                            self.config.transparency_pct = transparency;
                            self.geometry_dirty = true;
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Скругление").size(13.0).color(text_main));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!("{} px", self.config.corner_radius))
                                        .size(12.5)
                                        .color(text_dim),
                                );
                            });
                        });
                        let mut radius = self.config.corner_radius;
                        ui.add(egui::Slider::new(&mut radius, 8..=36).show_value(false));
                        if radius != self.config.corner_radius {
                            self.config.corner_radius = radius;
                            self.geometry_dirty = true;
                        }

                        ui.add_space(10.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Сетка").size(13.0).color(text_main));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(
                                    RichText::new(format!(
                                        "{} px",
                                        self.config.grid_step.round() as i32
                                    ))
                                    .size(12.5)
                                    .color(text_dim),
                                );
                            });
                        });
                        let mut step = self.config.grid_step.clamp(MIN_GRID_STEP, MAX_GRID_STEP);
                        ui.add(
                            egui::Slider::new(&mut step, MIN_GRID_STEP..=MAX_GRID_STEP)
                                .step_by(2.0)
                                .show_value(false),
                        );
                        if (step - self.config.grid_step).abs() > f32::EPSILON {
                            self.config.grid_step = step;
                            let _ = self.persist();
                        }

                        ui.add_space(12.0);
                        if ui
                            .checkbox(
                                &mut self.config.keep_behind_windows,
                                "Держать позади окон",
                            )
                            .changed()
                        {
                            let _ = self.persist();
                        }
                    });

                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    ui.label(RichText::new(&self.status).size(11.5).color(text_dim));
                });
            });

        // Main clean canvas with 2-column folder card grid
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(canvas_bg).inner_margin(Margin::symmetric(28, 24)))
            .show(ctx, |ui| {
                // Top header row
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Папки").strong().size(26.0).color(text_main));
                    ui.add_space(8.0);
                    Frame::NONE
                        .fill(slot_bg)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(9, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(self.config.folders.len().to_string())
                                    .size(12.5)
                                    .strong()
                                    .color(text_dim),
                            );
                        });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let save_btn = egui::Button::new(
                            RichText::new("Сохранить").size(13.0).color(primary_fg).strong(),
                        )
                        .fill(primary_bg)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add_sized([102.0, 32.0], save_btn).clicked() {
                            let _ = self.persist();
                        }
                        let show_btn = egui::Button::new(
                            RichText::new("Показать все").size(13.0).color(text_main),
                        )
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0, border))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add_sized([110.0, 32.0], show_btn).clicked() {
                            self.bring_widgets_front = true;
                        }
                    });
                });

                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Перетаскивайте .lnk, .exe и папки прямо на виджет. Клик по иконке — мгновенный запуск.",
                    )
                    .size(13.0)
                    .color(text_dim),
                );
                ui.add_space(20.0);

                let mut remove_id = None;
                let mut toggle_id = None;
                let mut commit_rename: Option<(Uuid, String)> = None;
                let mut cancel_rename = false;
                let mut start_rename: Option<(Uuid, String)> = None;

                egui::ScrollArea::vertical().show(ui, |ui| {
                    let gap = 14.0_f32;
                    let avail = ui.available_width();
                    let cols = if avail >= 620.0 { 2 } else { 1 };
                    let card_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;

                    for row in self.config.folders.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for folder in row {
                                ui.allocate_ui(Vec2::new(card_w, 128.0), |ui| {
                                    Frame::NONE
                                        .fill(card_bg)
                                        .stroke(Stroke::new(1.0, border))
                                        .corner_radius(CornerRadius::same(16))
                                        .inner_margin(Margin::same(16))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.horizontal(|ui| {
                                                // Live 2x2 mini preview thumbnail
                                                let (thumb_rect, _) = ui.allocate_exact_size(
                                                    Vec2::splat(56.0),
                                                    Sense::hover(),
                                                );
                                                ui.painter().rect_filled(
                                                    thumb_rect,
                                                    CornerRadius::same(12),
                                                    slot_bg,
                                                );
                                                let pad = 6.0;
                                                let igap = 4.0;
                                                let ts = (56.0 - pad * 2.0 - igap) * 0.5;
                                                for idx in 0..4 {
                                                    let c = (idx % 2) as f32;
                                                    let r = (idx / 2) as f32;
                                                    let tr = Rect::from_min_size(
                                                        Pos2::new(
                                                            thumb_rect.min.x + pad + c * (ts + igap),
                                                            thumb_rect.min.y + pad + r * (ts + igap),
                                                        ),
                                                        Vec2::splat(ts),
                                                    );
                                                    if let Some(sc) = folder.shortcuts.get(idx) {
                                                        let tex = preview_icons
                                                            .get(&sc.path)
                                                            .copied()
                                                            .flatten();
                                                        Self::paint_app_tile(
                                                            ui.painter(),
                                                            tr,
                                                            sc,
                                                            tex,
                                                            5,
                                                            false,
                                                        );
                                                    } else {
                                                        ui.painter().rect_filled(
                                                            tr,
                                                            CornerRadius::same(5),
                                                            card_bg,
                                                        );
                                                    }
                                                }

                                                ui.add_space(10.0);
                                                ui.vertical(|ui| {
                                                    if self.editing_folder_id == Some(folder.id) {
                                                        let resp = ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut self.editing_folder_name,
                                                            )
                                                            .desired_width(ui.available_width()),
                                                        );
                                                        let enter = resp.lost_focus()
                                                            && ui.input(|i| {
                                                                i.key_pressed(egui::Key::Enter)
                                                            });
                                                        ui.add_space(4.0);
                                                        ui.horizontal(|ui| {
                                                            if ui.small_button("ОК").clicked()
                                                                || enter
                                                            {
                                                                let new_name = self
                                                                    .editing_folder_name
                                                                    .trim()
                                                                    .to_owned();
                                                                if !new_name.is_empty() {
                                                                    commit_rename =
                                                                        Some((folder.id, new_name));
                                                                } else {
                                                                    cancel_rename = true;
                                                                }
                                                            }
                                                            if ui.small_button("Отмена").clicked() {
                                                                cancel_rename = true;
                                                            }
                                                        });
                                                    } else {
                                                        ui.label(
                                                            RichText::new(&folder.name)
                                                                .strong()
                                                                .size(16.0)
                                                                .color(text_main),
                                                        );
                                                        ui.add_space(2.0);
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{} ярл.  ·  {}, {}",
                                                                folder.shortcuts.len(),
                                                                folder.x.round() as i32,
                                                                folder.y.round() as i32,
                                                            ))
                                                            .size(12.0)
                                                            .color(text_dim),
                                                        );
                                                        ui.add_space(6.0);
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 6.0;
                                                            if ui
                                                                .small_button(if folder.expanded {
                                                                    "Свернуть"
                                                                } else {
                                                                    "Открыть"
                                                                })
                                                                .clicked()
                                                            {
                                                                toggle_id = Some(folder.id);
                                                            }
                                                            if ui
                                                                .small_button("Изменить")
                                                                .clicked()
                                                            {
                                                                start_rename = Some((
                                                                    folder.id,
                                                                    folder.name.clone(),
                                                                ));
                                                            }
                                                            if ui.small_button("Удалить").clicked()
                                                            {
                                                                remove_id = Some(folder.id);
                                                            }
                                                        });
                                                    }
                                                });
                                            });
                                        });
                                });
                            }
                        });
                        ui.add_space(gap);
                    }
                });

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
