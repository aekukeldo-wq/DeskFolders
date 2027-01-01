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
    pub items: Vec<String>,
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
                Folder { name: "Игры".into(), items: vec!["Counter-Strike 2".into(), "Minecraft".into()], ..Folder::new("Games", 48.0, 48.0) },
                Folder { name: "Творчество".into(), items: vec!["Blender".into(), "Krita".into()], ..Folder::new("Creative", 240.0, 48.0) },
                Folder { name: "Инструменты".into(), items: vec!["Settings".into(), "Terminal".into()], ..Folder::new("Tools", 432.0, 48.0) },
            ],
        }
    }
}

fn config_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "DeskFolders", "DeskFolders").map(|p| p.config_dir().join("settings.json"))
}

pub fn load_config() -> Result<AppConfig, String> {
    let Some(path) = config_path() else {
        return Err("could not determine the configuration directory".into());
    };

    match fs::read_to_string(&path) {
        Ok(contents) => serde_json::from_str(&contents)
            .map_err(|error| format!("{} ({})", error, path.display())),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(AppConfig::default()),
        Err(error) => Err(format!("{} ({})", error, path.display())),
    }
}

pub fn save_config(config: &AppConfig) -> Result<(), String> {
    let path = config_path().ok_or_else(|| "could not determine the configuration directory".to_owned())?;
    let parent = path.parent().ok_or_else(|| "invalid configuration path".to_owned())?;
    fs::create_dir_all(parent).map_err(|error| format!("{} ({})", error, parent.display()))?;

    let json = serde_json::to_vec_pretty(config).map_err(|error| error.to_string())?;
    let temp_path = path.with_extension("json.tmp");
    fs::write(&temp_path, json).map_err(|error| format!("{} ({})", error, temp_path.display()))?;

    // Windows rename cannot replace an existing destination. Keep a recoverable backup
    // until the new settings file has been moved into place.
    let backup_path = path.with_extension("json.bak");
    let had_previous = path.exists();
    if had_previous {
        if backup_path.exists() {
            fs::remove_file(&backup_path).map_err(|error| format!("{} ({})", error, backup_path.display()))?;
        }
        fs::rename(&path, &backup_path).map_err(|error| format!("{} ({})", error, path.display()))?;
    }

    if let Err(error) = fs::rename(&temp_path, &path) {
        if had_previous {
            let _ = fs::rename(&backup_path, &path);
        }
        let _ = fs::remove_file(&temp_path);
        return Err(format!("{} ({})", error, path.display()));
    }

    if had_previous {
        let _ = fs::remove_file(backup_path);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn legacy_folder_settings_get_default_dimensions() {
        let id = Uuid::new_v4();
        let json = format!(
            r#"{{"id":"{id}","name":"Legacy","x":12.0,"y":24.0,"columns":2,"items":[]}}"#
        );
        let folder: Folder = serde_json::from_str(&json).expect("legacy settings should load");
        assert_eq!(folder.width, 220.0);
        assert_eq!(folder.height, 150.0);
    }

    #[test]
    fn folder_dimensions_round_trip() {
        let mut folder = Folder::new("Test", 10.0, 20.0);
        folder.width = 360.0;
        folder.height = 240.0;
        let json = serde_json::to_string(&folder).expect("folder should serialize");
        let restored: Folder = serde_json::from_str(&json).expect("folder should deserialize");
        assert_eq!(restored.width, 360.0);
        assert_eq!(restored.height, 240.0);
        assert_eq!(restored.x, 10.0);
        assert_eq!(restored.y, 20.0);
    }
}
