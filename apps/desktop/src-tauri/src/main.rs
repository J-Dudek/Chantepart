#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod paths;
mod recorder;
mod recovery;
mod state;
mod system;

use tauri::{DragDropEvent, Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

use state::AppState;

/// Relance l'AppImage avec un affichage qui ne dépend pas des bibliothèques graphiques du
/// système : sans cela, la fenêtre reste vide là où `libGLESv2` manque.
#[cfg(target_os = "linux")]
fn choose_renderer() {
    use std::os::unix::process::CommandExt;

    const PLAIN: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::env::var_os("APPDIR").is_none() || std::env::var_os(PLAIN).is_some() {
        return;
    }
    if let Ok(program) = std::env::current_exe() {
        // Ne rend la main qu'en cas d'échec ; on continue alors comme si de rien n'était.
        let _ = std::process::Command::new(program)
            .args(std::env::args_os().skip(1))
            .env(PLAIN, "1")
            .exec();
    }
}

fn main() {
    system::warn_realtime_threads();
    #[cfg(target_os = "linux")]
    choose_renderer();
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
            commands::resume,
            commands::recover,
            commands::remember,
            commands::leave,
            commands::arrange,
            commands::engrave,
            commands::audio,
            commands::perform,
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
