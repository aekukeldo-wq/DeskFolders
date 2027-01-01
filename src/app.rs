#[cfg(target_os = "windows")]
use crate::desktop_layer;
use crate::model::{
    load_config, save_config, snap_grid_preset, snap_to_grid, AppConfig, Folder, FolderLayout,
    Shortcut, ThemeMode, GRID_PRESETS,
};
use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId,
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
enum NavTab {
    Overview,
    Folders,
    Settings,
}

#[derive(Clone, Copy)]
struct ActiveDrag {
    folder_id: Uuid,
    start_cursor_px: (i32, i32),
    start_win_px: (i32, i32),
    last_applied_px: (i32, i32),
}

struct Palette {
    canvas_bg: Color32,
    sidebar_bg: Color32,
    card_bg: Color32,
    hero_bg: Color32,
    slot_bg: Color32,
    nav_active_bg: Color32,
    border: Color32,
    text_main: Color32,
    text_dim: Color32,
    primary_bg: Color32,
    primary_fg: Color32,
}

impl Palette {
    fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                canvas_bg: Color32::from_rgb(13, 13, 16),
                sidebar_bg: Color32::from_rgb(19, 19, 22),
                card_bg: Color32::from_rgb(24, 24, 28),
                hero_bg: Color32::from_rgb(28, 28, 34),
                slot_bg: Color32::from_rgb(38, 38, 44),
                nav_active_bg: Color32::from_rgb(36, 36, 42),
                border: Color32::from_rgb(46, 46, 54),
                text_main: Color32::from_rgb(245, 245, 247),
                text_dim: Color32::from_rgb(148, 148, 158),
                primary_bg: Color32::from_rgb(245, 245, 247),
                primary_fg: Color32::from_rgb(13, 13, 16),
            }
        } else {
            Self {
                canvas_bg: Color32::from_rgb(244, 245, 247),
                sidebar_bg: Color32::from_rgb(255, 255, 255),
                card_bg: Color32::from_rgb(255, 255, 255),
                hero_bg: Color32::from_rgb(236, 237, 241),
                slot_bg: Color32::from_rgb(232, 233, 238),
                nav_active_bg: Color32::from_rgb(234, 235, 240),
                border: Color32::from_rgb(220, 222, 228),
                text_main: Color32::from_rgb(18, 18, 22),
                text_dim: Color32::from_rgb(106, 108, 118),
                primary_bg: Color32::from_rgb(18, 18, 22),
                primary_fg: Color32::from_rgb(255, 255, 255),
            }
        }
    }
}

