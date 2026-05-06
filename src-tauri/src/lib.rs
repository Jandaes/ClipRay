mod ai;
mod clipboard;
mod commands;
mod db;
mod sync;

use db::Database;
use sha2::Digest;
use std::sync::{atomic::AtomicBool, Arc, mpsc, Mutex};
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    tray::TrayIconBuilder,
    Manager, RunEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![]),
        ))
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    let current = app.state::<commands::CurrentShortcut>();
                    let matches = if let Ok(cur) = current.0.lock() {
                        shortcut == &*cur
                    } else {
                        false
                    };
                    if matches && event.state == ShortcutState::Pressed {
                        if let Some(w) = app.get_webview_window("main") {
                            let _ = commands::toggle_window(w);
                        }
                    }
                })
                .build(),
        )
        .setup(|app| {
            // Initialize database
            let app_data_dir = app
                .path()
                .app_data_dir()
                .expect("Failed to get app data dir");
            let db = Database::new(&app_data_dir).expect("Failed to initialize database");
            app.manage(db);

            // Load settings
            let settings: serde_json::Value = {
                let settings_path = app_data_dir.join("settings.json");
                if settings_path.exists() {
                    let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
                    serde_json::from_str(&content).unwrap_or_default()
                } else {
                    serde_json::json!({})
                }
            };

            // History limit state (0 = unlimited)
            let history_limit: i64 = settings["historyLimit"].as_i64().unwrap_or(0);
            let history_limit_arc = Arc::new(Mutex::new(history_limit));
            let history_limit_bg = history_limit_arc.clone();
            app.manage(commands::HistoryLimitState(history_limit_arc));

            // Clip type filters (default: all types enabled)
            let default_filters = vec![
                "text".to_string(), "code".to_string(), "link".to_string(),
                "file".to_string(), "image".to_string(),
            ];
            let clip_filters: Vec<String> = settings["clipFilters"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
                .unwrap_or_else(|| default_filters.clone());
            let clip_filters_arc = Arc::new(Mutex::new(clip_filters));
            let clip_filters_bg = clip_filters_arc.clone();
            app.manage(commands::ClipFiltersState(clip_filters_arc));

            // Monitoring state
            let monitoring = Arc::new(AtomicBool::new(true));
            let monitoring_bg = monitoring.clone();
            app.manage(commands::MonitoringState(monitoring));

            // AI config state
            let ai_cfg = ai::AIConfig {
                enabled: settings["ai"]["enabled"].as_bool().unwrap_or(false),
                endpoint: settings["ai"]["endpoint"]
                    .as_str()
                    .unwrap_or("https://api.openai.com/v1")
                    .to_string(),
                model: settings["ai"]["model"]
                    .as_str()
                    .unwrap_or("gpt-4o-mini")
                    .to_string(),
                api_key: settings["ai"]["api_key"]
                    .as_str()
                    .unwrap_or("")
                    .to_string(),
            };
            let ai_cfg_arc = Arc::new(Mutex::new(ai_cfg));
            app.manage(commands::AIConfigState(ai_cfg_arc));

            // Start clipboard monitor
            let (tx, rx) = mpsc::channel();
            clipboard::ClipboardMonitor::start(tx, monitoring_bg);

            // Process clips from monitor in background
            let db_bg = Database::new(&app_data_dir).expect("Failed to init background db");
            std::thread::spawn(move || {
                while let Ok(event) = rx.recv() {
                    match event {
                        clipboard::ClipboardEvent::Text(clip) => {
                            // Check filter
                            let allowed = if let Ok(f) = clip_filters_bg.lock() {
                                f.contains(&clip.clip_type)
                            } else {
                                true
                            };
                            if allowed {
                                if let Err(e) = db_bg.insert_clip(&clip) {
                                    eprintln!("Failed to save clip: {}", e);
                                }
                            }
                        }
                        clipboard::ClipboardEvent::Image { id, data, source_app, created_at } => {
                            // Check image filter
                            let allowed = if let Ok(f) = clip_filters_bg.lock() {
                                f.contains(&"image".to_string())
                            } else {
                                true
                            };
                            if allowed {
                                match db_bg.save_image(&id, &data) {
                                    Ok(relative_path) => {
                                        let hash = format!("{:x}", sha2::Sha256::digest(&data));
                                        let clip = db::Clip {
                                            id,
                                            content: relative_path,
                                            content_hash: hash,
                                            clip_type: "image".to_string(),
                                            language: None,
                                            source_app,
                                            is_pinned: false,
                                            created_at: created_at.clone(),
                                            updated_at: created_at,
                                        };
                                        if let Err(e) = db_bg.insert_clip(&clip) {
                                            eprintln!("Failed to save image clip: {}", e);
                                        }
                                    }
                                    Err(e) => eprintln!("Failed to save image file: {}", e),
                                }
                            }
                        }
                    }
                    // Prune if limit is set (> 0)
                    if let Ok(limit) = history_limit_bg.lock() {
                        if *limit > 0 {
                            let _ = db_bg.prune_clips(*limit);
                        }
                    }
                }
            });

            // Register global shortcut (load from settings or default)
            let default_shortcut = "Command+Shift+V";
            let shortcut_str = settings["shortcut"]
                .as_str()
                .unwrap_or(default_shortcut)
                .to_string();

            let (modifiers, code) = commands::parse_shortcut(&shortcut_str)
                .expect("Failed to parse shortcut");
            let shortcut = Shortcut::new(Some(modifiers), code);
            app.global_shortcut()
                .register(shortcut)
                .expect("Failed to register global shortcut");

            // Track current shortcut for dynamic updates
            app.manage(commands::CurrentShortcut(Mutex::new(shortcut)));

            // Setup system tray
            let show_item = MenuItemBuilder::with_id("show", "Show ClipRay").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let menu = MenuBuilder::new(app)
                .item(&show_item)
                .separator()
                .item(&quit_item)
                .build()?;

            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .tooltip("ClipRay");

            if let Some(icon) = app.default_window_icon().cloned() {
                tray = tray.icon(icon);
            }

            let tray_icon = tray.on_menu_event(|app, event| match event.id().as_ref() {
                "show" => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                    }
                }
                "quit" => {
                    app.exit(0);
                }
                _ => {}
            })
            .build(app)?;
            app.manage(commands::TrayHandle(Mutex::new(tray_icon)));

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_clips,
            commands::search_clips,
            commands::delete_clip,
            commands::clear_clips,
            commands::toggle_pin,
            commands::paste_clip,
            commands::get_image,
            commands::update_shortcut,
            commands::get_current_shortcut,
            commands::toggle_window,
            commands::save_snippet,
            commands::get_snippets,
            commands::update_snippet,
            commands::delete_snippet,
            commands::render_snippet,
            commands::clip_to_snippet,
            commands::unregister_shortcut,
            commands::register_shortcut,
            commands::get_history_limit,
            commands::set_history_limit,
            commands::is_monitoring,
            commands::toggle_monitoring,
            commands::get_clip_filters,
            commands::set_clip_filters,
            commands::get_storage_size,
            commands::update_tray_menu,
            commands::ai_config_get,
            commands::ai_config_set,
            commands::ai_test_connection,
            commands::search_semantic,
            commands::sync_get_config,
            commands::sync_set_webdav,
            commands::sync_test_webdav,
            commands::sync_set_lan,
            commands::sync_set_enabled,
            commands::sync_set_encryption_password,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app_handle, event| {
            if let RunEvent::ExitRequested { api, .. } = event {
                api.prevent_exit();
            }
        });
}
