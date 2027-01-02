#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
#[cfg(target_os = "windows")]
mod desktop_layer;
mod model;

use app::DeskFoldersApp;
use std::sync::Arc;

/// Loads the exact frosted white glass DeskFolders icon (no procedural redraw).
fn load_app_icon() -> egui::IconData {
    const SIZE: u32 = 64;
    let rgba = include_bytes!("../assets/app_icon_64.rgba").to_vec();
    egui::IconData {
        rgba,
        width: SIZE,
        height: SIZE,
    }
}

fn main() -> eframe::Result<()> {
    #[cfg(target_os = "windows")]
    desktop_layer::enable_per_monitor_dpi();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 740.0])
            .with_min_inner_size([840.0, 580.0])
            .with_title("DeskFolders")
            .with_icon(Arc::new(load_app_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "DeskFolders",
        options,
        Box::new(|cc| Ok(Box::new(DeskFoldersApp::new(cc)))),
    )
}