pub struct DeskFoldersApp {
    config: AppConfig,
    tab: NavTab,
    new_folder_name: String,
    editing_folder_id: Option<Uuid>,
    editing_folder_name: String,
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
            Ok(config) => (config, "Всё работает ровно".to_owned()),
            Err(error) => (
                AppConfig::default(),
                format!("Не удалось загрузить настройки: {error}"),
            ),
        };
        let dark = Self::resolve_dark_mode(config.theme);
        Self::set_visuals(&cc.egui_ctx, dark);
        Self {
            config,
            tab: NavTab::Overview,
            new_folder_name: String::new(),
            editing_folder_id: None,
            editing_folder_name: String::new(),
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
        let regular_candidates = [
            r"C:\Windows\Fonts\segoeui.ttf",
            r"C:\Windows\Fonts\arial.ttf",
        ];
        let bold_candidates = [
            r"C:\Windows\Fonts\segoeuib.ttf",
            r"C:\Windows\Fonts\arialbd.ttf",
        ];

        let mut loaded_regular = false;
        for path in regular_candidates {
            if let Ok(bytes) = std::fs::read(path) {
                fonts
                    .font_data
                    .insert("native_regular".to_owned(), Arc::new(FontData::from_owned(bytes)));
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

        // Always register the "bold" family so bold_font() can NEVER panic even without Windows fonts.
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
        let p = Palette::for_mode(dark);
        let mut visuals = if dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        visuals.override_text_color = Some(p.text_main);
        visuals.selection.bg_fill = p.primary_bg;
        visuals.selection.stroke = Stroke::new(1.0, p.primary_fg);
        visuals.widgets.noninteractive.bg_fill = p.slot_bg;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.border);
        visuals.widgets.inactive.bg_fill = p.slot_bg;
        visuals.widgets.inactive.weak_bg_fill = p.slot_bg;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, p.border);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(8);
        visuals.widgets.hovered.bg_fill = p.nav_active_bg;
        visuals.widgets.hovered.weak_bg_fill = p.nav_active_bg;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, p.text_dim);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(8);
        visuals.widgets.active.bg_fill = p.primary_bg;
        visuals.widgets.active.weak_bg_fill = p.primary_bg;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, p.primary_bg);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, p.primary_fg);
        visuals.widgets.active.corner_radius = CornerRadius::same(8);
        visuals.widgets.open.bg_fill = p.nav_active_bg;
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

    fn add_folder(&mut self, layout: FolderLayout) {
        let n = self.config.folders.len();
        let step = snap_grid_preset(self.config.grid_step);
        let x = snap_to_grid(48.0 + (n as f32 % 5.0) * 168.0, step);
        let y = snap_to_grid(48.0 + (n as f32 / 5.0).floor() * 192.0, step);
        let name = if self.new_folder_name.trim().is_empty() {
            format!("Папка {}", n + 1)
        } else {
            self.new_folder_name.trim().to_owned()
        };
        let mut folder = Folder::new(name, x, y);
        folder.layout = layout;
        self.config.folders.push(folder);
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
        painter.rect_filled(rect, CornerRadius::same(10), bg);
        let c = rect.center();
        let bw = rect.width() * 0.56;
        let bh = rect.height() * 0.36;
        let body = Rect::from_center_size(Pos2::new(c.x, c.y + rect.height() * 0.06), Vec2::new(bw, bh));
        let tab = Rect::from_min_size(
            Pos2::new(body.min.x, body.min.y - bh * 0.30),
            Vec2::new(bw * 0.44, bh * 0.36),
        );
        painter.rect_filled(tab, CornerRadius::same(2), fg);
        painter.rect_filled(body, CornerRadius::same(3), fg);
        let dot_s = bw * 0.16;
        for (dx, dy) in [(-0.20, -0.14), (0.20, -0.14), (-0.20, 0.18), (0.20, 0.18)] {
            let dr = Rect::from_center_size(
                Pos2::new(body.center().x + bw * dx, body.center().y + bh * dy),
                Vec2::splat(dot_s),
            );
            painter.rect_filled(dr, CornerRadius::same(1), bg);
        }
    }

    fn paint_nav_icon(painter: &egui::Painter, rect: Rect, tab: NavTab, color: Color32) {
        let c = rect.center();
        let s = Stroke::new(1.6, color);
        match tab {
            NavTab::Overview => {
                // Minimal home icon.
                let peak = Pos2::new(c.x, c.y - 6.0);
                let l = Pos2::new(c.x - 6.5, c.y - 0.5);
                let r = Pos2::new(c.x + 6.5, c.y - 0.5);
                painter.line_segment([l, peak], s);
                painter.line_segment([peak, r], s);
                let base = Rect::from_min_max(
                    Pos2::new(c.x - 4.8, c.y - 1.0),
                    Pos2::new(c.x + 4.8, c.y + 6.0),
                );
                painter.rect_stroke(base, CornerRadius::same(1), s, StrokeKind::Inside);
            }
            NavTab::Folders => {
                let body = Rect::from_center_size(Pos2::new(c.x, c.y + 1.0), Vec2::new(13.0, 9.0));
                let tab_r = Rect::from_min_size(Pos2::new(body.min.x, body.min.y - 3.0), Vec2::new(5.5, 3.5));
                painter.rect_stroke(tab_r, CornerRadius::same(1), s, StrokeKind::Inside);
                painter.rect_stroke(body, CornerRadius::same(2), s, StrokeKind::Inside);
            }
            NavTab::Settings => {
                // Three clean slider lines.
                for (dy, knob_x) in [(-4.5, -2.5), (0.0, 3.0), (4.5, -1.0)] {
                    painter.line_segment(
                        [Pos2::new(c.x - 6.5, c.y + dy), Pos2::new(c.x + 6.5, c.y + dy)],
                        Stroke::new(1.4, color),
                    );
                    painter.circle_filled(Pos2::new(c.x + knob_x, c.y + dy), 2.1, color);
                }
            }
        }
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
                Self::bold_font(font_size),
                Color32::WHITE,
            );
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

    fn paint_layout_preview(
        painter: &egui::Painter,
        rect: Rect,
        folder: &Folder,
        icons: &HashMap<PathBuf, Option<egui::TextureId>>,
        slot_bg: Color32,
        empty_bg: Color32,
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
                Self::paint_app_tile(painter, tr, sc, tex, 4, false);
            } else {
                painter.rect_filled(tr, CornerRadius::same(4), empty_bg);
            }
        }
    }

    fn desktop_widgets(&mut self, ctx: &egui::Context, dark: bool) {
        let p = Palette::for_mode(dark);
        let text_primary = p.text_main;
        let slot_bg = if dark {
            Color32::from_rgb(42, 42, 48)
        } else {
            Color32::from_rgb(226, 226, 232)
        };
        let corner_r = self.config.corner_radius.clamp(8, 36);
        let grid_step = snap_grid_preset(self.config.grid_step);

        // Preload real high-res icons once using the root context.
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
                .with_taskbar(false);

            let (rect, dropped, removed_shortcut, wants_drag) =
                ctx.show_viewport_immediate(viewport_id, builder, |widget_ctx, _class| {
                    if force_resize {
                        widget_ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(
                            Vec2::new(target_size[0], target_size[1]),
                        ));
                    }

                    let (outer_rect, dropped, hovering_files) = widget_ctx.input(|input| {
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
                        )
                    });

                    let (fill, stroke) = Self::card_colors(dark, hovering_files);
                    let mut removed = None;
                    let mut begin_drag = false;

                    egui::CentralPanel::default()
                        .frame(Frame::NONE.fill(fill))
                        .show(widget_ctx, |ui| {
                            let full_rect = Self::snap_rect(ui.available_rect_before_wrap());
                            let cr = CornerRadius::same(corner_r);
                            ui.painter().rect_stroke(full_rect, cr, stroke, StrokeKind::Inside);

                            let (cols, rows) = folder.layout.cols_rows();
                            let pad_x = 12.0;
                            let pad_top = 12.0;
                            let label_area_h = 26.0;
                            let gap = 8.0;

                            let avail_w = (full_rect.width() - pad_x * 2.0).max(40.0);
                            let avail_h = (full_rect.height() - pad_top - label_area_h).max(40.0);
                            let tile_w = (avail_w - gap * (cols as f32 - 1.0)) / cols as f32;
                            let tile_h = (avail_h - gap * (rows as f32 - 1.0)) / rows as f32;
                            let tile_side = tile_w.min(tile_h).floor().max(24.0);

                            let grid_w = tile_side * cols as f32 + gap * (cols as f32 - 1.0);
                            let grid_h = tile_side * rows as f32 + gap * (rows as f32 - 1.0);
                            let grid_origin = Pos2::new(
                                (full_rect.center().x - grid_w * 0.5).round(),
                                (full_rect.min.y + pad_top + (avail_h - grid_h) * 0.5).round(),
                            );

                            // Background drag registered BEFORE icons so icons always win clicks.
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
                                        begin_drag = true;
                                    } else if tile_resp.clicked() {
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

                            let max_chars = match folder.layout {
                                FolderLayout::Col4 => 9,
                                FolderLayout::Row4 => 28,
                                FolderLayout::Grid3x2 => 20,
                                FolderLayout::Grid2x2 => 14,
                            };
                            let label_pos = Pos2::new(
                                full_rect.center().x.round(),
                                (full_rect.max.y - 14.0).round(),
                            );
                            let title_text = if hovering_files {
                                "Отпустите…".to_owned()
                            } else {
                                Self::short_label(&folder.name, max_chars)
                            };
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

                    (outer_rect, dropped, removed, begin_drag)
                });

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

        if self.active_drag.is_none() {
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

    fn render_stat_card(ui: &mut egui::Ui, p: &Palette, width: f32, title: &str, value: &str, sub: &str) {
        ui.allocate_ui(Vec2::new(width, 108.0), |ui| {
            Frame::NONE
                .fill(p.card_bg)
                .stroke(Stroke::new(1.0, p.border))
                .corner_radius(CornerRadius::same(14))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(title)
                            .font(Self::regular_font(12.0))
                            .color(p.text_dim),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(value)
                            .font(Self::bold_font(28.0))
                            .color(p.text_main),
                    );
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(sub)
                            .font(Self::regular_font(11.5))
                            .color(p.text_dim),
                    );
                });
        });
    }

    fn render_overview_page(
        &mut self,
        ui: &mut egui::Ui,
        p: &Palette,
        preview_icons: &HashMap<PathBuf, Option<egui::TextureId>>,
    ) {
        ui.label(
            RichText::new("Обзор")
                .font(Self::bold_font(28.0))
                .color(p.text_main),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Управление виджетами папок на рабочем столе")
                .font(Self::regular_font(13.5))
                .color(p.text_dim),
        );
        ui.add_space(18.0);

        // Hero banner (GPU Doctor style, crisp monochrome)
        Frame::NONE
            .fill(p.hero_bg)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(24, 22))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        Frame::NONE
                            .fill(p.card_bg)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(12))
                            .inner_margin(Margin::symmetric(10, 4))
                            .show(ui, |ui| {
                                ui.label(
                                    RichText::new("●  Активно")
                                        .font(Self::regular_font(11.5))
                                        .color(p.text_main),
                                );
                            });
                        ui.add_space(10.0);
                        ui.label(
                            RichText::new("Виджеты на рабочем столе")
                                .font(Self::bold_font(22.0))
                                .color(p.text_main),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            RichText::new(
                                "Перетаскивай .lnk, .exe или папки прямо на виджет. Клик по иконке — запуск в 1 клик.",
                            )
                            .font(Self::regular_font(13.0))
                            .color(p.text_dim),
                        );
                    });

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 8.0;
                            let add_btn = egui::Button::new(
                                RichText::new("Новая папка")
                                    .font(Self::bold_font(13.0))
                                    .color(p.primary_fg),
                            )
                            .fill(p.primary_bg)
                            .corner_radius(CornerRadius::same(10));
                            if ui.add_sized([168.0, 36.0], add_btn).clicked() {
                                self.add_folder(FolderLayout::Grid2x2);
                            }

                            let show_btn = egui::Button::new(
                                RichText::new("Показать поверх")
                                    .font(Self::regular_font(13.0))
                                    .color(p.text_main),
                            )
                            .fill(p.card_bg)
                            .stroke(Stroke::new(1.0, p.border))
                            .corner_radius(CornerRadius::same(10));
                            if ui.add_sized([168.0, 36.0], show_btn).clicked() {
                                self.bring_widgets_front = true;
                            }
                        });
                    });
                });
            });

        ui.add_space(18.0);

        // 4 clean KPI cards
        let total_shortcuts: usize = self.config.folders.iter().map(|f| f.shortcuts.len()).sum();
        let step_val = snap_grid_preset(self.config.grid_step).round() as i32;
        let gap = 12.0_f32;
        let card_w = (ui.available_width() - gap * 3.0) / 4.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            Self::render_stat_card(
                ui,
                p,
                card_w,
                "Папки",
                &self.config.folders.len().to_string(),
                "виджетов",
            );
            Self::render_stat_card(
                ui,
                p,
                card_w,
                "Ярлыки",
                &total_shortcuts.to_string(),
                "внутри папок",
            );
            Self::render_stat_card(
                ui,
                p,
                card_w,
                "Шаг сетки",
                &format!("{step_val}"),
                "фикс. px",
            );
            Self::render_stat_card(
                ui,
                p,
                card_w,
                "Прозрачность",
                &format!("{}%", self.config.transparency_pct),
                if self.config.keep_behind_windows {
                    "позади окон"
                } else {
                    "обычный слой"
                },
            );
        });

        ui.add_space(18.0);

        // Quick preview card
        Frame::NONE
            .fill(p.card_bg)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(20, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Твои папки")
                            .font(Self::bold_font(15.5))
                            .color(p.text_main),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let open_btn = egui::Button::new(
                            RichText::new("Открыть все")
                                .font(Self::regular_font(12.5))
                                .color(p.text_main),
                        )
                        .fill(p.slot_bg)
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(8));
                        if ui.add_sized([108.0, 28.0], open_btn).clicked() {
                            self.tab = NavTab::Folders;
                        }
                    });
                });
                ui.add_space(12.0);
                if self.config.folders.is_empty() {
                    ui.label(
                        RichText::new("Пока нет ни одной папки — нажми «Новая папка» выше.")
                            .font(Self::regular_font(13.0))
                            .color(p.text_dim),
                    );
                } else {
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = Vec2::new(12.0, 12.0);
                        for folder in &self.config.folders {
                            Frame::NONE
                                .fill(p.canvas_bg)
                                .stroke(Stroke::new(1.0, p.border))
                                .corner_radius(CornerRadius::same(12))
                                .inner_margin(Margin::symmetric(12, 10))
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        let (r, _) = ui.allocate_exact_size(
                                            Vec2::new(66.0, 56.0),
                                            Sense::hover(),
                                        );
                                        Self::paint_layout_preview(
                                            ui.painter(),
                                            r,
                                            folder,
                                            preview_icons,
                                            p.slot_bg,
                                            p.card_bg,
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            RichText::new(Self::short_label(&folder.name, 10))
                                                .font(Self::bold_font(12.5))
                                                .color(p.text_main),
                                        );
                                        ui.label(
                                            RichText::new(format!(
                                                "{} · {} ярл.",
                                                folder.layout.short_label(),
                                                folder.shortcuts.len()
                                            ))
                                            .font(Self::regular_font(11.0))
                                            .color(p.text_dim),
                                        );
                                    });
                                });
                        }
                    });
                }
            });
    }

    fn render_folders_page(
        &mut self,
        ui: &mut egui::Ui,
        p: &Palette,
        preview_icons: &HashMap<PathBuf, Option<egui::TextureId>>,
    ) {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Папки")
                    .font(Self::bold_font(28.0))
                    .color(p.text_main),
            );
            ui.add_space(8.0);
            Frame::NONE
                .fill(p.slot_bg)
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(9, 3))
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(self.config.folders.len().to_string())
                            .font(Self::bold_font(12.5))
                            .color(p.text_dim),
                    );
                });
        });
        ui.add_space(2.0);
        ui.label(
            RichText::new("Выбирай форму каждой папки: 2×2 квадрат, 1×4 полоса, 4×1 столбик или 3×2 большая.")
                .font(Self::regular_font(13.0))
                .color(p.text_dim),
        );
        ui.add_space(16.0);

        // Create bar
        Frame::NONE
            .fill(p.card_bg)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(14))
            .inner_margin(Margin::symmetric(16, 12))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let enter = ui
                        .add(
                            egui::TextEdit::singleline(&mut self.new_folder_name)
                                .hint_text("Название новой папки (например, Игры или Учёба)…")
                                .margin(Margin::symmetric(10, 8))
                                .desired_width((ui.available_width() - 160.0).max(160.0)),
                        )
                        .lost_focus()
                        && ui.input(|i| i.key_pressed(egui::Key::Enter));
                    ui.add_space(8.0);
                    let create_btn = egui::Button::new(
                        RichText::new("+ Создать папку")
                            .font(Self::bold_font(13.0))
                            .color(p.primary_fg),
                    )
                    .fill(p.primary_bg)
                    .corner_radius(CornerRadius::same(10));
                    if enter || ui.add_sized([144.0, 34.0], create_btn).clicked() {
                        self.add_folder(FolderLayout::Grid2x2);
                    }
                });
            });

        ui.add_space(16.0);

        let mut remove_id = None;
        let mut commit_rename: Option<(Uuid, String)> = None;
        let mut cancel_rename = false;
        let mut start_rename: Option<(Uuid, String)> = None;
        let mut change_layout: Option<(Uuid, FolderLayout)> = None;

        egui::ScrollArea::vertical().show(ui, |ui| {
            let gap = 14.0_f32;
            let avail = ui.available_width();
            let cols = if avail >= 620.0 { 2 } else { 1 };
            let card_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;

            for row in self.config.folders.chunks(cols) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for folder in row {
                        ui.allocate_ui(Vec2::new(card_w, 152.0), |ui| {
                            Frame::NONE
                                .fill(p.card_bg)
                                .stroke(Stroke::new(1.0, p.border))
                                .corner_radius(CornerRadius::same(16))
                                .inner_margin(Margin::same(16))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let (thumb_rect, _) = ui.allocate_exact_size(
                                            Vec2::new(72.0, 72.0),
                                            Sense::hover(),
                                        );
                                        Self::paint_layout_preview(
                                            ui.painter(),
                                            thumb_rect,
                                            folder,
                                            preview_icons,
                                            p.slot_bg,
                                            p.card_bg,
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
                                                let enter = resp.lost_focus()
                                                    && ui.input(|i| {
                                                        i.key_pressed(egui::Key::Enter)
                                                    });
                                                ui.add_space(4.0);
                                                ui.horizontal(|ui| {
                                                    if ui.small_button("ОК").clicked() || enter {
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
                                                        .font(Self::bold_font(16.0))
                                                        .color(p.text_main),
                                                );
                                                ui.add_space(2.0);
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{} · {} ярл. · {}, {}",
                                                        folder.layout.label(),
                                                        folder.shortcuts.len(),
                                                        folder.x.round() as i32,
                                                        folder.y.round() as i32,
                                                    ))
                                                    .font(Self::regular_font(12.0))
                                                    .color(p.text_dim),
                                                );
                                                ui.add_space(8.0);
                                                ui.horizontal(|ui| {
                                                    ui.spacing_mut().item_spacing.x = 6.0;
                                                    if ui.small_button("Переименовать").clicked() {
                                                        start_rename = Some((
                                                            folder.id,
                                                            folder.name.clone(),
                                                        ));
                                                    }
                                                    if ui.small_button("Удалить").clicked() {
                                                        remove_id = Some(folder.id);
                                                    }
                                                });
                                            }
                                        });
                                    });

                                    ui.add_space(10.0);
                                    // Layout switcher pills (2x2, 1x4, 4x1, 3x2)
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new("Тип:")
                                                .font(Self::regular_font(11.5))
                                                .color(p.text_dim),
                                        );
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        for &layout in FolderLayout::ALL {
                                            let active = folder.layout == layout;
                                            let btn = egui::Button::new(
                                                RichText::new(layout.short_label())
                                                    .font(Self::regular_font(11.5))
                                                    .color(if active {
                                                        p.primary_fg
                                                    } else {
                                                        p.text_main
                                                    }),
                                            )
                                            .fill(if active { p.primary_bg } else { p.slot_bg })
                                            .stroke(Stroke::NONE)
                                            .corner_radius(CornerRadius::same(6));
                                            if ui.add_sized([42.0, 24.0], btn).clicked()
                                                && !active
                                            {
                                                change_layout = Some((folder.id, layout));
                                            }
                                        }
                                    });
                                });
                        });
                    }
                });
                ui.add_space(gap);
            }
        });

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
            let _ = self.persist();
        }
    }

    fn render_settings_page(&mut self, ui: &mut egui::Ui, p: &Palette) {
        ui.label(
            RichText::new("Настройки")
                .font(Self::bold_font(28.0))
                .color(p.text_main),
        );
        ui.add_space(2.0);
        ui.label(
            RichText::new("Точная сетка, прозрачность и поведение виджетов на рабочем столе")
                .font(Self::regular_font(13.0))
                .color(p.text_dim),
        );
        ui.add_space(18.0);

        // Fixed grid preset card
        Frame::NONE
            .fill(p.card_bg)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(22, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let cur = snap_grid_preset(self.config.grid_step);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Шаг сетки")
                            .font(Self::bold_font(15.5))
                            .color(p.text_main),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} px", cur.round() as i32))
                                .font(Self::bold_font(13.5))
                                .color(p.text_main),
                        );
                    });
                });
                ui.add_space(4.0);
                ui.label(
                    RichText::new(
                        "Только фиксированные значения (нельзя случайно поставить 127 или 126). Меньше — плавнее, больше — крупнее шаг.",
                    )
                    .font(Self::regular_font(12.5))
                    .color(p.text_dim),
                );
                ui.add_space(12.0);

                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(8.0, 8.0);
                    for &preset in GRID_PRESETS {
                        let active = (cur - preset).abs() < 0.1;
                        let btn = egui::Button::new(
                            RichText::new(format!("{} px", preset.round() as i32))
                                .font(if active {
                                    Self::bold_font(13.0)
                                } else {
                                    Self::regular_font(13.0)
                                })
                                .color(if active { p.primary_fg } else { p.text_main }),
                        )
                        .fill(if active { p.primary_bg } else { p.slot_bg })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(9));
                        if ui.add_sized([68.0, 34.0], btn).clicked() && !active {
                            self.config.grid_step = preset;
                            let _ = self.persist();
                        }
                    }
                });
            });

        ui.add_space(14.0);

        // Appearance card
        Frame::NONE
            .fill(p.card_bg)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(22, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Внешний вид виджетов")
                        .font(Self::bold_font(15.5))
                        .color(p.text_main),
                );
                ui.add_space(12.0);

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Прозрачность")
                            .font(Self::regular_font(13.5))
                            .color(p.text_main),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}%", self.config.transparency_pct))
                                .font(Self::regular_font(13.0))
                                .color(p.text_dim),
                        );
                    });
                });
                let mut transparency = self.config.transparency_pct;
                ui.add(egui::Slider::new(&mut transparency, 0..=100).show_value(false));
                if transparency != self.config.transparency_pct {
                    self.config.transparency_pct = transparency;
                    self.geometry_dirty = true;
                }

                ui.add_space(12.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("Скругление углов")
                            .font(Self::regular_font(13.5))
                            .color(p.text_main),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{} px", self.config.corner_radius))
                                .font(Self::regular_font(13.0))
                                .color(p.text_dim),
                        );
                    });
                });
                let mut radius = self.config.corner_radius;
                ui.add(egui::Slider::new(&mut radius, 8..=36).show_value(false));
                if radius != self.config.corner_radius {
                    self.config.corner_radius = radius;
                    self.geometry_dirty = true;
                }
            });

        ui.add_space(14.0);

        // Behavior card
        Frame::NONE
            .fill(p.card_bg)
            .stroke(Stroke::new(1.0, p.border))
            .corner_radius(CornerRadius::same(16))
            .inner_margin(Margin::symmetric(22, 18))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("Поведение")
                        .font(Self::bold_font(15.5))
                        .color(p.text_main),
                );
                ui.add_space(10.0);
                if ui
                    .checkbox(
                        &mut self.config.keep_behind_windows,
                        RichText::new("Держать позади окон")
                            .font(Self::regular_font(13.5))
                            .color(p.text_main),
                    )
                    .changed()
                {
                    let _ = self.persist();
                }
                ui.label(
                    RichText::new(
                        "Если включено — папки лежат под браузером, играми и другими окнами, чтобы не мешать. Выключено — ведут себя как обычные окна.",
                    )
                    .font(Self::regular_font(12.0))
                    .color(p.text_dim),
                );
            });
    }
}

