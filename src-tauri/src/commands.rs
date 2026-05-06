use crate::db::{Clip, Database};
use tauri::{AppHandle, Manager, WebviewWindow};
use std::fs;
use std::sync::Mutex;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};

/// Track the currently registered shortcut so we can unregister it
pub struct CurrentShortcut(pub Mutex<Shortcut>);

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
pub fn paste_clip(content: String) -> Result<(), String> {
    use arboard::Clipboard;
    let mut clipboard = Clipboard::new().map_err(|e| e.to_string())?;
    clipboard
        .set_text(&content)
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn get_image(db: tauri::State<'_, Database>, path: String) -> Result<Vec<u8>, String> {
    let full_path = db.image_path(&path);
    if !full_path.exists() {
        return Err("Image not found".to_string());
    }
    fs::read(&full_path).map_err(|e| e.to_string())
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
