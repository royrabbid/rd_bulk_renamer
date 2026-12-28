#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod look;

use eframe::egui;

fn main() -> eframe::Result {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/rd_bulk_renamer.png")).expect("the bundled icon is a valid PNG");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("rd_bulk_renamer - Rename Multiple Files")
            .with_app_id("rd_bulk_renamer")
            .with_icon(icon)
            .with_inner_size([600.0, 560.0])
            .with_min_inner_size([440.0, 400.0]),
        ..Default::default()
    };
    let files = std::env::args_os().skip(1).map(Into::into).collect();
    eframe::run_native("rd_bulk_renamer", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, files)))))
}
