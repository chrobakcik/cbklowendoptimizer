// No console window behind the GUI on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod backend;
mod catalog;
mod diag;
mod engine;
mod model;
mod programs;
mod startup;

use eframe::egui;

fn main() -> eframe::Result {
    let engine = engine::Engine::new(backend::platform(), catalog::all());
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("CBK Low End Optimizer")
            .with_inner_size([1120.0, 760.0])
            .with_min_inner_size([820.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native("CBK Low End Optimizer", options, Box::new(|cc| Ok(Box::new(app::App::new(cc, engine)))))
}
