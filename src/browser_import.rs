use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::models::{Bookmark, HistoryItem, PasswordEntry};

#[derive(Debug, Clone, Serialize)]
pub struct DetectedBrowserProfile {
    pub browser: String,
    pub profile_name: String,
    pub path: String,
    pub has_bookmarks: bool,
    pub has_history: bool,
}

fn read_chromium_profile_names(user_data_dir: &Path) -> std::collections::HashMap<String, String> {
    let mut map = std::collections::HashMap::new();
    let local_state = user_data_dir.join("Local State");
    if let Ok(raw) = fs::read_to_string(local_state) {
        if let Ok(v) = serde_json::from_str::<Value>(&raw) {
            if let Some(cache) = v
                .get("profile")
                .and_then(|p| p.get("info_cache"))
                .and_then(|c| c.as_object())
            {
                for (dir_name, info) in cache {
                    if let Some(name) = info.get("name").and_then(|n| n.as_str()) {
                        if !name.trim().is_empty() {
                            map.insert(dir_name.clone(), name.trim().to_string());
                        }
                    }
                }
            }
        }
    }
    map
}

pub fn scan_chromium_profiles() -> Vec<DetectedBrowserProfile> {
    let mut out = Vec::new();
    let mut roots: Vec<(&str, PathBuf, bool)> = Vec::new();

    if let Some(local) = dirs::data_local_dir() {
        roots.push(("Google Chrome", local.join("Google").join("Chrome").join("User Data"), false));
        roots.push(("Microsoft Edge", local.join("Microsoft").join("Edge").join("User Data"), false));
        roots.push(("Brave", local.join("BraveSoftware").join("Brave-Browser").join("User Data"), false));
    }
    if let Some(roaming) = dirs::config_dir() {
        roots.push(("Opera", roaming.join("Opera Software").join("Opera Stable"), true));
        roots.push(("Opera GX", roaming.join("Opera Software").join("Opera GX Stable"), true));
    }

    for (browser, base, is_single) in roots {
        if !base.exists() {
            continue;
        }
        if is_single {
            let has_bm = base.join("Bookmarks").exists();
            let has_hist = base.join("History").exists();
            if has_bm || has_hist {
                out.push(DetectedBrowserProfile {
                    browser: browser.to_string(),
                    profile_name: "Default".to_string(),
                    path: base.to_string_lossy().to_string(),
                    has_bookmarks: has_bm,
                    has_history: has_hist,
                });
            }
            continue;
        }

        let name_map = read_chromium_profile_names(&base);
        if let Ok(entries) = fs::read_dir(&base) {
            for entry in entries.flatten() {
                let p = entry.path();
                if !p.is_dir() {
                    continue;
                }
                let dir_name = entry.file_name().to_string_lossy().to_string();
                if dir_name != "Default" && !dir_name.starts_with("Profile ") {
                    continue;
                }
                let has_bm = p.join("Bookmarks").exists();
                let has_hist = p.join("History").exists();
                if !has_bm && !has_hist {
                    continue;
                }
                let prof_name = name_map
                    .get(&dir_name)
                    .cloned()
                    .unwrap_or_else(|| dir_name.clone());
                out.push(DetectedBrowserProfile {
                    browser: browser.to_string(),
                    profile_name: prof_name,
                    path: p.to_string_lossy().to_string(),
                    has_bookmarks: has_bm,
                    has_history: has_hist,
                });
            }
        }
    }

    out
}

fn collect_bookmarks_node(
    node: &Value,
    folder: &str,
    out: &mut Vec<(String, String, String)>,
) {
    let typ = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if typ == "url" {
        let title = node.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        let url = node.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
        if url.starts_with("http://") || url.starts_with("https://") {
            let t = if title.is_empty() { url } else { title };
            out.push((t.to_string(), url.to_string(), folder.to_string()));
        }
        return;
    }
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        let node_name = node.get("name").and_then(|v| v.as_str()).unwrap_or("").trim();
        let next_folder = if node_name.is_empty()
            || node_name.eq_ignore_ascii_case("Bookmarks bar")
            || node_name.eq_ignore_ascii_case("Other bookmarks")
            || node_name.eq_ignore_ascii_case("Mobile bookmarks")
        {
            folder.to_string()
        } else {
            node_name.to_string()
        };
        for child in children {
            collect_bookmarks_node(child, &next_folder, out);
        }
    }
}

