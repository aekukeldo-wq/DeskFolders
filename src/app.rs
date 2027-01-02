#[cfg(target_os = "windows")]
use crate::desktop_layer;
use crate::model::{
    load_config, save_config, snap_grid_preset, snap_to_grid, AppConfig, Folder, FolderLayout,
    Shortcut, ThemeMode, GRID_PRESETS,
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, CursorIcon, FontData, FontDefinitions, FontFamily, FontId,
    Frame, Layout, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, TextureHandle, Vec2,
};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ActiveView {
    Folders,
    Customization,
}

#[derive(Clone, Copy)]
struct ActiveDrag {
    folder_id: Uuid,
    start_cursor_px: (i32, i32),
    start_win_px: (i32, i32),
    last_applied_px: (i32, i32),
}

pub struct DeskFoldersApp {
    config: AppConfig,
    new_folder_name: String,
    editing_folder_id: Option<Uuid>,
    editing_folder_name: String,
    focus_rename_id: Option<Uuid>,
    confirm_delete_id: Option<Uuid>,
    active_view: ActiveView,
    applied_dark_mode: bool,
    bring_widgets_front: bool,
    pending_resize_ids: Vec<Uuid>,
    /// Cached real Windows icons (up to 256x256, no shortcut overlay arrow).
    icon_cache: HashMap<PathBuf, Option<TextureHandle>>,
    /// Active manual drag so widgets move strictly along the grid in real time.
    active_drag: Option<ActiveDrag>,
    status: String,
    geometry_dirty: bool,
    last_geometry_save: Instant,
}

