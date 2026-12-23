use std::env;

use gpui_kit::{App, QuitMode};

fn main() {
    if handle_cli() {
        return;
    }

    let app = gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .with_quit_mode(QuitMode::Explicit);

    app.run(|cx: &mut App| {
        cx.set_app_identity(cadence_ui::APPLICATION_ID, cadence_ui::APPLICATION_NAME);
        cadence_ui::init(cx);

        cx.spawn(async move |cx| {
            cadence_ui::open_main_window(cx)
                .await
                .expect("Failed to open Cadence window");
        })
        .detach();
    });
}

fn handle_cli() -> bool {
    let Some(argument) = env::args_os().nth(1) else {
        return false;
    };

    match argument.to_str() {
        Some("--version" | "-V") => {
            let info = cadence_ui::BuildInfo::current();
            println!(
                "{} {} ({}) · GPUI {}",
                cadence_ui::APPLICATION_NAME,
                info.version,
                info.commit,
                info.gpui_revision
            );
            true
        }
        Some("--help" | "-h") => {
            println!("Cadence — a local-first desktop timetable");
            println!();
            println!("Usage: cadence [OPTIONS]");
            println!();
            println!("Options:");
            println!("  -h, --help       Show this help message");
            println!("  -V, --version    Show the application version");
            true
        }
        _ => false,
    }
}
