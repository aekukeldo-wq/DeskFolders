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
    pub columns: u8,
    pub items: Vec<String>,
}

impl Folder {
    pub fn new(name: impl Into<String>, x: f32, y: f32) -> Self {
        Self {
            id: Uuid::new_v4(),
            name: name.into(),
            x,
            y,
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
                Folder { name: "Games".into(), items: vec!["Counter-Strike 2".into(), "Minecraft".into()], ..Folder::new("Games", 48.0, 48.0) },
                Folder { name: "Creative".into(), items: vec!["Blender".into(), "Krita".into()], ..Folder::new("Creative", 240.0, 48.0) },
                Folder { name: "Tools".into(), items: vec!["Settings".into(), "Terminal".into()], ..Folder::new("Tools", 432.0, 48.0) },
            ],
        }
    }
}

fn config_path() -> Option<PathBuf> {
    ProjectDirs::from("com", "DeskFolders", "DeskFolders").map(|p| p.config_dir().join("settings.json"))
}

pub fn load_config() -> AppConfig {
    config_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_config(config: &AppConfig) {
    if let Some(path) = config_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(config) {
            let _ = fs::write(path, json);
        }
    }
}