pub fn import_chromium_bookmarks(
    profile_dir: &Path,
    target_profile_id: &str,
    bookmarks: &mut Vec<Bookmark>,
) -> Result<usize, String> {
    let bm_path = profile_dir.join("Bookmarks");
    let raw = fs::read_to_string(&bm_path)
        .map_err(|e| format!("Gagal membaca Bookmarks: {e}"))?;
    let val: Value =
        serde_json::from_str(&raw).map_err(|e| format!("Format Bookmarks tidak valid: {e}"))?;

    let mut extracted = Vec::new();
    if let Some(roots) = val.get("roots").and_then(|v| v.as_object()) {
        for (_, root_node) in roots {
            collect_bookmarks_node(root_node, "Imported", &mut extracted);
        }
    }

    let mut seen: HashSet<String> = bookmarks
        .iter()
        .filter(|b| b.profile_id == target_profile_id)
        .map(|b| b.url.trim_end_matches('/').to_ascii_lowercase())
        .collect();

    let mut added = 0usize;
    for (title, url, folder) in extracted {
        let key = url.trim_end_matches('/').to_ascii_lowercase();
        if seen.contains(&key) {
            continue;
        }
        seen.insert(key);
        bookmarks.push(Bookmark {
            id: Uuid::new_v4().to_string(),
            profile_id: target_profile_id.to_string(),
            title,
            url,
            favicon: String::new(),
            thumbnail: String::new(),
            folder: if folder.is_empty() {
                "Imported".to_string()
            } else {
                folder
            },
            created_at: Utc::now().to_rfc3339(),
        });
        added += 1;
    }
    Ok(added)
}

fn webkit_us_to_rfc3339(webkit_us: i64) -> String {
    let unix_secs = (webkit_us / 1_000_000) - 11_644_473_600;
    DateTime::<Utc>::from_timestamp(unix_secs, 0)
        .map(|dt| dt.to_rfc3339())
        .unwrap_or_else(|| Utc::now().to_rfc3339())
}

pub fn import_chromium_history(
    profile_dir: &Path,
    target_profile_id: &str,
    history: &mut Vec<HistoryItem>,
) -> Result<usize, String> {
    let src = profile_dir.join("History");
    if !src.exists() {
        return Err("File History tidak ditemukan".to_string());
    }
    let tmp = std::env::temp_dir().join(format!("phy_hist_{}.db", Uuid::new_v4().simple()));
    fs::copy(&src, &tmp).map_err(|e| format!("Gagal menyalin database History: {e}"))?;

    let res = (|| -> Result<usize, String> {
        let conn = Connection::open_with_flags(&tmp, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("Gagal membuka database History: {e}"))?;
        let mut stmt = conn
            .prepare("SELECT url, title, last_visit_time, visit_count FROM urls WHERE url LIKE 'http%' ORDER BY last_visit_time DESC LIMIT 1000")
            .map_err(|e| format!("Gagal membaca tabel urls: {e}"))?;
        let rows = stmt
            .query_map([], |row| {
                let u: String = row.get(0)?;
                let t: String = row.get::<_, Option<String>>(1)?.unwrap_or_default();
                let ts: i64 = row.get::<_, Option<i64>>(2)?.unwrap_or(0);
                let vc: u32 = row.get::<_, Option<u32>>(3)?.unwrap_or(1).max(1);
                Ok((u, t, ts, vc))
            })
            .map_err(|e| format!("Query History gagal: {e}"))?;

        let mut seen: HashSet<String> = history
            .iter()
            .filter(|h| h.profile_id == target_profile_id)
            .map(|h| h.url.trim_end_matches('/').to_ascii_lowercase())
            .collect();

        let mut added = 0usize;
        for row in rows.flatten() {
            let (url, title, ts, vc) = row;
            let key = url.trim_end_matches('/').to_ascii_lowercase();
            if seen.contains(&key) {
                continue;
            }
            seen.insert(key);
            history.push(HistoryItem {
                id: Uuid::new_v4().to_string(),
                profile_id: target_profile_id.to_string(),
                title: if title.trim().is_empty() {
                    url.clone()
                } else {
                    title
                },
                url,
                visited_at: webkit_us_to_rfc3339(ts),
                visit_count: vc,
            });
            added += 1;
        }
        Ok(added)
    })();

    let _ = fs::remove_file(&tmp);
    res
}

