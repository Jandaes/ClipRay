//! ClipRay Sync Module
//! Handles WebDAV cloud sync and LAN P2P sync with end-to-end encryption.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

// ─── Encryption ────────────────────────────────────────────────────────────────

/// Derive a 32-byte key from password using PBKDF2
pub fn derive_key(password: &str, salt: &[u8]) -> [u8; 32] {
    use pbkdf2::pbkdf2_hmac_array;
    pbkdf2_hmac_array::<sha2::Sha256, 32>(password.as_bytes(), salt, 100_000)
}

/// Encrypt data using AES-256-GCM with a pre-derived key
pub fn encrypt(data: &[u8], key: &[u8; 32]) -> Vec<u8> {
    use aes_gcm::{
        aead::{Aead, KeyInit},
        Aes256Gcm, Nonce,
    };
    use rand::RngCore;

    let cipher = Aes256Gcm::new_from_slice(key).expect("Valid key size");
    let mut nonce_bytes = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce_bytes);
    let nonce = Nonce::from_slice(&nonce_bytes);

    let ciphertext = cipher.encrypt(nonce, data).expect("Encryption failed");

    // Prepend nonce to ciphertext
    let mut result = nonce_bytes.to_vec();
    result.extend(ciphertext);
    result
}

/// Decrypt data using AES-256-GCM with a pre-derived key
pub fn decrypt(encrypted: &[u8], key: &[u8; 32]) -> Result<Vec<u8>, String> {
    use aes_gcm::{
        aead::{Aead, KeyInit},
        Aes256Gcm, Nonce,
    };

    if encrypted.len() < 12 {
        return Err("Encrypted data too short".to_string());
    }

    let cipher = Aes256Gcm::new_from_slice(key).expect("Valid key size");
    let nonce = Nonce::from_slice(&encrypted[..12]);
    let ciphertext = &encrypted[12..];

    cipher
        .decrypt(nonce, ciphertext)
        .map_err(|e| format!("Decryption failed: {}", e))
}

// ─── WebDAV Client ─────────────────────────────────────────────────────────────

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebDAVConfig {
    pub url: String,
    pub username: String,
    pub password: String,
    pub sync_dir: String,
}

impl Default for WebDAVConfig {
    fn default() -> Self {
        Self {
            url: String::new(),
            username: String::new(),
            password: String::new(),
            sync_dir: "/.clipray-sync/".to_string(),
        }
    }
}

/// Sync configuration combining WebDAV and LAN settings
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncConfig {
    pub enabled: bool,
    pub webdav: WebDAVConfig,
    pub lan_enabled: bool,
    pub device_name: String,
    pub encryption_password: String,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            webdav: WebDAVConfig::default(),
            lan_enabled: false,
            device_name: "ClipRay Device".to_string(),
            encryption_password: String::new(),
        }
    }
}

impl WebDAVConfig {
    pub fn test(&self) -> Result<String, String> {
        if self.url.is_empty() {
            return Err("URL is empty".to_string());
        }

        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| e.to_string())?;

        let url = format!("{}/{}", self.url.trim_end_matches('/'), self.sync_dir.trim_start_matches('/'));

        let resp = client
            .request(
                reqwest::Method::from_bytes(b"PROPFIND").unwrap(),
                &url,
            )
            .basic_auth(&self.username, Some(&self.password))
            .header("Depth", "0")
            .send()
            .map_err(|e| format!("Request failed: {}", e))?;

