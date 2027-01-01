#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod app;
#[cfg(target_os = "windows")]
mod desktop_layer;
mod model;

use app::DeskFoldersApp;
use std::sync::Arc;

/// Generates a crisp anti-aliased 64x64 monochrome squircle app icon with a layered folder glyph.
fn build_app_icon() -> egui::IconData {
    const SIZE: usize = 64;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];

    let sdf_rounded_rect = |px: f32, py: f32, cx: f32, cy: f32, hw: f32, hh: f32, r: f32| -> f32 {
        let qx = (px - cx).abs() - hw + r;
        let qy = (py - cy).abs() - hh + r;
        let out_x = qx.max(0.0);
        let out_y = qy.max(0.0);
        (out_x * out_x + out_y * out_y).sqrt() + qx.max(qy).min(0.0) - r
    };

    let blend = |dst: &mut [u8], r: f32, g: f32, b: f32, a: f32| {
        let alpha = a.clamp(0.0, 1.0);
        let da = dst[3] as f32 / 255.0;
        let out_a = alpha + da * (1.0 - alpha);
        if out_a <= 0.0001 {
            return;
        }
        let dr = dst[0] as f32;
        let dg = dst[1] as f32;
        let db = dst[2] as f32;
        dst[0] = ((r * alpha + dr * da * (1.0 - alpha)) / out_a).round().clamp(0.0, 255.0) as u8;
        dst[1] = ((g * alpha + dg * da * (1.0 - alpha)) / out_a).round().clamp(0.0, 255.0) as u8;
        dst[2] = ((b * alpha + db * da * (1.0 - alpha)) / out_a).round().clamp(0.0, 255.0) as u8;
        dst[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    };

    for y in 0..SIZE {
        for x in 0..SIZE {
            let px = x as f32 + 0.5;
            let py = y as f32 + 0.5;
            let idx = (y * SIZE + x) * 4;

            // Dark squircle background with subtle vertical depth gradient.
            let bg_d = sdf_rounded_rect(px, py, 32.0, 32.0, 29.0, 29.0, 15.0);
            let bg_a = (0.5 - bg_d).clamp(0.0, 1.0);
            if bg_a > 0.0 {
                let t = (py / SIZE as f32).clamp(0.0, 1.0);
                let base = 28.0 - t * 14.0;
                blend(&mut rgba[idx..idx + 4], base, base, base + 2.0, bg_a);
            }

            // Crisp outer 1px highlight rim.
            let rim_a = (1.0 - (bg_d + 0.7).abs()).clamp(0.0, 1.0) * 0.25;
            if rim_a > 0.0 && bg_d <= 0.5 {
                blend(&mut rgba[idx..idx + 4], 255.0, 255.0, 255.0, rim_a);
            }

            // Layered minimal folder silhouette (back tab).
            let tab_d = sdf_rounded_rect(px, py, 24.5, 22.0, 8.5, 4.5, 2.5);
            let tab_a = (0.5 - tab_d).clamp(0.0, 1.0) * 0.78;
            if tab_a > 0.0 {
                blend(&mut rgba[idx..idx + 4], 210.0, 210.0, 216.0, tab_a);
            }

            // Folder body.
            let body_d = sdf_rounded_rect(px, py, 32.0, 35.0, 16.5, 11.5, 4.0);
            let body_a = (0.5 - body_d).clamp(0.0, 1.0);
            if body_a > 0.0 {
                blend(&mut rgba[idx..idx + 4], 246.0, 246.0, 248.0, body_a);
            }

            // Four subtle dark app dots inside the folder (2x2 preview motif).
            for (dx, dy) in [(-5.5, -3.5), (5.5, -3.5), (-5.5, 4.5), (5.5, 4.5)] {
                let tile_d = sdf_rounded_rect(px, py, 32.0 + dx, 34.5 + dy, 3.6, 3.1, 1.2);
                let tile_a = (0.5 - tile_d).clamp(0.0, 1.0);
                if tile_a > 0.0 {
                    blend(&mut rgba[idx..idx + 4], 24.0, 24.0, 28.0, tile_a);
                }
            }
        }
    }

    egui::IconData {
        rgba,
        width: SIZE as u32,
        height: SIZE as u32,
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
            .with_icon(Arc::new(build_app_icon())),
        ..Default::default()
    };

    eframe::run_native(
        "DeskFolders",
        options,
        Box::new(|cc| Ok(Box::new(DeskFoldersApp::new(cc)))),
    )
}
