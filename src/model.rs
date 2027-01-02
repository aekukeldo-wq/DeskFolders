use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{fs, io::Read, path::PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
    System,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum FolderLayout {
    #[default]
    Grid2x2,
    Row4,
    Col4,
    Grid3x2,
}

impl FolderLayout {
    pub const ALL: &'static [FolderLayout] = &[
        FolderLayout::Grid2x2,
        FolderLayout::Row4,
        FolderLayout::Col4,
        FolderLayout::Grid3x2,
    ];

    pub fn size(self) -> [f32; 2] {
        match self {
            FolderLayout::Grid2x2 => [140.0, 166.0],
            FolderLayout::Row4 => [252.0, 96.0],
            FolderLayout::Col4 => [86.0, 276.0],
            FolderLayout::Grid3x2 => [200.0, 166.0],
        }
    }

    pub fn cols_rows(self) -> (usize, usize) {
        match self {
            FolderLayout::Grid2x2 => (2, 2),
            FolderLayout::Row4 => (4, 1),
            FolderLayout::Col4 => (1, 4),
            FolderLayout::Grid3x2 => (3, 2),
        }
    }

    pub fn capacity(self) -> usize {
        let (c, r) = self.cols_rows();
        c * r
    }

    pub fn short_label(self) -> &'static str {
        match self {
            FolderLayout::Grid2x2 => "2×2",
            FolderLayout::Row4 => "1×4",
            FolderLayout::Col4 => "4×1",
            FolderLayout::Grid3x2 => "3×2",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            FolderLayout::Grid2x2 => "2×2 Квадрат",
            FolderLayout::Row4 => "1×4 Полоса",
            FolderLayout::Col4 => "4×1 Столбик",
            FolderLayout::Grid3x2 => "3×2 Большая",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Shortcut {
    pub name: String,
    pub path: PathBuf,
    #[serde(default)]
    pub is_dir: bool,
}

impl Shortcut {
    pub fn from_path(path: PathBuf) -> Option<Self> {
        if !path.exists() {
            return None;
        }
        let is_dir = path.is_dir();
        let raw_name = if is_dir {
            path.file_name()
        } else {
            path.file_stem().or_else(|| path.file_name())
        }?;
        let name = raw_name.to_string_lossy().trim().to_owned();
        if name.is_empty() {
            return None;
        }
        Some(Self { name, path, is_dir })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Folder {
    pub id: Uuid,
    pub name: String,
    pub x: f32,
    pub y: f32,
    #[serde(default = "default_folder_width")]
    pub width: f32,
    #[serde(default = "default_folder_height")]
    pub height: f32,
    #[serde(default)]
    pub expanded: bool,
    #[serde(default)]
    pub layout: FolderLayout,
    pub columns: u8,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
}

pub const COMPACT_WIDTH: f32 = 140.0;
pub const DEFAULT_EXPANDED_WIDTH: f32 = 430.0;
pub const DEFAULT_EXPANDED_HEIGHT: f32 = 200.0;
pub const DEFAULT_FOLDER_WIDTH: f32 = DEFAULT_EXPANDED_WIDTH;
pub const DEFAULT_FOLDER_HEIGHT: f32 = DEFAULT_EXPANDED_HEIGHT;
pub const GRID_PRESETS: &[f32] = &[4.0, 8.0, 16.0, 24.0, 32.0, 48.0, 64.0, 96.0, 128.0];
pub const MIN_GRID_STEP: f32 = 4.0;
pub const MAX_GRID_STEP: f32 = 128.0;
/// 0 = полностью непрозрачная, 100 = максимально прозрачная.
pub const DEFAULT_TRANSPARENCY_PCT: u8 = 18;
pub const DEFAULT_CORNER_RADIUS: u8 = 24;

fn default_folder_width() -> f32 {
    DEFAULT_EXPANDED_WIDTH
}

fn default_folder_height() -> f32 {
    DEFAULT_EXPANDED_HEIGHT
}

fn default_transparency_pct() -> u8 {
    DEFAULT_TRANSPARENCY_PCT
}

fn default_corner_radius() -> u8 {
    DEFAULT_CORNER_RADIUS
}

fn default_app_label_size() -> f32 {
    10.5
}

impl Folder {
    pub fn new(name: impl Into<String>, x: f32, y: f32) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            x,
            y,
            width: default_folder_width(),
            height: default_folder_height(),
            expanded: false,
            layout: FolderLayout::default(),
            columns: 2,
            items: Vec::new(),
            shortcuts: Vec::new(),
        }
    }

    pub fn add_shortcut(&mut self, path: PathBuf) -> bool {
        let Some(shortcut) = Shortcut::from_path(path) else {
            return false;
        };
        if self.shortcuts.iter().any(|existing| existing.path == shortcut.path) {
            return false;
        }
        self.shortcuts.push(shortcut);
        true
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: ThemeMode,
    pub grid_step: f32,
    #[serde(default)]
    pub keep_behind_windows: bool,
    /// Transparency percentage: 0 = fully opaque, 100 = maximally transparent.
    #[serde(default = "default_transparency_pct")]
    pub transparency_pct: u8,
    #[serde(default = "default_corner_radius")]
    pub corner_radius: u8,
    #[serde(default)]
    pub liquid_glass: bool,
    #[serde(default)]
    pub show_app_labels: bool,
    #[serde(default = "default_app_label_size")]
    pub app_label_size: f32,
    pub folders: Vec<Folder>,
}

impl AppConfig {
    /// Converts 0..=100 transparency % to Win32 window alpha (255 = opaque, 45 = most transparent).
    pub fn window_alpha(&self) -> u8 {
        let t = self.transparency_pct.clamp(0, 100) as f32 / 100.0;
        (255.0 - t * 210.0).round().clamp(45.0, 255.0) as u8
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Dark,
            grid_step: 24.0,
            keep_behind_windows: false,
            transparency_pct: DEFAULT_TRANSPARENCY_PCT,
            corner_radius: DEFAULT_CORNER_RADIUS,
            liquid_glass: false,
            show_app_labels: false,
            app_label_size: 10.5,
            folders: vec![
                Folder::new("Игры", 48.0, 48.0),
                Folder::new("Монтаж", 216.0, 48.0),
                Folder::new("Общение", 384.0, 48.0),
            ],
        }
    }
}

/// Snaps any arbitrary step to the nearest fixed grid preset (no 127/126 values).
pub fn snap_grid_preset(step: f32) -> f32 {
    if !step.is_finite() {
        return 24.0;
    }
    *GRID_PRESETS
        .iter()
        .min_by(|a, b| {
            (**a - step)
                .abs()
                .partial_cmp(&(**b - step).abs())
                .unwrap_or(std::cmp::Ordering::Equal)
        })
        .unwrap_or(&24.0)
}

pub fn snap_to_grid(value: f32, step: f32) -> f32 {
    let s = snap_grid_preset(step).clamp(MIN_GRID_STEP, MAX_GRID_STEP);
    (value / s).round() * s
}

fn config_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "DeskFolders", "DeskFolders")
        .map(|p| p.config_dir().join("settings.json"))
}

