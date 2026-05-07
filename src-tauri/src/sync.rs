//! ClipRay Sync Module
//! Handles WebDAV cloud sync and LAN P2P sync with end-to-end encryption.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, SocketAddr};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// mDNS service type for ClipRay
const SERVICE_TYPE: &str = "_clipray._tcp.local.";
/// Default TCP listening port (0 = auto-select)
#[allow(dead_code)]
const DEFAULT_PORT: u16 = 52413;
/// ClipRay protocol version
const PROTOCOL_VERSION: &str = "1.0.0";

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
    pub device_id: String,
    pub encryption_password: String,
}

impl Default for SyncConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            webdav: WebDAVConfig::default(),
            lan_enabled: false,
            device_name: "ClipRay Device".to_string(),
            device_id: uuid::Uuid::new_v4().to_string(),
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
#[allow(dead_code)]
pub const MSG_CLIP_NEW: u32 = 0x02;
#[allow(dead_code)]
pub const MSG_CLIP_DELETE: u32 = 0x03;
pub const MSG_SYNC_REQUEST: u32 = 0x04;
pub const MSG_SYNC_RESPONSE: u32 = 0x05;
#[allow(dead_code)]
pub const MSG_PING: u32 = 0x06;

/// Device info exchanged during handshake
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub version: String,
}

/// LAN peer state
#[derive(Debug, Clone, Serialize, Deserialize)]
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

/// Handle for the LAN sync service (communicates from commands to sync thread)
#[allow(dead_code)]
#[derive(Clone)]
pub struct SyncHandle {
    pub trigger_tx: std::sync::mpsc::Sender<super::SyncEvent>,
}

#[allow(dead_code)]
impl SyncHandle {
    pub fn new(tx: std::sync::mpsc::Sender<super::SyncEvent>) -> Self {
        Self { trigger_tx: tx }
    }

    pub fn trigger_sync(&self) {
        let _ = self.trigger_tx.send(super::SyncEvent::Trigger);
    }
}

/// LAN sync service that manages mDNS discovery and TCP connections
pub struct LANService {
    pub daemon: mdns_sd::ServiceDaemon,
    pub device_id: String,
    pub device_name: String,
    pub listen_port: u16,
    pub listener: Option<TcpListener>,
    pub peers: Arc<Mutex<HashMap<String, LANPeer>>>,
    pub service_name: Option<String>,
}

impl LANService {
    /// Create a new LAN service
    pub fn new(device_id: String, device_name: String) -> Result<Self, String> {
        let daemon = mdns_sd::ServiceDaemon::new()
            .map_err(|e| format!("Failed to create mDNS daemon: {}", e))?;
        Ok(Self {
            daemon,
            device_id,
            device_name,
            listen_port: 0,
            listener: None,
            peers: Arc::new(Mutex::new(HashMap::new())),
            service_name: None,
        })
    }

    /// Start the TCP listener on the given port (0 = auto)
    pub fn start_listener(&mut self, port: u16) -> Result<u16, String> {
        let addr = SocketAddr::from(([0, 0, 0, 0], port));
        let listener = TcpListener::bind(addr)
            .map_err(|e| format!("Failed to bind TCP listener: {}", e))?;
        let actual_port = listener.local_addr()
            .map_err(|e| e.to_string())?
            .port();
        listener.set_nonblocking(true)
            .map_err(|e| e.to_string())?;
        self.listen_port = actual_port;
        self.listener = Some(listener);
        Ok(actual_port)
    }

    /// Register this device as an mDNS service
    pub fn advertise(&mut self) -> Result<(), String> {
        use mdns_sd::ServiceInfo;

        let instance_name = format!("ClipRay-{}", &self.device_id[..8]);
        let hostname = hostname::get()
            .map(|h| h.to_string_lossy().into_owned())
            .unwrap_or_else(|_| "localhost".to_string());

        let props = [
            ("id", self.device_id.as_str()),
            ("v", PROTOCOL_VERSION),
        ];

        let service_info = ServiceInfo::new(
            SERVICE_TYPE,
            &instance_name,
            &format!("{}.local.", hostname),
            "0.0.0.0",
            self.listen_port,
            &props[..],
        ).map_err(|e| format!("Failed to create service info: {}", e))?;

        self.daemon.register(service_info)
            .map_err(|e| format!("Failed to register mDNS service: {}", e))?;
        self.service_name = Some(format!("{}.{}", instance_name, SERVICE_TYPE));
        println!("LAN: advertised as {}", instance_name);
        Ok(())
    }

