use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::models::{LanItem, LanPeer};

pub const LAN_UDP_PORT: u16 = 45888;
pub const LAN_TCP_PORT: u16 = 45889;
const CHUNK_SIZE: usize = 64 * 1024; // 64 KB streaming buffer (constant low RAM!)
const MAX_HEADER_BYTES: usize = 64 * 1024;

#[derive(Debug, Clone)]
pub enum LanEvent {
    PeersUpdated,
    ItemAdded(LanItem),
    Toast(String),
}

#[derive(Debug, Serialize, Deserialize)]
struct UdpBeacon {
    id: String,
    name: String,
    tcp_port: u16,
}

#[derive(Debug, Serialize, Deserialize)]
struct TcpHeader {
    kind: String, // "note" | "file"
    sender_id: String,
    sender_name: String,
    pin_hash: String,
    #[serde(default)]
    text: String,
    #[serde(default)]
    filename: String,
    #[serde(default)]
    size: u64,
}

struct LanInner {
    device_id: String,
    device_name: String,
    pin: String,
    tcp_port: u16,
    peers: HashMap<String, LanPeer>,
    items: Vec<LanItem>,
    items_path: PathBuf,
    downloads_dir: PathBuf,
}

#[derive(Clone)]
pub struct LanShareService {
    inner: Arc<Mutex<LanInner>>,
    notify: Arc<dyn Fn(LanEvent) + Send + Sync>,
}

fn hash_pin(pin: &str) -> String {
    let trimmed = pin.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut h = Sha256::new();
    h.update(b"PhyBrowser-LAN-");
    h.update(trimmed.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn default_device_name() -> String {
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "PhyBrowser-PC".to_string())
}

fn classify_file_kind(filename: &str) -> &'static str {
    let ext = Path::new(filename)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" => "image",
        "mp4" | "mkv" | "webm" | "mov" | "avi" | "m4v" => "video",
        _ => "file",
    }
}

