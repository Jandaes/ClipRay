use crate::db::{Clip, Database, Snippet};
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
