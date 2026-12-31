use std::fs;
use std::path::PathBuf;

use chrono::Utc;
use rand::Rng;
use uuid::Uuid;

use crate::crypto::{decrypt_json, derive_key, encrypt_json};
use crate::models::{
    BrowserSettings, PasswordEntry, PersistedState, PinnedApp, Profile, TabInfo,
};

pub struct Storage {
    base_dir: PathBuf,
    vault_key: [u8; 32],
}

impl Storage {
    pub fn new() -> Self {
        let base_dir = dirs::data_local_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("PhyBrowser");
        let _ = fs::create_dir_all(&base_dir);
        let _ = fs::create_dir_all(base_dir.join("profiles"));
        let _ = fs::create_dir_all(base_dir.join("sessions"));

        let key_path = base_dir.join(".vault.key");
        let secret = if let Ok(existing) = fs::read_to_string(&key_path) {
            existing.trim().to_string()
        } else {
            let mut bytes = [0u8; 32];
            rand::thread_rng().fill(&mut bytes);
            let generated: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
            let _ = fs::write(&key_path, &generated);
            generated
        };

        let vault_key = derive_key(&secret);

        Self {
            base_dir,
            vault_key,
        }
    }

    pub fn base_dir(&self) -> &std::path::Path {
        &self.base_dir
    }

