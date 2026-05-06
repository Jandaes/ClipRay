use crate::ai;
use crate::db::{Clip, Database, Snippet};
use crate::sync::{self, LANPeer, WebDAVConfig};
use crate::SyncState;
use tauri::{AppHandle, Manager, WebviewWindow};
use tauri::tray::TrayIcon;
use std::fs;
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, Mutex};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

/// Track the currently registered shortcut so we can unregister it
pub struct CurrentShortcut(pub Mutex<Shortcut>);

/// Store the tray icon handle for dynamic menu updates
pub struct TrayHandle(pub Mutex<TrayIcon>);

/// Track history limit (0 = unlimited). Shared between Tauri state and background thread.
pub struct HistoryLimitState(pub Arc<Mutex<i64>>);

/// Track which clip types to capture (e.g., ["text", "code", "link", "file", "image"])
pub struct ClipFiltersState(pub Arc<Mutex<Vec<String>>>);

/// Track whether clipboard monitoring is active
pub struct MonitoringState(pub Arc<AtomicBool>);

/// AI configuration state
pub struct AIConfigState(pub Arc<Mutex<ai::AIConfig>>);

#[tauri::command]
pub fn get_clips(db: tauri::State<'_, Database>, offset: i64, limit: i64) -> Result<Vec<Clip>, String> {
    db.get_clips(offset, limit)
}

#[tauri::command]
pub fn search_clips(db: tauri::State<'_, Database>, query: &str) -> Result<Vec<Clip>, String> {
    db.search_clips(query, 100)
}

#[tauri::command]
pub fn delete_clip(db: tauri::State<'_, Database>, id: &str) -> Result<(), String> {
    db.delete_clip(id)
}

#[tauri::command]
pub fn clear_clips(db: tauri::State<'_, Database>) -> Result<(), String> {
    db.clear_clips()
}

#[tauri::command]
pub fn toggle_pin(db: tauri::State<'_, Database>, id: &str) -> Result<bool, String> {
    db.toggle_pin(id)
}

