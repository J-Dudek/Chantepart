#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod paths;
mod recorder;
mod state;

use tauri::{DragDropEvent, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use state::AppState;

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data = paths::data_dir(app.handle())?;
            let state = AppState::new(&data);
            // « Ouvrir avec Chantepart » : le fichier est donné en argument.
            if let Some(path) = std::env::args_os().nth(1).map(std::path::PathBuf::from)
                && path.is_file()
            {
                state.open_at_start(path);
            }
            app.manage(state);
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default());
            #[cfg(all(windows, feature = "pilotage"))]
            let window = window.additional_browser_args("--remote-debugging-port=9222");
            window
                .title("Chantepart")
                .inner_size(1240.0, 820.0)
                .min_inner_size(820.0, 600.0)
                // En version portable, rien n'est écrit ailleurs que dans ce dossier.
                .data_directory(data.join("navigateur"))
                // L'application n'affiche que ses propres pages.
                .on_navigation(|url| {
                    matches!(url.scheme(), "tauri")
                        || url.host_str() == Some("tauri.localhost")
                        || (cfg!(debug_assertions) && url.host_str() == Some("localhost"))
                })
                .build()?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::DragDrop(event) = event {
                match event {
                    DragDropEvent::Enter { .. } => {
                        let _ = window.emit("drag", true);
                    }
                    DragDropEvent::Leave => {
                        let _ = window.emit("drag", false);
                    }
                    DragDropEvent::Drop { paths, .. } => {
                        let _ = window.emit("drag", false);
                        // Le chemin reste ici : l'interface ne reçoit que le nom du fichier.
                        if let Some(path) = paths.first() {
                            let picked = window.state::<AppState>().pick(path.clone());
                            let _ = window.emit("dropped", picked);
                        }
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::install_models,
            commands::import_model,
            commands::pick_file,
            commands::open_picked,
            commands::cancel,
            commands::arrange,
            commands::engrave,
            commands::audio,
            commands::save_project,
            commands::export_score,
            commands::amend,
            commands::common_shift,
            commands::export_parts,
            commands::find_lyrics,
            commands::record_start,
            commands::record_stop,
        ])
        .run(tauri::generate_context!())
        .expect("démarrage de Chantepart");
}