const MAX_CONFIG_BYTES: u64 = 5 * 1024 * 1024;
const MAX_FOLDERS: usize = 64;
const MAX_SHORTCUTS_PER_FOLDER: usize = 64;

fn read_bounded_string(path: &std::path::Path) -> Result<String, std::io::Error> {
    let file = fs::File::open(path)?;
    let len = file.metadata()?.len();
    if len > MAX_CONFIG_BYTES {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidData,
            format!(
                "Файл настроек превышает лимит {} МБ",
                MAX_CONFIG_BYTES / (1024 * 1024)
            ),
        ));
    }
    let mut contents = String::with_capacity(len.min(MAX_CONFIG_BYTES) as usize);
    file.take(MAX_CONFIG_BYTES).read_to_string(&mut contents)?;
    Ok(contents)
}

fn normalize_config(mut config: AppConfig) -> AppConfig {
    if config.folders.len() > MAX_FOLDERS {
        config.folders.truncate(MAX_FOLDERS);
    }
    config.grid_step = snap_grid_preset(config.grid_step);
    config.transparency_pct = config.transparency_pct.clamp(0, 100);
    config.corner_radius = config.corner_radius.clamp(8, 36);
    if !config.app_label_size.is_finite() {
        config.app_label_size = 10.5;
    }
    config.app_label_size = config.app_label_size.clamp(8.0, 16.0);
    for folder in &mut config.folders {
        if folder.shortcuts.len() > MAX_SHORTCUTS_PER_FOLDER {
            folder.shortcuts.truncate(MAX_SHORTCUTS_PER_FOLDER);
        }
        if !folder.x.is_finite() || folder.x < -10_000.0 || folder.x > 100_000.0 {
            folder.x = 48.0;
        }
        if !folder.y.is_finite() || folder.y < -10_000.0 || folder.y > 100_000.0 {
            folder.y = 48.0;
        }
        if !folder.width.is_finite() || folder.width < 260.0 {
            folder.width = DEFAULT_EXPANDED_WIDTH;
        }
        if !folder.height.is_finite() || folder.height < 140.0 {
            folder.height = DEFAULT_EXPANDED_HEIGHT;
        }
    }
    config
}