fn parse_csv_line(line: &str) -> Vec<String> {
    let mut fields = Vec::new();
    let mut cur = String::new();
    let mut in_quotes = false;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    cur.push('"');
                    chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                cur.push(ch);
            }
        } else if ch == '"' {
            in_quotes = true;
        } else if ch == ',' {
            fields.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(ch);
        }
    }
    fields.push(cur.trim().to_string());
    fields
}

pub fn pick_open_csv_dialog(hwnd_raw: isize) -> Option<PathBuf> {
    use windows::core::{w, PWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };

    let mut file_buf = vec![0u16; 520];
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: HWND(hwnd_raw as *mut std::ffi::c_void),
        lpstrFilter: w!("Password CSV (*.csv)\0*.csv\0All Files (*.*)\0*.*\0\0"),
        lpstrFile: PWSTR(file_buf.as_mut_ptr()),
        nMaxFile: file_buf.len() as u32,
        lpstrTitle: w!("Pilih File CSV Password (Chrome / Edge / Opera / Firefox)"),
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    unsafe {
        if GetOpenFileNameW(&mut ofn).as_bool() {
            let end = file_buf.iter().position(|&c| c == 0).unwrap_or(file_buf.len());
            let path_str = String::from_utf16_lossy(&file_buf[..end]);
            if !path_str.trim().is_empty() {
                return Some(PathBuf::from(path_str));
            }
        }
    }
    None
}

pub fn import_passwords_csv(
    csv_path: &Path,
    target_profile_id: &str,
    passwords: &mut Vec<PasswordEntry>,
) -> Result<usize, String> {
    let raw = fs::read_to_string(csv_path)
        .map_err(|e| format!("Gagal membaca file CSV: {e}"))?;
    let mut lines = raw.lines().filter(|l| !l.trim().is_empty());
    let Some(header_line) = lines.next() else {
        return Err("File CSV kosong".to_string());
    };
    let header_clean = header_line.trim_start_matches('\u{feff}');
    let headers: Vec<String> = parse_csv_line(header_clean)
        .into_iter()
        .map(|h| h.to_ascii_lowercase())
        .collect();

    let url_idx = headers.iter().position(|h| h == "url" || h == "origin");
    let name_idx = headers.iter().position(|h| h == "name" || h == "title");
    let user_idx = headers
        .iter()
        .position(|h| h == "username" || h == "user" || h == "login");
    let pass_idx = headers.iter().position(|h| h == "password" || h == "pass");

    let (Some(ui), Some(pi)) = (user_idx, pass_idx) else {
        return Err("Kolom username/password tidak ditemukan di CSV".to_string());
    };

    let mut seen: HashSet<(String, String)> = passwords
        .iter()
        .filter(|p| p.profile_id == target_profile_id)
        .map(|p| (p.domain.to_ascii_lowercase(), p.username.to_ascii_lowercase()))
        .collect();

    let mut added = 0usize;
    let now = Utc::now().to_rfc3339();
    for line in lines {
        let cols = parse_csv_line(line);
        let username = cols.get(ui).cloned().unwrap_or_default();
        let password = cols.get(pi).cloned().unwrap_or_default();
        if password.is_empty() {
            continue;
        }
        let raw_url = url_idx.and_then(|i| cols.get(i)).cloned().unwrap_or_default();
        let raw_name = name_idx.and_then(|i| cols.get(i)).cloned().unwrap_or_default();
        let domain = url::Url::parse(&raw_url)
            .ok()
            .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
            .unwrap_or_else(|| {
                if !raw_name.is_empty() {
                    raw_name.to_ascii_lowercase()
                } else {
                    raw_url.to_ascii_lowercase()
                }
            });
        if domain.is_empty() {
            continue;
        }
        let uname = if username.is_empty() {
            "(akun)".to_string()
        } else {
            username
        };
        let key = (domain.clone(), uname.to_ascii_lowercase());
        if seen.contains(&key) {
            continue;
        }
        seen.insert(key);
        passwords.push(PasswordEntry {
            id: Uuid::new_v4().to_string(),
            profile_id: target_profile_id.to_string(),
            domain,
            url: raw_url,
            username: uname,
            password,
            notes: "Imported CSV".to_string(),
            created_at: now.clone(),
            updated_at: now.clone(),
        });
        added += 1;
    }

    Ok(added)
}