    pub fn save_favbook_thumb(&self, id: &str, data_url: &str) -> String {
        use base64::Engine;
        let trimmed = data_url.trim();
        if trimmed.is_empty() {
            return String::new();
        }
        if !trimmed.starts_with("data:image/") {
            return trimmed.to_string();
        }
        let Some((_, b64)) = trimmed.split_once(',') else {
            return trimmed.to_string();
        };
        let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64.trim()) else {
            return trimmed.to_string();
        };
        let dir = self.base_dir.join("favbook_thumbs");
        let _ = fs::create_dir_all(&dir);
        let safe_id: String = id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let fname = format!("{safe_id}.jpg");
        if fs::write(dir.join(&fname), &bytes).is_ok() {
            format!("thumb:{fname}")
        } else {
            trimmed.to_string()
        }
    }

    pub fn resolve_favbook_thumb(&self, thumb: &str) -> String {
        use base64::Engine;
        if let Some(fname) = thumb.strip_prefix("thumb:") {
            let clean_name: String = fname
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
                .collect();
            let path = self.base_dir.join("favbook_thumbs").join(clean_name);
            if let Ok(bytes) = fs::read(path) {
                let b64 = base64::engine::general_purpose::STANDARD.encode(&bytes);
                return format!("data:image/jpeg;base64,{b64}");
            }
            return String::new();
        }
        thumb.to_string()
    }

    pub fn delete_favbook_thumb(&self, thumb: &str) {
        if let Some(fname) = thumb.strip_prefix("thumb:") {
            let clean_name: String = fname
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == '.')
                .collect();
            let _ = fs::remove_file(self.base_dir.join("favbook_thumbs").join(clean_name));
        }
    }

    pub fn cleanup_orphan_thumbs(&self, state: &PersistedState) {
        let dir = self.base_dir.join("favbook_thumbs");
        let Ok(entries) = fs::read_dir(&dir) else {
            return;
        };
        let mut active: std::collections::HashSet<String> = std::collections::HashSet::new();
        for f in &state.favorite_books {
            if let Some(fname) = f.thumbnail.strip_prefix("thumb:") {
                active.insert(fname.to_string());
            }
        }
        for b in &state.bookmarks {
            if let Some(fname) = b.thumbnail.strip_prefix("thumb:") {
                active.insert(fname.to_string());
            }
        }
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if !active.contains(name) {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
    }

    pub fn pick_save_backup_dialog(hwnd_raw: isize) -> Option<PathBuf> {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Controls::Dialogs::{
            GetSaveFileNameW, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT, OPENFILENAMEW,
        };
        let default_name = format!("phybrowser-backup-{}.phybackup", Utc::now().format("%Y%m%d"));
        let mut buffer = vec![0u16; 4096];
        for (i, u) in default_name.encode_utf16().enumerate() {
            if i + 1 < buffer.len() {
                buffer[i] = u;
            }
        }
        let filter: Vec<u16> = "PhyBrowser Backup (*.phybackup)\0*.phybackup\0JSON (*.json)\0*.json\0\0"
            .encode_utf16()
            .collect();
        let def_ext: Vec<u16> = "phybackup\0".encode_utf16().collect();
        let mut ofn = OPENFILENAMEW::default();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = HWND(hwnd_raw as *mut core::ffi::c_void);
        ofn.lpstrFilter = windows::core::PCWSTR(filter.as_ptr());
        ofn.lpstrFile = PWSTR(buffer.as_mut_ptr());
        ofn.nMaxFile = buffer.len() as u32;
        ofn.lpstrDefExt = windows::core::PCWSTR(def_ext.as_ptr());
        ofn.Flags = OFN_OVERWRITEPROMPT | OFN_NOCHANGEDIR;
        unsafe {
            if GetSaveFileNameW(&mut ofn).as_bool() {
                let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                return Some(PathBuf::from(String::from_utf16_lossy(&buffer[..len])));
            }
        }
        None
    }

    pub fn pick_open_html_dialog(hwnd_raw: isize) -> Option<PathBuf> {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Controls::Dialogs::{
            GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };
        let mut buffer = vec![0u16; 4096];
        let filter: Vec<u16> = "Bookmarks HTML (*.html;*.htm)\0*.html;*.htm\0\0"
            .encode_utf16()
            .collect();
        let mut ofn = OPENFILENAMEW::default();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = HWND(hwnd_raw as *mut core::ffi::c_void);
        ofn.lpstrFilter = windows::core::PCWSTR(filter.as_ptr());
        ofn.lpstrFile = PWSTR(buffer.as_mut_ptr());
        ofn.nMaxFile = buffer.len() as u32;
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        unsafe {
            if GetOpenFileNameW(&mut ofn).as_bool() {
                let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                return Some(PathBuf::from(String::from_utf16_lossy(&buffer[..len])));
            }
        }
        None
    }

    pub fn parse_bookmarks_html(html: &str) -> Vec<(String, String)> {
        let mut out = Vec::new();
        let lower = html.to_ascii_lowercase();
        let mut pos = 0usize;
        while let Some(rel_a) = lower[pos..].find("<a ") {
            let a_start = pos + rel_a;
            let Some(rel_gt) = lower[a_start..].find('>') else {
                break;
            };
            let tag_end = a_start + rel_gt;
            let attrs = &html[a_start..tag_end];
            let attrs_lower = &lower[a_start..tag_end];
            let Some(rel_close) = lower[tag_end + 1..].find("</a>") else {
                pos = tag_end + 1;
                continue;
            };
            let title_raw = html[tag_end + 1..tag_end + 1 + rel_close].trim();
            pos = tag_end + 1 + rel_close + 4;

            if let Some(href_idx) = attrs_lower.find("href=\"") {
                let rest = &attrs[href_idx + 6..];
                if let Some(end_q) = rest.find('"') {
                    let url = rest[..end_q].trim();
                    if url.starts_with("http://") || url.starts_with("https://") {
                        let title = title_raw
                            .replace("&amp;", "&")
                            .replace("&lt;", "<")
                            .replace("&gt;", ">")
                            .replace("&quot;", "\"");
                        out.push((
                            if title.is_empty() {
                                url.to_string()
                            } else {
                                title
                            },
                            url.to_string(),
                        ));
                    }
                }
            }
        }
        out
    }

    pub fn pick_open_backup_dialog(hwnd_raw: isize) -> Option<PathBuf> {
        use windows::core::PWSTR;
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::Controls::Dialogs::{
            GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };
        let mut buffer = vec![0u16; 4096];
        let filter: Vec<u16> = "PhyBrowser Backup (*.phybackup;*.json)\0*.phybackup;*.json\0\0"
            .encode_utf16()
            .collect();
        let mut ofn = OPENFILENAMEW::default();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = HWND(hwnd_raw as *mut core::ffi::c_void);
        ofn.lpstrFilter = windows::core::PCWSTR(filter.as_ptr());
        ofn.lpstrFile = PWSTR(buffer.as_mut_ptr());
        ofn.nMaxFile = buffer.len() as u32;
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        unsafe {
            if GetOpenFileNameW(&mut ofn).as_bool() {
                let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
                return Some(PathBuf::from(String::from_utf16_lossy(&buffer[..len])));
            }
        }
        None
    }

    pub fn shell_data_dir(&self) -> PathBuf {
        let dir = self.base_dir.join("shell_ui");
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn session_data_dir(&self, session_id: &str) -> PathBuf {
        let safe_id: String = session_id
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .collect();
        let dir = self.base_dir.join("sessions").join(safe_id);
        let _ = fs::create_dir_all(&dir);
        dir
    }

    pub fn delete_session_data_dir(&self, session_id: &str) {
        let dir = self.session_data_dir(session_id);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
    }

    pub fn delete_profile_data_dir(&self, profile_id: &str) {
        let dir = self.base_dir.join("profiles").join(profile_id);
        if dir.exists() {
            let _ = fs::remove_dir_all(&dir);
        }
        self.delete_session_data_dir(&format!("prof_{profile_id}"));
    }

    fn atomic_write_with_backup(path: &PathBuf, content: &str) {
        let tmp = path.with_extension("tmp");
        let bak = path.with_extension("bak");
        if fs::write(&tmp, content).is_ok() {
            if path.exists() {
                let _ = fs::copy(path, &bak);
            }
            if fs::rename(&tmp, path).is_err() {
                let _ = fs::write(path, content);
                let _ = fs::remove_file(&tmp);
            }
        }
    }

    pub fn load_state(&self) -> PersistedState {
        let path = self.base_dir.join("state.json");
        let bak = path.with_extension("bak");
        let candidates = [path, bak];
        for p in &candidates {
            if let Ok(raw) = fs::read_to_string(p) {
                match serde_json::from_str::<PersistedState>(&raw) {
                    Ok(mut state) => {
                        if state.profiles.is_empty() {
                            crate::logger::log_error("STORAGE", &format!("{} memiliki 0 profil", p.display()));
                            continue;
                        }
                    // Strip ephemeral profiles on cold start
                    state.profiles.retain(|pr| !pr.is_ephemeral);
                    if state.profiles.is_empty() {
                        continue;
                    }
                    // Ensure every pinned app has its own persistent session_id
                    for pr in &mut state.profiles {
                        for app in &mut pr.pinned_apps {
                            if app.session_id.is_empty() {
                                app.session_id = format!("app_{}", Uuid::new_v4().simple());
                            }
                        }
                    }
                    let valid_ids: std::collections::HashSet<String> =
                        state.profiles.iter().map(|pr| pr.id.clone()).collect();
                    if !state.settings.restore_session {
                        state.tabs.clear();
                    } else {
                        state.tabs.retain(|t| valid_ids.contains(&t.profile_id));
                        // Migrate any legacy tabs without session_id and mark background tabs sleeping
                        for t in &mut state.tabs {
                            if t.session_id.is_empty() {
                                t.session_id = if t.is_isolated || state.settings.isolate_per_tab {
                                    t.is_isolated = true;
                                    format!("tab_{}", Uuid::new_v4().simple())
                                } else {
                                    format!("prof_{}", t.profile_id)
                                };
                            }
                            t.is_loading = false;
                            if Some(t.id.as_str()) != state.active_tab_id.as_deref()
                                && !t.url.starts_with("phy://")
                            {
                                t.is_sleeping = true;
                            }
                        }
                    }
                    if !valid_ids.contains(&state.active_profile_id) {
                        state.active_profile_id = state.profiles[0].id.clone();
                    }
                    return state;
                    }
                    Err(e) => {
                        crate::logger::log_error(
                            "STORAGE",
                            &format!("Gagal parse {}: {e}", p.display()),
                        );
                    }
                }
            }
        }
        Self::default_state()
    }

    pub fn save_state(&self, state: &PersistedState) {
        let path = self.base_dir.join("state.json");
        if let Ok(json) = serde_json::to_string(state) {
            Self::atomic_write_with_backup(&path, &json);
        }
    }

    pub fn load_passwords(&self) -> Vec<PasswordEntry> {
        let path = self.base_dir.join("vault.enc");
        let bak = path.with_extension("bak");
        for p in [&path, &bak] {
            if let Ok(raw) = fs::read_to_string(p) {
                match decrypt_json::<Vec<PasswordEntry>>(&raw, &self.vault_key) {
                    Ok(entries) => return entries,
                    Err(e) => {
                        crate::logger::log_error(
                            "VAULT",
                            &format!("Gagal dekripsi {}: {e}", p.display()),
                        );
                    }
                }
            }
        }
        Vec::new()
    }

    pub fn save_passwords(&self, entries: &[PasswordEntry]) {
        let path = self.base_dir.join("vault.enc");
        if let Ok(encrypted) = encrypt_json(&entries, &self.vault_key) {
            Self::atomic_write_with_backup(&path, &encrypted);
        }
    }

    fn default_state() -> PersistedState {
        let now = Utc::now().to_rfc3339();
        let personal_id = "profile_personal".to_string();
        let work_id = "profile_work".to_string();
        let social_id = "profile_social".to_string();

        let profiles = vec![
            Profile {
                id: personal_id.clone(),
                name: "Personal".to_string(),
                icon: "🏠".to_string(),
                color: "#6366f1".to_string(),
                is_ephemeral: false,
                pinned_apps: vec![
                    PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title: "Google".to_string(),
                        custom_title: None,
                        url: "https://www.google.com".to_string(),
                        icon: "🔍".to_string(),
                        session_id: format!("app_{}", Uuid::new_v4().simple()),
                    },
                    PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title: "Gmail".to_string(),
                        custom_title: None,
                        url: "https://mail.google.com".to_string(),
                        icon: "✉️".to_string(),
                        session_id: format!("app_{}", Uuid::new_v4().simple()),
                    },
                    PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title: "YouTube".to_string(),
                        custom_title: None,
                        url: "https://www.youtube.com".to_string(),
                        icon: "▶️".to_string(),
                        session_id: format!("app_{}", Uuid::new_v4().simple()),
                    },
                ],
                blocker_enabled: true,
                pin_hash: None,
                emails: Vec::new(),
                dns_provider: String::new(),
                last_opened_at: Some(now.clone()),
                created_at: now.clone(),
            },
            Profile {
                id: work_id,
                name: "Work".to_string(),
                icon: "💼".to_string(),
                color: "#10b981".to_string(),
                is_ephemeral: false,
                pinned_apps: vec![
                    PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title: "Gmail Work".to_string(),
                        custom_title: None,
                        url: "https://mail.google.com".to_string(),
                        icon: "📧".to_string(),
                        session_id: format!("app_{}", Uuid::new_v4().simple()),
                    },
                    PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title: "GitHub".to_string(),
                        custom_title: None,
                        url: "https://github.com".to_string(),
                        icon: "🐙".to_string(),
                        session_id: format!("app_{}", Uuid::new_v4().simple()),
                    },
                    PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title: "Notion".to_string(),
                        custom_title: None,
                        url: "https://www.notion.so".to_string(),
                        icon: "📝".to_string(),
                        session_id: format!("app_{}", Uuid::new_v4().simple()),
                    },
                ],
                blocker_enabled: true,
                pin_hash: None,
                emails: Vec::new(),
                dns_provider: String::new(),
                last_opened_at: None,
                created_at: now.clone(),
            },
            Profile {
                id: social_id,
                name: "Social / WA".to_string(),
                icon: "💬".to_string(),
                color: "#ec4899".to_string(),
                is_ephemeral: false,
                pinned_apps: vec![
                    PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title: "WhatsApp".to_string(),
                        custom_title: None,
                        url: "https://web.whatsapp.com".to_string(),
                        icon: "💚".to_string(),
                        session_id: format!("app_{}", Uuid::new_v4().simple()),
                    },
                    PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title: "Instagram".to_string(),
                        custom_title: None,
                        url: "https://www.instagram.com".to_string(),
                        icon: "📸".to_string(),
                        session_id: format!("app_{}", Uuid::new_v4().simple()),
                    },
                    PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title: "X".to_string(),
                        custom_title: None,
                        url: "https://x.com".to_string(),
                        icon: "𝕏".to_string(),
                        session_id: format!("app_{}", Uuid::new_v4().simple()),
                    },
                ],
                blocker_enabled: true,
                pin_hash: None,
                emails: Vec::new(),
                dns_provider: String::new(),
                last_opened_at: None,
                created_at: now.clone(),
            },
        ];

        let initial_tab_id = Uuid::new_v4().to_string();
        let tabs = vec![TabInfo {
            id: initial_tab_id.clone(),
            profile_id: personal_id.clone(),
            session_id: format!("prof_{personal_id}"),
            title: "New Tab".to_string(),
            url: "phy://newtab".to_string(),
            favicon: String::new(),
            is_loading: false,
            is_sleeping: false,
            is_isolated: false,
            is_pinned: false,
            is_playing_audio: false,
            is_muted: false,
            group_name: String::new(),
            group_color: String::new(),
            custom_title: None,
            zoom_level: 1.0,
            last_active_at: Utc::now().timestamp(),
            created_at: now,
        }];

        PersistedState {
            profiles,
            tabs,
            active_profile_id: personal_id,
            active_tab_id: Some(initial_tab_id),
            bookmarks: Vec::new(),
            history: Vec::new(),
            notes: Vec::new(),
            favorite_books: Vec::new(),
            web_panels: Vec::new(),
            settings: BrowserSettings::default(),
        }
    }
}