#[tauri::command]
pub fn paste_clip(content: String, db: tauri::State<'_, Database>) -> Result<(), String> {
    use arboard::Clipboard;
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;

    // If content is an image path, paste the image
    if content.starts_with("images/") && content.ends_with(".png") {
        let full_path = db.image_path(&content);
        if full_path.exists() {
            let data = std::fs::read(&full_path).map_err(|e| e.to_string())?;
            let img = image::load_from_memory(&data).map_err(|e| format!("Failed to decode image: {}", e))?;
            let rgba = img.to_rgba8();
            let (w, h) = rgba.dimensions();
            let image_data = arboard::ImageData {
                width: w as usize,
                height: h as usize,
                bytes: rgba.as_raw().into(),
            };
            clipboard.set_image(image_data).map_err(|e| e.to_string())?;
            return Ok(());
        }
    }

    clipboard
        .set_text(&content)
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_image(db: tauri::State<'_, Database>, path: String) -> Result<String, String> {
    let full_path = db.image_path(&path);
    if !full_path.exists() {
        return Err("Image not found".to_string());
    }
    let data = fs::read(&full_path).map_err(|e| e.to_string())?;
    use base64::Engine;
    Ok(base64::engine::general_purpose::STANDARD.encode(&data))
}

/// Update the global shortcut for toggling the window.
/// `shortcut_str` format: "Command+Shift+V", "Ctrl+Alt+V", etc.
#[tauri::command]
pub fn update_shortcut(app: AppHandle, shortcut_str: String) -> Result<(), String> {
    let (modifiers, code) = parse_shortcut(&shortcut_str)?;
    let new_shortcut = Shortcut::new(Some(modifiers), code);

    let gs = app.global_shortcut();

    // Unregister the old shortcut
    let current = app.state::<CurrentShortcut>();
    if let Ok(old) = current.0.lock() {
        let _ = gs.unregister(*old);
    }

    // Register the new shortcut
    gs.register(new_shortcut)
        .map_err(|e| format!("Failed to register shortcut: {}", e))?;

    // Update tracked shortcut
    if let Ok(mut cur) = current.0.lock() {
        *cur = new_shortcut;
    }

    // Save to settings
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let settings = serde_json::json!({ "shortcut": shortcut_str });
    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;

    Ok(())
}

pub fn parse_shortcut(s: &str) -> Result<(Modifiers, Code), String> {
    let mut modifiers = Modifiers::empty();
    let mut code = None;

    for part in s.split('+') {
        let part = part.trim();
        match part.to_lowercase().as_str() {
            "command" | "cmd" | "super" | "win" => modifiers |= Modifiers::SUPER,
            "ctrl" | "control" => modifiers |= Modifiers::CONTROL,
            "alt" | "option" => modifiers |= Modifiers::ALT,
            "shift" => modifiers |= Modifiers::SHIFT,
            _ => {
                // Try to parse as key code
                let c = parse_key_code(part)?;
                code = Some(c);
            }
        }
    }

    let code = code.ok_or("No key code specified")?;
    Ok((modifiers, code))
}

fn parse_key_code(key: &str) -> Result<Code, String> {
    let code = match key.to_uppercase().as_str() {
        "A" => Code::KeyA, "B" => Code::KeyB, "C" => Code::KeyC, "D" => Code::KeyD,
        "E" => Code::KeyE, "F" => Code::KeyF, "G" => Code::KeyG, "H" => Code::KeyH,
        "I" => Code::KeyI, "J" => Code::KeyJ, "K" => Code::KeyK, "L" => Code::KeyL,
        "M" => Code::KeyM, "N" => Code::KeyN, "O" => Code::KeyO, "P" => Code::KeyP,
        "Q" => Code::KeyQ, "R" => Code::KeyR, "S" => Code::KeyS, "T" => Code::KeyT,
        "U" => Code::KeyU, "V" => Code::KeyV, "W" => Code::KeyW, "X" => Code::KeyX,
        "Y" => Code::KeyY, "Z" => Code::KeyZ,
        "0" => Code::Digit0, "1" => Code::Digit1, "2" => Code::Digit2,
        "3" => Code::Digit3, "4" => Code::Digit4, "5" => Code::Digit5,
        "6" => Code::Digit6, "7" => Code::Digit7, "8" => Code::Digit8,
        "9" => Code::Digit9,
        "SPACE" => Code::Space,
        "ENTER" | "RETURN" => Code::Enter,
        "TAB" => Code::Tab,
        "ESCAPE" | "ESC" => Code::Escape,
        "BACKSPACE" => Code::Backspace,
        "F1" => Code::F1, "F2" => Code::F2, "F3" => Code::F3, "F4" => Code::F4,
        "F5" => Code::F5, "F6" => Code::F6, "F7" => Code::F7, "F8" => Code::F8,
        "F9" => Code::F9, "F10" => Code::F10, "F11" => Code::F11, "F12" => Code::F12,
        _ => return Err(format!("Unknown key: {}", key)),
    };
    Ok(code)
}

#[tauri::command]
pub fn get_current_shortcut(app: AppHandle) -> Result<String, String> {
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).map_err(|e| e.to_string())?;
        let settings: serde_json::Value = serde_json::from_str(&content).unwrap_or_default();
        if let Some(shortcut) = settings["shortcut"].as_str() {
            return Ok(shortcut.to_string());
        }
    }
    Ok("Command+Shift+V".to_string())
}

