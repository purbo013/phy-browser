use chrono::Utc;
use serde_json::json;
use tao::event_loop::EventLoopProxy;
use tao::platform::windows::WindowExtWindows;
use tao::window::Window;
use uuid::Uuid;
use wry::WebView;

use crate::blocker::is_system_url;
use crate::models::{Bookmark, PinnedApp, Profile, ShellCommand, ViewportLayout};
use crate::native_menu::{show_native_profile_menu, show_native_tab_menu};
use crate::win32_layout::sync_shell_webview_bounds;
use crate::{hash_profile_pin, is_valid_profile_pin, logger, BrowserApp, UserEvent};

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
                self.push_ram_stats(proxy, true);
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
                    last_opened_at: Some(Utc::now().to_rfc3339()),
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
                    self.state.active_profile_id = pid.clone();
                    if let Some(p) = self.state.profiles.iter_mut().find(|p| p.id == pid) {
                        p.last_opened_at = Some(Utc::now().to_rfc3339());
                    }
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
                self.sort_pinned_tabs_first();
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
                reordered.append(&mut self.state.tabs);
                self.state.tabs = reordered;
                self.sort_pinned_tabs_first();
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
                        self.sort_pinned_tabs_first();
                        self.mark_dirty();
                        self.push_tabs_state(shell_wv);
                    }
                    2 => {
                        self.sleep_tab(&tab_id);
                        self.mark_dirty();
                        self.push_tabs_state(shell_wv);
                    }
                    3 => {
                        self.close_tab(window, proxy, &tab_id);
                        self.push_tabs_state(shell_wv);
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
                self.mark_dirty();
                self.push_tabs_state(shell_wv);
            }
            ShellCommand::SleepInactiveTabs => {
                let count = self.sleep_inactive_tabs();
                self.mark_dirty();
                self.push_tabs_state(shell_wv);
                self.push_ram_stats(proxy, true);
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
                    self.push_tabs_state(shell_wv);
                    if let Some(wv) = self.tab_webviews.get(&tid) {
                        let _ = wv.load_url(&resolved);
                    } else {
                        self.ensure_tab_webview(window, proxy, &tid);
                    }
                }
                self.sync_webview_visibility_and_bounds(window, proxy);
                self.mark_dirty();
                self.push_tabs_state(shell_wv);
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
                    self.push_tabs_state(shell_wv);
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
                folder,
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
                    let clean_folder = folder
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                        .unwrap_or("General")
                        .to_string();
                    self.state.bookmarks.insert(
                        0,
                        Bookmark {
                            id: bm_id.clone(),
                            profile_id,
                            title,
                            url: url.clone(),
                            favicon,
                            thumbnail: String::new(),
                            folder: clean_folder,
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
                folder,
            } => {
                if let Some(bm) = self.state.bookmarks.iter_mut().find(|b| b.id == bookmark_id) {
                    bm.title = title;
                    bm.url = url;
                    if let Some(f) = folder {
                        let clean = f.trim();
                        bm.folder = if clean.is_empty() {
                            "General".to_string()
                        } else {
                            clean.to_string()
                        };
                    }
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
            other => self.handle_feature_command(other, window, shell_wv, proxy),
        }
    }
}