impl DeskFoldersApp {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        Self::install_native_fonts(&cc.egui_ctx);
        let (config, status) = match load_config() {
            Ok(config) => (config, "Готово".to_owned()),
            Err(error) => (
                AppConfig::default(),
                format!("Не удалось загрузить настройки: {error}"),
            ),
        };
        let dark = Self::resolve_dark_mode(config.theme);
        Self::set_visuals(&cc.egui_ctx, dark);
        Self {
            config,
            new_folder_name: String::new(),
            editing_folder_id: None,
            editing_folder_name: String::new(),
            focus_rename_id: None,
            confirm_delete_id: None,
            active_view: ActiveView::Folders,
            applied_dark_mode: dark,
            bring_widgets_front: false,
            pending_resize_ids: Vec::new(),
            icon_cache: HashMap::new(),
            active_drag: None,
            status,
            geometry_dirty: false,
            last_geometry_save: Instant::now(),
        }
    }

    /// Loads crisp Windows Segoe UI + Bold fonts so Cyrillic strokes are even and native.
    fn install_native_fonts(ctx: &egui::Context) {
        let mut fonts = FontDefinitions::default();
        let windir = std::env::var_os("WINDIR")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let fonts_dir = windir.join("Fonts");
        let regular_candidates = [
            fonts_dir.join("segoeui.ttf"),
            fonts_dir.join("arial.ttf"),
        ];
        let bold_candidates = [
            fonts_dir.join("segoeuib.ttf"),
            fonts_dir.join("arialbd.ttf"),
        ];

        let mut loaded_regular = false;
        for path in regular_candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts.font_data.insert(
                    "native_regular".to_owned(),
                    Arc::new(FontData::from_owned(bytes)),
                );
                fonts
                    .families
                    .entry(FontFamily::Proportional)
                    .or_default()
                    .insert(0, "native_regular".to_owned());
                loaded_regular = true;
                break;
            }
        }

        let mut loaded_bold = false;
        for path in bold_candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("native_bold".to_owned(), Arc::new(FontData::from_owned(bytes)));
                let fam = fonts
                    .families
                    .entry(FontFamily::Name("bold".into()))
                    .or_default();
                fam.insert(0, "native_bold".to_owned());
                if loaded_regular {
                    fam.push("native_regular".to_owned());
                }
                loaded_bold = true;
                break;
            }
        }

        let prop_fallback = fonts
            .families
            .get(&FontFamily::Proportional)
            .cloned()
            .unwrap_or_default();
        if !loaded_bold {
            let bold_fam = fonts
                .families
                .entry(FontFamily::Name("bold".into()))
                .or_default();
            if loaded_regular {
                bold_fam.insert(0, "native_regular".to_owned());
            } else {
                *bold_fam = prop_fallback;
            }
        } else {
            let bold_fam = fonts
                .families
                .entry(FontFamily::Name("bold".into()))
                .or_default();
            for name in prop_fallback {
                if !bold_fam.contains(&name) {
                    bold_fam.push(name);
                }
            }
        }

        ctx.set_fonts(fonts);
    }

    fn bold_font(size: f32) -> FontId {
        FontId::new(size, FontFamily::Name("bold".into()))
    }

    fn regular_font(size: f32) -> FontId {
        FontId::new(size, FontFamily::Proportional)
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
        let step = snap_grid_preset(self.config.grid_step);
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
            if !path.exists() {
                return Err("Файл или папка больше не существуют".to_owned());
            }
            std::process::Command::new("xdg-open")
                .arg("--")
                .arg(path)
                .spawn()
                .map(|_| ())
                .map_err(|e| format!("Не удалось открыть файл: {e}"))
        }
    }

    fn grid_preset_index(step: f32) -> usize {
        let snapped = snap_grid_preset(step);
        GRID_PRESETS
            .iter()
            .position(|&p| (p - snapped).abs() < 0.1)
            .unwrap_or(3)
    }

    fn tile_accent(name: &str) -> Color32 {
        const PALETTE: &[Color32] = &[
            Color32::from_rgb(44, 44, 50),
            Color32::from_rgb(60, 60, 68),
            Color32::from_rgb(34, 34, 40),
            Color32::from_rgb(74, 74, 84),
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

    fn paint_app_logo(painter: &egui::Painter, rect: Rect, dark: bool) {
        let bg = if dark {
            Color32::from_rgb(245, 245, 247)
        } else {
            Color32::from_rgb(18, 18, 22)
        };
        let fg = if dark {
            Color32::from_rgb(18, 18, 22)
        } else {
            Color32::from_rgb(245, 245, 247)
        };
        painter.rect_filled(rect, CornerRadius::same(8), bg);
        let c = rect.center();
        let bw = rect.width() * 0.56;
        let bh = rect.height() * 0.36;
        let body =
            Rect::from_center_size(Pos2::new(c.x, c.y + rect.height() * 0.06), Vec2::new(bw, bh));
        let tab = Rect::from_min_size(
            Pos2::new(body.min.x, body.min.y - bh * 0.30),
            Vec2::new(bw * 0.44, bh * 0.36),
        );
        painter.rect_filled(tab, CornerRadius::same(2), fg);
        painter.rect_filled(body, CornerRadius::same(2), fg);
        let dot_s = bw * 0.16;
        for (dx, dy) in [(-0.20, -0.14), (0.20, -0.14), (-0.20, 0.18), (0.20, 0.18)] {
            let dr = Rect::from_center_size(
                Pos2::new(body.center().x + bw * dx, body.center().y + bh * dy),
                Vec2::splat(dot_s),
            );
            painter.rect_filled(dr, CornerRadius::same(1), bg);
        }
    }

    fn paint_app_tile(
        painter: &egui::Painter,
        raw_rect: Rect,
        shortcut: &Shortcut,
        icon_tex: Option<egui::TextureId>,
        radius: u8,
        hovered: bool,
        liquid_glass: bool,
        dark: bool,
    ) {
        let rect = Self::snap_rect(raw_rect);
        let cr = CornerRadius::same(radius);

        if let Some(tex_id) = icon_tex {
            if hovered {
                painter.rect_filled(
                    rect.expand(2.5),
                    CornerRadius::same(radius.saturating_add(2)),
                    if dark {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 36)
                    } else {
                        Color32::from_rgba_unmultiplied(24, 24, 28, 28)
                    },
                );
            }
            if liquid_glass {
                let plate = rect.expand(2.0);
                let p_cr = CornerRadius::same(radius.saturating_add(2));
                painter.rect_filled(
                    plate,
                    p_cr,
                    if dark {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 22)
                    } else {
                        Color32::from_rgba_unmultiplied(255, 255, 255, 110)
                    },
                );
                painter.rect_stroke(
                    plate,
                    p_cr,
                    Stroke::new(
                        0.9,
                        if dark {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 95)
                        } else {
                            Color32::from_rgba_unmultiplied(24, 24, 30, 55)
                        },
                    ),
                    StrokeKind::Inside,
                );
            }
            let uv = Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0));
            painter.image(tex_id, rect, uv, Color32::WHITE);
            return;
        }

        let bg = Self::tile_accent(&shortcut.name);
        painter.rect_filled(rect, cr, bg);
        painter.rect_stroke(
            rect,
            cr,
            Stroke::new(
                if hovered { 1.5 } else if liquid_glass { 1.0 } else { 0.8 },
                Color32::from_rgba_unmultiplied(
                    255,
                    255,
                    255,
                    if hovered { 195 } else if liquid_glass { 115 } else { 65 },
                ),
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
                Self::bold_font(font_size),
                Color32::WHITE,
            );
        }
    }

    fn paint_layout_preview(
        painter: &egui::Painter,
        rect: Rect,
        folder: &Folder,
        icons: &HashMap<PathBuf, Option<egui::TextureId>>,
        slot_bg: Color32,
        empty_bg: Color32,
        dark: bool,
    ) {
        painter.rect_filled(rect, CornerRadius::same(12), slot_bg);
        let (cols, rows) = folder.layout.cols_rows();
        let pad = 7.0;
        let gap = 4.0;
        let avail_w = rect.width() - pad * 2.0 - gap * (cols as f32 - 1.0);
        let avail_h = rect.height() - pad * 2.0 - gap * (rows as f32 - 1.0);
        let ts = (avail_w / cols as f32).min(avail_h / rows as f32).max(6.0);
        let total_w = ts * cols as f32 + gap * (cols as f32 - 1.0);
        let total_h = ts * rows as f32 + gap * (rows as f32 - 1.0);
        let ox = rect.center().x - total_w * 0.5;
        let oy = rect.center().y - total_h * 0.5;

        for idx in 0..(cols * rows) {
            let c = (idx % cols) as f32;
            let r = (idx / cols) as f32;
            let tr = Rect::from_min_size(
                Pos2::new(ox + c * (ts + gap), oy + r * (ts + gap)),
                Vec2::splat(ts),
            );
            if let Some(sc) = folder.shortcuts.get(idx) {
                let tex = icons.get(&sc.path).copied().flatten();
                Self::paint_app_tile(painter, tr, sc, tex, 4, false, false, dark);
            } else {
                painter.rect_filled(tr, CornerRadius::same(4), empty_bg);
            }
        }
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
            Color32::from_rgb(245, 245, 247)
        } else {
            Color32::from_rgb(18, 18, 22)
        };
        let slot_bg = if dark {
            Color32::from_rgb(42, 42, 48)
        } else {
            Color32::from_rgb(226, 226, 232)
        };
        let corner_r = self.config.corner_radius.clamp(8, 36);
        let grid_step = snap_grid_preset(self.config.grid_step);
        let liquid_glass = self.config.liquid_glass;
        let show_app_labels = self.config.show_app_labels;
        let app_label_size = self.config.app_label_size.clamp(8.0, 16.0);

        let mut shortcut_icons: HashMap<PathBuf, Option<egui::TextureId>> = HashMap::new();
        for folder in &self.config.folders {
            for shortcut in folder.shortcuts.iter().take(folder.layout.capacity()) {
                if !shortcut_icons.contains_key(&shortcut.path) {
                    let tex = Self::get_or_load_icon(&mut self.icon_cache, ctx, &shortcut.path);
                    shortcut_icons.insert(shortcut.path.clone(), tex);
                }
            }
        }

        // Active real-time grid-locked drag (zero feedback loop, ~60Hz throttle).
        #[cfg(target_os = "windows")]
        let mut drag_finished = false;
        #[cfg(target_os = "windows")]
        if let Some(drag) = &mut self.active_drag {
            let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
            if !esc && desktop_layer::is_left_mouse_down() {
                if let Some(cursor) = desktop_layer::get_cursor_pos_px() {
                    let step_i = grid_step.round().max(1.0) as i32;
                    let dx = cursor.0 - drag.start_cursor_px.0;
                    let dy = cursor.1 - drag.start_cursor_px.1;
                    let raw_x = drag.start_win_px.0 + dx;
                    let raw_y = drag.start_win_px.1 + dy;
                    let snapped_x = ((raw_x as f32 / step_i as f32).round() as i32) * step_i;
                    let snapped_y = ((raw_y as f32 / step_i as f32).round() as i32) * step_i;
                    if (snapped_x, snapped_y) != drag.last_applied_px {
                        let wid = drag.folder_id.to_string();
                        desktop_layer::set_window_pos_px(&wid, snapped_x, snapped_y);
                        drag.last_applied_px = (snapped_x, snapped_y);
                    }
                    ctx.request_repaint_after(Duration::from_millis(16));
                } else {
                    drag_finished = true;
                }
            } else {
                drag_finished = true;
            }
        }
        #[cfg(target_os = "windows")]
        if drag_finished {
            self.active_drag = None;
            self.geometry_dirty = true;
        }

        let pending_resizes = std::mem::take(&mut self.pending_resize_ids);
        let mut geometry_updates = Vec::with_capacity(self.config.folders.len());
        let mut dropped_by_folder: Vec<(Uuid, Vec<PathBuf>)> = Vec::new();
        let mut remove_shortcuts: Vec<(Uuid, PathBuf)> = Vec::new();
        let mut start_drag_for: Option<Uuid> = None;
        let mut widget_esc_pressed = false;
        let mut launch_error = None;
        let mut widget_ids = Vec::with_capacity(self.config.folders.len());

        for folder in &self.config.folders {
            let widget_id = folder.id.to_string();
            let viewport_id = egui::ViewportId::from_hash_of(folder.id);
            let target_size = folder.layout.size();
            let force_resize = pending_resizes.contains(&folder.id);

            let builder = egui::ViewportBuilder::default()
                .with_title(format!("DeskFoldersWidget-{widget_id}"))
                .with_position([folder.x, folder.y])
                .with_inner_size(target_size)
                .with_min_inner_size(target_size)
                .with_resizable(false)
                .with_decorations(false)
                .with_transparent(liquid_glass)
                .with_taskbar(false);

            let (rect, dropped, removed_shortcut, wants_drag, esc_here) =
                ctx.show_viewport_immediate(viewport_id, builder, |widget_ctx, _class| {
                    if force_resize {
                        widget_ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
                            Vec2::new(target_size[0], target_size[1]),
                        ));
                    }

                    let (outer_rect, dropped, hovering_files, esc_pressed) = widget_ctx.input(|input| {
                        let viewport = input.viewport();
                        let dropped = input
                            .raw
                            .dropped_files
                            .iter()
                            .filter_map(|file| file.path.clone())
                            .collect::<Vec<_>>();
                        (
                            viewport.outer_rect,
                            dropped,
                            !input.raw.hovered_files.is_empty(),
                            input.key_pressed(egui::Key::Escape),
                        )
                    });

                    let (mut fill, mut stroke) = Self::card_colors(dark, hovering_files);
                    if liquid_glass {
                        // True crystal translucency so the wallpaper & DWM blur shine straight through.
                        fill = if dark {
                            Color32::from_rgba_unmultiplied(18, 18, 26, 68)
                        } else {
                            Color32::from_rgba_unmultiplied(255, 255, 255, 42)
                        };
                        if !hovering_files {
                            stroke = Stroke::new(
                                1.15,
                                if dark {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 115)
                                } else {
                                    Color32::from_rgba_unmultiplied(255, 255, 255, 190)
                                },
                            );
                        }
                    }
                    let mut removed = None;
                    let mut begin_drag = false;

                    egui::CentralPanel::default()
                        .frame(Frame::NONE.fill(Color32::TRANSPARENT))
                        .show(widget_ctx, |ui| {
                            let full_rect = Self::snap_rect(ui.available_rect_before_wrap());
                            let cr = CornerRadius::same(corner_r);
                            ui.painter().rect_filled(full_rect, cr, fill);
                            if liquid_glass {
                                let inner = full_rect.shrink(1.0);
                                let inner_cr = CornerRadius::same(corner_r.saturating_sub(1));
                                ui.painter().rect_stroke(
                                    inner,
                                    inner_cr,
                                    Stroke::new(
                                        0.75,
                                        Color32::from_rgba_unmultiplied(255, 255, 255, if dark { 38 } else { 150 }),
                                    ),
                                    StrokeKind::Inside,
                                );
                            }
                            ui.painter().rect_stroke(full_rect, cr, stroke, StrokeKind::Inside);

                            let (cols, rows) = folder.layout.cols_rows();
                            let pad_x = 12.0;
                            let pad_top = 10.0;
                            let label_area_h = 24.0;
                            let per_icon_label_h = if show_app_labels { app_label_size + 5.0 } else { 0.0 };
                            let gap_x = 8.0;
                            let gap_y = 9.0;

                            let avail_w = (full_rect.width() - pad_x * 2.0).max(40.0);
                            let avail_h = (full_rect.height() - pad_top - label_area_h).max(40.0);
                            let tile_w = (avail_w - gap_x * (cols as f32 - 1.0)) / cols as f32;
                            let tile_h = (avail_h - gap_y * (rows as f32 - 1.0)) / rows as f32 - per_icon_label_h;
                            let tile_side = tile_w.min(tile_h).floor().max(20.0);

                            let row_h = tile_side + per_icon_label_h;
                            let grid_w = tile_side * cols as f32 + gap_x * (cols as f32 - 1.0);
                            let grid_h = row_h * rows as f32 + gap_y * (rows as f32 - 1.0);
                            let grid_origin = Pos2::new(
                                (full_rect.center().x - grid_w * 0.5).round(),
                                (full_rect.min.y + pad_top + (avail_h - grid_h) * 0.5).round(),
                            );

                            let bg_resp = ui.interact(
                                full_rect,
                                ui.id().with(("compact_bg", folder.id)),
                                Sense::drag(),
                            );

                            for idx in 0..(cols * rows) {
                                let col = (idx % cols) as f32;
                                let row = (idx / cols) as f32;
                                let tile_rect = Rect::from_min_size(
                                    Pos2::new(
                                        grid_origin.x + col * (tile_side + gap_x),
                                        grid_origin.y + row * (row_h + gap_y),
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
                                        liquid_glass,
                                        dark,
                                    );
                                    let tile_resp = tile_resp.on_hover_text(format!(
                                        "{}\n(ПКМ — убрать)",
                                        shortcut.name
                                    ));
                                    if tile_resp.drag_started() {
                                        begin_drag = true;
                                    } else if tile_resp.clicked() {
                                        if let Err(error) = Self::launch(&shortcut.path) {
                                            launch_error = Some(error);
                                        }
                                    }
                                    if show_app_labels {
                                        let label_max_chars = ((tile_w / (app_label_size * 0.64)).floor() as usize).clamp(4, 16);
                                        let max_label_y = full_rect.max.y - label_area_h - app_label_size * 0.35;
                                        let label_y = (tile_rect.max.y + app_label_size * 0.65).min(max_label_y).round();
                                        ui.painter().text(
                                            Pos2::new(tile_rect.center().x.round(), label_y),
                                            Align2::CENTER_CENTER,
                                            Self::short_label(&shortcut.name, label_max_chars),
                                            Self::regular_font(app_label_size),
                                            text_primary,
                                        );
                                    }
                                    tile_resp.context_menu(|ui| {
                                        if ui.button("Убрать из папки").clicked() {
                                            removed = Some(shortcut.path.clone());
                                            ui.close_menu();
                                        }
                                    });
                                } else {
                                    let empty_fill = if liquid_glass {
                                        if dark {
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 22)
                                        } else {
                                            Color32::from_rgba_unmultiplied(255, 255, 255, 52)
                                        }
                                    } else {
                                        slot_bg
                                    };
                                    ui.painter().rect_filled(
                                        tile_rect,
                                        CornerRadius::same(10),
                                        empty_fill,
                                    );
                                    if liquid_glass {
                                        ui.painter().rect_stroke(
                                            tile_rect,
                                            CornerRadius::same(10),
                                            Stroke::new(
                                                0.7,
                                                Color32::from_rgba_unmultiplied(
                                                    255,
                                                    255,
                                                    255,
                                                    if dark { 45 } else { 105 },
                                                ),
                                            ),
                                            StrokeKind::Inside,
                                        );
                                    }
                                }
                            }

                            // Show subtle +N overflow badge when more shortcuts exist than fit the current layout.
                            let overflow = folder.shortcuts.len().saturating_sub(cols * rows);
                            if overflow > 0 {
                                let badge_text = format!("+{overflow}");
                                let badge_rect = Rect::from_min_size(
                                    Pos2::new(full_rect.max.x - 28.0, full_rect.min.y + 6.0),
                                    Vec2::new(22.0, 15.0),
                                );
                                ui.painter().rect_filled(
                                    badge_rect,
                                    CornerRadius::same(7),
                                    if dark {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 38)
                                    } else {
                                        Color32::from_rgba_unmultiplied(20, 20, 24, 30)
                                    },
                                );
                                ui.painter().text(
                                    badge_rect.center(),
                                    Align2::CENTER_CENTER,
                                    badge_text,
                                    Self::bold_font(9.5),
                                    text_primary,
                                );
                            }

                            let max_chars = ((full_rect.width() - 22.0) / 7.4).floor().max(6.0) as usize;
                            let label_pos = Pos2::new(
                                full_rect.center().x.round(),
                                (full_rect.max.y - 14.0).round(),
                            );
                            let title_text = if hovering_files {
                                "Отпустите…".to_owned()
                            } else {
                                Self::short_label(&folder.name, max_chars)
                            };
                            if liquid_glass {
                                ui.painter().text(
                                    label_pos + Vec2::new(0.0, 1.0),
                                    Align2::CENTER_CENTER,
                                    &title_text,
                                    Self::regular_font(12.5),
                                    if dark {
                                        Color32::from_rgba_unmultiplied(0, 0, 0, 145)
                                    } else {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 165)
                                    },
                                );
                            }
                            ui.painter().text(
                                label_pos,
                                Align2::CENTER_CENTER,
                                title_text,
                                Self::regular_font(12.5),
                                text_primary,
                            );

                            if bg_resp.drag_started() {
                                begin_drag = true;
                            }
                        });

                    (outer_rect, dropped, removed, begin_drag, esc_pressed)
                });

            if esc_here {
                widget_esc_pressed = true;
            }
            if wants_drag {
                start_drag_for = Some(folder.id);
            }
            if let Some(outer) = rect {
                geometry_updates.push((folder.id, outer.min.x, outer.min.y));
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
        if widget_esc_pressed && self.active_drag.is_some() {
            self.active_drag = None;
            self.geometry_dirty = true;
        }

        if !widget_esc_pressed && self.active_drag.is_none() {
            if let Some(id) = start_drag_for {
                #[cfg(target_os = "windows")]
                {
                    let wid = id.to_string();
                    if let (Some(cursor), Some(win)) = (
                        desktop_layer::get_cursor_pos_px(),
                        desktop_layer::get_window_pos_px(&wid),
                    ) {
                        self.active_drag = Some(ActiveDrag {
                            folder_id: id,
                            start_cursor_px: cursor,
                            start_win_px: win,
                            last_applied_px: win,
                        });
                        ctx.request_repaint_after(Duration::from_millis(16));
                    }
                }
                #[cfg(not(target_os = "windows"))]
                {
                    let _ = id;
                }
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
                liquid_glass,
                dark,
                self.active_drag.is_some(),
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

        let dragging_id = self.active_drag.map(|d| d.folder_id);
        let mut changed = false;
        for (id, x, y) in geometry_updates {
            if dragging_id == Some(id) {
                continue;
            }
            if !x.is_finite() || !y.is_finite() || x < -10_000.0 || y < -10_000.0 {
                continue;
            }
            if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                if (folder.x - x).abs() > 1.0 || (folder.y - y).abs() > 1.0 {
                    folder.x = x;
                    folder.y = y;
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
        [0.0, 0.0, 0.0, 0.0]
    }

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

        let mut preview_icons: HashMap<PathBuf, Option<egui::TextureId>> = HashMap::new();
        for folder in &self.config.folders {
            for shortcut in folder.shortcuts.iter().take(folder.layout.capacity()) {
                if !preview_icons.contains_key(&shortcut.path) {
                    let tex = Self::get_or_load_icon(&mut self.icon_cache, ctx, &shortcut.path);
                    preview_icons.insert(shortcut.path.clone(), tex);
                }
            }
        }

        let app_version = option_env!("APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"));

        // Classic single-screen monochrome left sidebar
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
                egui::ScrollArea::vertical().id_salt("sidebar_scroll").show(ui, |ui| {
                    // Brand header with crisp app logo + real release version
                    ui.horizontal(|ui| {
                        let (logo_rect, _) =
                            ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
                        Self::paint_app_logo(ui.painter(), logo_rect, dark);
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("DeskFolders")
                                .font(Self::bold_font(20.0))
                                .color(text_main),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            Frame::NONE
                                .fill(slot_bg)
                                .corner_radius(CornerRadius::same(6))
                                .inner_margin(Margin::symmetric(7, 2))
                                .show(ui, |ui| {
                                    ui.label(
                                        RichText::new(format!("v{app_version}"))
                                            .font(Self::regular_font(11.0))
                                            .color(text_dim),
                                    );
                                });
                        });
                    });
                    ui.add_space(20.0);

                    // New folder input + primary monochrome CTA
                    ui.label(
                        RichText::new("Новая папка")
                            .font(Self::regular_font(12.0))
                            .color(text_dim),
                    );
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
                        RichText::new("+  Создать папку")
                            .font(Self::bold_font(13.5))
                            .color(primary_fg),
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

                    ui.add_space(22.0);

                    // Segmented theme control
                    ui.label(
                        RichText::new("ОФОРМЛЕНИЕ")
                            .font(Self::bold_font(11.0))
                            .color(text_dim),
                    );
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
                                            .font(Self::regular_font(12.5))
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

                    // Grouped widget settings card
                    ui.label(
                        RichText::new("ПАРАМЕТРЫ ВИДЖЕТОВ")
                            .font(Self::bold_font(11.0))
                            .color(text_dim),
                    );
                    ui.add_space(8.0);
                    Frame::NONE
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0, border))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(14, 12))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Прозрачность")
                                        .font(Self::regular_font(13.0))
                                        .color(text_main),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("{}%", self.config.transparency_pct))
                                            .font(Self::regular_font(12.5))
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
                                ui.label(
                                    RichText::new("Скругление")
                                        .font(Self::regular_font(13.0))
                                        .color(text_main),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("{} px", self.config.corner_radius))
                                            .font(Self::regular_font(12.5))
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
                            // Fixed-preset grid slider (only 4, 8, 16, 24, 32, 48, 64, 96, 128 px!)
                            let mut preset_idx = Self::grid_preset_index(self.config.grid_step);
                            let cur_px = GRID_PRESETS[preset_idx].round() as i32;
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Шаг сетки")
                                        .font(Self::regular_font(13.0))
                                        .color(text_main),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new(format!("{cur_px} px"))
                                            .font(Self::bold_font(12.5))
                                            .color(text_main),
                                    );
                                });
                            });
                            let max_idx = GRID_PRESETS.len() - 1;
                            ui.add(
                                egui::Slider::new(&mut preset_idx, 0..=max_idx)
                                    .integer()
                                    .show_value(false),
                            );
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new("Мелкая (4)")
                                        .font(Self::regular_font(10.5))
                                        .color(text_dim),
                                );
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    ui.label(
                                        RichText::new("Крупная (128)")
                                            .font(Self::regular_font(10.5))
                                            .color(text_dim),
                                    );
                                });
                            });
                            let new_step = GRID_PRESETS[preset_idx];
                            if (new_step - self.config.grid_step).abs() > 0.1 {
                                self.config.grid_step = new_step;
                                let _ = self.persist();
                            }

                        });

                    ui.add_space(14.0);
                    let custom_active = self.active_view == ActiveView::Customization;
                    let custom_btn = egui::Button::new(
                        RichText::new(if custom_active {
                            "←  К папкам"
                        } else {
                            "Кастомизация"
                        })
                        .font(Self::regular_font(13.5))
                        .color(if custom_active { primary_fg } else { text_main }),
                    )
                    .fill(if custom_active { primary_bg } else { card_bg })
                    .stroke(Stroke::new(1.0, if custom_active { primary_bg } else { border }))
                    .corner_radius(CornerRadius::same(10));
                    if ui.add_sized([ui.available_width(), 36.0], custom_btn).clicked() {
                        self.active_view = if custom_active {
                            ActiveView::Folders
                        } else {
                            ActiveView::Customization
                        };
                    }

                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(&self.status)
                            .font(Self::regular_font(11.5))
                            .color(text_dim),
                    );
                });
            });

        // Main clean canvas with 2-column folder card grid
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(canvas_bg).inner_margin(Margin::symmetric(28, 24)))
            .show(ctx, |ui| {
                if self.active_view == ActiveView::Customization {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Кастомизация")
                                .font(Self::bold_font(26.0))
                                .color(text_main),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let back_btn = egui::Button::new(
                                RichText::new("←  К папкам")
                                    .font(Self::regular_font(13.0))
                                    .color(text_main),
                            )
                            .fill(card_bg)
                            .stroke(Stroke::new(1.0, border))
                            .corner_radius(CornerRadius::same(8));
                            if ui.add_sized([112.0, 32.0], back_btn).clicked() {
                                self.active_view = ActiveView::Folders;
                            }
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new("Поведение и оформление виджетов на рабочем столе.")
                            .font(Self::regular_font(13.0))
                            .color(text_dim),
                    );
                    ui.add_space(20.0);

                    Frame::NONE
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0, border))
                        .corner_radius(CornerRadius::same(16))
                        .inner_margin(Margin::symmetric(20, 18))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width().min(560.0));

                            if ui
                                .checkbox(
                                    &mut self.config.liquid_glass,
                                    RichText::new("Жидкое стекло")
                                        .font(Self::regular_font(14.0))
                                        .color(text_main),
                                )
                                .changed()
                            {
                                let _ = self.persist();
                            }
                            ui.label(
                                RichText::new("Плавное размытие Windows (Blur Behind) и мягкая стеклянная рамка без лагов при перетаскивании.")
                                    .font(Self::regular_font(12.0))
                                    .color(text_dim),
                            );

                            ui.add_space(16.0);
                            if ui
                                .checkbox(
                                    &mut self.config.show_app_labels,
                                    RichText::new("Подписи приложений")
                                        .font(Self::regular_font(14.0))
                                        .color(text_main),
                                )
                                .changed()
                            {
                                let _ = self.persist();
                            }
                            ui.label(
                                RichText::new("Показывать названия программ прямо под иконками внутри виджета.")
                                    .font(Self::regular_font(12.0))
                                    .color(text_dim),
                            );
                            if self.config.show_app_labels {
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    ui.label(
                                        RichText::new("Размер подписи")
                                            .font(Self::regular_font(13.0))
                                            .color(text_main),
                                    );
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(
                                            RichText::new(format!("{:.0} px", self.config.app_label_size))
                                                .font(Self::regular_font(12.5))
                                                .color(text_dim),
                                        );
                                    });
                                });
                                let mut lsz = self.config.app_label_size.clamp(8.0, 16.0);
                                ui.add(egui::Slider::new(&mut lsz, 8.0..=16.0).step_by(0.5).show_value(false));
                                if (lsz - self.config.app_label_size).abs() > 0.05 {
                                    self.config.app_label_size = lsz;
                                    self.geometry_dirty = true;
                                }
                            }

                            ui.add_space(16.0);
                            if ui
                                .checkbox(
                                    &mut self.config.keep_behind_windows,
                                    RichText::new("Держать позади окон")
                                        .font(Self::regular_font(14.0))
                                        .color(text_main),
                                )
                                .changed()
                            {
                                let _ = self.persist();
                            }
                            ui.label(
                                RichText::new("Виджеты не всплывают поверх браузера и игр даже при клике.")
                                    .font(Self::regular_font(12.0))
                                    .color(text_dim),
                            );
                        });
                } else {

                // Top header row
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Папки")
                            .font(Self::bold_font(26.0))
                            .color(text_main),
                    );
                    ui.add_space(8.0);
                    Frame::NONE
                        .fill(slot_bg)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(9, 3))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(self.config.folders.len().to_string())
                                    .font(Self::bold_font(12.5))
                                    .color(text_dim),
                            );
                        });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let save_btn = egui::Button::new(
                            RichText::new("Сохранить")
                                .font(Self::bold_font(13.0))
                                .color(primary_fg),
                        )
                        .fill(primary_bg)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add_sized([104.0, 32.0], save_btn).clicked() {
                            let _ = self.persist();
                        }
                        let show_btn = egui::Button::new(
                            RichText::new("Показать все")
                                .font(Self::regular_font(13.0))
                                .color(text_main),
                        )
                        .fill(card_bg)
                        .stroke(Stroke::new(1.0, border))
                        .corner_radius(CornerRadius::same(8));
                        if ui.add_sized([112.0, 32.0], show_btn).clicked() {
                            self.bring_widgets_front = true;
                        }
                    });
                });

                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Перетаскивайте .lnk, .exe и папки прямо на виджет. Клик по иконке — мгновенный запуск.",
                    )
                    .font(Self::regular_font(13.0))
                    .color(text_dim),
                );
                ui.add_space(20.0);

                let mut remove_id = None;
                let mut commit_rename: Option<(Uuid, String)> = None;
                let mut cancel_rename = false;
                let mut start_rename: Option<(Uuid, String)> = None;
                let mut change_layout: Option<(Uuid, FolderLayout)> = None;
                let mut remove_sc: Option<(Uuid, PathBuf)> = None;

                egui::ScrollArea::vertical().id_salt("folders_scroll").show(ui, |ui| {
                    let gap = 14.0_f32;
                    let avail = ui.available_width();
                    let cols = if avail >= 620.0 { 2 } else { 1 };
                    let card_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;

                    for row in self.config.folders.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for folder in row {
                                ui.allocate_ui_with_layout(Vec2::new(card_w, 0.0), Layout::top_down(Align::Min), |ui| {
                                    Frame::NONE
                                        .fill(card_bg)
                                        .stroke(Stroke::new(1.0, border))
                                        .corner_radius(CornerRadius::same(16))
                                        .inner_margin(Margin::same(16))
                                        .show(ui, |ui| {
                                            ui.set_width(ui.available_width());
                                            ui.set_min_height(152.0);
                                            ui.horizontal(|ui| {
                                                let (thumb_rect, _) = ui.allocate_exact_size(
                                                    Vec2::splat(64.0),
                                                    Sense::hover(),
                                                );
                                                Self::paint_layout_preview(
                                                    ui.painter(),
                                                    thumb_rect,
                                                    folder,
                                                    &preview_icons,
                                                    slot_bg,
                                                    card_bg,
                                                    dark,
                                                );
                                                ui.add_space(12.0);
                                                ui.vertical(|ui| {
                                                    if self.editing_folder_id == Some(folder.id) {
                                                        let resp = ui.add(
                                                            egui::TextEdit::singleline(
                                                                &mut self.editing_folder_name,
                                                            )
                                                            .desired_width(ui.available_width()),
                                                        );
                                                        if self.focus_rename_id == Some(folder.id) {
                                                            resp.request_focus();
                                                            self.focus_rename_id = None;
                                                        }
                                                        let enter = resp.lost_focus()
                                                            && ui.input(|i| {
                                                                i.key_pressed(egui::Key::Enter)
                                                            });
                                                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                                                            cancel_rename = true;
                                                        }
                                                        ui.add_space(6.0);
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 6.0;
                                                            let ok_btn = egui::Button::new(
                                                                RichText::new("ОК")
                                                                    .font(Self::bold_font(12.0))
                                                                    .color(primary_fg),
                                                            )
                                                            .fill(primary_bg)
                                                            .corner_radius(CornerRadius::same(7));
                                                            if ui
                                                                .add_sized([52.0, 26.0], ok_btn)
                                                                .clicked()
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
                                                            let cancel_btn = egui::Button::new(
                                                                RichText::new("Отмена")
                                                                    .font(Self::regular_font(12.0))
                                                                    .color(text_main),
                                                            )
                                                            .fill(slot_bg)
                                                            .stroke(Stroke::NONE)
                                                            .corner_radius(CornerRadius::same(7));
                                                            if ui
                                                                .add_sized([70.0, 26.0], cancel_btn)
                                                                .clicked()
                                                            {
                                                                cancel_rename = true;
                                                            }
                                                        });
                                                    } else {
                                                        ui.label(
                                                            RichText::new(&folder.name)
                                                                .font(Self::bold_font(16.0))
                                                                .color(text_main),
                                                        );
                                                        ui.add_space(2.0);
                                                        ui.label(
                                                            RichText::new(format!(
                                                                "{} · {} ярл. · {}, {}",
                                                                folder.layout.short_label(),
                                                                folder.shortcuts.len(),
                                                                folder.x.round() as i32,
                                                                folder.y.round() as i32,
                                                            ))
                                                            .font(Self::regular_font(12.0))
                                                            .color(text_dim),
                                                        );
                                                        ui.add_space(8.0);
                                                        ui.horizontal(|ui| {
                                                            ui.spacing_mut().item_spacing.x = 6.0;
                                                            let rename_btn = egui::Button::new(
                                                                RichText::new("Переименовать")
                                                                    .font(Self::regular_font(12.0))
                                                                    .color(text_main),
                                                            )
                                                            .fill(slot_bg)
                                                            .stroke(Stroke::NONE)
                                                            .corner_radius(CornerRadius::same(7));
                                                            if ui
                                                                .add_sized([108.0, 26.0], rename_btn)
                                                                .clicked()
                                                            {
                                                                start_rename = Some((
                                                                    folder.id,
                                                                    folder.name.clone(),
                                                                ));
                                                            }
                                                            if self.confirm_delete_id == Some(folder.id) {
                                                                let yes_btn = egui::Button::new(
                                                                    RichText::new("Точно?")
                                                                        .font(Self::bold_font(12.0))
                                                                        .color(primary_fg),
                                                                )
                                                                .fill(primary_bg)
                                                                .corner_radius(CornerRadius::same(7));
                                                                if ui.add_sized([62.0, 26.0], yes_btn).clicked() {
                                                                    remove_id = Some(folder.id);
                                                                    self.confirm_delete_id = None;
                                                                }
                                                                let no_btn = egui::Button::new(
                                                                    RichText::new("Нет")
                                                                        .font(Self::regular_font(12.0))
                                                                        .color(text_main),
                                                                )
                                                                .fill(slot_bg)
                                                                .stroke(Stroke::NONE)
                                                                .corner_radius(CornerRadius::same(7));
                                                                if ui.add_sized([44.0, 26.0], no_btn).clicked() {
                                                                    self.confirm_delete_id = None;
                                                                }
                                                            } else {
                                                                let del_btn = egui::Button::new(
                                                                    RichText::new("Удалить")
                                                                        .font(Self::regular_font(12.0))
                                                                        .color(text_dim),
                                                                )
                                                                .fill(Color32::TRANSPARENT)
                                                                .stroke(Stroke::new(1.0, border))
                                                                .corner_radius(CornerRadius::same(7));
                                                                if ui
                                                                    .add_sized([74.0, 26.0], del_btn)
                                                                    .clicked()
                                                                {
                                                                    self.confirm_delete_id = Some(folder.id);
                                                                }
                                                            }
                                                        });
                                                    }
                                                });
                                            });

                                            ui.add_space(10.0);
                                            ui.horizontal(|ui| {
                                                ui.label(
                                                    RichText::new("Тип:")
                                                        .font(Self::regular_font(11.5))
                                                        .color(text_dim),
                                                );
                                                ui.spacing_mut().item_spacing.x = 5.0;
                                                for &layout in FolderLayout::ALL {
                                                    let active = folder.layout == layout;
                                                    let btn = egui::Button::new(
                                                        RichText::new(layout.short_label())
                                                            .font(Self::regular_font(11.5))
                                                            .color(if active {
                                                                primary_fg
                                                            } else {
                                                                text_main
                                                            }),
                                                    )
                                                    .fill(if active { primary_bg } else { slot_bg })
                                                    .stroke(Stroke::NONE)
                                                    .corner_radius(CornerRadius::same(6));
                                                    if ui.add_sized([42.0, 24.0], btn).clicked()
                                                        && !active
                                                    {
                                                        change_layout = Some((folder.id, layout));
                                                    }
                                                }
                                            });

                                            // Compact list of shortcuts inside this folder
                                            if !folder.shortcuts.is_empty() {
                                                ui.add_space(6.0);
                                                ui.horizontal_wrapped(|ui| {
                                                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 4.0);
                                                    for sc in folder.shortcuts.iter().take(6) {
                                                        Frame::NONE
                                                            .fill(slot_bg)
                                                            .corner_radius(CornerRadius::same(6))
                                                            .inner_margin(Margin::symmetric(6, 2))
                                                            .show(ui, |ui| {
                                                                ui.horizontal(|ui| {
                                                                    ui.spacing_mut().item_spacing.x = 4.0;
                                                                    ui.label(
                                                                        RichText::new(Self::short_label(&sc.name, 10))
                                                                            .font(Self::regular_font(11.0))
                                                                            .color(text_main),
                                                                    );
                                                                    let x_resp = ui.add(
                                                                        egui::Button::new(
                                                                            RichText::new("×")
                                                                                .font(Self::bold_font(11.5))
                                                                                .color(text_dim),
                                                                        )
                                                                        .frame(false),
                                                                    )
                                                                    .on_hover_cursor(CursorIcon::PointingHand)
                                                                    .on_hover_text("Убрать из папки");
                                                                    if x_resp.clicked() {
                                                                        remove_sc = Some((folder.id, sc.path.clone()));
                                                                    }
                                                                });
                                                            });
                                                    }
                                                    if folder.shortcuts.len() > 6 {
                                                        ui.label(
                                                            RichText::new(format!("+{}", folder.shortcuts.len() - 6))
                                                                .font(Self::regular_font(11.0))
                                                                .color(text_dim),
                                                        );
                                                    }
                                                });
                                            }
                                        });
                                });
                            }
                        });
                        ui.add_space(gap);
                    }
                });

                if let Some((fid, sc_path)) = remove_sc {
                    if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == fid) {
                        folder.shortcuts.retain(|s| s.path != sc_path);
                        let _ = self.persist();
                    }
                }
                if let Some((id, layout)) = change_layout {
                    if let Some(folder) = self.config.folders.iter_mut().find(|f| f.id == id) {
                        folder.layout = layout;
                        self.pending_resize_ids.push(id);
                        let _ = self.persist();
                    }
                }
                if let Some((id, name)) = start_rename {
                    self.editing_folder_id = Some(id);
                    self.editing_folder_name = name;
                    self.focus_rename_id = Some(id);
                    self.confirm_delete_id = None;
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
                    if self.active_drag.is_some_and(|d| d.folder_id == id) {
                        self.active_drag = None;
                    }
                    if self.confirm_delete_id == Some(id) {
                        self.confirm_delete_id = None;
                    }
                    let _ = self.persist();
                }
                }
            });

        self.desktop_widgets(ctx, dark);
    }
}
