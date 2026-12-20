mod ai;
mod commands;
pub mod credential;

#[cfg(not(target_os = "ios"))]
mod terminal;

use commands::filesystem::*;

#[cfg(not(target_os = "ios"))]
use terminal::TerminalState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_os::init());

    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    let builder = builder
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build());

    #[cfg(target_os = "android")]
    let builder = builder.plugin(tauri_plugin_android_fs::init());

    let builder = builder
        .plugin(tauri_plugin_upload::init())
        .plugin(tauri_plugin_android_installer::init());

    #[cfg(not(target_os = "ios"))]
    let builder =
        builder
            .manage(TerminalState::default())
            .invoke_handler(tauri::generate_handler![
                get_android_workspace,
                ai::ai_chat,
                credential::save_ai_credential,
                credential::has_ai_credential,
                credential::delete_ai_credential,
                read_file,
                write_file,
                list_directory,
                create_entry,
                rename_entry,
                delete_entry,
                parent_directory,
                terminal::terminal_spawn,
                terminal::terminal_write,
                terminal::terminal_resize,
                terminal::terminal_close
            ]);

    #[cfg(target_os = "ios")]
    let builder = builder.invoke_handler(tauri::generate_handler![
        ai::ai_chat,
        read_file,
        write_file,
        list_directory,
        create_entry,
        rename_entry,
        delete_entry,
        parent_directory
    ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running koai");
}
