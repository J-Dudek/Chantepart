#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod failure;
mod paths;
mod preferences;
mod recorder;
mod recovery;
mod scores;
mod shelf;
mod state;
mod system;
mod updates;

use tauri::{
    DragDropEvent, Emitter, Manager, RunEvent, WebviewUrl, WebviewWindowBuilder, WindowEvent,
};

use state::AppState;

/// Relance l'application avec un affichage qui ne dépend pas des bibliothèques graphiques du
/// système : sans cela, la fenêtre reste vide là où `libGLESv2` manque, ou avec certains pilotes
/// NVIDIA.
#[cfg(target_os = "linux")]
fn choose_renderer() {
    use std::os::unix::process::CommandExt;

    const PLAIN: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    if std::env::var_os(PLAIN).is_some() {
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

const WIDTH: f64 = 1240.0;
const HEIGHT: f64 = 820.0;
/// Hauteur prise autour de la page : barre de titre et barre du bureau.
const AROUND: f64 = 60.0;

/// Taille utile du plus petit écran, compte tenu de l'agrandissement réglé dans le système.
fn screen(app: &tauri::AppHandle) -> Option<(f64, f64)> {
    let screens = app.available_monitors().ok()?;
    screens
        .iter()
        .map(|m| {
            m.work_area()
                .size
                .to_logical::<f64>(m.scale_factor())
                .into()
        })
        .min_by(|a: &(f64, f64), b| a.1.total_cmp(&b.1))
}

/// La fenêtre tient-elle dans cet écran ? Sinon elle l'occupe tout entier, au lieu d'en sortir.
fn roomy((width, height): (f64, f64)) -> bool {
    width >= WIDTH && height >= HEIGHT + AROUND
}

fn main() {
    system::warn_realtime_threads();
    #[cfg(target_os = "linux")]
    choose_renderer();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data = paths::data_dir(app.handle())?;
            let state = AppState::new(&data);
            // « Ouvrir avec Chantepart » : les fichiers sont donnés en arguments.
            let files: Vec<_> = std::env::args_os()
                .skip(1)
                .map(|file| paths::launch_dir().join(file))
                .filter(|p| p.is_file())
                .collect();
            if !files.is_empty() {
                state.open_at_start(files);
            }
            app.manage(state);
            let window = WebviewWindowBuilder::new(app, "main", WebviewUrl::default());
            #[cfg(all(windows, feature = "pilotage"))]
            let window = window.additional_browser_args("--remote-debugging-port=9222");
            window
                .title("Chantepart")
                .inner_size(WIDTH, HEIGHT)
                .maximized(!screen(app.handle()).is_none_or(roomy))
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
                        // Les chemins restent ici : l'interface ne reçoit que les noms.
                        let picked = window.state::<AppState>().pick(paths.clone());
                        let _ = window.emit("dropped", picked);
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::bootstrap,
            commands::set_language,
            commands::install_models,
            commands::import_model,
            commands::pick_file,
            commands::unpick,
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
            scores::install_engine,
            scores::original_page,
            scores::remember_parts,
            scores::save_parts,
            scores::version,
            scores::inspect,
            scores::follow_part,
            scores::perform_part,
            scores::export_scores,
            shelf::open_library,
            shelf::choose_library,
            shelf::set_player,
            shelf::open_piece,
            shelf::piece_parts,
            shelf::shelve_parts,
            shelf::shelve_song,
            shelf::remove_piece,
            shelf::replace_part,
            updates::find_update,
            updates::install_update,
            updates::open_downloads,
            updates::set_updates,
        ])
        .build(tauri::generate_context!())
        .expect("démarrage de Chantepart")
        .run(|app, event| {
            if let RunEvent::Exit = event
                && let Some(state) = app.try_state::<AppState>()
            {
                state.stop();
            }
        });
}

#[cfg(test)]
mod tests {
    use super::roomy;

    #[test]
    fn occupe_tout_un_petit_ecran() {
        assert!(roomy((1920.0, 1080.0)));
        assert!(roomy((2560.0, 1400.0)));
        // 1920 × 1080 agrandi à 150 %, et un petit portable.
        assert!(!roomy((1280.0, 720.0)));
        assert!(!roomy((1366.0, 768.0)));
    }
}
