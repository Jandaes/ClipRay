use arboard::Clipboard;
use sha2::{Digest, Sha256};
use std::sync::{atomic::{AtomicBool, Ordering}, Arc, mpsc};
use std::thread;
use std::time::Duration;

use crate::db::Clip;

pub enum ClipboardEvent {
    Text(Clip),
    Image { id: String, data: Vec<u8>, source_app: Option<String>, created_at: String },
}

pub struct ClipboardMonitor;

impl ClipboardMonitor {
    pub fn start(tx: mpsc::Sender<ClipboardEvent>, monitoring: Arc<AtomicBool>) {
        thread::spawn(move || {
            let mut last_hash = String::new();

            loop {
                if !monitoring.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(500));
                    continue;
                }
                match Clipboard::new() {
                    Ok(mut clipboard) => {
                        // Try text first
                        if let Ok(text) = clipboard.get_text() {
                            if !text.is_empty() {
                                let hash = format!("{:x}", Sha256::digest(text.as_bytes()));
                                if hash != last_hash {
                                    last_hash = hash.clone();
                                    let now = chrono::Utc::now().to_rfc3339();
                                    let (clip_type, language) = detect_clip_type(&text);
                                    let source_app = get_frontmost_app();

                                    if is_private_source(&source_app) {
                                        continue;
                                    }

                                    let clip = Clip {
                                        id: uuid::Uuid::new_v4().to_string(),
                                        content: text,
                                        content_hash: hash,
                                        clip_type,
                                        language,
                                        source_app,
                                        is_pinned: false,
                                        created_at: now.clone(),
                                        updated_at: now,
                                    };

                                    let _ = tx.send(ClipboardEvent::Text(clip));
                                }
                            }
                        } else {
                            // No text — try image
                            if let Ok(image) = clipboard.get_image() {
                                // Convert ImageData to PNG bytes
                                let png_data = image_to_png(&image);
                                let hash = format!("{:x}", Sha256::digest(&png_data));
                                if hash != last_hash {
                                    last_hash = hash.clone();
                                    let id = uuid::Uuid::new_v4().to_string();
                                    let now = chrono::Utc::now().to_rfc3339();
                                    let source_app = get_frontmost_app();

                                    let _ = tx.send(ClipboardEvent::Image {
                                        id,
                                        data: png_data,
                                        source_app,
                                        created_at: now.clone(),
                                    });
                                }
                            }
                        }
                    }
                    Err(e) => {
                        eprintln!("Clipboard error: {}", e);
                    }
                }
                thread::sleep(Duration::from_millis(300));
            }
        });
    }
}

/// Convert arboard ImageData to PNG bytes
fn image_to_png(img: &arboard::ImageData) -> Vec<u8> {
    let mut png_data = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut png_data, img.width as u32, img.height as u32);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().expect("PNG header");
        // arboard gives BGRA on some platforms, but on macOS it's RGBA
        writer.write_image_data(img.bytes.as_ref()).expect("PNG write");
    }
    png_data
}

#[cfg(target_os = "macos")]
fn get_frontmost_app() -> Option<String> {
    use objc2_app_kit::NSWorkspace;
    let workspace = NSWorkspace::sharedWorkspace();
    let app = workspace.frontmostApplication()?;
    app.localizedName().map(|s| s.to_string())
}

#[cfg(not(target_os = "macos"))]
fn get_frontmost_app() -> Option<String> {
    None
}

/// Detect clip type and optionally the programming language
fn detect_clip_type(text: &str) -> (String, Option<String>) {
    if text.starts_with("http://") || text.starts_with("https://") {
        return ("link".to_string(), None);
    }
    if text.starts_with('/') || text.starts_with("C:\\") || text.starts_with("~") {
        return ("file".to_string(), None);
    }

    // Detect specific languages
    let lang = detect_language(text);
    if lang.is_some() {
        return ("code".to_string(), lang);
    }

    ("text".to_string(), None)
}

fn detect_language(text: &str) -> Option<String> {
    // Rust
    if (text.contains("fn ") || text.contains("let mut ")) && text.contains("::") {
        return Some("rust".to_string());
    }
    // Go
    if text.contains("func ") && text.contains(":=") {
        return Some("go".to_string());
    }
    // Python
    if (text.contains("def ") && text.contains(":"))
        || text.contains("import ") && text.contains("from ")
        || text.starts_with("#!") && text.contains("python")
    {
        return Some("python".to_string());
    }
    // JavaScript / TypeScript
    if (text.contains("const ") || text.contains("let ") || text.contains("=>"))
        && (text.contains("require(") || text.contains("import ") || text.contains("export "))
    {
        if text.contains(": ") && (text.contains("interface ") || text.contains("type ")) {
            return Some("typescript".to_string());
        }
        return Some("javascript".to_string());
    }
    // Java / Kotlin
    if (text.contains("public class ") || text.contains("private "))
        && text.contains("void ")
    {
        return Some("java".to_string());
    }
    // C / C++
    if text.contains("#include") && (text.contains("int main") || text.contains("std::")) {
        if text.contains("std::") || text.contains("class ") {
            return Some("cpp".to_string());
        }
        return Some("c".to_string());
    }
    // Shell / Bash
    if text.starts_with("#!/bin/bash")
        || text.starts_with("#!/bin/sh")
        || (text.contains("echo ") && (text.starts_with("if ") || text.contains("$(")))
    {
        return Some("bash".to_string());
    }
    // SQL
    if text.contains("SELECT ") && text.contains("FROM ")
        || text.contains("INSERT INTO ")
        || text.contains("CREATE TABLE ")
    {
        return Some("sql".to_string());
    }
    // HTML
    if text.contains("<!DOCTYPE") || (text.contains("<html") && text.contains("</html>")) {
        return Some("html".to_string());
    }
    // CSS
    if text.contains("{") && text.contains("}")
        && (text.contains("color:") || text.contains("display:") || text.contains("margin:"))
    {
        return Some("css".to_string());
    }
    // JSON
    if text.trim_start().starts_with('{') && text.contains(": \"") && text.contains(",") {
        return Some("json".to_string());
    }
    // YAML / TOML
    if text.contains("= ") && text.contains("[") && text.contains("]")
        && !text.contains("==")
    {
        return Some("toml".to_string());
    }
    if text.contains(": ") && !text.contains("::")
        && text.lines().any(|l| l.trim().starts_with("- "))
    {
        return Some("yaml".to_string());
    }
    // Generic code patterns
    if (text.contains("fn ") && text.contains('{'))
        || (text.contains("function ") && text.contains('{'))
        || (text.contains("class ") && text.contains('{'))
        || (text.contains("</") && text.contains(">"))
    {
        return Some("plaintext".to_string());
    }

    None
}

/// Apps whose clipboard content should be ignored for privacy
const PRIVACY_APPS: &[&str] = &[
    "1Password",
    "Bitwarden",
    "LastPass",
    "Dashlane",
    "Enpass",
    "KeePassXC",
    "KeePass",
    "Strongbox",
    "Authy",
    "Google Authenticator",
    "Microsoft Authenticator",
    "Raivo OTP",
    "Ente Auth",
];

/// Check if the source app is a password manager / sensitive app
fn is_private_source(source_app: &Option<String>) -> bool {
    match source_app {
        Some(app) => PRIVACY_APPS.iter().any(|pa| app.contains(pa)),
        None => false,
    }
}