#[tauri::command]
pub async fn toggle_window(window: WebviewWindow) -> Result<(), String> {
    if window.is_visible().map_err(|e| e.to_string())? {
        window.hide().map_err(|e| e.to_string())?;
    } else {
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

// ── Snippet Commands ──

#[tauri::command]
pub fn save_snippet(db: tauri::State<'_, Database>, name: String, content: String, language: Option<String>, tags: Option<String>) -> Result<Snippet, String> {
    let now = chrono::Utc::now().to_rfc3339();
    let snippet = Snippet {
        id: uuid::Uuid::new_v4().to_string(),
        name, content, language, tags,
        created_at: now.clone(),
        updated_at: now,
    };
    db.create_snippet(&snippet)?;
    Ok(snippet)
}

#[tauri::command]
pub fn get_snippets(db: tauri::State<'_, Database>) -> Result<Vec<Snippet>, String> {
    db.get_snippets()
}

#[tauri::command]
pub fn update_snippet(db: tauri::State<'_, Database>, id: String, name: String, content: String, language: Option<String>, tags: Option<String>) -> Result<Snippet, String> {
    let now = chrono::Utc::now().to_rfc3339();
    let snippet = Snippet {
        id, name, content, language, tags,
        created_at: String::new(), // not updated
        updated_at: now,
    };
    db.update_snippet(&snippet)?;
    Ok(snippet)
}

#[tauri::command]
pub fn delete_snippet(db: tauri::State<'_, Database>, id: String) -> Result<(), String> {
    db.delete_snippet(&id)
}

/// Replace {{variable}} placeholders in a snippet template with provided values
#[tauri::command]
pub fn render_snippet(template: String, variables: std::collections::HashMap<String, String>) -> Result<String, String> {
    let mut result = template;
    for (key, value) in variables {
        let placeholder = format!("{{{{{}}}}}", key);
        result = result.replace(&placeholder, &value);
    }
    Ok(result)
}

// ── History Limit ──

#[tauri::command]
pub fn get_history_limit(app: AppHandle) -> Result<i64, String> {
    let state = app.state::<HistoryLimitState>();
    let limit = state.0.lock().map_err(|e| e.to_string())?;
    Ok(*limit)
}

#[tauri::command]
pub fn set_history_limit(app: AppHandle, limit: i64) -> Result<(), String> {
    // Update state
    let state = app.state::<HistoryLimitState>();
    {
        let mut l = state.0.lock().map_err(|e| e.to_string())?;
        *l = limit;
    }
    // Save to settings
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };
    settings["historyLimit"] = serde_json::json!(limit);
    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    Ok(())
}

// ── Monitoring Control ──

#[tauri::command]
pub fn is_monitoring(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<MonitoringState>();
    Ok(state.0.load(Ordering::Relaxed))
}

#[tauri::command]
pub fn toggle_monitoring(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<MonitoringState>();
    let prev = state.0.fetch_xor(true, Ordering::Relaxed);
    Ok(!prev)
}

/// Temporarily unregister the current shortcut (for recording mode)
#[tauri::command]
pub fn unregister_shortcut(app: AppHandle) -> Result<(), String> {
    let gs = app.global_shortcut();
    let current = app.state::<CurrentShortcut>();
    if let Ok(old) = current.0.lock() {
        let _ = gs.unregister(*old);
    }
    Ok(())
}

/// Re-register the current shortcut after recording mode
#[tauri::command]
pub fn register_shortcut(app: AppHandle) -> Result<(), String> {
    let shortcut = app.state::<CurrentShortcut>();
    let current = shortcut.0.lock().map_err(|e| e.to_string())?;
    let gs = app.global_shortcut();
    gs.register(*current).map_err(|e| format!("Failed to register: {}", e))?;
    Ok(())
}

// ── AI Commands ──

#[tauri::command]
pub fn ai_config_get(app: AppHandle) -> Result<ai::AIConfig, String> {
    let state = app.state::<AIConfigState>();
    let cfg = state.0.lock().map_err(|e| e.to_string())?;
    Ok(cfg.clone())
}

#[tauri::command]
pub fn ai_config_set(
    app: AppHandle,
    enabled: bool,
    endpoint: String,
    model: String,
    api_key: String,
) -> Result<(), String> {
    let state = app.state::<AIConfigState>();
    {
        let mut cfg = state.0.lock().map_err(|e| e.to_string())?;
        cfg.enabled = enabled;
        cfg.endpoint = endpoint;
        cfg.model = model;
        cfg.api_key = api_key;
    }
    // Save to settings
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };
    let cfg = state.0.lock().map_err(|e| e.to_string())?;
    settings["ai"] = serde_json::json!({
        "enabled": cfg.enabled,
        "endpoint": cfg.endpoint,
        "model": cfg.model,
        "api_key": cfg.api_key,
    });
    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn ai_test_connection(
    endpoint: String,
    model: String,
    api_key: String,
) -> Result<String, String> {
    let cfg = ai::AIConfig {
        enabled: true,
        endpoint,
        model,
        api_key,
    };
    cfg.test_connection()
}

/// Semantic search using AI
#[tauri::command]
pub fn search_semantic(
    app: AppHandle,
    query: String,
    clips_json: String, // JSON array of Clip objects
) -> Result<String, String> {
    let state = app.state::<AIConfigState>();
    let cfg = state.0.lock().map_err(|e| e.to_string())?;

    if !cfg.enabled {
        return Err("AI search is not enabled".to_string());
    }
    if cfg.api_key.is_empty() {
        return Err("API key is not configured".to_string());
    }

    let clips: Vec<Clip> =
        serde_json::from_str(&clips_json).map_err(|e| format!("Failed to parse clips: {}", e))?;

    // Build context from clips (max 20)
    let clip_previews: Vec<(usize, String, String)> = clips
        .iter()
        .take(20)
        .enumerate()
        .map(|(i, c)| {
            let preview = c
                .content
                .chars()
                .take(150)
                .collect::<String>();
            (i + 1, c.clip_type.clone(), preview)
        })
        .collect();

    let indices = cfg.semantic_search(&query, &clip_previews)?;

    if indices.is_empty() {
        return Ok("[]".to_string());
    }

    // Map indices back to clip IDs (indices are 1-based)
    let matched_ids: Vec<String> = indices
        .iter()
        .filter_map(|&i| clips.get(i.saturating_sub(1)).map(|c| c.id.clone()))
        .collect();

    Ok(serde_json::to_string(&matched_ids).map_err(|e| e.to_string())?)
}

/// Direct AI chat for debugging — streams to console, returns full response
#[tauri::command]
pub fn ai_chat(prompt: String) -> Result<String, String> {
    use crate::ai::AIConfig;

    // Read config from settings
    let home = std::env::var("HOME").unwrap_or_default();
    let settings_path = std::path::PathBuf::from(&home)
        .join("Library/Application Support/com.clipray.app/settings.json");

    let (endpoint, model, api_key) = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
            let ai = &json["ai"];
            (
                ai.get("endpoint").and_then(|x| x.as_str()).unwrap_or("https://api.openai.com/v1").to_string(),
                ai.get("model").and_then(|x| x.as_str()).unwrap_or("gpt-4o-mini").to_string(),
                ai.get("api_key").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            )
        } else {
            (String::new(), String::new(), String::new())
        }
    } else {
        (String::new(), String::new(), String::new())
    };

    let cfg = AIConfig {
        enabled: true,
        endpoint,
        model,
        api_key,
    };

    if cfg.api_key.is_empty() {
        return Err("API key not configured".to_string());
    }

    println!("[AI Chat] User prompt: {}", prompt);
    cfg.chat_stream(
        "You are a helpful AI assistant. Respond concisely.",
        &prompt
    )
}

