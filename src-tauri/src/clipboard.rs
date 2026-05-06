use arboard::Clipboard;
use sha2::{Digest, Sha256};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use crate::db::Clip;

pub enum ClipboardEvent {
    Text(Clip),
    Image { id: String, data: Vec<u8>, source_app: Option<String>, created_at: String },
}

pub struct ClipboardMonitor;

impl ClipboardMonitor {
    pub fn start(tx: mpsc::Sender<ClipboardEvent>) {
        thread::spawn(move || {
            let mut last_hash = String::new();

            loop {
                match Clipboard::new() {
                    Ok(mut clipboard) => {
                        // Try text first
                        if let Ok(text) = clipboard.get_text() {
                            if !text.is_empty() {
                                let hash = format!("{:x}", Sha256::digest(text.as_bytes()));
                                if hash != last_hash {
                                    last_hash = hash.clone();
                                    let now = chrono::Utc::now().to_rfc3339();
                                    let clip_type = detect_clip_type(&text);
                                    let source_app = get_frontmost_app();

                                    if is_private_source(&source_app) {
                                        continue;
                                    }

                                    let clip = Clip {
                                        id: uuid::Uuid::new_v4().to_string(),
                                        content: text,
                                        content_hash: hash,
                                        clip_type,
                                        language: None,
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

fn detect_clip_type(text: &str) -> String {
    if text.starts_with("http://") || text.starts_with("https://") {
        return "link".to_string();
    }
    if text.starts_with('/') || text.starts_with("C:\\") || text.starts_with("~") {
        return "file".to_string();
    }
    if text.contains("fn ") && text.contains('{') {
        return "code".to_string();
    }
    if text.contains("import ") || text.contains("function ") || text.contains("class ") {
        return "code".to_string();
    }
    if text.contains("</") && text.contains(">") {
        return "code".to_string();
    }
    "text".to_string()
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