pub fn load_config() -> Result<AppConfig, String> {
    let Some(path) = config_path() else {
        return Err("Не удалось определить каталог настроек".into());
    };
    let backup = path.with_extension("json.bak");
    let loaded = match read_bounded_string(&path) {
        Ok(contents) => match serde_json::from_str(&contents) {
            Ok(config) => config,
            Err(primary_error) => {
                let backup_contents = read_bounded_string(&backup)
                    .map_err(|_| format!("{} ({})", primary_error, path.display()))?;
                serde_json::from_str(&backup_contents).map_err(|backup_error| {
                    format!("Основной файл: {primary_error}; резервный файл: {backup_error}")
                })?
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if backup.exists() {
                let contents = read_bounded_string(&backup)
                    .map_err(|e| format!("{} ({})", e, backup.display()))?;
                serde_json::from_str(&contents)
                    .map_err(|e| format!("{} ({})", e, backup.display()))?
            } else {
                AppConfig::default()
            }
        }
        Err(error) => return Err(format!("{} ({})", error, path.display())),
    };
    Ok(normalize_config(loaded))
}

pub fn save_config(config: &AppConfig) -> Result<(), String> {
    let path = config_path().ok_or_else(|| "Не удалось определить каталог настроек".to_owned())?;
    let parent = path.parent().ok_or_else(|| "Некорректный путь настроек".to_owned())?;
    fs::create_dir_all(parent).map_err(|e| format!("{} ({})", e, parent.display()))?;
    let json = serde_json::to_vec_pretty(config).map_err(|e| e.to_string())?;
    let temp_path = path.with_extension("json.tmp");
    let backup_path = path.with_extension("json.bak");
    fs::write(&temp_path, json).map_err(|e| format!("{} ({})", e, temp_path.display()))?;

    let had_previous = path.exists();
    if had_previous {
        if backup_path.exists() {
            fs::remove_file(&backup_path)
                .map_err(|e| format!("{} ({})", e, backup_path.display()))?;
        }
        fs::rename(&path, &backup_path).map_err(|e| format!("{} ({})", e, path.display()))?;
    }
    if let Err(error) = fs::rename(&temp_path, &path) {
        if had_previous {
            let _ = fs::rename(&backup_path, &path);
        }
        let _ = fs::remove_file(&temp_path);
        return Err(format!("{} ({})", error, path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn legacy_folder_settings_load_without_shortcuts() {
        let id = Uuid::new_v4();
        let json = format!(
            r#"{{"id":"{id}","name":"Legacy","x":12.0,"y":24.0,"columns":2,"items":[]}}"#
        );
        let folder: Folder = serde_json::from_str(&json).expect("legacy folder should load");
        assert_eq!(folder.width, DEFAULT_FOLDER_WIDTH);
        assert_eq!(folder.height, DEFAULT_FOLDER_HEIGHT);
        assert_eq!(folder.layout, FolderLayout::Grid2x2);
        assert!(!folder.expanded);
        assert!(folder.shortcuts.is_empty());
    }

    #[test]
    fn shortcuts_round_trip_with_unicode_paths() {
        let mut folder = Folder::new("Тест", 10.0, 20.0);
        folder.shortcuts.push(Shortcut {
            name: "Редактор".into(),
            path: Path::new("C:/Программы/Редактор.exe").to_path_buf(),
            is_dir: false,
        });
        let json = serde_json::to_string(&folder).unwrap();
        let restored: Folder = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.shortcuts, folder.shortcuts);
    }

    #[test]
    fn default_folders_do_not_overlap() {
        let config = AppConfig::default();
        for pair in config.folders.windows(2) {
            let left = &pair[0];
            let right = &pair[1];
            assert!(
                left.x + COMPACT_WIDTH <= right.x,
                "folders '{}' and '{}' overlap",
                left.name,
                right.name
            );
        }
    }

    #[test]
    fn transparency_pct_maps_correctly() {
        let mut c = AppConfig::default();
        c.transparency_pct = 0;
        assert_eq!(c.window_alpha(), 255);
        c.transparency_pct = 100;
        assert_eq!(c.window_alpha(), 45);
    }

    #[test]
    fn snap_to_grid_rounds_to_nearest_step() {
        assert_eq!(snap_to_grid(53.0, 24.0), 48.0);
        assert_eq!(snap_to_grid(65.0, 24.0), 72.0);
    }

    #[test]
    fn grid_preset_snaps_arbitrary_values() {
        assert_eq!(snap_grid_preset(127.0), 128.0);
        assert_eq!(snap_grid_preset(100.0), 96.0);
        assert_eq!(snap_grid_preset(3.0), 4.0);
        assert_eq!(snap_grid_preset(25.0), 24.0);
    }

    #[test]
    fn folder_layout_capacities_match() {
        assert_eq!(FolderLayout::Grid2x2.capacity(), 4);
        assert_eq!(FolderLayout::Row4.capacity(), 4);
        assert_eq!(FolderLayout::Col4.capacity(), 4);
        assert_eq!(FolderLayout::Grid3x2.capacity(), 6);
    }

    #[test]
    fn shortcut_from_directory_preserves_dots_in_name() {
        let dir = std::env::temp_dir().join(format!("deskfolders.test.{}", Uuid::new_v4()));
        fs::create_dir_all(&dir).expect("temp dir should be created");
        let shortcut = Shortcut::from_path(dir.clone()).expect("dir shortcut should be created");
        assert!(shortcut.name.contains('.'));
        assert!(shortcut.is_dir);
        let _ = fs::remove_dir_all(&dir);
    }
}
