#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
mod model;

use app::DeskFoldersApp;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([820.0, 600.0])
            .with_title("DeskFolders"),
        ..Default::default()
    };

    eframe::run_native(
        "DeskFolders",
        options,
        Box::new(|cc| Ok(Box::new(DeskFoldersApp::new(cc)))),
    )
}