// ── Sync Commands ──

#[tauri::command]
pub fn sync_get_config(app: AppHandle) -> Result<sync::SyncConfig, String> {
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };

    let webdav = if let Some(v) = settings["sync"]["webdav"].as_object() {
        WebDAVConfig {
            url: v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            username: v.get("username").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            password: v.get("password").and_then(|x| x.as_str()).unwrap_or("").to_string(),
            sync_dir: v.get("sync_dir").and_then(|x| x.as_str()).unwrap_or("/.clipray-sync/").to_string(),
        }
    } else {
        WebDAVConfig::default()
    };

    Ok(sync::SyncConfig {
        enabled: settings["sync"]["enabled"].as_bool().unwrap_or(false),
        webdav,
        lan_enabled: settings["sync"]["lan_enabled"].as_bool().unwrap_or(false),
        device_name: settings["sync"]["device_name"].as_str().unwrap_or("My Device").to_string(),
        device_id: settings["sync"]["device_id"].as_str().unwrap_or(&uuid::Uuid::new_v4().to_string()).to_string(),
        encryption_password: settings["sync"]["encryption_password"].as_str().unwrap_or("").to_string(),
    })
}

#[tauri::command]
pub fn sync_set_webdav(
    app: AppHandle,
    url: String,
    username: String,
    password: String,
) -> Result<(), String> {
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };

    settings["sync"]["webdav"] = serde_json::json!({
        "url": url,
        "username": username,
        "password": password,
        "sync_dir": "/.clipray-sync/",
    });

    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn sync_test_webdav(
    url: String,
    username: String,
    password: String,
) -> Result<String, String> {
    let cfg = WebDAVConfig {
        url,
        username,
        password,
        sync_dir: "/.clipray-sync/".to_string(),
    };
    cfg.test()
}

