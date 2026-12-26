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
use crate::models::{
    Bookmark, GlobalNote, InstalledExtension, PasswordEntry, PinnedApp, Profile, ShellCommand,
    TabInfo, ViewportLayout,
};
use crate::native_menu::{
    show_native_bookmark_menu, show_native_profile_menu, show_native_tab_menu,
};
use crate::scripts::build_autofill_script;
use crate::win32_layout::{shell_bg_for_theme, sync_shell_webview_bounds};
use crate::{
    adblock, hash_profile_pin, hash_vault_passcode, is_valid_profile_pin, is_valid_vault_passcode,
    logger, vpn_proxy, BrowserApp, UserEvent,
};

impl BrowserApp {
    pub(crate) fn handle_shell_command(
        &mut self,
        cmd: ShellCommand,
        window: &Window,
        shell_wv: &WebView,
        proxy: &EventLoopProxy<UserEvent>,
    ) {
        match cmd {
            ShellCommand::Init => {
                sync_shell_webview_bounds(window, shell_wv);
                self.push_state(shell_wv);
                self.sync_webview_visibility_and_bounds(window, proxy);
                self.push_ram_stats(shell_wv, true);
                self.push_lan_state(shell_wv, false);
            }
            ShellCommand::LogJsError {
                message,
                source,
                line,
            } => {
                logger::log_error(
                    "UI_JS",
                    &format!(
                        "{message} ({}:{})",
                        source.as_deref().unwrap_or("?"),
                        line.unwrap_or(0)
                    ),
                );
            }
            ShellCommand::OpenLogFile => {
                if let Some(path) = logger::ensure_log_file() {
                    let _ = std::process::Command::new("notepad.exe")
                        .arg(&path)
                        .spawn();
                }
            }
            ShellCommand::RenameTab { tab_id, title } => {
                self.apply_rename_tab(shell_wv, &tab_id, &title);
            }
            ShellCommand::SetContentBlur { blurred } => {
                let js = if blurred {
                    "(function(){if(document.getElementById('__phy_blur_ov'))return;const d=document.createElement('div');d.id='__phy_blur_ov';d.style.cssText='position:fixed;inset:0;z-index:2147483645;background:rgba(5,7,12,0.32);backdrop-filter:blur(5px);-webkit-backdrop-filter:blur(5px);pointer-events:none;';(document.body||document.documentElement).appendChild(d);})();"
                } else {
                    "(function(){const d=document.getElementById('__phy_blur_ov');if(d)d.remove();})();"
                };
                if blurred {
                    if let Some(ref tid) = self.state.active_tab_id {
                        if let Some(wv) = self.tab_webviews.get(tid) {
                            let _ = wv.evaluate_script(js);
                        }
                    }
                } else {
                    for wv in self.tab_webviews.values() {
                        let _ = wv.evaluate_script(js);
                    }
                }
            }
            ShellCommand::SaveWebPanel {
                id,
                title,
                url,
                icon,
            } => {
                use crate::models::GlobalWebPanel;
                let clean_url = url.trim().to_string();
                let clean_title = if title.trim().is_empty() {
                    clean_url.clone()
                } else {
                    title.trim().to_string()
                };
                let clean_icon = icon.trim().to_string();
                if let Some(pid) = id {
                    let mut url_changed = false;
                    if let Some(p) = self.state.web_panels.iter_mut().find(|x| x.id == pid) {
                        url_changed = p.url != clean_url;
                        p.title = clean_title;
                        p.url = clean_url.clone();
                        p.icon = clean_icon;
                    }
                    if url_changed {
                        self.panel_webviews.remove(&pid);
                    }
                } else {
                    let new_id = format!("wp_{}", Uuid::new_v4().simple());
                    self.state.web_panels.push(GlobalWebPanel {
                        id: new_id.clone(),
                        title: clean_title,
                        url: clean_url,
                        icon: clean_icon,
                    });
                    self.active_web_panel_id = Some(new_id);
                }
                self.save_all();
                self.push_state(shell_wv);
                self.sync_webview_visibility_and_bounds(window, proxy);
            }
            ShellCommand::DeleteWebPanel { panel_id } => {
                self.state.web_panels.retain(|p| p.id != panel_id);
                self.panel_webviews.remove(&panel_id);
                if self.active_web_panel_id.as_deref() == Some(panel_id.as_str()) {
                    self.active_web_panel_id = None;
                }
                self.save_all();
                self.push_state(shell_wv);
                self.sync_webview_visibility_and_bounds(window, proxy);
            }
            ShellCommand::OpenWebPanel { panel_id } => {
                if self.active_web_panel_id.as_deref() == Some(panel_id.as_str()) {
                    self.active_web_panel_id = None;
                } else if self.state.web_panels.iter().any(|p| p.id == panel_id) {
                    self.active_web_panel_id = Some(panel_id);
                }
                self.push_state(shell_wv);
                self.sync_webview_visibility_and_bounds(window, proxy);
            }
            ShellCommand::CloseWebPanel => {
                self.active_web_panel_id = None;
                self.push_state(shell_wv);
                self.sync_webview_visibility_and_bounds(window, proxy);
            }
            ShellCommand::ReloadWebPanel => {
                if let Some(ref pid) = self.active_web_panel_id {
                    if let Some(wv) = self.panel_webviews.get(pid) {
                        let _ = wv.evaluate_script("window.location.reload();");
                    }
                }
            }
            ShellCommand::OpenWebPanelInTab => {
                if let Some(ref pid) = self.active_web_panel_id.clone() {
                    if let Some(p) = self.state.web_panels.iter().find(|x| &x.id == pid).cloned() {
                        self.active_web_panel_id = None;
                        let _ = self.create_tab(window, proxy, None, Some(p.url), None, None);
                        self.push_state(shell_wv);
                        self.sync_webview_visibility_and_bounds(window, proxy);
                    }
                }
            }
            ShellCommand::UpdateLayout {
                x,
                y,
                width,
                height,
                vw,
                vh,
                cutouts,
                panel_rect,
                content_visible,
            } => {
                if vw > 0.0 && vh > 0.0 {
                    self.layout = ViewportLayout {
                        x,
                        y,
                        width,
                        height,
                        vw,
                        vh,
                        cutouts,
                        panel_rect,
                        content_visible,
                    };
                    self.layout_pending_resize = false;
                } else if width > 0.0 && height > 0.0 {
                    self.layout.x = x;
                    self.layout.y = y;
                    self.layout.width = width;
                    self.layout.height = height;
                    self.layout.cutouts = cutouts;
                    self.layout.panel_rect = panel_rect;
                    self.layout.content_visible = content_visible;
                    self.layout_pending_resize = false;
                } else {
                    self.layout.panel_rect = panel_rect;
                    self.layout.content_visible = content_visible;
                }
                self.sync_webview_visibility_and_bounds(window, proxy);
            }
            ShellCommand::SwitchProfile { profile_id } => {
                if let Some(target) = self.state.profiles.iter().find(|p| p.id == profile_id) {
                    if target.pin_hash.is_some() && profile_id != self.state.active_profile_id {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "profile_pin_error", "message": "Masukkan PIN 4 angka untuk membuka profil ini" }),
                        );
                        return;
                    }
                    self.activate_profile(window, proxy, shell_wv, &profile_id);
                }
            }
            ShellCommand::UnlockProfile { profile_id, pin } => {
                let clean_pin = pin.trim().to_string();
                let valid = self
                    .state
                    .profiles
                    .iter()
                    .find(|p| p.id == profile_id)
                    .is_some_and(|p| match &p.pin_hash {
                        Some(expected) => hash_profile_pin(&clean_pin) == *expected,
                        None => true,
                    });
                if valid {
                    self.activate_profile(window, proxy, shell_wv, &profile_id);
                    self.push_event(shell_wv, json!({ "type": "profile_unlocked" }));
                } else {
                    self.push_event(
                        shell_wv,
                        json!({ "type": "profile_pin_error", "message": "PIN salah! Coba lagi." }),
                    );
                }
            }
            ShellCommand::CreateProfile {
                name,
                icon,
                color,
                pin,
                emails,
                dns_provider,
            } => {
                let id = format!("profile_{}", Uuid::new_v4().simple());
                let pin_hash = pin
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| is_valid_profile_pin(s))
                    .map(hash_profile_pin);
                let clean_emails: Vec<String> = emails
                    .into_iter()
                    .map(|e| e.trim().to_string())
                    .filter(|e| !e.is_empty())
                    .collect();
                self.state.profiles.push(Profile {
                    id: id.clone(),
                    name,
                    icon,
                    color,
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
                    ],
                    blocker_enabled: true,
                    pin_hash,
                    emails: clean_emails,
                    dns_provider,
                    created_at: Utc::now().to_rfc3339(),
                });
                self.state.active_profile_id = id.clone();
                let _ = self.create_tab(window, proxy, Some(id.clone()), None, None, None);
                if self.state.settings.sleep_other_profiles_on_switch {
                    self.sleep_other_profiles(&id);
                }
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::UpdateProfile {
                profile_id,
                name,
                icon,
                color,
                pin,
                clear_pin,
                emails,
                dns_provider,
            } => {
                let clean_emails: Vec<String> = emails
                    .into_iter()
                    .map(|e| e.trim().to_string())
                    .filter(|e| !e.is_empty())
                    .collect();
                let mut dns_changed = false;
                if let Some(p) = self.state.profiles.iter_mut().find(|x| x.id == profile_id) {
                    p.name = name;
                    p.icon = icon;
                    p.color = color;
                    p.emails = clean_emails;
                    if p.dns_provider != dns_provider {
                        p.dns_provider = dns_provider;
                        dns_changed = true;
                    }
                    if clear_pin {
                        p.pin_hash = None;
                    } else if let Some(raw_pin) = pin {
                        let clean = raw_pin.trim();
                        if is_valid_profile_pin(clean) {
                            p.pin_hash = Some(hash_profile_pin(clean));
                        }
                    }
                }
                self.save_all();
                self.push_state(shell_wv);
                if dns_changed {
                    self.push_event(
                        shell_wv,
                        json!({ "type": "toast", "message": "DNS profil diperbarui (restart PhyBrowser agar DNS baru aktif)" }),
                    );
                }
            }
            ShellCommand::DeleteProfile { profile_id } => {
                let non_ephemeral = self
                    .state
                    .profiles
                    .iter()
                    .filter(|p| !p.is_ephemeral)
                    .count();
                if non_ephemeral <= 1 {
                    return;
                }
                let tab_sessions: Vec<(String, String)> = self
                    .state
                    .tabs
                    .iter()
                    .filter(|t| t.profile_id == profile_id)
                    .map(|t| (t.id.clone(), t.session_id.clone()))
                    .collect();
                for (tid, sid) in tab_sessions {
                    self.tab_webviews.remove(&tid);
                    self.web_contexts.remove(&sid);
                    self.storage.delete_session_data_dir(&sid);
                }
                if let Some(prof) = self.state.profiles.iter().find(|p| p.id == profile_id) {
                    for app in &prof.pinned_apps {
                        self.web_contexts.remove(&app.session_id);
                        self.storage.delete_session_data_dir(&app.session_id);
                    }
                }
                self.state.tabs.retain(|t| t.profile_id != profile_id);
                self.state.bookmarks.retain(|b| b.profile_id != profile_id);
                self.state.history.retain(|h| h.profile_id != profile_id);
                self.passwords.retain(|p| p.profile_id != profile_id);
                self.storage.save_passwords(&self.passwords);
                self.web_contexts.remove(&format!("prof_{profile_id}"));
                self.state.profiles.retain(|p| p.id != profile_id);
                self.storage.delete_profile_data_dir(&profile_id);

                if self.state.active_profile_id == profile_id {
                    self.state.active_profile_id = self.state.profiles[0].id.clone();
                }
                if self.state.tabs.is_empty() {
                    let _ = self.create_tab(window, proxy, None, None, None, None);
                } else {
                    self.state.active_tab_id = self
                        .state
                        .tabs
                        .iter()
                        .find(|t| t.profile_id == self.state.active_profile_id)
                        .or_else(|| self.state.tabs.first())
                        .map(|t| t.id.clone());
                }
                self.sync_webview_visibility_and_bounds(window, proxy);
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::ReorderProfiles { profile_ids } => {
                let mut reordered = Vec::with_capacity(self.state.profiles.len());
                for pid in &profile_ids {
                    if let Some(pos) = self.state.profiles.iter().position(|p| &p.id == pid) {
                        reordered.push(self.state.profiles.remove(pos));
                    }
                }
                // Append any remaining (e.g., ephemeral profiles)
                reordered.append(&mut self.state.profiles);
                self.state.profiles = reordered;
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::ShowProfileMenu { profile_id } => {
                let non_ephemeral = self
                    .state
                    .profiles
                    .iter()
                    .filter(|p| !p.is_ephemeral)
                    .count();
                let Some(prof) = self.state.profiles.iter().find(|p| p.id == profile_id).cloned() else {
                    return;
                };
                let choice = show_native_profile_menu(window.hwnd(), non_ephemeral > 1);
                match choice {
                    1 => {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "edit_profile", "profile": prof }),
                        );
                    }
                    2 => {
                        if non_ephemeral <= 1 {
                            self.push_event(
                                shell_wv,
                                json!({ "type": "toast", "message": "Minimal harus ada 1 profil aktif" }),
                            );
                        } else {
                            self.push_event(
                                shell_wv,
                                json!({ "type": "confirm_delete_profile", "profile": prof }),
                            );
                        }
                    }
                    _ => {}
                }
            }
            ShellCommand::ClearProfileData { profile_id } => {
                let tab_sessions: Vec<(String, String)> = self
                    .state
                    .tabs
                    .iter()
                    .filter(|t| t.profile_id == profile_id)
                    .map(|t| (t.id.clone(), t.session_id.clone()))
                    .collect();
                for (tid, sid) in &tab_sessions {
                    self.tab_webviews.remove(tid);
                    self.web_contexts.remove(sid);
                    self.storage.delete_session_data_dir(sid);
                }
                if let Some(prof) = self.state.profiles.iter().find(|p| p.id == profile_id) {
                    for app in &prof.pinned_apps {
                        self.web_contexts.remove(&app.session_id);
                        self.storage.delete_session_data_dir(&app.session_id);
                    }
                }
                self.web_contexts.remove(&format!("prof_{profile_id}"));
                self.storage.delete_profile_data_dir(&profile_id);
                self.sync_webview_visibility_and_bounds(window, proxy);
                self.push_state(shell_wv);
            }
            ShellCommand::AddPinnedApp {
                profile_id,
                title,
                url,
                icon,
            } => {
                // If pinning the active tab, adopt its session_id so the current login stays attached!
                let active_sid = self
                    .state
                    .active_tab_id
                    .as_ref()
                    .and_then(|aid| self.state.tabs.iter().find(|t| &t.id == aid))
                    .map(|t| t.session_id.clone())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("app_{}", Uuid::new_v4().simple()));
                if let Some(p) = self.state.profiles.iter_mut().find(|x| x.id == profile_id) {
                    p.pinned_apps.push(PinnedApp {
                        id: Uuid::new_v4().to_string(),
                        title,
                        custom_title: None,
                        url,
                        icon,
                        session_id: active_sid,
                    });
                }
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::RemovePinnedApp { profile_id, app_id } => {
                if let Some(p) = self.state.profiles.iter_mut().find(|x| x.id == profile_id) {
                    p.pinned_apps.retain(|a| a.id != app_id);
                }
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::RenamePinnedApp {
                profile_id,
                app_id,
                title,
            } => {
                let clean = title.trim().to_string();
                if let Some(p) = self.state.profiles.iter_mut().find(|x| x.id == profile_id) {
                    if let Some(app) = p.pinned_apps.iter_mut().find(|a| a.id == app_id) {
                        if clean.is_empty() {
                            app.custom_title = None;
                        } else {
                            app.custom_title = Some(clean.clone());
                            app.title = clean;
                        }
                    }
                }
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::NewTab {
                profile_id,
                url,
                isolated,
                session_id,
            } => {
                if let Some(prev_id) = self.state.active_tab_id.clone() {
                    self.trigger_auto_pip_for_tab(&prev_id);
                }
                let tid = self.create_tab(window, proxy, profile_id, url, isolated, session_id);
                if let Some(t_url) = self.state.tabs.iter().find(|t| t.id == tid).map(|t| t.url.clone()) {
                    let _ = self.enforce_blocker_for_tab(window, proxy, shell_wv, &tid, &t_url);
                }
                self.push_tabs_state(shell_wv);
            }
            ShellCommand::ActivateTab { tab_id } => {
                let prev_id = self.state.active_tab_id.clone();
                if prev_id.as_deref() != Some(tab_id.as_str()) {
                    if let Some(ref prev) = prev_id {
                        self.trigger_auto_pip_for_tab(prev);
                    }
                }
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.last_active_at = Utc::now().timestamp();
                    let pid = tab.profile_id.clone();
                    self.state.active_tab_id = Some(tab_id.clone());
                    self.state.active_profile_id = pid;
                    self.exit_auto_pip_for_tab(&tab_id);
                    self.sync_webview_visibility_and_bounds(window, proxy);
                    self.mark_dirty();
                    self.push_tabs_state(shell_wv);
                }
            }
            ShellCommand::CloseTab { tab_id } => {
                self.close_tab(window, proxy, &tab_id);
                self.push_tabs_state(shell_wv);
            }
            ShellCommand::TogglePinTab { tab_id } => {
                if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                    t.is_pinned = !t.is_pinned;
                }
                // Keep pinned tabs grouped at the front
                let mut pinned: Vec<TabInfo> = Vec::new();
                let mut normal: Vec<TabInfo> = Vec::new();
                for t in self.state.tabs.drain(..) {
                    if t.is_pinned {
                        pinned.push(t);
                    } else {
                        normal.push(t);
                    }
                }
                pinned.extend(normal);
                self.state.tabs = pinned;
                self.mark_dirty();
                self.push_tabs_state(shell_wv);
            }
            ShellCommand::ReorderTabs { tab_ids } => {
                let mut reordered = Vec::with_capacity(self.state.tabs.len());
                for tid in &tab_ids {
                    if let Some(pos) = self.state.tabs.iter().position(|t| &t.id == tid) {
                        reordered.push(self.state.tabs.remove(pos));
                    }
                }
                // Keep tabs from other profiles intact
                reordered.append(&mut self.state.tabs);
                // Ensure pinned tabs always precede unpinned tabs
                let mut pinned: Vec<TabInfo> = Vec::new();
                let mut normal: Vec<TabInfo> = Vec::new();
                for t in reordered {
                    if t.is_pinned {
                        pinned.push(t);
                    } else {
                        normal.push(t);
                    }
                }
                pinned.extend(normal);
                self.state.tabs = pinned;
                self.mark_dirty();
                self.push_tabs_state(shell_wv);
            }
            ShellCommand::ShowTabMenu { tab_id } => {
                let Some(tab) = self.state.tabs.iter().find(|t| t.id == tab_id).cloned() else {
                    return;
                };
                let can_sleep = !tab.is_sleeping
                    && !tab.url.starts_with("phy://")
                    && self.state.active_tab_id.as_deref() != Some(tab.id.as_str());
                let can_move_global = tab.url.starts_with("http");
                let choice = show_native_tab_menu(window.hwnd(), tab.is_pinned, can_sleep, can_move_global);
                match choice {
                    1 => {
                        if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                            t.is_pinned = !t.is_pinned;
                        }
                        let mut pinned: Vec<TabInfo> = Vec::new();
                        let mut normal: Vec<TabInfo> = Vec::new();
                        for t in self.state.tabs.drain(..) {
                            if t.is_pinned {
                                pinned.push(t);
                            } else {
                                normal.push(t);
                            }
                        }
                        pinned.extend(normal);
                        self.state.tabs = pinned;
                        self.save_all();
                        self.push_state(shell_wv);
                    }
                    2 => {
                        self.sleep_tab(&tab_id);
                        self.save_all();
                        self.push_state(shell_wv);
                    }
                    3 => {
                        self.close_tab(window, proxy, &tab_id);
                        self.push_state(shell_wv);
                    }
                    4 => {
                        if !is_system_url(&tab.url) {
                            self.blocker.add_block(&tab.url, "domain");
                            self.blocker.save(self.storage.base_dir());
                            self.close_tab(window, proxy, &tab_id);
                            self.push_state(shell_wv);
                            self.push_event(
                                shell_wv,
                                json!({ "type": "toast", "message": "🚫 Domain tab diblokir & ditutup!" }),
                            );
                        }
                    }
                    5 => {
                        if !is_system_url(&tab.url) {
                            self.blocker.add_block(&tab.url, "full");
                            self.blocker.save(self.storage.base_dir());
                            self.close_tab(window, proxy, &tab_id);
                            self.push_state(shell_wv);
                            self.push_event(
                                shell_wv,
                                json!({ "type": "toast", "message": "🚫 Halaman tab diblokir & ditutup!" }),
                            );
                        }
                    }
                    6 => {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "rename_tab", "tab_id": tab.id, "title": tab.title }),
                        );
                    }
                    7 => {
                        if tab.url.starts_with("http") {
                            let _ = proxy.send_event(UserEvent::WebContextAction {
                                tab_id: tab.id,
                                action: "move_to_web_panel".to_string(),
                                value: tab.url,
                            });
                        }
                    }
                    8 => {
                        self.push_event(
                            shell_wv,
                            json!({
                                "type": "open_tab_group_modal",
                                "tab_id": tab.id,
                                "group_name": tab.group_name,
                                "group_color": tab.group_color,
                            }),
                        );
                    }
                    _ => {}
                }
            }
            ShellCommand::SleepTab { tab_id } => {
                self.sleep_tab(&tab_id);
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::SleepInactiveTabs => {
                let count = self.sleep_inactive_tabs();
                self.save_all();
                self.push_state(shell_wv);
                self.push_ram_stats(shell_wv, true);
                let msg = if count > 0 {
                    format!("{count} tab latar belakang ditidurkan — RAM dibebaskan")
                } else {
                    "Tidak ada tab latar belakang aktif yang perlu ditidurkan".to_string()
                };
                self.push_event(shell_wv, json!({ "type": "toast", "message": msg }));
            }
            ShellCommand::Navigate { tab_id, input } => {
                let resolved = self.resolve_url(&input);
                let target_id = tab_id.or_else(|| self.state.active_tab_id.clone());
                let Some(tid) = target_id else { return };

                if self.enforce_blocker_for_tab(window, proxy, shell_wv, &tid, &resolved) {
                    self.push_state(shell_wv);
                    return;
                }

                let mut nav_profile_id = None;
                if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tid) {
                    t.url = resolved.clone();
                    if resolved == "phy://newtab" {
                        t.title = "New Tab".to_string();
                        t.favicon.clear();
                    } else {
                        nav_profile_id = Some(t.profile_id.clone());
                    }
                    t.last_active_at = Utc::now().timestamp();
                }
                if let Some(pid) = nav_profile_id {
                    self.record_history(&pid, &resolved, &resolved);
                }

                if resolved.starts_with("phy://") {
                    self.tab_webviews.remove(&tid);
                    self.layout.content_visible = false;
                } else {
                    self.layout.content_visible = true;
                    // Push updated URL/loading state before WebView2 creation so shell UI never appears frozen
                    self.push_state(shell_wv);
                    if let Some(wv) = self.tab_webviews.get(&tid) {
                        let _ = wv.load_url(&resolved);
                    } else {
                        self.ensure_tab_webview(window, proxy, &tid);
                    }
                }
                self.sync_webview_visibility_and_bounds(window, proxy);
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::GoBack => {
                if let Some(ref tid) = self.state.active_tab_id {
                    if let Some(wv) = self.tab_webviews.get(tid) {
                        let _ = wv.evaluate_script("window.history.back();");
                    }
                }
            }
            ShellCommand::GoForward => {
                if let Some(ref tid) = self.state.active_tab_id {
                    if let Some(wv) = self.tab_webviews.get(tid) {
                        let _ = wv.evaluate_script("window.history.forward();");
                    }
                }
            }
            ShellCommand::Reload => {
                if let Some(ref tid) = self.state.active_tab_id {
                    if let Some(wv) = self.tab_webviews.get(tid) {
                        let _ = wv.evaluate_script("window.location.reload();");
                    }
                }
            }
            ShellCommand::Zoom { delta, reset } => {
                if let Some(ref tid) = self.state.active_tab_id {
                    if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == *tid) {
                        if reset.unwrap_or(false) {
                            t.zoom_level = 1.0;
                        } else {
                            t.zoom_level = (t.zoom_level + delta).clamp(0.5, 2.5);
                        }
                        if let Some(wv) = self.tab_webviews.get(tid) {
                            let _ = wv.zoom(t.zoom_level);
                        }
                    }
                    self.push_state(shell_wv);
                }
            }
            ShellCommand::ToggleDevtools => {
                if let Some(ref tid) = self.state.active_tab_id {
                    if let Some(wv) = self.tab_webviews.get(tid) {
                        if wv.is_devtools_open() {
                            wv.close_devtools();
                        } else {
                            wv.open_devtools();
                        }
                    }
                }
            }
            ShellCommand::TogglePip => {
                if let Some(ref tid) = self.state.active_tab_id {
                    if let Some(wv) = self.tab_webviews.get(tid) {
                        let _ = wv.evaluate_script(
                            "window.__PHY_TOGGLE_PIP__ && window.__PHY_TOGGLE_PIP__();",
                        );
                    }
                }
            }
            ShellCommand::ToggleBookmark {
                title,
                url,
                profile_id,
                favicon,
            } => {
                if let Some(pos) = self
                    .state
                    .bookmarks
                    .iter()
                    .position(|b| b.url == url && b.profile_id == profile_id)
                {
                    let old_thumb = self.state.bookmarks[pos].thumbnail.clone();
                    self.storage.delete_favbook_thumb(&old_thumb);
                    self.state.bookmarks.remove(pos);
                } else {
                    let bm_id = Uuid::new_v4().to_string();
                    self.state.bookmarks.insert(
                        0,
                        Bookmark {
                            id: bm_id.clone(),
                            profile_id,
                            title,
                            url: url.clone(),
                            favicon,
                            thumbnail: String::new(),
                            folder: "General".to_string(),
                            created_at: Utc::now().to_rfc3339(),
                        },
                    );
                    if let Some(ref tid) = self.state.active_tab_id {
                        if let Some(t) = self.state.tabs.iter().find(|x| &x.id == tid) {
                            if t.url == url {
                                if let Some(wv) = self.tab_webviews.get(tid) {
                                    crate::capture_bookmark_preview_jpeg(wv, bm_id, proxy.clone());
                                }
                            }
                        }
                    }
                }
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::UpdateBookmark {
                bookmark_id,
                title,
                url,
            } => {
                if let Some(bm) = self.state.bookmarks.iter_mut().find(|b| b.id == bookmark_id) {
                    bm.title = title;
                    bm.url = url;
                }
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::DeleteBookmark { bookmark_id } => {
                if let Some(old) = self.state.bookmarks.iter().find(|b| b.id == bookmark_id) {
                    self.storage.delete_favbook_thumb(&old.thumbnail);
                }
                self.state.bookmarks.retain(|b| b.id != bookmark_id);
                self.save_all();
                self.push_state(shell_wv);
            }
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
            ShellCommand::UpdateSettings { mut settings } => {
                let region_changed = self.state.settings.region != settings.region;
                let theme_changed = self.state.settings.theme != settings.theme;
                let vpn_changed = self.state.settings.vpn_adapter != settings.vpn_adapter;
                let adblock_changed = self.state.settings.adblock_enabled != settings.adblock_enabled
                    || self.state.settings.adblock_level != settings.adblock_level;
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
            }
            ShellCommand::OpenExternalUrl { url } => {
                let _ = self.create_tab(window, proxy, None, Some(url), None, None);
                self.push_state(shell_wv);
            }
            ShellCommand::ListNetworkAdapters => {
                let adapters = vpn_proxy::list_adapters();
                self.push_event(
                    shell_wv,
                    json!({ "type": "network_adapters", "adapters": adapters }),
                );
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
        }
    }
}