mod commands;

use tauri::Manager;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::overview::get_overview,
            commands::about::get_about_env,
            commands::about::check_for_updates,
            commands::about::run_cli_update,
            commands::about::run_extension_update,
            commands::about::open_external_url,
            commands::memory::get_events,
            commands::memory::add_note,
            commands::memory::run_compact,
            commands::memory::export_memory,
            commands::memory::import_memory,
            commands::pins::get_pins,
            commands::pins::add_pin,
            commands::pins::remove_pin,
            commands::pins::get_profile,
            commands::pins::get_profile_card,
            commands::pins::save_profile_card,
            commands::pins::save_profile_entry,
            commands::pins::delete_profile_entry,
            commands::hub::get_agents,
            commands::hub::toggle_agent_managed,
            commands::hub::get_hub_items,
            commands::hub::run_migrate,
            commands::hub::run_sync,
            commands::hub::run_rollback,
            commands::hooks::get_hooks_info,
            commands::hooks::write_steering_rules,
            commands::hooks::remove_steering_rules,
            commands::hooks::save_steering_snippet,
            commands::hooks::connect_agent_mcp,
            commands::hooks::disconnect_agent_mcp,
            commands::backups::run_backup,
            commands::backups::run_restore,
            commands::metrics::get_metrics,
            commands::usage::get_usage_summary,
            commands::settings::get_settings,
            commands::settings::save_settings,
            commands::settings::pick_folder,
            commands::updater::check_app_update,
            commands::updater::install_app_update,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Sifony Desktop");
}