    /// Stop advertising the mDNS service
    pub fn unadvertise(&mut self) {
        if let Some(name) = self.service_name.take() {
            let _ = self.daemon.unregister(&name);
            println!("LAN: stopped advertising {}", name);
        }
    }

    /// Browse for other ClipRay devices on the LAN
    pub fn browse(&self) -> Result<HashMap<String, LANPeer>, String> {
        let receiver = self.daemon.browse(SERVICE_TYPE)
            .map_err(|e| format!("Failed to browse: {}", e))?;

        let mut discovered = HashMap::new();

        // Collect discoveries for 5 seconds using try_recv
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while std::time::Instant::now() < deadline {
            match receiver.try_recv() {
                Ok(event) => {
                    if let mdns_sd::ServiceEvent::ServiceResolved(info) = event {
                        if let Some(peer) = self.parse_peer(&info) {
                            discovered.insert(peer.id.clone(), peer);
                        }
                    }
                }
                Err(flume::TryRecvError::Empty) => {
                    thread::sleep(Duration::from_millis(50));
                    continue;
                }
                Err(_) => break,
            }
        }

        // Update peers map
        let mut peers = self.peers.lock().map_err(|e| e.to_string())?;
        for (id, peer) in &discovered {
            if id != &self.device_id {
                peers.insert(id.clone(), peer.clone());
            }
        }

        Ok(discovered)
    }

    fn parse_peer(&self, info: &mdns_sd::ServiceInfo) -> Option<LANPeer> {
        let peer_id = info.get_property_val_str("id")?.to_string();
        let port = info.get_port();

        // Try to get first IPv4 address
        let addresses = info.get_addresses_v4();
        let ip = addresses
            .iter()
            .next()
            .map(|a| a.to_string())
            .unwrap_or_else(|| {
                info.get_hostname().replace(".local.", "")
            });

        Some(LANPeer {
            id: peer_id,
            name: info.get_fullname().to_string(),
            ip,
            port,
            connected: false,
        })
    }

    /// Accept incoming TCP connections (non-blocking)
    pub fn accept(&mut self) -> Option<Result<TcpStream, std::io::Error>> {
        self.listener.as_mut()?.accept().ok().map(|(s, _)| Ok(s))
    }