fn sanitize_filename(raw: &str) -> String {
    let base = Path::new(raw)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file.bin");
    let clean: String = base
        .chars()
        .map(|c| {
            if c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    if clean.trim().is_empty() {
        "received_file.bin".to_string()
    } else {
        clean
    }
}

fn unique_dest_path(dir: &Path, filename: &str) -> PathBuf {
    let _ = fs::create_dir_all(dir);
    let safe = sanitize_filename(filename);
    let candidate = dir.join(&safe);
    if !candidate.exists() {
        return candidate;
    }
    let stem = Path::new(&safe)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("file");
    let ext = Path::new(&safe)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| format!(".{e}"))
        .unwrap_or_default();
    for i in 1..10_000 {
        let alt = dir.join(format!("{stem} ({i}){ext}"));
        if !alt.exists() {
            return alt;
        }
    }
    dir.join(format!("{stem}_{}{ext}", Uuid::new_v4().simple()))
}

impl LanShareService {
    pub fn start<F>(base_dir: &Path, custom_name: &str, pin: &str, notify: F) -> Self
    where
        F: Fn(LanEvent) + Send + Sync + 'static,
    {
        let device_id_path = base_dir.join(".device_id");
        let device_id = fs::read_to_string(&device_id_path)
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                let id = Uuid::new_v4().to_string();
                let _ = fs::write(&device_id_path, &id);
                id
            });

        let device_name = if custom_name.trim().is_empty() {
            default_device_name()
        } else {
            custom_name.trim().to_string()
        };

        let downloads_dir = dirs::download_dir()
            .unwrap_or_else(|| base_dir.join("downloads"))
            .join("PhyBrowser");
        let _ = fs::create_dir_all(&downloads_dir);

        let items_path = base_dir.join("lan_items.json");
        let items: Vec<LanItem> = fs::read_to_string(&items_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();

        // Bind TCP listener on LAN_TCP_PORT or fallback ephemeral port
        let listener = TcpListener::bind(("0.0.0.0", LAN_TCP_PORT))
            .or_else(|_| TcpListener::bind(("0.0.0.0", 0)))
            .ok();
        let tcp_port = listener
            .as_ref()
            .and_then(|l| l.local_addr().ok())
            .map(|a| a.port())
            .unwrap_or(LAN_TCP_PORT);

        let inner = Arc::new(Mutex::new(LanInner {
            device_id,
            device_name,
            pin: pin.trim().to_string(),
            tcp_port,
            peers: HashMap::new(),
            items,
            items_path,
            downloads_dir,
        }));

        let svc = Self {
            inner,
            notify: Arc::new(notify),
        };

        if let Some(l) = listener {
            svc.spawn_tcp_server(l);
        }
        svc.spawn_udp_discovery();
        svc
    }

    pub fn update_identity(&self, name: &str, pin: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.device_name = if name.trim().is_empty() {
                default_device_name()
            } else {
                name.trim().to_string()
            };
            g.pin = pin.trim().to_string();
        }
    }

    pub fn info(&self) -> (String, u16, bool) {
        if let Ok(g) = self.inner.lock() {
            (g.device_name.clone(), g.tcp_port, !g.pin.is_empty())
        } else {
            ("PhyBrowser".to_string(), LAN_TCP_PORT, false)
        }
    }

    pub fn peers(&self) -> Vec<LanPeer> {
        let now = Utc::now().timestamp();
        if let Ok(mut g) = self.inner.lock() {
            g.peers.retain(|_, p| p.is_manual || now - p.last_seen <= 15);
            let mut list: Vec<LanPeer> = g.peers.values().cloned().collect();
            list.sort_by(|a, b| a.name.cmp(&b.name));
            list
        } else {
            Vec::new()
        }
    }

    pub fn items(&self) -> Vec<LanItem> {
        if let Ok(g) = self.inner.lock() {
            g.items.clone()
        } else {
            Vec::new()
        }
    }

    pub fn add_manual_peer(&self, ip: String, port: Option<u16>, name: Option<String>) {
        let clean_ip = ip.trim().to_string();
        if clean_ip.is_empty() {
            return;
        }
        let tcp_port = port.unwrap_or(LAN_TCP_PORT);
        let peer_name = name
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| format!("Manual ({clean_ip})"));
        let key = format!("manual_{clean_ip}:{tcp_port}");
        if let Ok(mut g) = self.inner.lock() {
            g.peers.insert(
                key.clone(),
                LanPeer {
                    id: key,
                    name: peer_name,
                    ip: clean_ip,
                    tcp_port,
                    is_manual: true,
                    last_seen: Utc::now().timestamp(),
                },
            );
        }
        (self.notify)(LanEvent::PeersUpdated);
    }

    pub fn delete_item(&self, item_id: &str) {
        if let Ok(mut g) = self.inner.lock() {
            g.items.retain(|i| i.id != item_id);
            Self::save_items_locked(&g);
        }
    }

    pub fn clear_items(&self) {
        if let Ok(mut g) = self.inner.lock() {
            g.items.clear();
            Self::save_items_locked(&g);
        }
    }

    fn save_items_locked(g: &LanInner) {
        if let Ok(json) = serde_json::to_string_pretty(&g.items) {
            let _ = fs::write(&g.items_path, json);
        }
    }

    fn record_item(&self, item: LanItem) {
        if let Ok(mut g) = self.inner.lock() {
            g.items.insert(0, item.clone());
            if g.items.len() > 100 {
                g.items.truncate(100);
            }
            Self::save_items_locked(&g);
        }
        (self.notify)(LanEvent::ItemAdded(item));
    }

    fn spawn_tcp_server(&self, listener: TcpListener) {
        let svc = self.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let svc_conn = svc.clone();
                thread::spawn(move || {
                    svc_conn.handle_incoming_tcp(stream);
                });
            }
        });
    }

    fn handle_incoming_tcp(&self, mut stream: TcpStream) {
        let peer_ip = stream
            .peer_addr()
            .map(|a| a.ip().to_string())
            .unwrap_or_else(|_| "unknown".to_string());
        let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));

        let mut len_buf = [0u8; 4];
        if stream.read_exact(&mut len_buf).is_err() {
            return;
        }
        let header_len = u32::from_be_bytes(len_buf) as usize;
        if header_len == 0 || header_len > MAX_HEADER_BYTES {
            let _ = stream.write_all(b"ERR:Invalid header\n");
            return;
        }

        let mut hbuf = vec![0u8; header_len];
        if stream.read_exact(&mut hbuf).is_err() {
            return;
        }
        let Ok(header) = serde_json::from_slice::<TcpHeader>(&hbuf) else {
            let _ = stream.write_all(b"ERR:Bad JSON\n");
            return;
        };

        let (expected_pin_hash, downloads_dir) = if let Ok(g) = self.inner.lock() {
            (hash_pin(&g.pin), g.downloads_dir.clone())
        } else {
            return;
        };

        if !expected_pin_hash.is_empty() && header.pin_hash != expected_pin_hash {
            let _ = stream.write_all(b"ERR:PIN salah atau diperlukan\n");
            (self.notify)(LanEvent::Toast(format!(
                "Kiriman dari {} ditolak (PIN salah)",
                header.sender_name
            )));
            return;
        }

        if header.kind == "note" {
            let _ = stream.write_all(b"OK\n");
            let item = LanItem {
                id: Uuid::new_v4().to_string(),
                direction: "in".to_string(),
                kind: "note".to_string(),
                peer_name: header.sender_name.clone(),
                peer_ip,
                text: header.text,
                filename: String::new(),
                file_path: String::new(),
                size_bytes: 0,
                created_at: Utc::now().to_rfc3339(),
            };
            self.record_item(item);
            return;
        }

        if header.kind == "file" {
            let dest = unique_dest_path(&downloads_dir, &header.filename);
            let Ok(mut out_file) = File::create(&dest) else {
                let _ = stream.write_all(b"ERR:Gagal membuat file\n");
                return;
            };

            let mut remaining = header.size;
            let mut buf = vec![0u8; CHUNK_SIZE];
            let mut ok = true;
            while remaining > 0 {
                let to_read = (remaining as usize).min(CHUNK_SIZE);
                match stream.read(&mut buf[..to_read]) {
                    Ok(0) => {
                        ok = false;
                        break;
                    }
                    Ok(n) => {
                        if out_file.write_all(&buf[..n]).is_err() {
                            ok = false;
                            break;
                        }
                        remaining -= n as u64;
                    }
                    Err(_) => {
                        ok = false;
                        break;
                    }
                }
            }
            let _ = out_file.flush();

            if !ok {
                let _ = fs::remove_file(&dest);
                let _ = stream.write_all(b"ERR:Transfer terputus\n");
                return;
            }

            let _ = stream.write_all(b"OK\n");
            let saved_name = dest
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or(&header.filename)
                .to_string();
            let kind = classify_file_kind(&saved_name).to_string();
            let item = LanItem {
                id: Uuid::new_v4().to_string(),
                direction: "in".to_string(),
                kind,
                peer_name: header.sender_name,
                peer_ip,
                text: header.text,
                filename: saved_name,
                file_path: dest.to_string_lossy().to_string(),
                size_bytes: header.size,
                created_at: Utc::now().to_rfc3339(),
            };
            self.record_item(item);
        }
    }

    fn spawn_udp_discovery(&self) {
        let svc = self.clone();
        // Listener + periodic broadcaster
        thread::spawn(move || {
            let recv_sock = UdpSocket::bind(("0.0.0.0", LAN_UDP_PORT)).ok();
            if let Some(ref s) = recv_sock {
                let _ = s.set_read_timeout(Some(Duration::from_millis(800)));
            }
            let send_sock = UdpSocket::bind(("0.0.0.0", 0)).ok();
            if let Some(ref s) = send_sock {
                let _ = s.set_broadcast(true);
            }

            let mut last_broadcast = std::time::Instant::now() - Duration::from_secs(10);
            let mut buf = [0u8; 2048];

            loop {
                // Broadcast our presence every 3 seconds
                if last_broadcast.elapsed() >= Duration::from_secs(3) {
                    last_broadcast = std::time::Instant::now();
                    if let Some(ref s) = send_sock {
                        let beacon = if let Ok(g) = svc.inner.lock() {
                            Some(UdpBeacon {
                                id: g.device_id.clone(),
                                name: g.device_name.clone(),
                                tcp_port: g.tcp_port,
                            })
                        } else {
                            None
                        };
                        if let Some(b) = beacon {
                            if let Ok(payload) = serde_json::to_vec(&b) {
                                let _ = s.send_to(&payload, ("255.255.255.255", LAN_UDP_PORT));
                            }
                        }
                    }
                }

                // Listen for incoming beacons
                if let Some(ref s) = recv_sock {
                    match s.recv_from(&mut buf) {
                        Ok((n, addr)) => {
                            if let Ok(b) = serde_json::from_slice::<UdpBeacon>(&buf[..n]) {
                                let mut changed = false;
                                if let Ok(mut g) = svc.inner.lock() {
                                    if b.id != g.device_id {
                                        let ip = addr.ip().to_string();
                                        let now = Utc::now().timestamp();
                                        let is_new_or_changed = match g.peers.get(&b.id) {
                                            Some(existing) => {
                                                existing.name != b.name
                                                    || existing.ip != ip
                                                    || existing.tcp_port != b.tcp_port
                                            }
                                            None => true,
                                        };
                                        g.peers.insert(
                                            b.id.clone(),
                                            LanPeer {
                                                id: b.id,
                                                name: b.name,
                                                ip,
                                                tcp_port: b.tcp_port,
                                                is_manual: false,
                                                last_seen: now,
                                            },
                                        );
                                        changed = is_new_or_changed;
                                    }
                                }
                                if changed {
                                    (svc.notify)(LanEvent::PeersUpdated);
                                }
                            }
                        }
                        Err(_) => {
                            // Timeout; prune stale peers if any
                            let now = Utc::now().timestamp();
                            let mut pruned = false;
                            if let Ok(mut g) = svc.inner.lock() {
                                let before = g.peers.len();
                                g.peers.retain(|_, p| p.is_manual || now - p.last_seen <= 15);
                                pruned = g.peers.len() != before;
                            }
                            if pruned {
                                (svc.notify)(LanEvent::PeersUpdated);
                            }
                        }
                    }
                } else {
                    thread::sleep(Duration::from_secs(3));
                }
            }
        });
    }

    pub fn send_note(&self, target_ip: String, target_port: u16, target_name: String, text: String) {
        let svc = self.clone();
        thread::spawn(move || {
            let (sender_id, sender_name, pin_hash) = if let Ok(g) = svc.inner.lock() {
                (g.device_id.clone(), g.device_name.clone(), hash_pin(&g.pin))
            } else {
                return;
            };

            let header = TcpHeader {
                kind: "note".to_string(),
                sender_id,
                sender_name,
                pin_hash,
                text: text.clone(),
                filename: String::new(),
                size: 0,
            };

            match Self::send_tcp_payload(&target_ip, target_port, &header, None) {
                Ok(()) => {
                    svc.record_item(LanItem {
                        id: Uuid::new_v4().to_string(),
                        direction: "out".to_string(),
                        kind: "note".to_string(),
                        peer_name: target_name,
                        peer_ip: target_ip,
                        text,
                        filename: String::new(),
                        file_path: String::new(),
                        size_bytes: 0,
                        created_at: Utc::now().to_rfc3339(),
                    });
                }
                Err(e) => (svc.notify)(LanEvent::Toast(format!("Gagal kirim note: {e}"))),
            }
        });
    }

    pub fn send_file_path(
        &self,
        target_ip: String,
        target_port: u16,
        target_name: String,
        file_path: PathBuf,
    ) {
        let svc = self.clone();
        thread::spawn(move || {
            let Ok(meta) = fs::metadata(&file_path) else {
                (svc.notify)(LanEvent::Toast("File tidak ditemukan".to_string()));
                return;
            };
            let size = meta.len();
            let filename = file_path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file.bin")
                .to_string();

            let (sender_id, sender_name, pin_hash) = if let Ok(g) = svc.inner.lock() {
                (g.device_id.clone(), g.device_name.clone(), hash_pin(&g.pin))
            } else {
                return;
            };

            (svc.notify)(LanEvent::Toast(format!("Mengirim {filename} ke {target_name}...")));

            let header = TcpHeader {
                kind: "file".to_string(),
                sender_id,
                sender_name,
                pin_hash,
                text: String::new(),
                filename: filename.clone(),
                size,
            };

            match Self::send_tcp_payload(&target_ip, target_port, &header, Some(&file_path)) {
                Ok(()) => {
                    let kind = classify_file_kind(&filename).to_string();
                    svc.record_item(LanItem {
                        id: Uuid::new_v4().to_string(),
                        direction: "out".to_string(),
                        kind,
                        peer_name: target_name,
                        peer_ip: target_ip,
                        text: String::new(),
                        filename,
                        file_path: file_path.to_string_lossy().to_string(),
                        size_bytes: size,
                        created_at: Utc::now().to_rfc3339(),
                    });
                }
                Err(e) => (svc.notify)(LanEvent::Toast(format!("Gagal kirim file: {e}"))),
            }
        });
    }

    pub fn send_bytes(
        &self,
        target_ip: String,
        target_port: u16,
        target_name: String,
        filename: String,
        data_b64: String,
    ) {
        let svc = self.clone();
        thread::spawn(move || {
            let Ok(bytes) = B64.decode(data_b64.trim()) else {
                (svc.notify)(LanEvent::Toast("Data gambar/file tidak valid".to_string()));
                return;
            };
            let downloads_dir = if let Ok(g) = svc.inner.lock() {
                g.downloads_dir.clone()
            } else {
                return;
            };
            let sent_dir = downloads_dir.join("sent");
            let temp_path = unique_dest_path(&sent_dir, &filename);
            if fs::write(&temp_path, &bytes).is_err() {
                (svc.notify)(LanEvent::Toast("Gagal memproses file".to_string()));
                return;
            }
            svc.send_file_path(target_ip, target_port, target_name, temp_path);
        });
    }

    fn send_tcp_payload(
        target_ip: &str,
        target_port: u16,
        header: &TcpHeader,
        file_path: Option<&Path>,
    ) -> Result<(), String> {
        let addr_str = format!("{target_ip}:{target_port}");
        let addr: SocketAddr = addr_str
            .parse()
            .map_err(|_| format!("Alamat IP tidak valid: {addr_str}"))?;
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(5))
            .map_err(|e| format!("Tidak dapat terhubung ke {addr_str}: {e}"))?;
        let _ = stream.set_write_timeout(Some(Duration::from_secs(60)));
        let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));

        let header_bytes = serde_json::to_vec(header).map_err(|e| e.to_string())?;
        let len_prefix = (header_bytes.len() as u32).to_be_bytes();
        stream.write_all(&len_prefix).map_err(|e| e.to_string())?;
        stream.write_all(&header_bytes).map_err(|e| e.to_string())?;

        if let Some(path) = file_path {
            let f = File::open(path).map_err(|e| format!("Gagal baca file: {e}"))?;
            let mut reader = BufReader::with_capacity(CHUNK_SIZE, f);
            let mut buf = vec![0u8; CHUNK_SIZE];
            loop {
                let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                stream.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            }
        }
        let _ = stream.flush();

        let mut resp = [0u8; 256];
        let n = stream.read(&mut resp).unwrap_or(0);
        let reply = String::from_utf8_lossy(&resp[..n]).trim().to_string();
        if reply.starts_with("OK") || reply.is_empty() {
            Ok(())
        } else {
            Err(reply.trim_start_matches("ERR:").to_string())
        }
    }
}