impl eframe::App for DeskFoldersApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let dark = self.sync_theme(ctx);
        let p = Palette::for_mode(dark);

        // Preload real icons for live previews in Overview and Folders pages.
        let mut preview_icons: HashMap<PathBuf, Option<egui::TextureId>> = HashMap::new();
        for folder in &self.config.folders {
            for shortcut in folder.shortcuts.iter().take(folder.layout.capacity()) {
                if !preview_icons.contains_key(&shortcut.path) {
                    let tex = Self::get_or_load_icon(&mut self.icon_cache, ctx, &shortcut.path);
                    preview_icons.insert(shortcut.path.clone(), tex);
                }
            }
        }

        // Left navigation sidebar (GPU Doctor 2.1 layout, crisp monochrome)
        egui::SidePanel::left("sidebar")
            .resizable(false)
            .exact_width(232.0)
            .frame(
                Frame::NONE
                    .fill(p.sidebar_bg)
                    .inner_margin(Margin::symmetric(16, 20))
                    .stroke(Stroke::new(1.0, p.border)),
            )
            .show(ctx, |ui| {
                // App logo + brand
                ui.horizontal(|ui| {
                    let (logo_rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
                    Self::paint_app_logo(ui.painter(), logo_rect, dark);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("DeskFolders")
                                .font(Self::bold_font(16.5))
                                .color(p.text_main),
                        );
                        ui.label(
                            RichText::new(format!("версия {}", option_env!("APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))))
                                .font(Self::regular_font(11.5))
                                .color(p.text_dim),
                        );
                    });
                });

                ui.add_space(22.0);

                // Navigation buttons with crisp vector icons
                for (tab, label) in [
                    (NavTab::Overview, "Обзор"),
                    (NavTab::Folders, "Папки"),
                    (NavTab::Settings, "Настройки"),
                ] {
                    let selected = self.tab == tab;
                    let (row_rect, resp) =
                        ui.allocate_exact_size(Vec2::new(ui.available_width(), 38.0), Sense::click());
                    if selected {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::same(10),
                            p.nav_active_bg,
                        );
                        let bar = Rect::from_min_size(
                            Pos2::new(row_rect.min.x, row_rect.min.y + 9.0),
                            Vec2::new(3.0, 20.0),
                        );
                        ui.painter()
                            .rect_filled(bar, CornerRadius::same(2), p.primary_bg);
                    } else if resp.hovered() {
                        ui.painter().rect_filled(
                            row_rect,
                            CornerRadius::same(10),
                            Color32::from_rgba_unmultiplied(128, 128, 138, 22),
                        );
                    }

                    let color = if selected { p.text_main } else { p.text_dim };
                    let icon_rect = Rect::from_center_size(
                        Pos2::new(row_rect.min.x + 22.0, row_rect.center().y),
                        Vec2::splat(16.0),
                    );
                    Self::paint_nav_icon(ui.painter(), icon_rect, tab, color);
                    ui.painter().text(
                        Pos2::new(row_rect.min.x + 40.0, row_rect.center().y),
                        Align2::LEFT_CENTER,
                        label,
                        if selected {
                            Self::bold_font(13.5)
                        } else {
                            Self::regular_font(13.5)
                        },
                        color,
                    );
                    if resp.clicked() {
                        self.tab = tab;
                    }
                    ui.add_space(4.0);
                }

                // Bottom info & Theme switcher
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    let mut theme = self.config.theme;
                    Frame::NONE
                        .fill(p.slot_bg)
                        .corner_radius(CornerRadius::same(10))
                        .inner_margin(Margin::same(3))
                        .show(ui, |ui| {
                            let seg_w = (ui.available_width() - 4.0) / 3.0;
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 2.0;
                                for (mode, label) in [
                                    (ThemeMode::Dark, "Тёмн."),
                                    (ThemeMode::Light, "Светл."),
                                    (ThemeMode::System, "Авто"),
                                ] {
                                    let selected = theme == mode;
                                    let btn = egui::Button::new(
                                        RichText::new(label)
                                            .font(Self::regular_font(11.5))
                                            .color(if selected { p.text_main } else { p.text_dim }),
                                    )
                                    .fill(if selected { p.card_bg } else { Color32::TRANSPARENT })
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(7));
                                    if ui.add_sized([seg_w, 26.0], btn).clicked() {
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

                    ui.add_space(8.0);
                    ui.label(
                        RichText::new("Тема")
                            .font(Self::regular_font(11.5))
                            .color(p.text_dim),
                    );
                    ui.add_space(10.0);
                    let total_sc: usize = self.config.folders.iter().map(|f| f.shortcuts.len()).sum();
                    ui.label(
                        RichText::new(&self.status)
                            .font(Self::regular_font(11.0))
                            .color(p.text_dim),
                    );
                    ui.label(
                        RichText::new(format!(
                            "{} папок · {} ярлыков\nсетка {} px",
                            self.config.folders.len(),
                            total_sc,
                            snap_grid_preset(self.config.grid_step).round() as i32
                        ))
                        .font(Self::regular_font(11.5))
                        .color(p.text_dim),
                    );
                });
            });

        // Main content area
        egui::CentralPanel::default()
            .frame(Frame::NONE.fill(p.canvas_bg).inner_margin(Margin::symmetric(28, 24)))
            .show(ctx, |ui| match self.tab {
                NavTab::Overview => {
                    egui::ScrollArea::vertical().id_salt("overview_scroll").show(ui, |ui| {
                        self.render_overview_page(ui, &p, &preview_icons);
                    });
                }
                NavTab::Folders => self.render_folders_page(ui, &p, &preview_icons),
                NavTab::Settings => {
                    egui::ScrollArea::vertical().id_salt("settings_scroll").show(ui, |ui| {
                        self.render_settings_page(ui, &p);
                    });
                }
            });

        self.desktop_widgets(ctx, dark);
    }
}
