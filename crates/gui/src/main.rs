//! WinSchedulerOptimized's window: opens it and hands everything else to [`App`](win_scheduler_optimized_gui::app::App).
//!
//! On Windows this program asks for elevation (see `build.rs`), because the daemon's pipe only admits
//! SYSTEM and Administrators.

use eframe::egui;
use win_scheduler_optimized_core::paths;
use win_scheduler_optimized_gui::app::App;
use win_scheduler_optimized_gui::backend::{Backend, BackendConfig};
use win_scheduler_optimized_gui::i18n::{Text, t};
use win_scheduler_optimized_gui::views::theme;
use win_scheduler_optimized_ipc::transport::Endpoint;

fn main() -> eframe::Result {
    let endpoint = Endpoint::for_data_dir(&paths::data_dir(None));
    let options = eframe::NativeOptions {
        // wgpu, decided by the spike on a Windows machine without a GPU (D14): it falls back to DX12's
        // software adapter there, where OpenGL does not exist.
        renderer: eframe::Renderer::Wgpu,
        viewport: egui::ViewportBuilder::default()
            .with_title(t(Text::AppTitle))
            .with_inner_size([960.0, 600.0]),
        ..Default::default()
    };
    eframe::run_native(
        t(Text::AppTitle),
        options,
        Box::new(move |cc| {
            theme::apply_style(&cc.egui_ctx);
            let ctx = cc.egui_ctx.clone();
            let backend = Backend::spawn(endpoint, BackendConfig::default(), move || ctx.request_repaint())?;
            Ok(Box::new(App::new(backend)))
        }),
    )
}