#[tauri::command]
pub fn sync_set_lan(
    app: AppHandle,
    enabled: bool,
    device_name: String,
) -> Result<(), String> {
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };

    settings["sync"]["lan_enabled"] = serde_json::json!(enabled);
    settings["sync"]["device_name"] = serde_json::json!(device_name);

    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn sync_set_enabled(app: AppHandle, enabled: bool) -> Result<(), String> {
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };

    settings["sync"]["enabled"] = serde_json::json!(enabled);
    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn sync_set_encryption_password(
    app: AppHandle,
    password: String,
) -> Result<(), String> {
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };

    settings["sync"]["encryption_password"] = serde_json::json!(password);
    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn sync_browse_devices(app: AppHandle) -> Result<Vec<LANPeer>, String> {
    // Get device ID from settings
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let device_id = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        if let Ok(json) = serde_json::from_str::<serde_json::Value>(&content) {
            json.get("sync")
                .and_then(|s| s.get("device_id"))
                .and_then(|x| x.as_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| uuid::Uuid::new_v4().to_string())
        } else {
            uuid::Uuid::new_v4().to_string()
        }
    } else {
        uuid::Uuid::new_v4().to_string()
    };

    let mut svc = sync::LANService::new(device_id, String::new())?;
    let peers = svc.browse()?;
    Ok(peers.into_iter().map(|(_, p)| p).collect())
}

#[tauri::command]
pub fn sync_manual_connect(
    app: AppHandle,
    ip: String,
    port: u16,
) -> Result<String, String> {
    // Get device ID and encryption password from settings
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let (device_id, enc_password) = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        let json = serde_json::from_str::<serde_json::Value>(&content).unwrap_or_default();
        let id = json.get("sync")
            .and_then(|s| s.get("device_id"))
            .and_then(|x| x.as_str())
            .map(String::from)
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
        let pwd = json.get("sync")
            .and_then(|s| s.get("encryption_password"))
            .and_then(|x| x.as_str())
            .unwrap_or("");
        (id, pwd.to_string())
    } else {
        (uuid::Uuid::new_v4().to_string(), String::new())
    };

    let mut svc = sync::LANService::new(device_id, "".to_string())?;
    let peer = LANPeer {
        id: String::new(),
        name: ip.clone(),
        ip: ip.clone(),
        port,
        connected: false,
    };

    let password = if enc_password.is_empty() {
        return Err("Encryption password not configured".to_string());
    } else {
        enc_password
    };
    let salt = b"ClipRay-Sync-v1";
    let key: [u8; 32] = sync::derive_key(&password, salt);

    // Get app data dir for the sync
    let data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;

    svc.connect_and_sync(&peer, &key, &data_dir)
}


// ── Clip Type Filters ──

#[tauri::command]
pub fn get_clip_filters(app: AppHandle) -> Result<Vec<String>, String> {
    let state = app.state::<ClipFiltersState>();
    let filters = state.0.lock().map_err(|e| e.to_string())?;
    Ok(filters.clone())
}

