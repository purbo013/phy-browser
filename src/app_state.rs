use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use chrono::Utc;
use serde_json::{json, Value};
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use uuid::Uuid;
use wry::{
    dpi::{PhysicalPosition as WryPhysicalPosition, PhysicalSize as WryPhysicalSize},
    MemoryUsageLevel, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
};

use crate::blocker::{is_system_url, BlockDecision, BlockerEngine};
use crate::extensions::{build_extensions_init_script, load_extensions};
use crate::lan_share::{LanEvent, LanShareService};
use crate::models::{HistoryItem, TabInfo, ViewportLayout};
use crate::native_menu::attach_webview_context_menu;
use crate::scripts::tab_init_script;
use crate::storage::Storage;
use crate::webview_helpers::{attach_webview_audio_listener, attach_webview_nav_guard};
use crate::win32_layout::{
    apply_webview_physical_bounds, apply_webview_region, compute_content_physical_bounds,
    ensure_clipsiblings, window_client_physical_size,
};
use crate::{adblock, download_bridge, logger, vpn_proxy, BrowserApp, UserEvent};


impl BrowserApp {
    pub(crate) fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let storage = Storage::new();
        logger::init(storage.base_dir().to_path_buf());
        let mut state = storage.load_state();
        for t in &mut state.tabs {
            t.is_playing_audio = false;
            t.is_muted = false;
        }
        storage.cleanup_orphan_thumbs(&state);
        adblock::set_enabled(state.settings.adblock_enabled);
        adblock::set_level(state.settings.adblock_level);
        let passwords = storage.load_passwords();
        let extensions = load_extensions(storage.base_dir());
        let blocker = BlockerEngine::load(storage.base_dir());
        let vpn_adapter_shared = Arc::new(RwLock::new(state.settings.vpn_adapter.clone()));
        let local_proxy_port = vpn_proxy::start_local_proxy(Arc::clone(&vpn_adapter_shared)).ok();
        let metric_proxy = proxy.clone();
        vpn_proxy::start_auto_metric_watcher(Arc::clone(&vpn_adapter_shared), move |msg| {
            let _ = metric_proxy.send_event(UserEvent::LanEvent(LanEvent::Toast(msg)));
        });
        let lan_proxy = proxy.clone();
        let lan_share = LanShareService::start(
            storage.base_dir(),
            &state.settings.lan_device_name,
            &state.settings.lan_pin,
            move |ev| {
                let _ = lan_proxy.send_event(UserEvent::LanEvent(ev));
            },
        );
        Self {
            storage,
            state,
            passwords,
            pending_password: None,
            layout: ViewportLayout {
                x: 288.0,
                y: 50.0,
                width: 1052.0,
                height: 790.0,
                vw: 0.0,
                vh: 0.0,
                cutouts: Vec::new(),
                panel_rect: None,
                content_visible: false,
            },
            layout_pending_resize: false,
            web_contexts: HashMap::new(),
            session_lru: Vec::new(),
            tab_webviews: HashMap::new(),
            applied_bounds_cache: None,
            applied_visible_tabs: HashMap::new(),
            last_sleep_check: Instant::now(),
            last_ram_check: Instant::now() - Duration::from_secs(10),
            ram_probe_in_flight: Arc::new(AtomicBool::new(false)),
            vpn_adapter_shared,
            local_proxy_port,
            dns_proxies: HashMap::new(),
            lan_share,
            extensions,
            blocker,
            state_dirty: false,
            pip_playing_tabs: HashSet::new(),
            pip_active_tabs: HashSet::new(),
            auto_pip_tabs: HashSet::new(),
            active_web_panel_id: None,
            panel_webviews: HashMap::new(),
        }
    }

    pub(crate) fn effective_proxy_server(&self) -> Option<String> {
        if !self.state.settings.vpn_adapter.trim().is_empty() {
            return self
                .local_proxy_port
                .map(|port| format!("http://127.0.0.1:{port}"));
        }
        let p = self.state.settings.proxy_server.trim();
        if !p.is_empty() {
            return Some(p.to_string());
        }
        // Always route through local_proxy_port when available so toggling VPN Adapter
        // in Settings takes effect immediately without restarting PhyBrowser.
        self.local_proxy_port
            .map(|port| format!("http://127.0.0.1:{port}"))
    }

    pub(crate) fn effective_proxy_for_tab(&self, tab_id: &str) -> Option<String> {
        let has_vpn_or_proxy = !self.state.settings.vpn_adapter.trim().is_empty()
            || !self.state.settings.proxy_server.trim().is_empty();
        if has_vpn_or_proxy {
            return self.effective_proxy_server();
        }
        let prof_dns = self
            .state
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .and_then(|t| self.state.profiles.iter().find(|p| p.id == t.profile_id))
            .map(|p| p.dns_provider.as_str())
            .unwrap_or("");
        if !prof_dns.trim().is_empty() {
            if let Some(&port) = self.dns_proxies.get(prof_dns) {
                return Some(format!("http://127.0.0.1:{port}"));
            }
        }
        self.effective_proxy_server()
    }

    pub(crate) fn profile_blocker_enabled(&self, tab_id: &str) -> bool {
        self.state
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .and_then(|t| self.state.profiles.iter().find(|p| p.id == t.profile_id))
            .map(|p| p.blocker_enabled)
            .unwrap_or(true)
    }

    pub(crate) fn enforce_blocker_for_tab(
        &mut self,
        window: &Window,
        proxy: &EventLoopProxy<UserEvent>,
        shell_wv: &WebView,
        tab_id: &str,
        url: &str,
    ) -> bool {
        if is_system_url(url) || !self.profile_blocker_enabled(tab_id) {
            return false;
        }
        match self.blocker.check_url(url) {
            BlockDecision::Blocked(reason) => {
                self.close_tab(window, proxy, tab_id);
                self.push_event(
                    shell_wv,
                    json!({ "type": "toast", "message": format!("🚫 Tab ditutup oleh Blocker ({reason})") }),
                );
                true
            }
            BlockDecision::Pending | BlockDecision::Allow => false,
        }
    }

    pub(crate) fn enforce_blocker_on_navigation(
        &mut self,
        window: &Window,
        proxy: &EventLoopProxy<UserEvent>,
        shell_wv: &WebView,
        tab_id: &str,
        url: &str,
    ) -> bool {
        if is_system_url(url) || !self.profile_blocker_enabled(tab_id) {
            return false;
        }
        if let BlockDecision::Blocked(reason) = self.blocker.check_blocked_only(url) {
            self.close_tab(window, proxy, tab_id);
            self.push_state(shell_wv);
            self.push_event(
                shell_wv,
                json!({ "type": "toast", "message": format!("🚫 Tab ditutup oleh Blocker ({reason})") }),
            );
            return true;
        }
        false
    }

    pub(crate) fn sweep_open_tabs_against_blocker(
        &mut self,
        window: &Window,
        proxy: &EventLoopProxy<UserEvent>,
        shell_wv: &WebView,
    ) -> usize {
        let candidates: Vec<(String, String)> = self
            .state
            .tabs
            .iter()
            .filter(|t| {
                !is_system_url(&t.url)
                    && self
                        .state
                        .profiles
                        .iter()
                        .find(|p| p.id == t.profile_id)
                        .map(|p| p.blocker_enabled)
                        .unwrap_or(true)
            })
            .map(|t| (t.id.clone(), t.url.clone()))
            .collect();
        let mut closed = 0usize;
        for (tid, url) in candidates {
            if matches!(self.blocker.check_url(&url), BlockDecision::Blocked(_)) {
                self.close_tab(window, proxy, &tid);
                closed += 1;
            }
        }
        if closed > 0 {
            self.push_event(
                shell_wv,
                json!({ "type": "toast", "message": format!("🚫 {closed} tab cocok aturan blokir ditutup otomatis") }),
            );
        }
        closed
    }

    pub(crate) fn mark_dirty(&mut self) {
        self.state_dirty = true;
    }

    pub(crate) fn sort_pinned_tabs_first(&mut self) {
        let mut pinned = Vec::with_capacity(self.state.tabs.len());
        let mut normal = Vec::new();
        for t in self.state.tabs.drain(..) {
            if t.is_pinned {
                pinned.push(t);
            } else {
                normal.push(t);
            }
        }
        pinned.extend(normal);
        self.state.tabs = pinned;
    }

    pub(crate) fn apply_rename_tab(&mut self, shell_wv: &WebView, tab_id: &str, title: &str) {
        let clean = title.trim().to_string();
        if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
            if clean.is_empty() {
                tab.custom_title = None;
                if tab.url == "phy://newtab" {
                    tab.title = "New Tab".to_string();
                } else if let Some(wv) = self.tab_webviews.get(tab_id) {
                    let _ = wv.evaluate_script(
                        "window.ipc && window.ipc.postMessage(JSON.stringify({type:'title',title:document.title}));",
                    );
                }
            } else {
                tab.custom_title = Some(clean.clone());
                tab.title = clean;
            }
        }
        self.mark_dirty();
        self.push_tabs_state(shell_wv);
    }

    pub(crate) fn sleep_other_profiles(&mut self, keep_profile_id: &str) {
        let tabs_to_sleep: Vec<String> = self
            .state
            .tabs
            .iter()
            .filter(|t| t.profile_id != keep_profile_id && self.tab_webviews.contains_key(&t.id))
            .map(|t| t.id.clone())
            .collect();
        for tid in tabs_to_sleep {
            if self.tab_webviews.remove(&tid).is_some() {
                if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tid) {
                    t.is_sleeping = true;
                }
            }
        }
        let mut keep_sessions = std::collections::HashSet::new();
        keep_sessions.insert(format!("prof_{keep_profile_id}"));
        for t in &self.state.tabs {
            if t.profile_id == keep_profile_id {
                let sk = if t.session_id.is_empty() {
                    format!("prof_{}", t.profile_id)
                } else {
                    t.session_id.clone()
                };
                keep_sessions.insert(sk);
            }
        }
        self.web_contexts.retain(|k, _| keep_sessions.contains(k));
        self.session_lru.retain(|k| keep_sessions.contains(k));
    }

    pub(crate) fn activate_profile(
        &mut self,
        window: &Window,
        proxy: &EventLoopProxy<UserEvent>,
        shell_wv: &WebView,
        profile_id: &str,
    ) {
        if let Some(prev_id) = self.state.active_tab_id.clone() {
            self.trigger_auto_pip_for_tab(&prev_id);
        }
        let now_iso = Utc::now().to_rfc3339();
        let prev_prof_id = self.state.active_profile_id.clone();
        if prev_prof_id != profile_id {
            if let Some(prev_p) = self.state.profiles.iter_mut().find(|p| p.id == prev_prof_id) {
                prev_p.last_opened_at = Some(now_iso.clone());
            }
        }
        if let Some(target_p) = self.state.profiles.iter_mut().find(|p| p.id == profile_id) {
            target_p.last_opened_at = Some(now_iso);
        }
        self.state.active_profile_id = profile_id.to_string();
        let tab_in_profile = self
            .state
            .tabs
            .iter()
            .rev()
            .find(|t| t.profile_id == profile_id)
            .map(|t| t.id.clone());
        if let Some(tid) = tab_in_profile {
            self.state.active_tab_id = Some(tid);
        } else {
            let _ = self.create_tab(window, proxy, Some(profile_id.to_string()), None, None, None);
        }
        if self.state.settings.sleep_other_profiles_on_switch {
            self.sleep_other_profiles(profile_id);
        }
        self.sync_webview_visibility_and_bounds(window, proxy);
        self.save_all();
        self.push_state(shell_wv);
    }

    pub(crate) fn save_all(&mut self) {
        self.storage.save_state(&self.state);
        self.state_dirty = false;
    }

    pub(crate) fn save_if_dirty(&mut self) {
        if self.state_dirty {
            self.save_all();
        }
    }

    pub(crate) fn push_tabs_state(&self, shell_wv: &WebView) {
        let payload = json!({
            "type": "state_sync",
            "tabs_only": true,
            "tabs": self.state.tabs,
            "active_profile_id": self.state.active_profile_id,
            "active_tab_id": self.state.active_tab_id,
        });
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        if let Err(e) = shell_wv.evaluate_script(&js) {
            logger::log_error("SHELL_EVAL", &format!("{e:?}"));
        }
    }

    pub(crate) fn push_state(&self, shell_wv: &WebView) {
        let payload = json!({
            "type": "state_sync",
            "profiles": self.state.profiles,
            "tabs": self.state.tabs,
            "active_profile_id": self.state.active_profile_id,
            "active_tab_id": self.state.active_tab_id,
            "bookmarks": self.state.bookmarks,
            "history_count": self.state.history.len(),
            "notes": self.state.notes,
            "favbooks_count": self.state.favorite_books.len(),
            "web_panels": self.state.web_panels,
            "active_web_panel_id": self.active_web_panel_id,
            "passwords": self.passwords,
            "settings": self.state.settings,
            "pending_password": self.pending_password,
            "extensions": self.extensions,
            "blocker": self.blocker.config,
            "adblock_blocked": adblock::blocked_count(),
            "vpn_split_status": vpn_proxy::get_split_tunnel_status(&self.state.settings.vpn_adapter),
        });
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        if let Err(e) = shell_wv.evaluate_script(&js) {
            logger::log_error("SHELL_EVAL", &format!("{e:?}"));
        }
    }

    pub(crate) fn push_history_state(&self, shell_wv: &WebView) {
        let payload = json!({
            "type": "history_sync",
            "history": self.state.history,
        });
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        if let Err(e) = shell_wv.evaluate_script(&js) {
            logger::log_error("SHELL_EVAL", &format!("{e:?}"));
        }
    }

    pub(crate) fn push_favbooks_state(&self, shell_wv: &WebView) {
        let resolved: Vec<crate::models::FavoriteBook> = self
            .state
            .favorite_books
            .iter()
            .map(|f| {
                let mut item = f.clone();
                if !item.thumbnail.is_empty() {
                    item.thumbnail = self.storage.resolve_favbook_thumb(&item.thumbnail);
                }
                item
            })
            .collect();
        let payload = json!({
            "type": "favbooks_sync",
            "favorite_books": resolved,
        });
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        if let Err(e) = shell_wv.evaluate_script(&js) {
            logger::log_error("SHELL_EVAL", &format!("{e:?}"));
        }
    }

    pub(crate) fn push_bookmarks_state(&self, shell_wv: &WebView) {
        let resolved: Vec<crate::models::Bookmark> = self
            .state
            .bookmarks
            .iter()
            .map(|b| {
                let mut item = b.clone();
                if !item.thumbnail.is_empty() {
                    item.thumbnail = self.storage.resolve_favbook_thumb(&item.thumbnail);
                }
                item
            })
            .collect();
        let payload = json!({
            "type": "bookmarks_sync",
            "bookmarks": resolved,
        });
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        if let Err(e) = shell_wv.evaluate_script(&js) {
            logger::log_error("SHELL_EVAL", &format!("{e:?}"));
        }
    }

    pub(crate) fn quick_menu_payload(&self) -> Value {
        let active_prof = self
            .state
            .profiles
            .iter()
            .find(|pr| pr.id == self.state.active_profile_id);
        let accent = active_prof
            .map(|pr| pr.color.clone())
            .unwrap_or_else(|| "#6366f1".to_string());
        let zoom_pct = self
            .state
            .active_tab_id
            .as_ref()
            .and_then(|aid| self.state.tabs.iter().find(|t| &t.id == aid))
            .map(|t| (t.zoom_level * 100.0).round() as i32)
            .unwrap_or(100);
        json!({
            "theme": self.state.settings.theme,
            "accent": accent,
            "settings": self.state.settings,
            "adblock_blocked": adblock::blocked_count(),
            "zoom_pct": zoom_pct,
        })
    }

    pub(crate) fn blocker_payload(&self) -> Value {
        let active_prof = self
            .state
            .profiles
            .iter()
            .find(|pr| pr.id == self.state.active_profile_id);
        let accent = active_prof
            .map(|pr| pr.color.clone())
            .unwrap_or_else(|| "#6366f1".to_string());
        json!({
            "theme": self.state.settings.theme,
            "accent": accent,
            "active_profile_id": self.state.active_profile_id,
            "active_profile_name": active_prof.map(|pr| pr.name.as_str()).unwrap_or("Profil"),
            "profile_blocker_enabled": active_prof.map(|pr| pr.blocker_enabled).unwrap_or(true),
            "blocker": self.blocker.config,
        })
    }

    pub(crate) fn push_event(&self, shell_wv: &WebView, payload: Value) {
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        if let Err(e) = shell_wv.evaluate_script(&js) {
            logger::log_error("SHELL_EVAL", &format!("{e:?}"));
        }
    }

    pub(crate) fn push_lan_state(&self, shell_wv: &WebView, unread: bool) {
        let (device_name, tcp_port, has_pin) = self.lan_share.info();
        self.push_event(
            shell_wv,
            json!({
                "type": "lan_sync",
                "device_name": device_name,
                "tcp_port": tcp_port,
                "has_pin": has_pin,
                "peers": self.lan_share.peers(),
                "items": self.lan_share.items(),
                "unread": unread,
            }),
        );
    }

    pub(crate) fn push_ram_stats(&mut self, proxy: &EventLoopProxy<UserEvent>, force: bool) {
        if !force && self.last_ram_check.elapsed() < Duration::from_secs(8) {
            return;
        }
        if self.ram_probe_in_flight.swap(true, Ordering::AcqRel) {
            return;
        }
        self.last_ram_check = Instant::now();
        let in_flight = Arc::clone(&self.ram_probe_in_flight);
        let vpn_adapter = self.state.settings.vpn_adapter.clone();
        let p = proxy.clone();
        std::thread::spawn(move || {
            let stats = crate::ram::measure_browser_ram();
            let split_status = vpn_proxy::get_split_tunnel_status(&vpn_adapter);
            let active_downloads = crate::media_engine::active_download_count();
            let payload = json!({
                "type": "ram_stats",
                "total_mb": stats.total_mb,
                "shell_mb": stats.shell_mb,
                "webview_mb": stats.webview_mb,
                "process_count": stats.process_count,
                "adblock_blocked": adblock::blocked_count(),
                "vpn_split_status": split_status,
                "active_downloads": active_downloads,
            });
            in_flight.store(false, Ordering::Release);
            let _ = p.send_event(UserEvent::RamStatsReady(payload));
        });
    }

    pub(crate) fn resolve_url(&self, raw: &str) -> String {
        let s = raw.trim();
        if s.is_empty() || s.starts_with("phy://") {
            return if s.is_empty() {
                "phy://newtab".to_string()
            } else {
                s.to_string()
            };
        }
        if s.starts_with("http://") || s.starts_with("https://") {
            return s.to_string();
        }
        // Check if it looks like a domain or localhost
        let looks_like_host = !s.contains(' ')
            && (s.contains('.')
                || s.starts_with("localhost")
                || s.starts_with("127.0.0.1"));
        if looks_like_host {
            let scheme = if s.starts_with("localhost") || s.starts_with("127.0.0.1") {
                "http"
            } else {
                "https"
            };
            return format!("{scheme}://{s}");
        }
        // Otherwise use configured search engine
        let encoded: String = url::form_urlencoded::byte_serialize(s.as_bytes()).collect();
        match self.state.settings.search_engine.as_str() {
            "duckduckgo" => format!("https://duckduckgo.com/?q={encoded}"),
            "bing" => format!("https://www.bing.com/search?q={encoded}"),
            "brave" => format!("https://search.brave.com/search?q={encoded}"),
            _ => format!("https://www.google.com/search?q={encoded}"),
        }
    }

    pub(crate) fn content_physical_bounds(&self, window: &Window) -> Option<(i32, i32, i32, i32)> {
        let (cw, ch) = window_client_physical_size(window);
        compute_content_physical_bounds(
            &self.layout,
            cw,
            ch,
            window.scale_factor(),
            self.layout_pending_resize,
        )
    }

    pub(crate) fn content_physical_cutouts(
        &self,
        window: &Window,
        tab_x: i32,
        tab_y: i32,
    ) -> Vec<(i32, i32, i32, i32, bool)> {
        if self.layout.cutouts.is_empty() {
            return Vec::new();
        }
        let (cw, ch) = window_client_physical_size(window);
        if cw <= 0 || ch <= 0 {
            return Vec::new();
        }
        let scale = window.scale_factor().max(0.5);
        let use_ratio = !self.layout_pending_resize && self.layout.vw > 0.0 && self.layout.vh > 0.0;
        let sx = if use_ratio { cw as f64 / self.layout.vw } else { scale };
        let sy = if use_ratio { ch as f64 / self.layout.vh } else { scale };
        self.layout
            .cutouts
            .iter()
            .filter_map(|c| {
                let left = (c.x * sx).round() as i32 - tab_x;
                let top = (c.y * sy).round() as i32 - tab_y;
                let right = ((c.x + c.width) * sx).round() as i32 - tab_x;
                let bottom = ((c.y + c.height) * sy).round() as i32 - tab_y;
                if right > left && bottom > top {
                    Some((left, top, right, bottom, c.sharp))
                } else {
                    None
                }
            })
            .collect()
    }

    pub(crate) fn content_rect(&self, window: &Window) -> Rect {
        if let Some((x, y, w, h)) = self.content_physical_bounds(window) {
            Rect {
                position: WryPhysicalPosition::new(x, y).into(),
                size: WryPhysicalSize::new(w, h).into(),
            }
        } else {
            let scale = window.scale_factor().max(0.5);
            Rect {
                position: WryPhysicalPosition::new(
                    (self.layout.x * scale).round() as i32,
                    (self.layout.y * scale).round() as i32,
                )
                .into(),
                size: WryPhysicalSize::new(
                    (self.layout.width.max(1.0) * scale).round() as i32,
                    (self.layout.height.max(1.0) * scale).round() as i32,
                )
                .into(),
            }
        }
    }

    pub(crate) fn notify_active_webview_moved(&self, shell_wv: &WebView) {
        unsafe {
            let _ = shell_wv.controller().NotifyParentWindowPositionChanged();
        }
        if let Some(ref aid) = self.state.active_tab_id {
            if let Some(wv) = self.tab_webviews.get(aid) {
                unsafe {
                    let _ = wv.controller().NotifyParentWindowPositionChanged();
                }
            }
        }
    }

    pub(crate) fn touch_session_lru(&mut self, session_key: &str) {
        self.session_lru.retain(|k| k != session_key);
        self.session_lru.push(session_key.to_string());
    }

    /// Evicts oldest inactive WebViews and WebContexts when exceeding configured RAM caps
    /// so having 20 profiles x 20 tabs never bloats memory.
    pub(crate) fn enforce_memory_caps(&mut self) {
        let active_tab_id = self.state.active_tab_id.clone();
        let active_session = active_tab_id
            .as_ref()
            .and_then(|aid| self.state.tabs.iter().find(|t| &t.id == aid))
            .map(|t| {
                if t.session_id.is_empty() {
                    format!("prof_{}", t.profile_id)
                } else {
                    t.session_id.clone()
                }
            });

        // 1. Cap simultaneous active WebViews (tabs)
        let max_tabs = self.state.settings.max_active_tabs.max(1) as usize;
        if self.tab_webviews.len() > max_tabs {
            let mut candidates: Vec<(String, i64)> = self
                .state
                .tabs
                .iter()
                .filter(|t| {
                    Some(t.id.as_str()) != active_tab_id.as_deref()
                        && self.tab_webviews.contains_key(&t.id)
                })
                .map(|t| (t.id.clone(), t.last_active_at))
                .collect();
            // Oldest first
            candidates.sort_by_key(|x| x.1);
            let excess = self.tab_webviews.len().saturating_sub(max_tabs);
            for (tid, _) in candidates.into_iter().take(excess) {
                self.sleep_tab(&tid);
            }
        }

        // 2. Cap simultaneous active WebContexts (profiles/sessions)
        let max_profiles = self.state.settings.max_active_profiles.max(1) as usize;
        while self.web_contexts.len() > max_profiles {
            let victim = self
                .session_lru
                .iter()
                .find(|s| Some(s.as_str()) != active_session.as_deref())
                .cloned();
            let Some(victim_key) = victim else { break };

            // Sleep all tabs belonging to this evicted session first
            let tabs_to_sleep: Vec<String> = self
                .state
                .tabs
                .iter()
                .filter(|t| {
                    let sk = if t.session_id.is_empty() {
                        format!("prof_{}", t.profile_id)
                    } else {
                        t.session_id.clone()
                    };
                    sk == victim_key && self.tab_webviews.contains_key(&t.id)
                })
                .map(|t| t.id.clone())
                .collect();
            for tid in tabs_to_sleep {
                self.sleep_tab(&tid);
            }
            self.web_contexts.remove(&victim_key);
            self.session_lru.retain(|k| k != &victim_key);
        }
    }

    pub(crate) fn ensure_tab_webview(
        &mut self,
        window: &Window,
        proxy: &EventLoopProxy<UserEvent>,
        tab_id: &str,
    ) {
        let tab_opt = self.state.tabs.iter().find(|t| t.id == tab_id).cloned();
        let Some(tab) = tab_opt else { return };
        if tab.url.starts_with("phy://") {
            return;
        }
        let session_key = if tab.session_id.is_empty() {
            format!("tab_{}", tab.id)
        } else {
            tab.session_id.clone()
        };
        self.touch_session_lru(&session_key);

        if self.tab_webviews.contains_key(tab_id) {
            return;
        }

        let session_dir = self.storage.session_data_dir(&session_key);
        let mut init_js = tab_init_script(
            &tab.id,
            self.state.settings.adblock_enabled,
            self.state.settings.adblock_level,
            &self.state.settings.region,
            self.state.settings.floating_video_grab,
        );
        let ext_js = build_extensions_init_script(&self.extensions);
        if !ext_js.is_empty() {
            init_js.push('\n');
            init_js.push_str(&ext_js);
        }
        let rect = self.content_rect(window);

        let has_vpn_or_proxy = !self.state.settings.vpn_adapter.trim().is_empty()
            || !self.state.settings.proxy_server.trim().is_empty();
        let prof_dns = self
            .state
            .profiles
            .iter()
            .find(|p| p.id == tab.profile_id)
            .map(|p| p.dns_provider.clone())
            .unwrap_or_default();

        let effective_proxy = if !has_vpn_or_proxy && !prof_dns.trim().is_empty() {
            let port_opt = if let Some(&p) = self.dns_proxies.get(&prof_dns) {
                Some(p)
            } else if let Ok(port) = vpn_proxy::start_dns_proxy(prof_dns.clone()) {
                self.dns_proxies.insert(prof_dns.clone(), port);
                Some(port)
            } else {
                None
            };
            port_opt
                .map(|p| format!("http://127.0.0.1:{p}"))
                .or_else(|| self.effective_proxy_server())
        } else {
            self.effective_proxy_server()
        };

        let web_context = self
            .web_contexts
            .entry(session_key)
            .or_insert_with(|| WebContext::new(Some(session_dir)));

        let p_ipc = proxy.clone();
        let p_title = proxy.clone();
        let p_newwin = proxy.clone();
        let tid_title = tab.id.clone();
        let tid_newwin = tab.id.clone();

        let mut browser_args = String::from(
            "--disable-gpu-shader-disk-cache --disk-cache-size=33554432 --media-cache-size=16777216 --renderer-process-limit=4 --enable-features=AutoPictureInPictureForVideoPlayback,FluentOverlayScrollbar,OverlayScrollbar --autoplay-policy=no-user-gesture-required",
        );
        if let Some(ref proxy_val) = effective_proxy {
            browser_args.push_str(&format!(" --proxy-server={proxy_val}"));
        }

        let builder = WebViewBuilder::with_web_context(web_context)
            .with_bounds(rect)
            .with_visible(false)
            .with_url(&tab.url)
            .with_devtools(true)
            .with_additional_browser_args(&browser_args)
            .with_initialization_script(&init_js)
            .with_ipc_handler(move |req| {
                let _ = p_ipc.send_event(UserEvent::TabIpc(req.body().to_string()));
            })
            .with_document_title_changed_handler(move |title| {
                let _ = p_title.send_event(UserEvent::TabTitleChanged {
                    tab_id: tid_title.clone(),
                    title,
                });
            })
            .with_new_window_req_handler(move |url| {
                let _ = p_newwin.send_event(UserEvent::TabNewWindow {
                    tab_id: tid_newwin.clone(),
                    url,
                });
                false // Handled inside PhyBrowser as a new tab in the same isolated profile!
            });

        let t_build = Instant::now();
        if let Ok(wv) = builder.build_as_child(window) {
            let elapsed_ms = t_build.elapsed().as_millis();
            if elapsed_ms >= 2000 {
                logger::log_error(
                    "WEBVIEW_BUILD_SLOW",
                    &format!("build_as_child took {elapsed_ms}ms for tab {tab_id}"),
                );
            }
            ensure_clipsiblings(&wv);
            if let Some((x, y, w, h)) = self.content_physical_bounds(window) {
                apply_webview_physical_bounds(&wv, x, y, w, h, None);
            }
            let _ = wv.zoom(tab.zoom_level);
            attach_webview_context_menu(&wv, tab.id.clone(), proxy.clone());
            attach_webview_nav_guard(&wv, tab.id.clone(), proxy.clone());
            attach_webview_audio_listener(&wv, tab.id.clone(), proxy.clone());
            adblock::attach_webview_adblocker(&wv);
            download_bridge::attach_webview_download_handler(&wv, proxy.clone(), effective_proxy.clone());
            if self.state.settings.disable_cache {
                crate::webview_helpers::apply_webview_disable_cache(&wv, true);
            }
            self.tab_webviews.insert(tab.id.clone(), wv);
            self.applied_bounds_cache = None;
            self.applied_visible_tabs.remove(&tab.id);
            if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                t.is_sleeping = false;
                t.last_active_at = Utc::now().timestamp();
            }
        }
    }

    pub(crate) fn panel_physical_bounds(&self, window: &Window) -> Option<(i32, i32, i32, i32)> {
        let pr = self.layout.panel_rect.as_ref()?;
        if pr.width <= 1.0 || pr.height <= 1.0 {
            return None;
        }
        let (cw, ch) = window_client_physical_size(window);
        if cw == 0 || ch == 0 {
            return None;
        }
        let vw = self.layout.vw.max(1.0);
        let vh = self.layout.vh.max(1.0);
        let sx = cw as f64 / vw;
        let sy = ch as f64 / vh;
        let x = (pr.x * sx).round() as i32;
        let y = (pr.y * sy).round() as i32;
        let w = (pr.width * sx).round().max(1.0) as i32;
        let h = (pr.height * sy).round().max(1.0) as i32;
        Some((x, y, w, h))
    }

    pub(crate) fn ensure_panel_webview(&mut self, window: &Window, panel_id: &str) {
        if self.panel_webviews.contains_key(panel_id) {
            return;
        }
        let Some(panel) = self.state.web_panels.iter().find(|p| p.id == panel_id).cloned() else {
            return;
        };
        let session_key = "global_panels".to_string();
        let session_dir = self.storage.session_data_dir(&session_key);
        let effective_proxy = self.effective_proxy_server();
        let rect = self.content_rect(window);
        let web_context = self
            .web_contexts
            .entry(session_key)
            .or_insert_with(|| WebContext::new(Some(session_dir)));

        let mut browser_args = String::from(
            "--disable-gpu-shader-disk-cache --disk-cache-size=33554432 --media-cache-size=16777216 --renderer-process-limit=4 --enable-features=FluentOverlayScrollbar,OverlayScrollbar",
        );
        if let Some(ref proxy_val) = effective_proxy {
            browser_args.push_str(&format!(" --proxy-server={proxy_val}"));
        }
        let builder = WebViewBuilder::with_web_context(web_context)
            .with_bounds(rect)
            .with_visible(false)
            .with_url(&panel.url)
            .with_devtools(true)
            .with_initialization_script(crate::scripts::panel_init_script())
            .with_additional_browser_args(&browser_args);

        if let Ok(wv) = builder.build_as_child(window) {
            ensure_clipsiblings(&wv);
            if let Some((x, y, w, h)) = self.panel_physical_bounds(window) {
                apply_webview_physical_bounds(&wv, x, y, w, h, None);
            }
            adblock::attach_webview_adblocker(&wv);
            if self.state.settings.disable_cache {
                crate::webview_helpers::apply_webview_disable_cache(&wv, true);
            }
            self.panel_webviews.insert(panel.id, wv);
        }
    }

    pub(crate) fn sync_webview_visibility_and_bounds(&mut self, window: &Window, proxy: &EventLoopProxy<UserEvent>) {
        let active_id = self.state.active_tab_id.clone();

        if self.layout.content_visible {
            if let Some(ref aid) = active_id {
                self.ensure_tab_webview(window, proxy, aid);
                self.enforce_memory_caps();
            }
        }

        let phys_bounds = self.content_physical_bounds(window);
        let cutouts = if self.layout_pending_resize {
            Vec::new()
        } else {
            phys_bounds
                .map(|(x, y, _, _)| self.content_physical_cutouts(window, x, y))
                .unwrap_or_default()
        };
        let corner_radius = (28.0 * window.scale_factor().max(0.5)).round() as i32;

        for (tid, wv) in &self.tab_webviews {
            let show = self.layout.content_visible && Some(tid.as_str()) == active_id.as_deref();
            if show {
                if let Some((x, y, w, h)) = phys_bounds {
                    let next_key = (tid.clone(), x, y, w, h);
                    if self.applied_bounds_cache.as_ref() != Some(&next_key) {
                        let hwnd_top = windows::Win32::UI::WindowsAndMessaging::HWND_TOP;
                        apply_webview_physical_bounds(wv, x, y, w, h, Some(hwnd_top));
                        self.applied_bounds_cache = Some(next_key);
                    }
                    apply_webview_region(wv, w, h, &cutouts, corner_radius);
                }
                if self.applied_visible_tabs.get(tid).copied() != Some(true) {
                    let _ = wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                    let _ = wv.set_visible(true);
                    self.applied_visible_tabs.insert(tid.clone(), true);
                }
            } else if self.applied_visible_tabs.get(tid).copied() != Some(false) {
                let _ = wv.set_visible(false);
                if !self.pip_active_tabs.contains(tid) && !self.pip_playing_tabs.contains(tid) {
                    let _ = wv.set_memory_usage_level(MemoryUsageLevel::Low);
                }
                self.applied_visible_tabs.insert(tid.clone(), false);
            }
        }
        self.applied_visible_tabs
            .retain(|tid, _| self.tab_webviews.contains_key(tid));
        if !self.layout.content_visible {
            self.applied_bounds_cache = None;
        }

        if let Some(ref pid) = self.active_web_panel_id.clone() {
            if self.panel_physical_bounds(window).is_some() {
                self.ensure_panel_webview(window, pid);
            }
        }
        let panel_bounds = self.panel_physical_bounds(window);
        let active_panel = self.active_web_panel_id.clone();
        for (pid, wv) in &self.panel_webviews {
            let show = Some(pid.as_str()) == active_panel.as_deref() && panel_bounds.is_some();
            if show {
                let _ = wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                let _ = wv.set_visible(true);
                if let Some((x, y, w, h)) = panel_bounds {
                    let hwnd_top = windows::Win32::UI::WindowsAndMessaging::HWND_TOP;
                    apply_webview_physical_bounds(wv, x, y, w, h, Some(hwnd_top));
                    let panel_cutouts = if self.layout_pending_resize {
                        Vec::new()
                    } else {
                        self.content_physical_cutouts(window, x, y)
                    };
                    apply_webview_region(wv, w, h, &panel_cutouts, corner_radius);
                }
            } else {
                let _ = wv.set_visible(false);
            }
        }
    }

    pub(crate) fn create_tab(
        &mut self,
        window: &Window,
        proxy: &EventLoopProxy<UserEvent>,
        profile_id: Option<String>,
        url: Option<String>,
        isolated: Option<bool>,
        explicit_session_id: Option<String>,
    ) -> String {
        let target_profile_id = profile_id.unwrap_or_else(|| self.state.active_profile_id.clone());
        let is_isolated = isolated.unwrap_or(self.state.settings.isolate_per_tab);

        // If a PinnedApp already has an open tab with this session_id, focus it (Shift-style)
        if let Some(ref sid) = explicit_session_id {
            if sid.starts_with("app_") {
                if let Some(existing) = self.state.tabs.iter().find(|t| t.session_id == *sid) {
                    let existing_id = existing.id.clone();
                    self.state.active_tab_id = Some(existing_id.clone());
                    self.state.active_profile_id = existing.profile_id.clone();
                    self.layout.content_visible = !existing.url.starts_with("phy://");
                    self.sync_webview_visibility_and_bounds(window, proxy);
                    self.save_all();
                    return existing_id;
                }
            }
        }

        let session_id = if let Some(sid) = explicit_session_id {
            sid
        } else if is_isolated {
            format!("tab_{}", Uuid::new_v4().simple())
        } else {
            format!("prof_{target_profile_id}")
        };

        let resolved = url
            .map(|u| self.resolve_url(&u))
            .unwrap_or_else(|| {
                let hp = self.state.settings.homepage.trim();
                if hp.is_empty() {
                    "phy://newtab".to_string()
                } else {
                    self.resolve_url(hp)
                }
            });
        let title = if resolved == "phy://newtab" {
            "New Tab".to_string()
        } else {
            resolved.clone()
        };

        let tab_id = Uuid::new_v4().to_string();
        self.state.tabs.push(TabInfo {
            id: tab_id.clone(),
            profile_id: target_profile_id.clone(),
            session_id: session_id.clone(),
            title,
            url: resolved.clone(),
            favicon: String::new(),
            is_loading: !resolved.starts_with("phy://"),
            is_sleeping: false,
            is_isolated: !session_id.starts_with("prof_"),
            is_pinned: false,
            is_playing_audio: false,
            is_muted: false,
            group_name: String::new(),
            group_color: String::new(),
            custom_title: None,
            zoom_level: self.state.settings.default_zoom.clamp(0.5, 2.0),
            last_active_at: Utc::now().timestamp(),
            created_at: Utc::now().to_rfc3339(),
        });

        self.state.active_profile_id = target_profile_id;
        self.state.active_tab_id = Some(tab_id.clone());
        self.layout.content_visible = !resolved.starts_with("phy://");
        self.sync_webview_visibility_and_bounds(window, proxy);
        self.mark_dirty();
        tab_id
    }

    pub(crate) fn close_tab(&mut self, window: &Window, proxy: &EventLoopProxy<UserEvent>, tab_id: &str) {
        self.pip_playing_tabs.remove(tab_id);
        self.pip_active_tabs.remove(tab_id);
        self.auto_pip_tabs.remove(tab_id);
        self.tab_webviews.remove(tab_id);
        let removed = self.state.tabs.iter().find(|t| t.id == tab_id).cloned();
        self.state.tabs.retain(|t| t.id != tab_id);

        if let Some(tab) = removed {
            // Only remove per-tab session directory if no other tab or pinned app uses it
            if tab.session_id.starts_with("tab_") {
                let still_used = self.state.tabs.iter().any(|t| t.session_id == tab.session_id)
                    || self.state.profiles.iter().any(|p| {
                        p.pinned_apps.iter().any(|a| a.session_id == tab.session_id)
                    });
                if !still_used {
                    self.web_contexts.remove(&tab.session_id);
                    self.storage.delete_session_data_dir(&tab.session_id);
                }
            }
        }

        if self.state.active_tab_id.as_deref() == Some(tab_id) {
            let next_tab = self
                .state
                .tabs
                .iter()
                .rev()
                .find(|t| t.profile_id == self.state.active_profile_id)
                .or_else(|| self.state.tabs.last())
                .map(|t| t.id.clone());

            if let Some(nid) = next_tab {
                let next_is_sys = self
                    .state
                    .tabs
                    .iter()
                    .find(|t| t.id == nid)
                    .map(|t| is_system_url(&t.url))
                    .unwrap_or(false);
                self.state.active_tab_id = Some(nid);
                self.layout.content_visible = !next_is_sys;
            } else {
                let _ = self.create_tab(window, proxy, None, None, None, None);
                return;
            }
        }

        self.sync_webview_visibility_and_bounds(window, proxy);
        self.mark_dirty();
    }

    pub(crate) fn trigger_auto_pip_for_tab(&mut self, tab_id: &str) {
        if !self.state.settings.auto_pip {
            return;
        }
        if !self.pip_playing_tabs.contains(tab_id) || self.pip_active_tabs.contains(tab_id) {
            return;
        }
        if let Some(wv) = self.tab_webviews.get(tab_id) {
            let _ = wv.evaluate_script("window.__PHY_ENTER_PIP__ && window.__PHY_ENTER_PIP__();");
            self.auto_pip_tabs.insert(tab_id.to_string());
        }
    }

    pub(crate) fn exit_auto_pip_for_tab(&mut self, tab_id: &str) {
        if self.auto_pip_tabs.remove(tab_id) {
            if let Some(wv) = self.tab_webviews.get(tab_id) {
                let _ = wv.evaluate_script("window.__PHY_EXIT_PIP__ && window.__PHY_EXIT_PIP__();");
            }
        }
    }

    pub(crate) fn sleep_tab(&mut self, tab_id: &str) {
        if self.state.active_tab_id.as_deref() == Some(tab_id) {
            return;
        }
        if self.pip_active_tabs.contains(tab_id) || self.pip_playing_tabs.contains(tab_id) {
            return;
        }
        if self.tab_webviews.remove(tab_id).is_some() {
            if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                t.is_sleeping = true;
            }
        }
    }

    pub(crate) fn sleep_inactive_tabs(&mut self) -> usize {
        let active = self.state.active_tab_id.clone();
        let ids: Vec<String> = self
            .tab_webviews
            .keys()
            .filter(|id| Some(id.as_str()) != active.as_deref())
            .cloned()
            .collect();
        let count = ids.len();
        for id in ids {
            self.sleep_tab(&id);
        }
        count
    }

    pub(crate) fn check_auto_sleep(&mut self, shell_wv: &WebView) {
        let mins = self.state.settings.auto_sleep_minutes;
        if mins == 0 || self.last_sleep_check.elapsed() < Duration::from_secs(60) {
            return;
        }
        self.last_sleep_check = Instant::now();
        let cutoff = Utc::now().timestamp() - (mins as i64 * 60);
        let active = self.state.active_tab_id.clone();
        let to_sleep: Vec<String> = self
            .state
            .tabs
            .iter()
            .filter(|t| {
                Some(t.id.as_str()) != active.as_deref()
                    && !t.is_sleeping
                    && !t.url.starts_with("phy://")
                    && t.last_active_at < cutoff
                    && self.tab_webviews.contains_key(&t.id)
            })
            .map(|t| t.id.clone())
            .collect();
        if !to_sleep.is_empty() {
            for id in to_sleep {
                self.sleep_tab(&id);
            }
            self.push_tabs_state(shell_wv);
        }
    }

    pub(crate) fn record_history(&mut self, profile_id: &str, title: &str, url: &str) {
        if url.starts_with("phy://") || url.is_empty() {
            return;
        }
        if let Some(existing) = self
            .state
            .history
            .iter_mut()
            .find(|h| h.url == url && h.profile_id == profile_id)
        {
            existing.title = title.to_string();
            existing.visited_at = Utc::now().to_rfc3339();
            existing.visit_count += 1;
        } else {
            self.state.history.insert(
                0,
                HistoryItem {
                    id: Uuid::new_v4().to_string(),
                    profile_id: profile_id.to_string(),
                    title: title.to_string(),
                    url: url.to_string(),
                    visited_at: Utc::now().to_rfc3339(),
                    visit_count: 1,
                },
            );
            if self.state.history.len() > 500 {
                self.state.history.truncate(500);
            }
        }
    }

}