        if resp.status().is_success() || resp.status().as_u16() == 207 {
            Ok("connected".to_string())
        } else {
            Err(format!("HTTP {}", resp.status()))
        }
    }

    /// Upload encrypted data to WebDAV path
    pub fn upload(&self, path: &str, data: &[u8]) -> Result<(), String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;

        let url = format!(
            "{}/{}",
            self.url.trim_end_matches('/'),
            path.trim_start_matches('/')
        );

        let resp = client
            .put(&url)
            .basic_auth(&self.username, Some(&self.password))
            .header("Content-Type", "application/octet-stream")
            .body(data.to_vec())
            .send()
            .map_err(|e| format!("Upload failed: {}", e))?;

        if resp.status().is_success() || resp.status().as_u16() == 201 {
            Ok(())
        } else {
            Err(format!("Upload failed: HTTP {}", resp.status()))
        }
    }

    /// Download encrypted data from WebDAV path
    pub fn download(&self, path: &str) -> Result<Vec<u8>, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(30))
            .build()
            .map_err(|e| e.to_string())?;

        let url = format!(
            "{}/{}",
            self.url.trim_end_matches('/'),
            path.trim_start_matches('/')
        );

        let resp = client
            .get(&url)
            .basic_auth(&self.username, Some(&self.password))
            .send()
            .map_err(|e| format!("Download failed: {}", e))?;

        if resp.status().is_success() {
            resp.bytes()
                .map(|b| b.to_vec())
                .map_err(|e| format!("Read failed: {}", e))
        } else if resp.status().as_u16() == 404 {
            Err("Not found".to_string())
        } else {
            Err(format!("Download failed: HTTP {}", resp.status()))
        }
    }

    /// List files in a WebDAV directory
    pub fn list(&self, dir: &str) -> Result<Vec<String>, String> {
        let client = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|e| e.to_string())?;

        let url = format!(
            "{}/{}",
            self.url.trim_end_matches('/'),
            dir.trim_start_matches('/')
        );

        let resp = client
            .request(
                reqwest::Method::from_bytes(b"PROPFIND").unwrap(),
                &url,
            )
            .basic_auth(&self.username, Some(&self.password))
            .header("Depth", "1")
            .send()
            .map_err(|e| format!("List failed: {}", e))?;

        if resp.status().is_success() || resp.status().as_u16() == 207 {
            let body = resp.text().map_err(|e| e.to_string())?;
            // Simple parsing: extract href values from XML response
            let mut files = Vec::new();
            for line in body.lines() {
                if line.contains("<D:href>") || line.contains("<d:href>") {
                    if let Some(start) = line.find("<D:href>").or(line.find("<d:href>")) {
                        let rest = &line[start..];
                        if let Some(s) = rest.find('>').map(|p| &rest[p + 1..]) {
                            if let Some(end) = s.find("</") {
                                let path = &s[..end];
                                if !path.ends_with("/") && !path.is_empty() {
                                    files.push(path.to_string());
                                }
                            }
                        }
                    }
                }
            }
            Ok(files)
        } else {
            Err(format!("List failed: HTTP {}", resp.status()))
        }
    }
}

// ─── LAN P2P ───────────────────────────────────────────────────────────────────

/// Message types for LAN P2P protocol
pub const MSG_HANDSHAKE: u32 = 0x01;
pub const MSG_CLIP_NEW: u32 = 0x02;
pub const MSG_CLIP_DELETE: u32 = 0x03;
pub const MSG_SYNC_REQUEST: u32 = 0x04;
pub const MSG_SYNC_RESPONSE: u32 = 0x05;
pub const MSG_PING: u32 = 0x06;

/// Device info exchanged during handshake
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub version: String,
}

/// LAN peer state
#[derive(Debug, Clone)]
pub struct LANPeer {
    pub id: String,
    pub name: String,
    pub ip: String,
    pub port: u16,
    pub connected: bool,
}

/// Send a framed message to a TCP stream
pub fn send_message(stream: &mut TcpStream, msg_type: u32, payload: &[u8]) -> Result<(), String> {
    let len = payload.len() as u32;
    let mut header = [0u8; 8];
    header[..4].copy_from_slice(&len.to_le_bytes());
    header[4..].copy_from_slice(&msg_type.to_le_bytes());

    stream
        .write_all(&header)
        .map_err(|e| format!("Write header failed: {}", e))?;
    stream
        .write_all(payload)
        .map_err(|e| format!("Write payload failed: {}", e))?;
    stream.flush().map_err(|e| e.to_string())?;
    Ok(())
}

/// Receive a framed message from a TCP stream
pub fn recv_message(stream: &mut TcpStream) -> Result<(u32, Vec<u8>), String> {
    let mut header = [0u8; 8];
    stream
        .read_exact(&mut header)
        .map_err(|e| format!("Read header failed: {}", e))?;

    let len = u32::from_le_bytes(header[..4].try_into().unwrap());
    let msg_type = u32::from_le_bytes(header[4..].try_into().unwrap());

    let mut payload = vec![0u8; len as usize];
    stream
        .read_exact(&mut payload)
        .map_err(|e| format!("Read payload failed: {}", e))?;

    Ok((msg_type, payload))
}