    /// Connect to a peer and perform handshake + full sync
    pub fn sync_with_peer(
        &self,
        peer: &LANPeer,
        encryption_key: &[u8; 32],
        data_dir: &std::path::Path,
    ) -> Result<(), String> {
        if peer.ip.is_empty() || peer.port == 0 {
            return Err("Invalid peer address".to_string());
        }

        let addr = format!("{}:{}", peer.ip, peer.port);
        let mut stream = TcpStream::connect_timeout(
            &addr.parse::<SocketAddr>().map_err(|e| format!("Invalid address: {}", e))?,
            Duration::from_secs(5),
        ).map_err(|e| format!("Connection failed: {}", e))?;

        stream.set_read_timeout(Some(Duration::from_secs(30)))
            .map_err(|e| e.to_string())?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))
            .map_err(|e| e.to_string())?;

        // Send handshake
        let device_info = DeviceInfo {
            id: self.device_id.clone(),
            name: self.device_name.clone(),
            version: PROTOCOL_VERSION.to_string(),
        };
        let handshake_json = serde_json::to_string(&device_info)
            .map_err(|e| e.to_string())?;
        send_message(&mut stream, MSG_HANDSHAKE, handshake_json.as_bytes())?;

        // Receive handshake response
        let (msg_type, _) = recv_message(&mut stream)?;
        if msg_type != MSG_HANDSHAKE {
            return Err(format!("Expected HANDSHAKE, got {}", msg_type));
        }
        println!("LAN: connected to peer {} ({})", peer.name, peer.id);

        // Full sync: send SYNC_REQUEST with our clips, receive SYNC_RESPONSE
        self.perform_sync_exchange(&mut stream, encryption_key, data_dir, false)
    }

    /// Connect and sync (used by manual connect command)
    pub fn connect_and_sync(
        &mut self,
        peer: &LANPeer,
        encryption_key: &[u8; 32],
        data_dir: &std::path::Path,
    ) -> Result<String, String> {
        if peer.ip.is_empty() || peer.port == 0 {
            return Err("Invalid peer address".to_string());
        }

        let addr = format!("{}:{}", peer.ip, peer.port);
        let mut stream = TcpStream::connect_timeout(
            &addr.parse::<SocketAddr>().map_err(|e| format!("Invalid address: {}", e))?,
            Duration::from_secs(5),
        ).map_err(|e| format!("Connection failed: {}", e))?;

        stream.set_read_timeout(Some(Duration::from_secs(30)))
            .map_err(|e| e.to_string())?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))
            .map_err(|e| e.to_string())?;

        // Handshake
        let device_info = DeviceInfo {
            id: self.device_id.clone(),
            name: self.device_name.clone(),
            version: PROTOCOL_VERSION.to_string(),
        };
        let handshake_json = serde_json::to_string(&device_info)
            .map_err(|e| e.to_string())?;
        send_message(&mut stream, MSG_HANDSHAKE, handshake_json.as_bytes())?;
        let (msg_type, _) = recv_message(&mut stream)?;
        if msg_type != MSG_HANDSHAKE {
            return Err(format!("Handshake failed: expected HANDSHAKE, got {}", msg_type));
        }

        // Perform sync
        self.perform_sync_exchange(&mut stream, encryption_key, data_dir, false)?;

        Ok(format!("Connected to {}:{}", peer.ip, peer.port))
    }

    /// Perform the sync exchange: send local clips, receive remote clips
    fn perform_sync_exchange(
        &self,
        stream: &mut TcpStream,
        encryption_key: &[u8; 32],
        data_dir: &std::path::Path,
        _is_server: bool,
    ) -> Result<(), String> {
        use crate::db::Database;

        let db = Database::new(&data_dir.to_path_buf())
            .map_err(|e| format!("DB error: {}", e))?;

        // Export our clips to JSON
        let clips_json = db.export_clips_json()?;
        let encrypted = encrypt(clips_json.as_bytes(), encryption_key);

        // Send SYNC_REQUEST with encrypted clips
        send_message(stream, MSG_SYNC_REQUEST, &encrypted)?;

        // Receive SYNC_RESPONSE
        let (msg_type, payload) = recv_message(stream)?;
        if msg_type == MSG_SYNC_RESPONSE {
            // Decrypt and import remote clips
            let remote_json = decrypt(&payload, encryption_key)?;
            let imported = db.import_clips(std::str::from_utf8(&remote_json)
                .map_err(|_| "Invalid UTF-8 in remote data")?)?;
            println!("LAN: imported {} clips from peer", imported);
        } else if msg_type == MSG_SYNC_REQUEST {
            // Peer is also sending clips — we're the one who responds first
            // This happens when we're the one who initiated
            // Just import their clips and send ours back
            let remote_json = decrypt(&payload, encryption_key)?;
            let imported = db.import_clips(std::str::from_utf8(&remote_json)
                .map_err(|_| "Invalid UTF-8")?)?;

            // Send our clips back
            let clips_json = db.export_clips_json()?;
            let encrypted = encrypt(clips_json.as_bytes(), encryption_key);
            send_message(stream, MSG_SYNC_RESPONSE, &encrypted)?;
            println!("LAN: imported {} clips, sent {} clips back", imported, imported);
        }

        Ok(())
    }

    /// Handle an incoming connection from a peer
    pub fn handle_incoming(
        stream: &mut TcpStream,
        device_id: &str,
        device_name: &str,
    ) -> Result<(), String> {
        stream.set_read_timeout(Some(Duration::from_secs(30)))
            .map_err(|e| e.to_string())?;
        stream.set_write_timeout(Some(Duration::from_secs(30)))
            .map_err(|e| e.to_string())?;

        // Receive handshake
        let (msg_type, _payload) = recv_message(stream)?;
        if msg_type != MSG_HANDSHAKE {
            return Err(format!("Expected HANDSHAKE, got {}", msg_type));
        }

        // Respond with our info
        let device_info = DeviceInfo {
            id: device_id.to_string(),
            name: device_name.to_string(),
            version: PROTOCOL_VERSION.to_string(),
        };
        let handshake_json = serde_json::to_string(&device_info)
            .map_err(|e| e.to_string())?;
        send_message(stream, MSG_HANDSHAKE, handshake_json.as_bytes())?;

        Ok(())
    }
}

