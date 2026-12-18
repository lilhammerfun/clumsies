#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod upgrade;

fn main() {
    tauri::Builder::default()
        .manage(commands::Imports::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            commands::memory,
            upgrade::start_memory_space,
            commands::connect_host,
            commands::import_session,
            commands::cancel_import,
            commands::open_sign_in,
        ])
        .run(tauri::generate_context!())
        .expect("could not run the Clumsies window");
}
