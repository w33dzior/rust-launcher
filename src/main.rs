#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod auth;
mod commands;
mod config;
mod download;
mod fabric;
mod install;
mod instances;
mod java;
mod launch;
mod modrinth;
mod report;
mod versions;

use tauri::Manager;

fn main() {
    tauri::Builder::default()
        .manage(commands::AppState::new())
        .setup(|app| {
            let st = app.state::<commands::AppState>();
            st.rep.set_app(app.handle().clone());
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_status,
            commands::get_settings,
            commands::save_settings,
            commands::list_versions,
            commands::list_instances,
            commands::instance_cover,
            commands::get_sessions,
            commands::create_instance,
            commands::update_instance,
            commands::delete_instance,
            commands::open_folder,
            commands::open_url,
            commands::get_log,
            commands::launch,
            commands::login,
            commands::cancel_login,
            commands::logout,
            commands::skin_url,
            commands::search_mods,
            commands::install_mod,
            commands::list_mods,
            commands::set_mod_enabled,
            commands::remove_mod,
        ])
        .run(tauri::generate_context!())
        .expect("Nie udało się uruchomić Rust Launchera");
}
