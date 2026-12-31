use serde_json::{json, Value};
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use wry::WebView;

use crate::models::PendingPasswordPrompt;
use crate::{download_bridge, BrowserApp, UserEvent};

impl BrowserApp {
    pub(crate) fn handle_tab_ipc(
        &mut self,
        raw: &str,
        window: &Window,
        shell_wv: &WebView,
        proxy: &EventLoopProxy<UserEvent>,
    ) {
        let Ok(val) = serde_json::from_str::<Value>(raw) else {
            return;
        };
        let msg_type = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let tab_id = val.get("tab_id").and_then(|v| v.as_str()).unwrap_or("");

        match msg_type {
            "meta" => {
                let title = val.get("title").and_then(|v| v.as_str()).unwrap_or("");
                let url = val.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let favicon = val.get("favicon").and_then(|v| v.as_str()).unwrap_or("");
                let mut profile_id_for_hist = None;
                let mut changed = false;

                let mut updated_title = None;
                let mut updated_favicon = None;
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    if tab.custom_title.is_none() && !title.is_empty() && tab.title != title {
                        tab.title = title.to_string();
                        updated_title = Some(tab.title.clone());
                        changed = true;
                    }
                    if !url.is_empty() && tab.url != url {
                        tab.url = url.to_string();
                        profile_id_for_hist = Some(tab.profile_id.clone());
                        changed = true;
                    }
                    if !favicon.is_empty() && tab.favicon != favicon {
                        tab.favicon = favicon.to_string();
                        updated_favicon = Some(tab.favicon.clone());
                        changed = true;
                    }
                    tab.is_loading = false;
                }
                if let Some(pid) = profile_id_for_hist {
                    self.record_history(&pid, title, url);
                    self.save_all();
                    if self.enforce_blocker_for_tab(window, proxy, shell_wv, tab_id, url) {
                        self.push_state(shell_wv);
                        return;
                    }
                    self.push_tabs_state(shell_wv);
                } else if changed {
                    self.mark_dirty();
                    self.push_event(
                        shell_wv,
                        json!({
                            "type": "tab_meta_update",
                            "tab_id": tab_id,
                            "title": updated_title,
                            "favicon": updated_favicon,
                        }),
                    );
                }
            }
            "password_capture" => {
                if !self.state.settings.ask_save_password {
                    return;
                }
                let domain = val.get("domain").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let url = val.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let username = val.get("username").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let password = val.get("password").and_then(|v| v.as_str()).unwrap_or("").to_string();
                if domain.is_empty() || password.is_empty() {
                    return;
                }
                let profile_id = self
                    .state
                    .tabs
                    .iter()
                    .find(|t| t.id == tab_id)
                    .map(|t| t.profile_id.clone())
                    .unwrap_or_else(|| self.state.active_profile_id.clone());

                // Don't prompt if exact credential is already saved
                let already_saved = self.passwords.iter().any(|p| {
                    p.domain == domain
                        && p.username == username
                        && p.password == password
                        && p.profile_id == profile_id
                });
                if !already_saved {
                    self.pending_password = Some(PendingPasswordPrompt {
                        tab_id: tab_id.to_string(),
                        profile_id,
                        domain,
                        url,
                        username,
                        password,
                    });
                    self.push_state(shell_wv);
                }
            }
            "shortcut" => {
                let action = val.get("action").and_then(|v| v.as_str()).unwrap_or("");
                match action {
                    "new_tab" => {
                        let _ = self.create_tab(window, proxy, None, None, None, None);
                        self.push_tabs_state(shell_wv);
                    }
                    "new_isolated_tab" => {
                        let _ = self.create_tab(window, proxy, None, None, Some(true), None);
                        self.push_tabs_state(shell_wv);
                    }
                    "close_tab" => {
                        if let Some(aid) = self.state.active_tab_id.clone() {
                            self.close_tab(window, proxy, &aid);
                            self.push_tabs_state(shell_wv);
                        }
                    }
                    other => {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "shortcut", "action": other }),
                        );
                    }
                }
            }
            "open_new_tab" => {
                let url = val
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim()
                    .to_string();
                if !url.is_empty() {
                    let (pid, sid) = self
                        .state
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .map(|t| (Some(t.profile_id.clone()), Some(t.session_id.clone())))
                        .unwrap_or((None, None));
                    let _ = self.create_tab(window, proxy, pid, Some(url), None, sid);
                    self.push_tabs_state(shell_wv);
                }
            }
            "find_result" => {
                let total = val.get("total").and_then(|v| v.as_u64()).unwrap_or(0);
                let active = val.get("active").and_then(|v| v.as_u64()).unwrap_or(0);
                self.push_event(
                    shell_wv,
                    json!({ "type": "find_result", "total": total, "active": active }),
                );
            }
            "phy_dm_rpc" => {
                let req_id = val.get("req_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let payload = val.get("payload").cloned().unwrap_or_else(|| json!({}));
                let msg_type = payload.get("type").and_then(|v| v.as_str()).unwrap_or("");
                if !req_id.is_empty() && msg_type == "GET_SAVED_LOGINS" {
                    let raw_dom = payload
                        .get("domain")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    let dom = raw_dom.strip_prefix("www.").unwrap_or(&raw_dom);
                    let tab_prof = self
                        .state
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .map(|t| t.profile_id.clone())
                        .unwrap_or_else(|| self.state.active_profile_id.clone());
                    let items: Vec<serde_json::Value> = if dom.is_empty() {
                        Vec::new()
                    } else {
                        self.passwords
                            .iter()
                            .filter(|pw| pw.profile_id == tab_prof && !pw.domain.is_empty())
                            .filter(|pw| {
                                let pd_raw = pw.domain.trim().to_ascii_lowercase();
                                let pd = pd_raw.strip_prefix("www.").unwrap_or(&pd_raw);
                                dom == pd
                                    || dom.ends_with(&format!(".{pd}"))
                                    || pd.ends_with(&format!(".{dom}"))
                            })
                            .map(|pw| {
                                json!({
                                    "id": pw.id,
                                    "domain": pw.domain,
                                    "username": pw.username,
                                    "password": pw.password,
                                })
                            })
                            .collect()
                    };
                    let _ = proxy.send_event(UserEvent::PhyDmRpcReply {
                        tab_id: tab_id.to_string(),
                        req_id,
                        response_json: json!({ "success": true, "items": items }).to_string(),
                    });
                } else if !req_id.is_empty() {
                    download_bridge::handle_rpc_async(
                        tab_id.to_string(),
                        req_id,
                        payload,
                        proxy.clone(),
                        self.effective_proxy_for_tab(tab_id),
                    );
                }
            }
            "copy_image_rgba" => {
                let width = val.get("width").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let height = val.get("height").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
                let b64 = val.get("data_b64").and_then(|v| v.as_str()).unwrap_or("");
                use base64::Engine;
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(b64) {
                    if crate::native_menu::set_clipboard_rgba(&bytes, width, height) {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "toast", "message": "🖼️ Gambar disalin ke clipboard!" }),
                        );
                    } else {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "toast", "message": "Gagal menyalin gambar ke clipboard" }),
                        );
                    }
                }
            }
            "copy_image_err" => {
                let msg = val
                    .get("message")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Gagal menyalin gambar");
                self.push_event(shell_wv, json!({ "type": "toast", "message": msg }));
            }
            "video_state" => {
                let playing = val.get("playing").and_then(|v| v.as_bool()).unwrap_or(false);
                let in_pip = val.get("in_pip").and_then(|v| v.as_bool()).unwrap_or(false);
                if playing {
                    self.pip_playing_tabs.insert(tab_id.to_string());
                } else {
                    self.pip_playing_tabs.remove(tab_id);
                }
                if in_pip {
                    self.pip_active_tabs.insert(tab_id.to_string());
                } else {
                    self.pip_active_tabs.remove(tab_id);
                    self.auto_pip_tabs.remove(tab_id);
                }
            }
            "phydm_grab_video" => {
                let raw_url = val.get("url").and_then(|v| v.as_str()).unwrap_or("").trim();
                let page_url = val.get("page_url").and_then(|v| v.as_str()).unwrap_or("").trim();
                let tab_info = self.state.tabs.iter().find(|t| t.id == tab_id);
                let target_url = if !raw_url.is_empty() && !raw_url.starts_with("blob:") {
                    raw_url.to_string()
                } else if !page_url.is_empty() && !page_url.starts_with("blob:") {
                    page_url.to_string()
                } else {
                    tab_info.map(|t| t.url.clone()).unwrap_or_default()
                };
                if !target_url.is_empty() && !target_url.starts_with("phy://") {
                    let title = val
                        .get("title")
                        .and_then(|v| v.as_str())
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| s.to_string())
                        .or_else(|| tab_info.map(|t| t.title.clone()))
                        .unwrap_or_else(|| "Web Video".to_string());
                    download_bridge::send_media_grab_async(
                        target_url,
                        title,
                        proxy.clone(),
                        self.effective_proxy_for_tab(tab_id),
                    );
                }
            }
            _ => {}
        }
    }
}