/// Opens a native Windows File Open dialog to pick any video, image, or document
/// directly from disk (streams without loading the whole file into RAM).
pub fn pick_file_dialog(hwnd_raw: isize) -> Option<PathBuf> {
    use windows::core::{w, PWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let mut buffer = vec![0u16; 4096];
    let filter: Vec<u16> = "All Files (*.*)\0*.*\0Images & Videos\0*.png;*.jpg;*.jpeg;*.gif;*.webp;*.mp4;*.mkv;*.webm;*.mov;*.avi\0\0"
        .encode_utf16()
        .collect();

    let mut ofn = OPENFILENAMEW::default();
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = HWND(hwnd_raw as *mut core::ffi::c_void);
    ofn.lpstrFilter = windows::core::PCWSTR(filter.as_ptr());
    ofn.lpstrFile = PWSTR(buffer.as_mut_ptr());
    ofn.nMaxFile = buffer.len() as u32;
    ofn.lpstrTitle = w!("Pilih Gambar, Video, atau File untuk Dikirim");
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;

    unsafe {
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
            let path_str = String::from_utf16_lossy(&buffer[..end]);
            if !path_str.is_empty() {
                return Some(PathBuf::from(path_str));
            }
        }
    }
    None
}

/// Opens a file or its containing folder in Windows Explorer.
pub fn open_path_in_shell(path_str: &str) {
    use windows::core::{w, PCWSTR};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    let wide: Vec<u16> = path_str.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}
