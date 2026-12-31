use chrono::Utc;
use serde_json::json;
use tao::event_loop::EventLoopProxy;
use tao::platform::windows::WindowExtWindows;
use tao::window::Window;
use uuid::Uuid;
use wry::{WebView, WebViewExtWindows};

use crate::blocker::is_system_url;
use crate::crypto::generate_strong_password;
use crate::extensions::{load_unpacked_from_folder, pick_folder_dialog, save_extensions};
use crate::lan_share::{open_path_in_shell, pick_file_dialog, LanEvent};
use crate::models::{Bookmark, GlobalNote, InstalledExtension, PasswordEntry, ShellCommand};
use crate::native_menu::show_native_bookmark_menu;
use crate::scripts::build_autofill_script;
use crate::win32_layout::shell_bg_for_theme;
use crate::{
    adblock, hash_vault_passcode, is_valid_vault_passcode, vpn_proxy, BrowserApp, UserEvent,
};

impl BrowserApp {
    pub(crate) fn handle_feature_command(
        &mut self,
        cmd: ShellCommand,
        window: &Window,
        shell_wv: &WebView,
        proxy: &EventLoopProxy<UserEvent>,
    ) {
        match cmd {
            ShellCommand::SaveNote {
                id,
                title,
                content,
                tags,
                color,
                profile_id,
                pinned,
            } => {
                let now = Utc::now().to_rfc3339();
                let mut clean_tags: Vec<String> = Vec::new();
                for raw in tags {
                    let t = raw.trim().trim_start_matches('#').to_string();
                    if !t.is_empty() && !clean_tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                        clean_tags.push(t);
                    }
                }
                let clean_profile_id = if profile_id.trim().is_empty() {
                    self.state.active_profile_id.clone()
                } else {
                    profile_id.trim().to_string()
                };
                if let Some(nid) = id {
                    if let Some(existing) = self.state.notes.iter_mut().find(|n| n.id == nid) {
                        existing.title = title;
                        existing.content = content;
                        existing.tags = clean_tags;
                        existing.color = color;
                        if !profile_id.trim().is_empty() {
                            existing.profile_id = profile_id.trim().to_string();
                        } else if existing.profile_id.is_empty() {
                            existing.profile_id = clean_profile_id;
                        }
                        if let Some(p) = pinned {
                            existing.pinned = p;
                        }
                        if existing.created_at.is_empty() {
                            existing.created_at = now.clone();
                        }
                        existing.updated_at = now;
                    }
                } else {
                    self.state.notes.insert(
                        0,
                        GlobalNote {
                            id: Uuid::new_v4().to_string(),
                            title,
                            content,
                            tags: clean_tags,
                            color,
                            profile_id: clean_profile_id,
                            pinned: pinned.unwrap_or(false),
                            created_at: now.clone(),
                            updated_at: now,
                        },
                    );
                    self.state.notes.sort_by_key(|a| std::cmp::Reverse(a.pinned));
                }
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::DeleteNote { note_id } => {
                self.state.notes.retain(|n| n.id != note_id);
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::TogglePinNote { note_id } => {
                if let Some(note) = self.state.notes.iter_mut().find(|n| n.id == note_id) {
                    note.pinned = !note.pinned;
                }
                self.state.notes.sort_by_key(|a| std::cmp::Reverse(a.pinned));
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::SaveFavoriteBook {
                id,
                title,
                url,
                artist,
                tags,
                notes,
                favicon,
                thumbnail,
                profile_id,
                pinned,
            } => {
                let now = Utc::now().to_rfc3339();
                let mut clean_tags: Vec<String> = Vec::new();
                for raw in tags {
                    let t = raw.trim().trim_start_matches('#').to_string();
                    if !t.is_empty() && !clean_tags.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                        clean_tags.push(t);
                    }
                }
                let clean_url = url.trim().to_string();
                let norm = |u: &str| u.trim().trim_end_matches('/').to_ascii_lowercase();
                let target_norm = norm(&clean_url);
                if let Some(dup) = self
                    .state
                    .favorite_books
                    .iter()
                    .find(|f| id.as_deref() != Some(f.id.as_str()) && norm(&f.url) == target_norm)
                {
                    let dup_title = dup.title.clone();
                    self.push_event(
                        shell_wv,
                        json!({
                            "type": "toast",
                            "message": format!("⚠️ Link sudah ada di Favorite Book: \"{dup_title}\"")
                        }),
                    );
                    return;
                }
                let clean_artist = artist.trim().to_string();
                let clean_notes = notes.trim().to_string();
                let clean_profile_id = if profile_id.trim().is_empty() {
                    self.state.active_profile_id.clone()
                } else {
                    profile_id.trim().to_string()
                };
                let clean_title = if title.trim().is_empty() {
                    url.trim().to_string()
                } else {
                    title.trim().to_string()
                };
                if let Some(fid) = id {
                    let stored_thumb = if !thumbnail.trim().is_empty() {
                        Some(self.storage.save_favbook_thumb(&fid, &thumbnail))
                    } else {
                        None
                    };
                    if let Some(existing) =
                        self.state.favorite_books.iter_mut().find(|f| f.id == fid)
                    {
                        existing.title = clean_title;
                        existing.url = url.trim().to_string();
                        existing.artist = clean_artist;
                        existing.tags = clean_tags;
                        existing.notes = clean_notes;
                        if !favicon.trim().is_empty() {
                            existing.favicon = favicon;
                        }
                        if let Some(st) = stored_thumb {
                            existing.thumbnail = st;
                        }
                        if !profile_id.trim().is_empty() {
                            existing.profile_id = profile_id.trim().to_string();
                        } else if existing.profile_id.is_empty() {
                            existing.profile_id = clean_profile_id;
                        }
                        if let Some(p) = pinned {
                            existing.pinned = p;
                        }
                        if existing.created_at.is_empty() {
                            existing.created_at = now.clone();
                        }
                        existing.updated_at = now;
                    }
                } else {
                    use crate::models::FavoriteBook;
                    let new_id = Uuid::new_v4().to_string();
                    let stored_thumb = self.storage.save_favbook_thumb(&new_id, &thumbnail);
                    self.state.favorite_books.insert(
                        0,
                        FavoriteBook {
                            id: new_id,
                            title: clean_title,
                            url: url.trim().to_string(),
                            artist: clean_artist,
                            tags: clean_tags,
                            notes: clean_notes,
                            favicon,
                            thumbnail: stored_thumb,
                            profile_id: clean_profile_id,
                            pinned: pinned.unwrap_or(false),
                            created_at: now.clone(),
                            updated_at: now,
                        },
                    );
                    self.state
                        .favorite_books
                        .sort_by(|a, b| b.pinned.cmp(&a.pinned));
                }
                self.save_all();
                self.push_favbooks_state(shell_wv);
            }
            ShellCommand::DeleteFavoriteBook { fav_id } => {
                if let Some(old) = self.state.favorite_books.iter().find(|f| f.id == fav_id) {
                    self.storage.delete_favbook_thumb(&old.thumbnail);
                }
                self.state.favorite_books.retain(|f| f.id != fav_id);
                self.save_all();
                self.push_favbooks_state(shell_wv);
            }
            ShellCommand::CaptureTabThumbnail { tab_id } => {
                let tid = tab_id.or_else(|| self.state.active_tab_id.clone());
                if let Some(tid) = tid {
                    if let Some(wv) = self.tab_webviews.get(&tid) {
                        crate::capture_tab_preview_jpeg(wv, proxy.clone());
                    }
                }
            }
            ShellCommand::TogglePinFavoriteBook { fav_id } => {
                if let Some(fav) = self
                    .state
                    .favorite_books
                    .iter_mut()
                    .find(|f| f.id == fav_id)
                {
                    fav.pinned = !fav.pinned;
                }
                self.state
                    .favorite_books
                    .sort_by(|a, b| b.pinned.cmp(&a.pinned));
                self.save_all();
                self.push_favbooks_state(shell_wv);
            }
            ShellCommand::ReorderBookmark {
                bookmark_id,
                target_bookmark_id,
                insert_after,
            } => {
                if bookmark_id != target_bookmark_id {
                    if let Some(from_idx) = self
                        .state
                        .bookmarks
                        .iter()
                        .position(|b| b.id == bookmark_id)
                    {
                        let bm = self.state.bookmarks.remove(from_idx);
                        if let Some(to_idx) = self
                            .state
                            .bookmarks
                            .iter()
                            .position(|b| b.id == target_bookmark_id)
                        {
                            let insert_idx = if insert_after { to_idx + 1 } else { to_idx };
                            self.state.bookmarks.insert(insert_idx, bm);
                        } else {
                            let fallback = from_idx.min(self.state.bookmarks.len());
                            self.state.bookmarks.insert(fallback, bm);
                        }
                        self.save_all();
                        self.push_state(shell_wv);
                    }
                }
            }
            ShellCommand::ShowBookmarkMenu { bookmark_id } => {
                let Some(bm) = self.state.bookmarks.iter().find(|b| b.id == bookmark_id).cloned() else {
                    return;
                };
                let choice = show_native_bookmark_menu(window.hwnd());
                match choice {
                    1 => {
                        let _ = self.create_tab(window, proxy, Some(bm.profile_id), Some(bm.url), None, None);
                        self.push_state(shell_wv);
                    }
                    2 => {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "edit_bookmark", "bookmark": bm }),
                        );
                    }
                    3 => {
                        self.state.bookmarks.retain(|b| b.id != bookmark_id);
                        self.save_all();
                        self.push_state(shell_wv);
                        self.push_event(
                            shell_wv,
                            json!({ "type": "toast", "message": "Bookmark dihapus" }),
                        );
                    }
                    _ => {}
                }
            }
            ShellCommand::DeleteHistoryItem { history_id } => {
                self.state.history.retain(|h| h.id != history_id);
                self.save_all();
                self.push_history_state(shell_wv);
            }
            ShellCommand::ClearHistory => {
                self.state.history.clear();
                self.save_all();
                self.push_history_state(shell_wv);
            }
            ShellCommand::RequestHistory => {
                self.push_history_state(shell_wv);
            }
            ShellCommand::RequestFavoriteBooks => {
                self.push_favbooks_state(shell_wv);
            }
            ShellCommand::RequestBookmarks => {
                self.push_bookmarks_state(shell_wv);
            }
            ShellCommand::ToggleMuteTab { tab_id } => {
                if let Some(wv) = self.tab_webviews.get(&tab_id) {
                    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
                    use windows::core::Interface;
                    use windows::Win32::Foundation::BOOL;
                    unsafe {
                        if let Ok(core) = wv.controller().CoreWebView2() {
                            if let Ok(core8) = core.cast::<ICoreWebView2_8>() {
                                let mut muted = BOOL(0);
                                let _ = core8.IsMuted(&mut muted);
                                let next_muted = !muted.as_bool();
                                let _ = core8.SetIsMuted(BOOL::from(next_muted));
                                let mut audio_info = None;
                                if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                                    t.is_muted = next_muted;
                                    audio_info = Some(t.is_playing_audio);
                                }
                                if let Some(is_playing) = audio_info {
                                    self.push_event(
                                        shell_wv,
                                        json!({
                                            "type": "tab_audio_update",
                                            "tab_id": tab_id,
                                            "is_playing_audio": is_playing,
                                            "is_muted": next_muted,
                                        }),
                                    );
                                }
                            }
                        }
                    }
                }
            }
            ShellCommand::ExportBackup => {
                if let Some(path) = crate::storage::Storage::pick_save_backup_dialog(window.hwnd()) {
                    let mut export_state = self.state.clone();
                    for f in &mut export_state.favorite_books {
                        if !f.thumbnail.is_empty() {
                            f.thumbnail = self.storage.resolve_favbook_thumb(&f.thumbnail);
                        }
                    }
                    for b in &mut export_state.bookmarks {
                        if !b.thumbnail.is_empty() {
                            b.thumbnail = self.storage.resolve_favbook_thumb(&b.thumbnail);
                        }
                    }
                    let bundle = json!({
                        "version": 1,
                        "exported_at": Utc::now().to_rfc3339(),
                        "state": export_state,
                        "passwords": self.passwords,
                        "blocker": self.blocker.config,
                    });
                    match serde_json::to_vec_pretty(&bundle) {
                        Ok(bytes) => {
                            if std::fs::write(&path, bytes).is_ok() {
                                self.push_event(
                                    shell_wv,
                                    json!({ "type": "toast", "message": "✅ Backup berhasil diekspor!" }),
                                );
                            } else {
                                self.push_event(
                                    shell_wv,
                                    json!({ "type": "toast", "message": "⚠️ Gagal menulis file backup" }),
                                );
                            }
                        }
                        Err(_) => {
                            self.push_event(
                                shell_wv,
                                json!({ "type": "toast", "message": "⚠️ Gagal membuat data backup" }),
                            );
                        }
                    }
                }
            }
            ShellCommand::ImportBackup => {
                if let Some(path) = crate::storage::Storage::pick_open_backup_dialog(window.hwnd()) {
                    if let Ok(raw) = std::fs::read(&path) {
                        if let Ok(val) = serde_json::from_slice::<serde_json::Value>(&raw) {
                            let mut ok = false;
                            if let Some(st_val) = val.get("state") {
                                if let Ok(mut next_state) =
                                    serde_json::from_value::<crate::models::PersistedState>(st_val.clone())
                                {
                                    for f in &mut next_state.favorite_books {
                                        if f.thumbnail.starts_with("data:image/") {
                                            f.thumbnail = self.storage.save_favbook_thumb(&f.id, &f.thumbnail);
                                        }
                                    }
                                    for b in &mut next_state.bookmarks {
                                        if b.thumbnail.starts_with("data:image/") {
                                            b.thumbnail = self.storage.save_favbook_thumb(&format!("bm_{}", b.id), &b.thumbnail);
                                        }
                                    }
                                    for t in &mut next_state.tabs {
                                        t.is_playing_audio = false;
                                        t.is_muted = false;
                                    }
                                    self.state = next_state;
                                    ok = true;
                                }
                            }
                            if let Some(pw_val) = val.get("passwords") {
                                if let Ok(pws) = serde_json::from_value::<Vec<crate::models::PasswordEntry>>(pw_val.clone()) {
                                    self.passwords = pws;
                                    self.storage.save_passwords(&self.passwords);
                                }
                            }
                            if let Some(blk_val) = val.get("blocker") {
                                if let Ok(cfg) = serde_json::from_value::<crate::blocker::BlockerConfig>(blk_val.clone()) {
                                    self.blocker.config = cfg;
                                    self.blocker.save(self.storage.base_dir());
                                }
                            }
                            if ok {
                                self.save_all();
                                self.push_state(shell_wv);
                                self.push_bookmarks_state(shell_wv);
                                self.push_favbooks_state(shell_wv);
                                self.push_history_state(shell_wv);
                                self.push_event(
                                    shell_wv,
                                    json!({ "type": "toast", "message": "✅ Backup berhasil dipulihkan!" }),
                                );
                            } else {
                                self.push_event(
                                    shell_wv,
                                    json!({ "type": "toast", "message": "⚠️ Format file backup tidak valid" }),
                                );
                            }
                        }
                    }
                }
            }
            ShellCommand::FindInPage {
                query,
                forward,
                clear,
            } => {
                if let Some(ref tid) = self.state.active_tab_id {
                    if let Some(wv) = self.tab_webviews.get(tid) {
                        let q_json = serde_json::to_string(&query).unwrap_or_else(|_| "\"\"".into());
                        let tid_json = serde_json::to_string(tid).unwrap_or_else(|_| "\"\"".into());
                        let fwd = if forward { "true" } else { "false" };
                        let clr = if clear { "true" } else { "false" };
                        let js = format!(
                            r#"(function(){{
  const q = {q_json};
  const tid = {tid_json};
  const fwd = {fwd};
  const clr = {clr};
  const post = (total, active) => {{ try {{ window.ipc && window.ipc.postMessage(JSON.stringify({{ type: 'find_result', tab_id: tid, total, active }})); }} catch(_){{}} }};
  if (clr || !q) {{
    try {{ window.getSelection().removeAllRanges(); }} catch(_){{}}
    post(0, 0);
    return;
  }}
  let total = 0;
  try {{
    const txt = (document.body && document.body.innerText) || '';
    const esc = q.replace(/[.*+?^${{}}()|[\]\\]/g, '\\$&');
    const m = txt.match(new RegExp(esc, 'gi'));
    total = m ? m.length : 0;
  }} catch(_) {{}}
  const ok = window.find(q, false, !fwd, true, false, false, false);
  post(total, ok && total > 0 ? 1 : 0);
}})();"#
                        );
                        let _ = wv.evaluate_script(&js);
                    }
                }
            }
            ShellCommand::ImportBookmarksHtml { profile_id } => {
                if let Some(path) = crate::storage::Storage::pick_open_html_dialog(window.hwnd()) {
                    if let Ok(html) = std::fs::read_to_string(&path) {
                        let pairs = crate::storage::Storage::parse_bookmarks_html(&html);
                        let target_prof = if profile_id.trim().is_empty() {
                            self.state.active_profile_id.clone()
                        } else {
                            profile_id
                        };
                        let mut added = 0usize;
                        for (title, url) in pairs {
                            let exists = self
                                .state
                                .bookmarks
                                .iter()
                                .any(|b| b.profile_id == target_prof && b.url == url);
                            if !exists {
                                self.state.bookmarks.push(Bookmark {
                                    id: Uuid::new_v4().to_string(),
                                    profile_id: target_prof.clone(),
                                    title,
                                    url,
                                    favicon: String::new(),
                                    thumbnail: String::new(),
                                    folder: "Imported".to_string(),
                                    created_at: Utc::now().to_rfc3339(),
                                });
                                added += 1;
                            }
                        }
                        self.save_all();
                        self.push_state(shell_wv);
                        self.push_bookmarks_state(shell_wv);
                        self.push_event(
                            shell_wv,
                            json!({ "type": "toast", "message": format!("✅ {added} bookmark berhasil diimpor!") }),
                        );
                    }
                }
            }
            ShellCommand::ScanBrowserProfiles => {
                let profiles = crate::browser_import::scan_chromium_profiles();
                self.push_event(
                    shell_wv,
                    json!({ "type": "browser_profiles_scanned", "items": profiles }),
                );
            }
            ShellCommand::ImportFromBrowser {
                source_path,
                import_bookmarks,
                import_history,
            } => {
                let target_prof = self.state.active_profile_id.clone();
                let src_dir = std::path::PathBuf::from(source_path.trim());
                let mut bm_added = 0usize;
                let mut hist_added = 0usize;
                let mut errs = Vec::new();
                if import_bookmarks {
                    match crate::browser_import::import_chromium_bookmarks(
                        &src_dir,
                        &target_prof,
                        &mut self.state.bookmarks,
                    ) {
                        Ok(n) => bm_added = n,
                        Err(e) => errs.push(e),
                    }
                }
                if import_history {
                    match crate::browser_import::import_chromium_history(
                        &src_dir,
                        &target_prof,
                        &mut self.state.history,
                    ) {
                        Ok(n) => hist_added = n,
                        Err(e) => errs.push(e),
                    }
                }
                if bm_added > 0 || hist_added > 0 {
                    self.save_all();
                    self.push_state(shell_wv);
                    if bm_added > 0 {
                        self.push_bookmarks_state(shell_wv);
                    }
                    if hist_added > 0 {
                        self.push_history_state(shell_wv);
                    }
                }
                let msg = if !errs.is_empty() && bm_added == 0 && hist_added == 0 {
                    format!("⚠️ {}", errs.join(" • "))
                } else {
                    format!("📥 Diimpor ke profil aktif: {bm_added} bookmark, {hist_added} riwayat")
                };
                self.push_event(shell_wv, json!({ "type": "toast", "message": msg }));
            }
            ShellCommand::ImportPasswordsCsv => {
                if let Some(csv_path) = crate::browser_import::pick_open_csv_dialog(window.hwnd()) {
                    let target_prof = self.state.active_profile_id.clone();
                    match crate::browser_import::import_passwords_csv(
                        &csv_path,
                        &target_prof,
                        &mut self.passwords,
                    ) {
                        Ok(added) => {
                            let _ = self.storage.save_passwords(&self.passwords);
                            self.push_state(shell_wv);
                            self.push_event(
                                shell_wv,
                                json!({ "type": "toast", "message": format!("🔑 {added} akun berhasil diimpor ke profil aktif!") }),
                            );
                        }
                        Err(e) => {
                            self.push_event(
                                shell_wv,
                                json!({ "type": "toast", "message": format!("⚠️ {e}") }),
                            );
                        }
                    }
                }
            }
            ShellCommand::SetTabGroup {
                tab_id,
                group_name,
                group_color,
            } => {
                if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                    t.group_name = group_name.trim().to_string();
                    t.group_color = if t.group_name.is_empty() {
                        String::new()
                    } else if group_color.trim().is_empty() {
                        "#6366f1".to_string()
                    } else {
                        group_color.trim().to_string()
                    };
                }
                self.save_all();
                self.push_tabs_state(shell_wv);
            }
            ShellCommand::TriggerPhyDmGrab => {
                if let Some(ref tid) = self.state.active_tab_id {
                    if let Some(t) = self.state.tabs.iter().find(|x| &x.id == tid) {
                        if t.url.starts_with("http") {
                            let _ = proxy.send_event(UserEvent::WebContextAction {
                                tab_id: tid.clone(),
                                action: "phydm_grab_page".to_string(),
                                value: t.url.clone(),
                            });
                            return;
                        }
                    }
                }
                self.push_event(
                    shell_wv,
                    json!({ "type": "toast", "message": "Buka halaman web terlebih dahulu untuk Grab Media" }),
                );
            }
            ShellCommand::ListDownloads => {
                let data = crate::media_engine::list_downloads();
                let items = data
                    .get("downloads")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.push_event(
                    shell_wv,
                    json!({ "type": "downloads_list", "items": items }),
                );
            }
            ShellCommand::PauseDownload { download_id } => {
                let _ = crate::media_engine::pause_download(&download_id);
                let items = crate::media_engine::list_downloads()
                    .get("downloads")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.push_event(
                    shell_wv,
                    json!({ "type": "downloads_list", "items": items }),
                );
            }
            ShellCommand::ResumeDownload { download_id } => {
                let _ = crate::media_engine::resume_download(&download_id);
                let items = crate::media_engine::list_downloads()
                    .get("downloads")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.push_event(
                    shell_wv,
                    json!({ "type": "downloads_list", "items": items }),
                );
            }
            ShellCommand::StopDownload { download_id } => {
                let _ = crate::media_engine::stop_download(&download_id);
                let items = crate::media_engine::list_downloads()
                    .get("downloads")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.push_event(
                    shell_wv,
                    json!({ "type": "downloads_list", "items": items }),
                );
            }
            ShellCommand::DeleteDownload { download_id } => {
                let _ = crate::media_engine::delete_download(&download_id);
                let items = crate::media_engine::list_downloads()
                    .get("downloads")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.push_event(
                    shell_wv,
                    json!({ "type": "downloads_list", "items": items }),
                );
            }
            ShellCommand::OpenDownloadFile { download_id } => {
                let _ = crate::media_engine::open_file(&download_id);
            }
            ShellCommand::OpenDownloadFolder { download_id } => {
                if download_id.trim().is_empty() {
                    let _ = crate::media_engine::open_downloads_dir();
                } else {
                    let _ = crate::media_engine::open_folder(&download_id);
                }
            }
            ShellCommand::ClearFinishedDownloads => {
                let _ = crate::media_engine::clear_finished_downloads();
                let items = crate::media_engine::list_downloads()
                    .get("downloads")
                    .cloned()
                    .unwrap_or_else(|| json!([]));
                self.push_event(
                    shell_wv,
                    json!({ "type": "downloads_list", "items": items }),
                );
            }
            ShellCommand::SavePassword {
                id,
                profile_id,
                domain,
                url,
                username,
                password,
                notes,
            } => {
                let now = Utc::now().to_rfc3339();
                if let Some(existing_id) = id {
                    if let Some(e) = self.passwords.iter_mut().find(|p| p.id == existing_id) {
                        e.username = username;
                        e.password = password;
                        e.notes = notes.unwrap_or_default();
                        e.updated_at = now;
                    }
                } else if let Some(e) = self.passwords.iter_mut().find(|p| {
                    p.domain == domain && p.username == username && p.profile_id == profile_id
                }) {
                    e.password = password;
                    e.url = url;
                    e.updated_at = now;
                } else {
                    self.passwords.insert(
                        0,
                        PasswordEntry {
                            id: Uuid::new_v4().to_string(),
                            profile_id,
                            domain,
                            url,
                            username,
                            password,
                            notes: notes.unwrap_or_default(),
                            created_at: now.clone(),
                            updated_at: now,
                        },
                    );
                }
                self.pending_password = None;
                self.storage.save_passwords(&self.passwords);
                self.push_state(shell_wv);
            }
            ShellCommand::DeletePassword { password_id } => {
                self.passwords.retain(|p| p.id != password_id);
                self.storage.save_passwords(&self.passwords);
                self.push_state(shell_wv);
            }
            ShellCommand::AutofillPassword { password_id } => {
                if let Some(entry) = self.passwords.iter().find(|p| p.id == password_id) {
                    if let Some(ref tid) = self.state.active_tab_id {
                        if let Some(wv) = self.tab_webviews.get(tid) {
                            let js = build_autofill_script(&entry.username, &entry.password);
                            let _ = wv.evaluate_script(&js);
                        }
                    }
                }
            }
            ShellCommand::GeneratePassword { length } => {
                let pw = generate_strong_password(length.unwrap_or(20));
                self.push_event(
                    shell_wv,
                    json!({ "type": "generated_password", "password": pw }),
                );
            }
            ShellCommand::DismissPasswordPrompt => {
                self.pending_password = None;
                self.push_state(shell_wv);
            }
            ShellCommand::SetVaultPasscode {
                current_passcode,
                new_passcode,
                clear,
            } => {
                if let Some(ref expected) = self.state.settings.vault_passcode_hash {
                    let cur = current_passcode.as_deref().map(str::trim).unwrap_or("");
                    if cur.is_empty() || hash_vault_passcode(cur) != *expected {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "toast", "message": "❌ Passcode lama salah!" }),
                        );
                        return;
                    }
                }
                if clear {
                    self.state.settings.vault_passcode_hash = None;
                    self.save_all();
                    self.push_state(shell_wv);
                    self.push_event(
                        shell_wv,
                        json!({ "type": "vault_passcode_updated", "cleared": true }),
                    );
                } else {
                    let clean = new_passcode.as_deref().map(str::trim).unwrap_or("");
                    if !is_valid_vault_passcode(clean) {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "toast", "message": "Passcode Vault harus 4–7 digit angka" }),
                        );
                        return;
                    }
                    self.state.settings.vault_passcode_hash = Some(hash_vault_passcode(clean));
                    self.save_all();
                    self.push_state(shell_wv);
                    self.push_event(
                        shell_wv,
                        json!({ "type": "vault_passcode_updated", "cleared": false }),
                    );
                }
            }
            ShellCommand::UnlockVault { passcode } => {
                let clean = passcode.trim();
                let valid = match &self.state.settings.vault_passcode_hash {
                    Some(expected) => !clean.is_empty() && hash_vault_passcode(clean) == *expected,
                    None => true,
                };
                if valid {
                    self.push_event(shell_wv, json!({ "type": "vault_unlocked" }));
                } else {
                    self.push_event(
                        shell_wv,
                        json!({ "type": "vault_passcode_error", "message": "Passcode salah! Coba lagi." }),
                    );
                }
            }
            ShellCommand::ToggleDisableCache { enabled } => {
                self.state.settings.disable_cache = enabled;
                for wv in self.tab_webviews.values() {
                    crate::webview_helpers::apply_webview_disable_cache(wv, enabled);
                }
                for wv in self.panel_webviews.values() {
                    crate::webview_helpers::apply_webview_disable_cache(wv, enabled);
                }
                self.save_all();
                self.push_state(shell_wv);
                let msg = if enabled {
                    "🚫 Disable Cache: ON (cache dinonaktifkan)"
                } else {
                    "💾 Disable Cache: OFF (cache aktif)"
                };
                self.push_event(shell_wv, json!({ "type": "toast", "message": msg }));
            }
            ShellCommand::UpdateSettings { mut settings } => {
                let region_changed = self.state.settings.region != settings.region;
                let theme_changed = self.state.settings.theme != settings.theme;
                let vpn_changed = self.state.settings.vpn_adapter != settings.vpn_adapter;
                let adblock_changed = self.state.settings.adblock_enabled != settings.adblock_enabled
                    || self.state.settings.adblock_level != settings.adblock_level;
                let grab_changed =
                    self.state.settings.floating_video_grab != settings.floating_video_grab;
                let new_region = settings.region.clone();
                settings.adblock_level = settings.adblock_level.clamp(1, 3);
                let new_adblock_enabled = settings.adblock_enabled;
                let new_adblock_level = settings.adblock_level;
                adblock::set_enabled(new_adblock_enabled);
                adblock::set_level(new_adblock_level);
                settings.vault_passcode_hash = self.state.settings.vault_passcode_hash.clone();
                if let Ok(mut g) = self.vpn_adapter_shared.write() {
                    *g = settings.vpn_adapter.clone();
                }
                vpn_proxy::clear_adapter_cache();
                if vpn_changed {
                    vpn_proxy::set_auto_metric_enabled(true);
                }
                self.lan_share
                    .update_identity(&settings.lan_device_name, &settings.lan_pin);
                self.state.settings = settings;
                if self.state.settings.sleep_other_profiles_on_switch {
                    let keep_pid = self.state.active_profile_id.clone();
                    self.sleep_other_profiles(&keep_pid);
                }
                if theme_changed {
                    let _ = shell_wv.set_background_color(shell_bg_for_theme(&self.state.settings.theme));
                }
                self.save_all();
                self.push_state(shell_wv);
                self.push_lan_state(shell_wv, false);
                if vpn_changed {
                    self.push_event(shell_wv, json!({ "type": "recheck_ip" }));
                }
                if region_changed {
                    let region_js = format!(
                        "if(window.__PHY_APPLY_REGION__) window.__PHY_APPLY_REGION__({});",
                        serde_json::to_string(&new_region).unwrap_or_else(|_| "\"auto\"".to_string())
                    );
                    for wv in self.tab_webviews.values() {
                        let _ = wv.evaluate_script(&region_js);
                    }
                }
                if adblock_changed {
                    let ab_js = format!(
                        "if(window.__PHY_SET_ADBLOCK__) window.__PHY_SET_ADBLOCK__({}, {});",
                        if new_adblock_enabled { "true" } else { "false" },
                        new_adblock_level
                    );
                    for wv in self.tab_webviews.values() {
                        let _ = wv.evaluate_script(&ab_js);
                    }
                }
                if grab_changed {
                    let grab_js = format!(
                        "if(window.__PHY_SET_VIDEO_GRAB__) window.__PHY_SET_VIDEO_GRAB__({});",
                        if self.state.settings.floating_video_grab {
                            "true"
                        } else {
                            "false"
                        }
                    );
                    for wv in self.tab_webviews.values() {
                        let _ = wv.evaluate_script(&grab_js);
                    }
                }
            }
            ShellCommand::OpenExternalUrl { url } => {
                let _ = self.create_tab(window, proxy, None, Some(url), None, None);
                self.push_state(shell_wv);
            }
            ShellCommand::ListNetworkAdapters => {
                let p = proxy.clone();
                std::thread::spawn(move || {
                    let adapters = vpn_proxy::list_adapters();
                    let _ = p.send_event(UserEvent::NetworkAdaptersReady(adapters));
                });
            }
            ShellCommand::SetVpnAdapterMetric { adapter_name } => {
                vpn_proxy::set_auto_metric_enabled(true);
                let p = proxy.clone();
                std::thread::spawn(move || {
                    let msg = match vpn_proxy::set_adapter_metric_high(&adapter_name) {
                        Ok(()) => format!("Metric '{adapter_name}' diatur ke 500! Aplikasi Windows lain tetap memakai internet normal."),
                        Err(e) => e,
                    };
                    vpn_proxy::clear_adapter_cache();
                    let _ = p.send_event(UserEvent::LanEvent(LanEvent::Toast(msg)));
                });
            }
            ShellCommand::ResetVpnAdapterMetric { adapter_name } => {
                vpn_proxy::set_auto_metric_enabled(false);
                let p = proxy.clone();
                std::thread::spawn(move || {
                    let msg = match vpn_proxy::reset_adapter_metric_auto(&adapter_name) {
                        Ok(()) => format!("Metric '{adapter_name}' dilepas (kembali ke Auto Windows)."),
                        Err(e) => e,
                    };
                    vpn_proxy::clear_adapter_cache();
                    let _ = p.send_event(UserEvent::LanEvent(LanEvent::Toast(msg)));
                });
            }
            ShellCommand::LanRefreshPeers => {
                self.push_lan_state(shell_wv, false);
            }
            ShellCommand::LanAddManualPeer { ip, port, name } => {
                self.lan_share.add_manual_peer(ip, port, name);
                self.push_lan_state(shell_wv, false);
            }
            ShellCommand::LanSendNote {
                target_ip,
                target_port,
                target_name,
                text,
            } => {
                if !text.trim().is_empty() {
                    self.lan_share
                        .send_note(target_ip, target_port, target_name, text);
                }
            }
            ShellCommand::LanPickAndSendFile {
                target_ip,
                target_port,
                target_name,
            } => {
                if let Some(path) = pick_file_dialog(window.hwnd()) {
                    self.lan_share
                        .send_file_path(target_ip, target_port, target_name, path);
                }
            }
            ShellCommand::LanSendBytes {
                target_ip,
                target_port,
                target_name,
                filename,
                data_b64,
            } => {
                self.lan_share
                    .send_bytes(target_ip, target_port, target_name, filename, data_b64);
            }
            ShellCommand::LanOpenPath { path } => {
                open_path_in_shell(&path);
            }
            ShellCommand::LanDeleteItem { item_id } => {
                self.lan_share.delete_item(&item_id);
                self.push_lan_state(shell_wv, false);
            }
            ShellCommand::LanClearItems => {
                self.lan_share.clear_items();
                self.push_lan_state(shell_wv, false);
            }
            ShellCommand::ExtPickUnpacked => {
                if let Some(folder) = pick_folder_dialog(window.hwnd()) {
                    match load_unpacked_from_folder(&folder) {
                        Ok(ext) => {
                            let name = ext.name.clone();
                            self.extensions.insert(0, ext);
                            save_extensions(self.storage.base_dir(), &self.extensions);
                            self.push_state(shell_wv);
                            self.push_event(
                                shell_wv,
                                json!({ "type": "toast", "message": format!("Extension '{name}' dipasang! Reload tab agar aktif.") }),
                            );
                        }
                        Err(e) => {
                            self.push_event(shell_wv, json!({ "type": "toast", "message": e }));
                        }
                    }
                }
            }
            ShellCommand::ExtAddUserscript {
                name,
                matches,
                custom_js,
                custom_css,
            } => {
                let clean_name = if name.trim().is_empty() {
                    "Custom Userscript".to_string()
                } else {
                    name.trim().to_string()
                };
                self.extensions.insert(
                    0,
                    InstalledExtension {
                        id: Uuid::new_v4().to_string(),
                        kind: "userscript".to_string(),
                        name: clean_name.clone(),
                        version: "1.0".to_string(),
                        description: "Userscript kustom".to_string(),
                        folder_path: String::new(),
                        popup_path: String::new(),
                        matches: if matches.trim().is_empty() {
                            "*://*/*".to_string()
                        } else {
                            matches.trim().to_string()
                        },
                        custom_js,
                        custom_css,
                        script_count: 1,
                        enabled: true,
                        created_at: Utc::now().to_rfc3339(),
                    },
                );
                save_extensions(self.storage.base_dir(), &self.extensions);
                self.push_state(shell_wv);
                self.push_event(
                    shell_wv,
                    json!({ "type": "toast", "message": format!("Userscript '{clean_name}' ditambahkan!") }),
                );
            }
            ShellCommand::ExtToggle { ext_id } => {
                if let Some(ext) = self.extensions.iter_mut().find(|e| e.id == ext_id) {
                    ext.enabled = !ext.enabled;
                }
                save_extensions(self.storage.base_dir(), &self.extensions);
                self.push_state(shell_wv);
            }
            ShellCommand::ExtReload { ext_id } => {
                if let Some(ext) = self.extensions.iter_mut().find(|e| e.id == ext_id) {
                    if ext.kind == "unpacked" && !ext.folder_path.is_empty() {
                        let folder = std::path::PathBuf::from(&ext.folder_path);
                        match load_unpacked_from_folder(&folder) {
                            Ok(fresh) => {
                                ext.name = fresh.name;
                                ext.version = fresh.version;
                                ext.description = fresh.description;
                                ext.popup_path = fresh.popup_path;
                                ext.script_count = fresh.script_count;
                                save_extensions(self.storage.base_dir(), &self.extensions);
                                self.push_state(shell_wv);
                                self.push_event(
                                    shell_wv,
                                    json!({ "type": "toast", "message": "Extension di-reload dari folder! Refresh tab web." }),
                                );
                            }
                            Err(e) => {
                                self.push_event(shell_wv, json!({ "type": "toast", "message": e }));
                            }
                        }
                    }
                }
            }
            ShellCommand::ExtRemove { ext_id } => {
                self.extensions.retain(|e| e.id != ext_id);
                save_extensions(self.storage.base_dir(), &self.extensions);
                self.push_state(shell_wv);
            }
            ShellCommand::ExtOpenPopup { ext_id } => {
                if let Some(ext) = self.extensions.iter().find(|e| e.id == ext_id).cloned() {
                    if !ext.popup_path.is_empty() {
                        let norm = ext.popup_path.replace('\\', "/");
                        let url = format!("file:///{norm}");
                        let _ = self.create_tab(window, proxy, None, Some(url), None, None);
                        self.push_state(shell_wv);
                    }
                }
            }
            ShellCommand::BlockerToggleEnabled => {
                self.blocker.config.enabled = !self.blocker.config.enabled;
                if self.blocker.config.enabled {
                    let _ = self.sweep_open_tabs_against_blocker(window, proxy, shell_wv);
                }
                self.blocker.save(self.storage.base_dir());
                self.push_state(shell_wv);
            }
            ShellCommand::BlockerToggleProfile { profile_id } => {
                let mut turned_on = false;
                if let Some(prof) = self.state.profiles.iter_mut().find(|p| p.id == profile_id) {
                    prof.blocker_enabled = !prof.blocker_enabled;
                    turned_on = prof.blocker_enabled;
                }
                if turned_on && self.blocker.config.enabled {
                    let _ = self.sweep_open_tabs_against_blocker(window, proxy, shell_wv);
                }
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::BlockerSetDefaultMode { mode } => {
                self.blocker.config.default_mode = if mode == "full" {
                    "full".to_string()
                } else {
                    "domain".to_string()
                };
                self.blocker.save(self.storage.base_dir());
                self.push_state(shell_wv);
            }
            ShellCommand::BlockerBlockUrl {
                url,
                mode,
                close_tab_id,
            } => {
                self.blocker.add_block(&url, &mode);
                if let Some(tid) = close_tab_id {
                    self.close_tab(window, proxy, &tid);
                } else {
                    let _ = self.sweep_open_tabs_against_blocker(window, proxy, shell_wv);
                }
                self.blocker.save(self.storage.base_dir());
                self.push_state(shell_wv);
            }
            ShellCommand::BlockerAllowUrl { url } => {
                self.blocker.add_whitelist(&url);
                self.blocker.sanitize_pending();
                self.blocker.save(self.storage.base_dir());
                self.push_state(shell_wv);
            }
            ShellCommand::BlockerAddKeyword { keyword } => {
                if self.blocker.add_keyword(&keyword) {
                    let _ = self.sweep_open_tabs_against_blocker(window, proxy, shell_wv);
                    self.blocker.save(self.storage.base_dir());
                    self.push_state(shell_wv);
                }
            }
            ShellCommand::BlockerRemoveEntry {
                list_type,
                value,
                mode,
            } => {
                self.blocker
                    .remove_entry(&list_type, &value, mode.as_deref());
                self.blocker.save(self.storage.base_dir());
                self.push_state(shell_wv);
            }
            ShellCommand::BlockerDismissPending { url } => {
                self.blocker.dismiss_pending(&url);
                self.blocker.save(self.storage.base_dir());
                self.push_state(shell_wv);
            }
            ShellCommand::BlockerClearPending => {
                self.blocker.clear_pending();
                self.blocker.save(self.storage.base_dir());
                self.push_state(shell_wv);
            }
            ShellCommand::BlockerBlockActiveTab => {
                let active_tab = self
                    .state
                    .active_tab_id
                    .as_ref()
                    .and_then(|aid| self.state.tabs.iter().find(|t| &t.id == aid))
                    .cloned();
                if let Some(tab) = active_tab {
                    if !is_system_url(&tab.url) {
                        let mode = self.blocker.config.default_mode.clone();
                        self.blocker.add_block(&tab.url, &mode);
                        self.blocker.save(self.storage.base_dir());
                        self.close_tab(window, proxy, &tab.id);
                        self.push_state(shell_wv);
                        self.push_event(
                            shell_wv,
                            json!({ "type": "toast", "message": "🚫 Halaman diblokir & tab ditutup!" }),
                        );
                    }
                }
            }
            ShellCommand::ShowFloatingPanel {
                kind,
                x,
                y,
                align_right,
                payload,
            } => {
                let _ = proxy.send_event(UserEvent::ShowFloatingPanel {
                    kind,
                    x,
                    y,
                    align_right,
                    payload,
                });
            }
            ShellCommand::HideFloatingPanel { kind } => {
                let _ = proxy.send_event(UserEvent::HideFloatingPanel { kind });
            }
            ShellCommand::UpdateFloatingPanel { kind, payload } => {
                let _ = proxy.send_event(UserEvent::UpdateFloatingPanel { kind, payload });
            }
            _ => {}
        }
    }
}
