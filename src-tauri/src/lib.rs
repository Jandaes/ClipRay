mod clipboard;
mod commands;
mod db;
mod sync;

use db::Database;
use sha2::Digest;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, mpsc, Mutex};
use std::time::Duration;
use tauri::{
    menu::{MenuBuilder, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    Emitter, Manager, RunEvent,
};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use crate::sync::WebDAVConfig;
use crate::sync::SyncConfig;

/// Event sent to the sync thread
#[derive(Debug, Clone)]
pub enum SyncEvent {
    ClipAdded(String),      // clip_id of newly added clip
    ClipDeleted(String),   // clip_id of deleted clip
    Trigger,               // manual trigger
}

/// Get or create a device ID for this device
#[allow(dead_code)]
fn get_device_id(data_dir: &std::path::PathBuf) -> String {
    let settings_path = data_dir.join("settings.json");
    if settings_path.exists() {
        if let Ok(content) = std::fs::read_to_string(&settings_path) {
            if let Ok(settings) = serde_json::from_str::<serde_json::Value>(&content) {
                if let Some(id) = settings.get("sync")
                    .and_then(|s| s.get("device_id"))
                    .and_then(|x| x.as_str()) {
                    return id.to_string();
                }
            }
        }
    }
    let id = uuid::Uuid::new_v4().to_string();
    // Save it
    let mut settings: serde_json::Value = if settings_path.exists() {
        std::fs::read_to_string(&settings_path)
            .ok()
            .and_then(|c| serde_json::from_str(&c).ok())
            .unwrap_or_default()
    } else {
        serde_json::json!({})
    };
    settings["sync"]["device_id"] = serde_json::json!(id);
    let _ = std::fs::write(&settings_path, settings.to_string());
    id
}

/// Sync state: running flag + config
pub struct SyncState {
    pub running: Arc<AtomicBool>,
    pub config: Arc<Mutex<SyncConfig>>,
}

impl Default for SyncState {
    fn default() -> Self {
        Self {
            running: Arc::new(AtomicBool::new(false)),
            config: Arc::new(Mutex::new(SyncConfig::default())),
        }
    }
}

/// Perform a full sync cycle: upload local clips, then download remote changes
fn perform_sync(cfg: &SyncConfig, data_dir: &std::path::PathBuf) -> Result<(), String> {
    if cfg.webdav.url.is_empty() {
        return Err("WebDAV URL not configured".to_string());
    }

    let db = Database::new(data_dir).map_err(|e| format!("DB error: {}", e))?;

    // Derive encryption key from password
    let password = if cfg.encryption_password.is_empty() {
        &cfg.webdav.password
    } else {
        &cfg.encryption_password
    };
    if password.is_empty() {
        return Err("Encryption password is required".to_string());
    }
    let salt = b"ClipRay-Sync-v1"; // Fixed salt for simplicity
    let key: [u8; 32] = sync::derive_key(password, salt);

    // Export local clips to JSON
    let clips_json = db.export_clips_json()?;
    let encrypted = sync::encrypt(clips_json.as_bytes(), &key);

    // Upload to WebDAV
    cfg.webdav
        .upload(".clipray-sync/clips.bin", &encrypted)?;

    // Download remote clips
    match cfg.webdav.download(".clipray-sync/clips.bin") {
        Ok(remote_encrypted) => {
            let remote_json = sync::decrypt(&remote_encrypted, &key)?;
            let imported = db.import_clips(std::str::from_utf8(&remote_json)
                .map_err(|_| "Invalid UTF-8 in remote data")?)?;
            if imported > 0 {
                println!("Sync: imported {} clips from remote", imported);
            }
        }
        Err(e) if e == "Not found" => {
            // No remote data yet, first sync — push local
            println!("Sync: first sync, uploaded {} bytes", encrypted.len());
        }
        Err(e) => {
            return Err(format!("Download failed: {}", e));
        }
    }

    Ok(())
}

/// Configure macOS window to appear over fullscreen apps
#[cfg(target_os = "macos")]
fn configure_macos_window(window: &tauri::WebviewWindow) {
    use objc2_app_kit::{NSWindow, NSWindowCollectionBehavior};

    if let Ok(ptr) = window.ns_window() {
        unsafe {
            let ns_window: &NSWindow = &*(ptr as *const NSWindow);
            let behavior = ns_window.collectionBehavior()
                | NSWindowCollectionBehavior::CanJoinAllSpaces
                | NSWindowCollectionBehavior::FullScreenAuxiliary;
            ns_window.setCollectionBehavior(behavior);
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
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
                            if w.is_visible().unwrap_or(false) {
                                let _ = w.hide();
                            } else {
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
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

            // macOS: configure window to appear over fullscreen apps
            #[cfg(target_os = "macos")]
            if let Some(window) = app.get_webview_window("main") {
                configure_macos_window(&window);
            }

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

            // Load sync config
            let sync_cfg: SyncConfig = {
                if let Some(v) = settings.get("sync") {
                    let device_id = v.get("device_id").and_then(|x| x.as_str())
                        .map(String::from)
                        .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
                    SyncConfig {
                        enabled: v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false),
                        webdav: v.get("webdav").map(|w| WebDAVConfig {
                            url: w.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            username: w.get("username").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            password: w.get("password").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                            sync_dir: w.get("sync_dir").and_then(|x| x.as_str()).unwrap_or("/.clipray-sync/").to_string(),
                        }).unwrap_or_default(),
                        lan_enabled: v.get("lan_enabled").and_then(|x| x.as_bool()).unwrap_or(false),
                        device_name: v.get("device_name").and_then(|x| x.as_str()).unwrap_or("ClipRay Device").to_string(),
                        device_id,
                        encryption_password: v.get("encryption_password").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    }
                } else {
                    SyncConfig::default()
                }
            };
            let sync_cfg_arc = Arc::new(Mutex::new(sync_cfg));
            let sync_running = Arc::new(AtomicBool::new(false));

            // Create sync event channel
            let (sync_tx, sync_rx) = mpsc::channel::<SyncEvent>();

            // Sync thread (start if enabled)
            let sync_cfg_for_thread = sync_cfg_arc.clone();
            let sync_running_for_thread = sync_running.clone();
            let app_data_dir_sync = app_data_dir.clone();
            std::thread::spawn(move || {
                // Initialize LAN service if enabled
                let mut lan_service: Option<sync::LANService> = None;
                let mut lan_browse_counter = 0u32;

                loop {
                    match sync_rx.recv_timeout(Duration::from_secs(30)) {
                        Ok(SyncEvent::ClipAdded(_)) | Ok(SyncEvent::Trigger) | Err(mpsc::RecvTimeoutError::Timeout) => {
                            if !sync_running_for_thread.load(Ordering::Relaxed) {
                                continue;
                            }
                            let cfg = match sync_cfg_for_thread.lock() {
                                Ok(c) => c.clone(),
                                Err(_) => continue,
                            };

                            // WebDAV sync
                            if cfg.enabled && !cfg.webdav.url.is_empty() {
                                if let Err(e) = perform_sync(&cfg, &app_data_dir_sync) {
                                    eprintln!("Sync error (WebDAV): {}", e);
                                }
                            }

                            // LAN sync
                            if cfg.lan_enabled {
                                // Ensure LAN service is initialized
                                if lan_service.is_none() {
                                    match sync::LANService::new(
                                        cfg.device_id.clone(),
                                        cfg.device_name.clone(),
                                    ) {
                                        Ok(mut svc) => {
                                            if let Ok(port) = svc.start_listener(52413) {
                                                println!("LAN: listening on port {}", port);
                                                if let Err(e) = svc.advertise() {
                                                    eprintln!("LAN: advertise failed: {}", e);
                                                }
                                                lan_service = Some(svc);
                                            }
                                        }
                                        Err(e) => eprintln!("LAN: init failed: {}", e),
                                    }
                                }

                                // Handle incoming connections
                                if let Some(ref mut svc) = lan_service {
                                    if let Some(result) = svc.accept() {
                                        match result {
                                            Ok(mut stream) => {
                                                let _ = sync::LANService::handle_incoming(
                                                    &mut stream,
                                                    &svc.device_id,
                                                    &svc.device_name,
                                                );
                                            }
                                            Err(e) => eprintln!("LAN: accept error: {}", e),
                                        }
                                    }

                                    // Browse for peers every 6 iterations (3 minutes)
                                    lan_browse_counter += 1;
                                    if lan_browse_counter >= 6 {
                                        lan_browse_counter = 0;
                                        match svc.browse() {
                                            Ok(peers) => {
                                                for (_, peer) in peers {
                                                    if peer.id != svc.device_id {
                                                        let password = if cfg.encryption_password.is_empty() {
                                                            &cfg.webdav.password
                                                        } else {
                                                            &cfg.encryption_password
                                                        };
                                                        if !password.is_empty() {
                                                            let salt = b"ClipRay-Sync-v1";
                                                            let key: [u8; 32] = sync::derive_key(password, salt);
                                                            if let Err(e) = svc.sync_with_peer(&peer, &key, &app_data_dir_sync) {
                                                                eprintln!("LAN: sync with {} failed: {}", peer.name, e);
                                                            }
                                                        }
                                                    }
                                                }
                                            }
                                            Err(e) => eprintln!("LAN: browse failed: {}", e),
                                        }
                                    }
                                }
                            } else {
                                // LAN disabled - clean up
                                if let Some(ref mut svc) = lan_service {
                                    svc.unadvertise();
                                }
                                lan_service = None;
                            }
                        }
                        Ok(SyncEvent::ClipDeleted(_)) => {
                            if sync_running_for_thread.load(Ordering::Relaxed) {
                                let cfg = match sync_cfg_for_thread.lock() {
                                    Ok(c) => c.clone(),
                                    Err(_) => continue,
                                };
                                if cfg.enabled && !cfg.webdav.url.is_empty() {
                                    if let Err(e) = perform_sync(&cfg, &app_data_dir_sync) {
                                        eprintln!("Sync error (WebDAV): {}", e);
                                    }
                                }
                            }
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => break,
                    }
                }

                // Cleanup
                if let Some(ref mut svc) = lan_service {
                    svc.unadvertise();
                }
            });

            // Start clipboard monitor
            let (tx, rx) = mpsc::channel();
            clipboard::ClipboardMonitor::start(tx, monitoring_bg);

            // Process clips from monitor in background
            let db_bg = Database::new(&app_data_dir).expect("Failed to init background db");
            let sync_tx_bg = sync_tx.clone();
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
                                let saved = db_bg.insert_clip(&clip);
                                if let Ok(true) = saved {
                                    let _ = sync_tx_bg.send(SyncEvent::ClipAdded(clip.id));
                                }
                                if let Err(e) = saved {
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
                                        let saved = db_bg.insert_clip(&clip);
                                        if let Ok(true) = saved {
                                            let _ = sync_tx_bg.send(SyncEvent::ClipAdded(clip.id));
                                        }
                                        if let Err(e) = saved {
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

            // Manage sync state
            app.manage(SyncState {
                running: sync_running,
                config: sync_cfg_arc,
            });

            // Register global shortcut (load from settings or default)
            let default_shortcut = if cfg!(target_os = "macos") {
                "Command+Alt+V"
            } else {
                "Control+Alt+V"
            };
            let shortcut_str = settings["shortcut"]
                .as_str()
                .unwrap_or(default_shortcut)
                .to_string();

            let (modifiers, code) = commands::parse_shortcut(&shortcut_str)
                .expect("Failed to parse shortcut");
            let shortcut = Shortcut::new(Some(modifiers), code);
            if let Err(e) = app.global_shortcut().register(shortcut) {
                eprintln!("Warning: failed to register global shortcut: {e}. The app will run without the global hotkey.");
            }

            // Track current shortcut for dynamic updates
            app.manage(commands::CurrentShortcut(Mutex::new(shortcut)));

            // macOS: hide from Dock, only show in menu bar
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // Setup system tray
            let show_item = MenuItemBuilder::with_id("show", "Show ClipRay").build(app)?;
            let settings_item = MenuItemBuilder::with_id("settings", "Settings").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;
            let menu = MenuBuilder::new(app)
                .item(&show_item)
                .item(&settings_item)
                .separator()
                .item(&quit_item)
                .build()?;

            let mut tray = TrayIconBuilder::new()
                .menu(&menu)
                .show_menu_on_left_click(false)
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
                "settings" => {
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.set_focus();
                        let _ = window.emit("navigate-to-settings", ());
                    }
                }
                "quit" => {
                    std::process::exit(0);
                }
                _ => {}
            })
            .on_tray_icon_event(|tray, event| {
                if let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
                {
                    if let Some(window) = tray.app_handle().get_webview_window("main") {
                        if window.is_visible().unwrap_or(false) {
                            let _ = window.hide();
                        } else {
                            let _ = window.show();
                            let _ = window.set_focus();
                        }
                    }
                }
            })
            .build(app)?;
            app.manage(commands::TrayHandle(Mutex::new(tray_icon)));

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_clips,
            commands::get_clips_count,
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
            commands::sync_get_config,
            commands::sync_set_webdav,
            commands::sync_test_webdav,
            commands::sync_set_lan,
            commands::sync_set_enabled,
            commands::sync_set_encryption_password,
            commands::sync_start,
            commands::sync_stop,
            commands::sync_is_running,
            commands::sync_browse_devices,
            commands::sync_manual_connect,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app_handle, event| {
            if let RunEvent::ExitRequested { api, .. } = event {
                api.prevent_exit();
            }
        });
}
