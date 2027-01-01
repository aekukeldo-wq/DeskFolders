use directories::ProjectDirs;
use serde::{Deserialize, Serialize};
use std::{fs, path::PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
    System,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Shortcut {
    pub name: String,
    pub path: PathBuf,
}

impl Shortcut {
    pub fn from_path(path: PathBuf) -> Option<Self> {
        if !path.is_file() { return None; }
        let name = path.file_stem()?.to_string_lossy().trim().to_owned();
        if name.is_empty() { return None; }
        Some(Self { name, path })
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
    pub columns: u8,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
}

fn default_folder_width() -> f32 { 220.0 }
fn default_folder_height() -> f32 { 150.0 }

impl Folder {
    pub fn new(name: impl Into<String>, x: f32, y: f32) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            x,
            y,
            width: default_folder_width(),
            height: default_folder_height(),
            columns: 2,
            items: Vec::new(),
            shortcuts: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppConfig {
    pub theme: ThemeMode,
    pub grid_step: f32,
    pub folders: Vec<Folder>,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            theme: ThemeMode::System,
            grid_step: 16.0,
            folders: vec![
                Folder::new("Игры", 48.0, 48.0),
                Folder::new("Творчество", 240.0, 48.0),
                Folder::new("Инструменты", 432.0, 48.0),
            ],
        }
    }
}

fn config_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "DeskFolders", "DeskFolders").map(|p| p.config_dir().join("settings.json"))
}

pub fn load_config() -> Result<AppConfig, String> {
    let Some(path) = config_path() else {
        return Err("Не удалось определить каталог настроек".into());
    };
    let backup = path.with_extension("json.bak");
    match fs::read_to_string(&path) {
        Ok(contents) => match serde_json::from_str(&contents) {
            Ok(config) => Ok(config),
            Err(primary_error) => {
                let backup_contents = fs::read_to_string(&backup)
                    .map_err(|_| format!("{} ({})", primary_error, path.display()))?;
                serde_json::from_str(&backup_contents)
                    .map_err(|backup_error| format!("Основной файл: {primary_error}; резервный файл: {backup_error}"))
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if backup.exists() {
                let contents = fs::read_to_string(&backup).map_err(|e| format!("{} ({})", e, backup.display()))?;
                serde_json::from_str(&contents).map_err(|e| format!("{} ({})", e, backup.display()))
            } else {
                Ok(AppConfig::default())
            }
        }
        Err(error) => Err(format!("{} ({})", error, path.display())),
    }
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
            fs::remove_file(&backup_path).map_err(|e| format!("{} ({})", e, backup_path.display()))?;
        }
        fs::rename(&path, &backup_path).map_err(|e| format!("{} ({})", e, path.display()))?;
    }
    if let Err(error) = fs::rename(&temp_path, &path) {
        if had_previous { let _ = fs::rename(&backup_path, &path); }
        let _ = fs::remove_file(&temp_path);
        return Err(format!("{} ({})", error, path.display()));
    }
    // Keep the previous valid configuration as a recovery copy.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn legacy_folder_settings_load_without_shortcuts() {
        let id = Uuid::new_v4();
        let json = format!(r#"{{"id":"{id}","name":"Legacy","x":12.0,"y":24.0,"columns":2,"items":[]}}"#);
        let folder: Folder = serde_json::from_str(&json).expect("legacy folder should load");
        assert_eq!(folder.width, 220.0);
        assert_eq!(folder.height, 150.0);
        assert!(folder.shortcuts.is_empty());
    }

    #[test]
    fn shortcuts_round_trip_with_unicode_paths() {
        let mut folder = Folder::new("Тест", 10.0, 20.0);
        folder.shortcuts.push(Shortcut { name: "Редактор".into(), path: Path::new("C:/Программы/Редактор.exe").to_path_buf() });
        let json = serde_json::to_string(&folder).unwrap();
        let restored: Folder = serde_json::from_str(&json).unwrap();
        assert_eq!(restored.shortcuts, folder.shortcuts);
    }
}