#[tauri::command]
pub fn set_clip_filters(app: AppHandle, filters: Vec<String>) -> Result<(), String> {
    let state = app.state::<ClipFiltersState>();
    {
        let mut f = state.0.lock().map_err(|e| e.to_string())?;
        *f = filters.clone();
    }
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };
    settings["clipFilters"] = serde_json::json!(filters);
    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    Ok(())
}

// ── Storage Size ──

#[tauri::command]
pub fn get_storage_size(app: AppHandle) -> Result<String, String> {
    let app_data_dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let db_path = app_data_dir.join("clipray.db");
    let images_dir = app_data_dir.join("images");

    let mut total: u64 = 0;
    if db_path.exists() {
        total += std::fs::metadata(&db_path).map(|m| m.len()).unwrap_or(0);
    }
    if images_dir.exists() {
        if let Ok(entries) = std::fs::read_dir(&images_dir) {
            for entry in entries.flatten() {
                if let Ok(meta) = entry.metadata() {
                    total += meta.len();
                }
            }
        }
    }

    Ok(format_size(total))
}

/// Update tray menu items with localized labels
#[tauri::command]
pub fn update_tray_menu(app: AppHandle, show_label: String, quit_label: String) -> Result<(), String> {
    let show_item = tauri::menu::MenuItemBuilder::with_id("show", show_label)
        .build(&app)
        .map_err(|e| e.to_string())?;
    let quit_item = tauri::menu::MenuItemBuilder::with_id("quit", quit_label)
        .build(&app)
        .map_err(|e| e.to_string())?;
    let menu = tauri::menu::MenuBuilder::new(&app)
        .item(&show_item)
        .separator()
        .item(&quit_item)
        .build()
        .map_err(|e| e.to_string())?;

    let tray_state = app.state::<TrayHandle>();
    let tray = tray_state.0.lock().map_err(|e| e.to_string())?;
    tray.set_menu(Some(menu)).map_err(|e| e.to_string())?;
    Ok(())
}

fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} B", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.2} GB", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

/// Save a clip as a snippet
#[tauri::command]
pub fn clip_to_snippet(db: tauri::State<'_, Database>, clip_id: String, name: String) -> Result<Snippet, String> {
    let clips = db.get_clips(0, 1000)?;
    let clip = clips.iter().find(|c| c.id == clip_id)
        .ok_or("Clip not found")?;
    save_snippet(db, name, clip.content.clone(), clip.language.clone(), None)
}

// ── Sync Control ──

#[tauri::command]
pub fn sync_start(app: AppHandle) -> Result<(), String> {
    let state = app.state::<SyncState>();
    state.running.store(true, std::sync::atomic::Ordering::Relaxed);
    // Update config
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };
    settings["sync"]["enabled"] = serde_json::json!(true);
    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    // Update in-memory config
    if let Ok(mut cfg) = state.config.lock() {
        cfg.enabled = true;
    }
    Ok(())
}

#[tauri::command]
pub fn sync_stop(app: AppHandle) -> Result<(), String> {
    let state = app.state::<SyncState>();
    state.running.store(false, std::sync::atomic::Ordering::Relaxed);
    let settings_path = app.path().app_data_dir().map_err(|e| e.to_string())?.join("settings.json");
    let mut settings: serde_json::Value = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path).unwrap_or_default();
        serde_json::from_str(&content).unwrap_or_default()
    } else {
        serde_json::json!({})
    };
    settings["sync"]["enabled"] = serde_json::json!(false);
    std::fs::write(&settings_path, settings.to_string()).map_err(|e| e.to_string())?;
    if let Ok(mut cfg) = state.config.lock() {
        cfg.enabled = false;
    }
    Ok(())
}

#[tauri::command]
pub fn sync_is_running(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<SyncState>();
    Ok(state.running.load(std::sync::atomic::Ordering::Relaxed))
}
