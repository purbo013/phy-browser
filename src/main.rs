#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod blocker;
mod crypto;
mod download_bridge;
mod extensions;
mod floating_panel;
mod lan_share;
mod logger;
mod models;
mod native_menu;
mod ram;
mod scripts;
mod shell_commands;
mod storage;
mod tab_ipc;
mod vpn_proxy;
mod win32_layout;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::Utc;
use serde_json::{json, Value};
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Window, WindowBuilder},
};
use uuid::Uuid;
use wry::{
    dpi::{PhysicalPosition as WryPhysicalPosition, PhysicalSize as WryPhysicalSize},
    MemoryUsageLevel, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
};

use crate::blocker::{is_system_url, BlockDecision, BlockerEngine};
use crate::extensions::{build_extensions_init_script, load_extensions};
use crate::floating_panel::FloatingPanelHost;
use crate::lan_share::{LanEvent, LanShareService};
use crate::models::{
    HistoryItem, InstalledExtension, PasswordEntry, PendingPasswordPrompt, PersistedState,
    ShellCommand, TabInfo, ViewportLayout,
};
use crate::native_menu::{attach_webview_context_menu, set_clipboard_text};
use crate::scripts::{build_autofill_script, tab_init_script};
use crate::storage::Storage;
use crate::win32_layout::{
    apply_webview_physical_bounds, apply_webview_region, compute_content_physical_bounds,
    ensure_clipsiblings, load_window_icon, shell_bg_for_theme, sync_shell_webview_bounds,
    window_client_physical_size,
};

#[derive(Debug)]
pub(crate) enum UserEvent {
    ShellIpc(String),
    TabIpc(String),
    TabTitleChanged { tab_id: String, title: String },
    TabNewWindow { tab_id: String, url: String },
    LanEvent(LanEvent),
    WebContextAction {
        tab_id: String,
        action: String,
        value: String,
    },
    OpenContextMenu(WebContextPayload),
    CtxIpc(String),
    FloatIpc(String),
    ShowFloatingPanel {
        kind: String,
        x: f64,
        y: f64,
        align_right: bool,
        payload: Value,
    },
    HideFloatingPanel {
        kind: Option<String>,
    },
    UpdateFloatingPanel {
        kind: String,
        payload: Value,
    },
    PhyDmRpcReply {
        tab_id: String,
        req_id: String,
        response_json: String,
    },
    MigratePanelCookies {
        panel_id: String,
        url: String,
        cookies: Vec<MigratedCookie>,
    },
    FavBookThumbCaptured {
        data_url: String,
    },
    BookmarkThumbCaptured {
        bookmark_id: String,
        data_url: String,
    },
    TabAudioChanged {
        tab_id: String,
        is_playing: bool,
    },
}

#[derive(Debug, Clone)]
pub(crate) struct MigratedCookie {
    name: String,
    value: String,
    domain: String,
    path: String,
    expires: f64,
    is_http_only: bool,
    is_secure: bool,
    same_site: i32,
}

#[derive(Debug, Clone, serde::Serialize)]
pub(crate) struct WebContextPayload {
    tab_id: String,
    page_uri: String,
    frame_uri: String,
    is_main_frame: bool,
    link_uri: String,
    src_uri: String,
    selection_text: String,
    is_editable: bool,
    screen_x: i32,
    screen_y: i32,
}

struct BrowserApp {
    storage: Storage,
    state: PersistedState,
    passwords: Vec<PasswordEntry>,
    pending_password: Option<PendingPasswordPrompt>,
    layout: ViewportLayout,
    layout_pending_resize: bool,
    // Isolated WebView2 environments keyed by session_id (LRU-capped for low RAM)
    web_contexts: HashMap<String, WebContext>,
    // LRU order of session_ids (most recently used at back)
    session_lru: Vec<String>,
    // Active (non-sleeping) child WebViews keyed by tab_id
    tab_webviews: HashMap<String, WebView>,
    last_sleep_check: Instant,
    last_ram_check: Instant,
    vpn_adapter_shared: Arc<RwLock<String>>,
    local_proxy_port: Option<u16>,
    dns_proxies: HashMap<String, u16>,
    lan_share: LanShareService,
    extensions: Vec<InstalledExtension>,
    blocker: BlockerEngine,
    state_dirty: bool,
    pip_playing_tabs: HashSet<String>,
    pip_active_tabs: HashSet<String>,
    auto_pip_tabs: HashSet<String>,
    active_web_panel_id: Option<String>,
    panel_webviews: HashMap<String, WebView>,
}

impl BrowserApp {
    fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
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
            last_sleep_check: Instant::now(),
            last_ram_check: Instant::now() - Duration::from_secs(10),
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

    fn effective_proxy_server(&self) -> Option<String> {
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

    fn enforce_blocker_for_tab(
        &mut self,
        window: &Window,
        proxy: &EventLoopProxy<UserEvent>,
        shell_wv: &WebView,
        tab_id: &str,
        url: &str,
    ) -> bool {
        if is_system_url(url) {
            return false;
        }
        let profile_blocker_on = self
            .state
            .tabs
            .iter()
            .find(|t| t.id == tab_id)
            .and_then(|t| self.state.profiles.iter().find(|p| p.id == t.profile_id))
            .map(|p| p.blocker_enabled)
            .unwrap_or(true);
        if !profile_blocker_on {
            return false;
        }
        match self.blocker.check_url(url) {
            BlockDecision::Blocked(reason) => {
                if let Some(wv) = self.tab_webviews.get(tab_id) {
                    if webview_can_go_back(wv) && webview_go_back(wv) {
                        self.push_event(
                            shell_wv,
                            json!({ "type": "toast", "message": format!("↩️ Diblokir oleh Blocker ({reason}) — kembali ke halaman sebelumnya") }),
                        );
                        return true;
                    }
                }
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

    fn sweep_open_tabs_against_blocker(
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

    fn mark_dirty(&mut self) {
        self.state_dirty = true;
    }

    fn apply_rename_tab(&mut self, shell_wv: &WebView, tab_id: &str, title: &str) {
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

    fn sleep_other_profiles(&mut self, keep_profile_id: &str) {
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

    fn activate_profile(
        &mut self,
        window: &Window,
        proxy: &EventLoopProxy<UserEvent>,
        shell_wv: &WebView,
        profile_id: &str,
    ) {
        if let Some(prev_id) = self.state.active_tab_id.clone() {
            self.trigger_auto_pip_for_tab(&prev_id);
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

    fn save_all(&mut self) {
        self.storage.save_state(&self.state);
        self.state_dirty = false;
    }

    fn save_if_dirty(&mut self) {
        if self.state_dirty {
            self.save_all();
        }
    }

    fn push_tabs_state(&self, shell_wv: &WebView) {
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

    fn push_state(&self, shell_wv: &WebView) {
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

    fn quick_menu_payload(&self) -> Value {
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

    fn blocker_payload(&self) -> Value {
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

    fn push_event(&self, shell_wv: &WebView, payload: Value) {
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        if let Err(e) = shell_wv.evaluate_script(&js) {
            logger::log_error("SHELL_EVAL", &format!("{e:?}"));
        }
    }

    fn push_lan_state(&self, shell_wv: &WebView, unread: bool) {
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

    fn push_ram_stats(&mut self, shell_wv: &WebView, force: bool) {
        if !force && self.last_ram_check.elapsed() < Duration::from_secs(8) {
            return;
        }
        self.last_ram_check = Instant::now();
        let stats = crate::ram::measure_browser_ram();
        self.push_event(
            shell_wv,
            json!({
                "type": "ram_stats",
                "total_mb": stats.total_mb,
                "shell_mb": stats.shell_mb,
                "webview_mb": stats.webview_mb,
                "process_count": stats.process_count,
                "adblock_blocked": adblock::blocked_count(),
                "vpn_split_status": vpn_proxy::get_split_tunnel_status(&self.state.settings.vpn_adapter),
                "phy_dm_active": download_bridge::is_phydm_online(),
            }),
        );
    }

    fn resolve_url(&self, raw: &str) -> String {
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

    fn content_physical_bounds(&self, window: &Window) -> Option<(i32, i32, i32, i32)> {
        let (cw, ch) = window_client_physical_size(window);
        compute_content_physical_bounds(
            &self.layout,
            cw,
            ch,
            window.scale_factor(),
            self.layout_pending_resize,
        )
    }

    fn content_physical_cutouts(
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

    fn content_rect(&self, window: &Window) -> Rect {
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

    fn notify_active_webview_moved(&self, shell_wv: &WebView) {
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

    fn touch_session_lru(&mut self, session_key: &str) {
        self.session_lru.retain(|k| k != session_key);
        self.session_lru.push(session_key.to_string());
    }

    /// Evicts oldest inactive WebViews and WebContexts when exceeding configured RAM caps
    /// so having 20 profiles x 20 tabs never bloats memory.
    fn enforce_memory_caps(&mut self) {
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

    fn ensure_tab_webview(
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
            "--disable-gpu-shader-disk-cache --disk-cache-size=33554432 --media-cache-size=16777216 --renderer-process-limit=4 --enable-features=AutoPictureInPictureForVideoPlayback --autoplay-policy=no-user-gesture-required",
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
            attach_webview_nav_guard(&wv, proxy.clone());
            attach_webview_audio_listener(&wv, tab.id.clone(), proxy.clone());
            adblock::attach_webview_adblocker(&wv);
            download_bridge::attach_webview_download_handler(&wv, proxy.clone(), effective_proxy.clone());
            self.tab_webviews.insert(tab.id.clone(), wv);
            if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                t.is_sleeping = false;
                t.last_active_at = Utc::now().timestamp();
            }
        }
    }

    fn panel_physical_bounds(&self, window: &Window) -> Option<(i32, i32, i32, i32)> {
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
            "--disable-gpu-shader-disk-cache --disk-cache-size=33554432 --media-cache-size=16777216 --renderer-process-limit=4",
        );
        if let Some(ref proxy_val) = effective_proxy {
            browser_args.push_str(&format!(" --proxy-server={proxy_val}"));
        }
        let builder = WebViewBuilder::with_web_context(web_context)
            .with_bounds(rect)
            .with_visible(false)
            .with_url(&panel.url)
            .with_devtools(true)
            .with_additional_browser_args(&browser_args);

        if let Ok(wv) = builder.build_as_child(window) {
            ensure_clipsiblings(&wv);
            if let Some((x, y, w, h)) = self.panel_physical_bounds(window) {
                apply_webview_physical_bounds(&wv, x, y, w, h, None);
            }
            adblock::attach_webview_adblocker(&wv);
            self.panel_webviews.insert(panel.id, wv);
        }
    }

    fn sync_webview_visibility_and_bounds(&mut self, window: &Window, proxy: &EventLoopProxy<UserEvent>) {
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
                let _ = wv.set_memory_usage_level(MemoryUsageLevel::Normal);
                let _ = wv.set_visible(true);
                if let Some((x, y, w, h)) = phys_bounds {
                    let hwnd_top = windows::Win32::UI::WindowsAndMessaging::HWND_TOP;
                    apply_webview_physical_bounds(wv, x, y, w, h, Some(hwnd_top));
                    apply_webview_region(wv, w, h, &cutouts, corner_radius);
                }
            } else {
                let _ = wv.set_visible(false);
                if !self.pip_active_tabs.contains(tid) && !self.pip_playing_tabs.contains(tid) {
                    let _ = wv.set_memory_usage_level(MemoryUsageLevel::Low);
                }
            }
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
                }
            } else {
                let _ = wv.set_visible(false);
            }
        }
    }

    fn create_tab(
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

    fn close_tab(&mut self, window: &Window, proxy: &EventLoopProxy<UserEvent>, tab_id: &str) {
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

    fn sleep_tab(&mut self, tab_id: &str) {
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

    fn sleep_inactive_tabs(&mut self) -> usize {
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

    fn check_auto_sleep(&mut self, shell_wv: &WebView) {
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

    fn record_history(&mut self, profile_id: &str, title: &str, url: &str) {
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

fn on_main_window_geometry_changed(
    window: &Window,
    shell_wv: &WebView,
    app: &mut BrowserApp,
    proxy: &EventLoopProxy<UserEvent>,
) {
    if window.is_minimized() {
        return;
    }
    sync_shell_webview_bounds(window, shell_wv);
    app.layout_pending_resize = true;
    app.sync_webview_visibility_and_bounds(window, proxy);
    let _ = shell_wv.evaluate_script(
        "window.__PHY_SYNC_LAYOUT__ && window.__PHY_SYNC_LAYOUT__();",
    );
}


fn is_valid_vault_passcode(code: &str) -> bool {
    (4..=7).contains(&code.len()) && code.chars().all(|c| c.is_ascii_digit())
}

fn hash_vault_passcode(code: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"phy_vault_v1:");
    hasher.update(code.as_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn is_valid_profile_pin(pin: &str) -> bool {
    pin.len() == 4 && pin.chars().all(|c| c.is_ascii_digit())
}

fn hash_profile_pin(pin: &str) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"phy_pin_v1:");
    hasher.update(pin.as_bytes());
    let digest = hasher.finalize();
    digest.iter().map(|b| format!("{b:02x}")).collect()
}


fn build_shell_html() -> String {
    let html = include_str!("ui/index.html");
    let css = include_str!("ui/styles.css");
    let js_parts = [
        "(() => {\n",
        include_str!("ui/js/core.js"),
        "\n",
        include_str!("ui/js/tabs_profiles.js"),
        "\n",
        include_str!("ui/js/panels.js"),
        "\n",
        include_str!("ui/js/bookmarks_notes.js"),
        "\n",
        include_str!("ui/js/ip_check.js"),
        "\n",
        include_str!("ui/js/events.js"),
        "\n",
        include_str!("ui/js/receiver.js"),
        "\n})();",
    ];
    let js_len: usize = js_parts.iter().map(|s| s.len()).sum();
    let icon_png = include_bytes!("../assets/icon_64.png");
    let mut icon_uri = String::with_capacity((icon_png.len() + 2) / 3 * 4 + 24);
    icon_uri.push_str("data:image/png;base64,");
    B64.encode_string(icon_png, &mut icon_uri);

    let mut out = String::with_capacity(html.len() + css.len() + js_len + icon_uri.len() * 4);
    let rest = if let Some((head, tail)) = html.split_once("/*__PHY_CSS__*/") {
        out.push_str(head);
        out.push_str(css);
        tail
    } else {
        html
    };
    let rest = if let Some((head, tail)) = rest.split_once("/*__PHY_JS__*/") {
        out.push_str(head);
        for part in js_parts {
            out.push_str(part);
        }
        tail
    } else {
        rest
    };
    out.push_str(rest);
    out.replace("__PHY_ICON_URI__", &icon_uri)
}


fn main() -> wry::Result<()> {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let mut win_builder = WindowBuilder::new()
        .with_title("PhyBrowser — Multi-Account Rust Browser")
        .with_inner_size(LogicalSize::new(1340.0, 840.0))
        .with_min_inner_size(LogicalSize::new(780.0, 520.0));
    if let Some(icon) = load_window_icon() {
        win_builder = win_builder.with_window_icon(Some(icon));
    }
    let window = win_builder
        .build(&event_loop)
        .expect("Failed to create PhyBrowser window");

    let mut app = BrowserApp::new(proxy.clone());
    let mut shell_context = WebContext::new(Some(app.storage.shell_data_dir()));

    let shell_html = build_shell_html();
    let shell_proxy = proxy.clone();
    let mut shell_args = String::from(
        "--disable-gpu-shader-disk-cache --disk-cache-size=8388608 --renderer-process-limit=2 --disable-backgrounding-occluded-windows --disable-renderer-backgrounding",
    );
    if let Some(proxy_val) = app.effective_proxy_server() {
        shell_args.push_str(&format!(" --proxy-server={proxy_val}"));
    }
    let (init_cw, init_ch) = window_client_physical_size(&window);
    let shell_wv = WebViewBuilder::with_web_context(&mut shell_context)
        .with_bounds(Rect {
            position: WryPhysicalPosition::new(0, 0).into(),
            size: WryPhysicalSize::new(init_cw.max(1), init_ch.max(1)).into(),
        })
        .with_html(&shell_html)
        .with_background_color(shell_bg_for_theme(&app.state.settings.theme))
        .with_devtools(true)
        .with_additional_browser_args(&shell_args)
        .with_ipc_handler(move |req| {
            let _ = shell_proxy.send_event(UserEvent::ShellIpc(req.body().to_string()));
        })
        .build_as_child(&window)?;
    ensure_clipsiblings(&shell_wv);
    sync_shell_webview_bounds(&window, &shell_wv);

    // Floating glassmorphism context menu window (built lazily on first right-click so startup never blocks)
    let ctx_window = WindowBuilder::new()
        .with_decorations(false)
        .with_always_on_top(true)
        .with_visible(false)
        .with_skip_taskbar(true)
        .with_owner_window(window.hwnd())
        .with_inner_size(LogicalSize::new(268.0, 320.0))
        .build(&event_loop)
        .expect("Failed to create context menu window");

    let ctx_html = include_str!("ui/context_menu.html");
    let ctx_proxy = proxy.clone();
    let ctx_wv: Option<WebView> = match WebViewBuilder::with_web_context(&mut shell_context)
        .with_html(ctx_html)
        .with_background_color(shell_bg_for_theme(&app.state.settings.theme))
        .with_additional_browser_args(&shell_args)
        .with_ipc_handler(move |req| {
            let _ = ctx_proxy.send_event(UserEvent::CtxIpc(req.body().to_string()));
        })
        .build(&ctx_window)
    {
        Ok(wv) => Some(wv),
        Err(e) => {
            logger::log_error("CTX_WEBVIEW", &format!("{e:?}"));
            None
        }
    };
    let mut float_host = FloatingPanelHost::new(
        &event_loop,
        &window,
        &mut shell_context,
        &shell_args,
        proxy.clone(),
    );
    float_host.set_opacity_percent(app.state.settings.floating_opacity);
    let mut pending_ctx_payload: Option<Value> = None;
    let mut last_ctx_shown = Instant::now() - Duration::from_secs(10);
    let mut last_state_save = Instant::now();
    let mut last_blocker_save = Instant::now();

    let heartbeat = Arc::new(AtomicU64::new(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
    ));
    let last_op = Arc::new(Mutex::new(String::from("startup")));
    {
        let hb = Arc::clone(&heartbeat);
        let op = Arc::clone(&last_op);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(6));
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            let prev = hb.load(Ordering::Relaxed);
            if now.saturating_sub(prev) >= 12 {
                let what = op.lock().map(|g| g.clone()).unwrap_or_default();
                logger::log_error("MAIN_THREAD_STALL", &format!("Event loop stalled >=12s at: {what}"));
            }
        });
    }

    event_loop.run(move |event, _, control_flow| {
        heartbeat.store(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs(),
            Ordering::Relaxed,
        );
        if let Ok(mut g) = last_op.lock() {
            *g = match &event {
                Event::UserEvent(UserEvent::ShellIpc(body)) => {
                    let cmd_name = serde_json::from_str::<Value>(body)
                        .ok()
                        .and_then(|v| v.get("cmd").and_then(|c| c.as_str()).map(str::to_string))
                        .unwrap_or_else(|| "unknown".to_string());
                    format!("ShellIpc:{cmd_name}")
                }
                Event::UserEvent(UserEvent::TabIpc(_)) => "TabIpc".to_string(),
                Event::UserEvent(UserEvent::TabTitleChanged { .. }) => "TabTitleChanged".to_string(),
                Event::UserEvent(UserEvent::TabNewWindow { .. }) => "TabNewWindow".to_string(),
                Event::UserEvent(UserEvent::LanEvent(_)) => "LanEvent".to_string(),
                Event::UserEvent(UserEvent::WebContextAction { action, .. }) => format!("WebCtxAction:{action}"),
                Event::UserEvent(UserEvent::OpenContextMenu(_)) => "OpenContextMenu".to_string(),
                Event::UserEvent(UserEvent::FloatIpc(_)) => "FloatIpc".to_string(),
                Event::UserEvent(UserEvent::ShowFloatingPanel { .. }) => "ShowFloatingPanel".to_string(),
                Event::UserEvent(UserEvent::HideFloatingPanel { .. }) => "HideFloatingPanel".to_string(),
                Event::UserEvent(UserEvent::UpdateFloatingPanel { .. }) => "UpdateFloatingPanel".to_string(),
                Event::UserEvent(UserEvent::CtxIpc(_)) => "CtxIpc".to_string(),
                Event::UserEvent(UserEvent::MigratePanelCookies { .. }) => "MigratePanelCookies".to_string(),
                Event::UserEvent(UserEvent::FavBookThumbCaptured { .. }) => "FavBookThumbCaptured".to_string(),
                Event::UserEvent(UserEvent::BookmarkThumbCaptured { .. }) => "BookmarkThumbCaptured".to_string(),
                Event::UserEvent(UserEvent::TabAudioChanged { .. }) => "TabAudioChanged".to_string(),
                Event::NewEvents(StartCause::ResumeTimeReached { .. }) => "TimerTick".to_string(),
                Event::WindowEvent { event: we, .. } => format!("WindowEvent:{we:?}"),
                Event::MainEventsCleared => "MainEventsCleared".to_string(),
                Event::RedrawRequested(_) => "RedrawRequested".to_string(),
                _ => "OtherEvent".to_string(),
            };
        }
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(4));

        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                app.check_auto_sleep(&shell_wv);
                app.push_ram_stats(&shell_wv, false);
                if last_state_save.elapsed() >= Duration::from_secs(15) {
                    app.save_if_dirty();
                    last_state_save = Instant::now();
                }
                if last_blocker_save.elapsed() >= Duration::from_secs(20) {
                    app.blocker.save_if_dirty(app.storage.base_dir());
                    last_blocker_save = Instant::now();
                }
            }
            Event::UserEvent(user_ev) => match user_ev {
                UserEvent::ShellIpc(body) => {
                    match serde_json::from_str::<ShellCommand>(&body) {
                        Ok(cmd) => {
                            let prev_op = app.state.settings.floating_opacity;
                            app.handle_shell_command(cmd, &window, &shell_wv, &proxy);
                            if app.state.settings.floating_opacity != prev_op {
                                float_host.set_opacity_percent(app.state.settings.floating_opacity);
                            }
                        }
                        Err(e) => logger::log_error("SHELL_IPC", &format!("Invalid cmd ({e}): {body}")),
                    }
                }
                UserEvent::TabIpc(body) => {
                    app.handle_tab_ipc(&body, &window, &shell_wv, &proxy);
                }
                UserEvent::TabTitleChanged { tab_id, title } => {
                    if let Some(tab) = app.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                        if tab.custom_title.is_none() && !title.is_empty() && tab.title != title {
                            tab.title = title.clone();
                            app.mark_dirty();
                            app.push_event(
                                &shell_wv,
                                json!({
                                    "type": "tab_title_update",
                                    "tab_id": tab_id,
                                    "title": title,
                                }),
                            );
                        }
                    }
                }
                UserEvent::TabNewWindow { tab_id, url } => {
                    if adblock::is_enabled()
                        && adblock::get_level() >= 2
                        && adblock::should_block_url(&url)
                    {
                        adblock::record_blocked();
                        app.push_event(
                            &shell_wv,
                            json!({ "type": "toast", "message": "🛡️ Pop-up iklan diblokir" }),
                        );
                        return;
                    }
                    // Links/OAuth popups opened from inside a tab inherit that tab's session_id
                    let (pid, sid) = app
                        .state
                        .tabs
                        .iter()
                        .find(|t| t.id == tab_id)
                        .map(|t| (Some(t.profile_id.clone()), Some(t.session_id.clone())))
                        .unwrap_or((None, None));
                    let _ = app.create_tab(&window, &proxy, pid, Some(url), None, sid);
                    app.push_state(&shell_wv);
                }
                UserEvent::LanEvent(ev) => match ev {
                    LanEvent::PeersUpdated => {
                        app.push_lan_state(&shell_wv, false);
                    }
                    LanEvent::ItemAdded(item) => {
                        let is_incoming = item.direction == "in";
                        app.push_lan_state(&shell_wv, is_incoming);
                        let msg = if is_incoming {
                            if item.kind == "note" {
                                format!("📝 Note baru dari {}", item.peer_name)
                            } else {
                                format!("📥 File '{}' diterima dari {}", item.filename, item.peer_name)
                            }
                        } else if item.kind == "note" {
                            format!("Note terkirim ke {}", item.peer_name)
                        } else {
                            format!("File '{}' terkirim ke {}", item.filename, item.peer_name)
                        };
                        app.push_event(&shell_wv, json!({ "type": "toast", "message": msg }));
                    }
                    LanEvent::Toast(msg) => {
                        app.push_event(&shell_wv, json!({ "type": "toast", "message": msg }));
                    }
                },
                UserEvent::WebContextAction {
                    tab_id,
                    action,
                    value,
                } => {
                    match action.as_str() {
                        "save_favorite_book" => {
                            let tab_meta = app.state.tabs.iter().find(|t| t.id == tab_id);
                            let title = tab_meta.map(|t| t.title.clone()).unwrap_or_default();
                            let favicon = tab_meta.map(|t| t.favicon.clone()).unwrap_or_default();
                            let profile_id = tab_meta
                                .map(|t| t.profile_id.clone())
                                .filter(|p| !p.is_empty())
                                .unwrap_or_else(|| app.state.active_profile_id.clone());
                            if let Some(wv) = app.tab_webviews.get(&tab_id) {
                                capture_tab_preview_jpeg(wv, proxy.clone());
                            }
                            app.push_event(
                                &shell_wv,
                                json!({
                                    "type": "open_save_fav_book",
                                    "title": title,
                                    "url": value,
                                    "favicon": favicon,
                                    "profile_id": profile_id
                                }),
                            );
                        }
                        "move_to_web_panel" => {
                            let target_url = value.trim().to_string();
                            if target_url.starts_with("http") {
                                let tab_meta = app.state.tabs.iter().find(|t| t.id == tab_id);
                                let raw_title = tab_meta
                                    .map(|t| t.title.trim().to_string())
                                    .filter(|t| !t.is_empty())
                                    .unwrap_or_else(|| {
                                        url::Url::parse(&target_url)
                                            .ok()
                                            .and_then(|u| u.host_str().map(str::to_string))
                                            .unwrap_or_else(|| "Web Panel".to_string())
                                    });
                                let panel_id = if let Some(existing) = app
                                    .state
                                    .web_panels
                                    .iter_mut()
                                    .find(|p| p.url.trim_end_matches('/') == target_url.trim_end_matches('/'))
                                {
                                    existing.title = raw_title;
                                    existing.id.clone()
                                } else {
                                    let new_id = Uuid::new_v4().to_string();
                                    app.state.web_panels.push(crate::models::GlobalWebPanel {
                                        id: new_id.clone(),
                                        title: raw_title,
                                        url: target_url.clone(),
                                        icon: String::new(),
                                    });
                                    new_id
                                };
                                app.active_web_panel_id = Some(panel_id.clone());
                                app.save_all();
                                app.push_state(&shell_wv);
                                app.ensure_panel_webview(&window, &panel_id);
                                app.sync_webview_visibility_and_bounds(&window, &proxy);

                                if let Some(src_wv) = app.tab_webviews.get(&tab_id) {
                                    copy_cookies_for_panel(src_wv, panel_id, target_url, proxy.clone());
                                }
                            }
                        }
                        "copy_image" => {
                            if let Some(wv) = app.tab_webviews.get(&tab_id) {
                                let url_json = serde_json::to_string(&value)
                                    .unwrap_or_else(|_| "\"\"".to_string());
                                let tid_json = serde_json::to_string(&tab_id)
                                    .unwrap_or_else(|_| "\"\"".to_string());
                                let js = format!(
                                    r#"(async function(){{
  const srcUrl = {url_json};
  const tabId = {tid_json};
  const post = (p) => {{ try {{ window.ipc && window.ipc.postMessage(JSON.stringify(Object.assign({{ tab_id: tabId }}, p))); }} catch(_){{}} }};
  try {{
    let bmp = null;
    try {{
      const resp = await fetch(srcUrl, {{ credentials: 'include' }});
      if (resp.ok) {{
        const blob = await resp.blob();
        bmp = await createImageBitmap(blob);
      }}
    }} catch(_) {{}}
    if (!bmp) {{
      const img = Array.from(document.querySelectorAll('img')).find(i => i.currentSrc === srcUrl || i.src === srcUrl);
      if (img && img.complete && img.naturalWidth > 0) {{
        bmp = await createImageBitmap(img);
      }}
    }}
    if (!bmp) {{
      post({{ type: 'copy_image_err', message: 'Gagal memuat gambar untuk disalin' }});
      return;
    }}
    let w = bmp.width, h = bmp.height;
    const maxDim = 2400;
    if (w > maxDim || h > maxDim) {{
      const r = Math.min(maxDim / w, maxDim / h);
      w = Math.max(1, Math.round(w * r));
      h = Math.max(1, Math.round(h * r));
    }}
    const canvas = document.createElement('canvas');
    canvas.width = w; canvas.height = h;
    const ctx = canvas.getContext('2d');
    ctx.drawImage(bmp, 0, 0, w, h);
    const rgba = ctx.getImageData(0, 0, w, h).data;
    let bin = '';
    const chunk = 0x8000;
    for (let i = 0; i < rgba.length; i += chunk) {{
      bin += String.fromCharCode.apply(null, rgba.subarray(i, i + chunk));
    }}
    post({{ type: 'copy_image_rgba', width: w, height: h, data_b64: btoa(bin) }});
  }} catch(e) {{
    post({{ type: 'copy_image_err', message: 'Gambar diblokir CORS atau gagal disalin' }});
  }}
}})();"#
                                );
                                let _ = wv.evaluate_script(&js);
                            }
                        }
                        "phydm_download_link" => {
                            if value.starts_with("http") {
                                download_bridge::send_download_async(
                                    value,
                                    None,
                                    String::new(),
                                    proxy.clone(),
                                    app.effective_proxy_for_tab(&tab_id),
                                );
                            }
                        }
                        "phydm_grab_page" => {
                            if value.starts_with("http") {
                                let title = app
                                    .state
                                    .tabs
                                    .iter()
                                    .find(|t| t.id == tab_id)
                                    .map(|t| t.title.clone())
                                    .unwrap_or_default();
                                download_bridge::send_media_grab_async(
                                    value,
                                    title,
                                    proxy.clone(),
                                    app.effective_proxy_for_tab(&tab_id),
                                );
                            }
                        }
                        "block_page" => {
                            if !is_system_url(&value) {
                                app.blocker.add_block(&value, "full");
                                app.blocker.save(app.storage.base_dir());
                                app.close_tab(&window, &proxy, &tab_id);
                                app.push_state(&shell_wv);
                                app.push_event(
                                    &shell_wv,
                                    json!({ "type": "toast", "message": "🚫 Halaman diblokir & tab ditutup!" }),
                                );
                            }
                        }
                        "block_domain" => {
                            if !is_system_url(&value) {
                                app.blocker.add_block(&value, "domain");
                                app.blocker.save(app.storage.base_dir());
                                app.close_tab(&window, &proxy, &tab_id);
                                app.push_state(&shell_wv);
                                app.push_event(
                                    &shell_wv,
                                    json!({ "type": "toast", "message": "🚫 Domain diblokir & tab ditutup!" }),
                                );
                            }
                        }
                        "block_frame" => {
                            if !is_system_url(&value) {
                                app.blocker.add_block(&value, "domain");
                                app.blocker.save(app.storage.base_dir());
                                let dom = crate::blocker::to_domain_url(&value);
                                if let Some(wv) = app.tab_webviews.get(&tab_id) {
                                    let dom_json = serde_json::to_string(&dom).unwrap_or_else(|_| "\"\"".to_string());
                                    let js = format!(
                                        "(function(){{const d={dom_json};document.querySelectorAll('iframe').forEach(f=>{{try{{if(f.src && f.src.toLowerCase().startsWith(d)) f.remove();}}catch(_){{}}}});}})();"
                                    );
                                    let _ = wv.evaluate_script(&js);
                                }
                                app.push_state(&shell_wv);
                                app.push_event(
                                    &shell_wv,
                                    json!({ "type": "toast", "message": format!("🖼️ Frame diblokir: {dom}") }),
                                );
                            }
                        }
                        "block_link" => {
                            if !is_system_url(&value) {
                                app.blocker.add_block(&value, "full");
                                app.blocker.save(app.storage.base_dir());
                                app.push_state(&shell_wv);
                                app.push_event(
                                    &shell_wv,
                                    json!({ "type": "toast", "message": "🔗 URL link ditambahkan ke daftar blokir" }),
                                );
                            }
                        }
                        "block_keyword" if app.blocker.add_keyword(&value) => {
                            let _ = app.sweep_open_tabs_against_blocker(&window, &proxy, &shell_wv);
                            app.blocker.save(app.storage.base_dir());
                            app.push_state(&shell_wv);
                            app.push_event(
                                &shell_wv,
                                json!({ "type": "toast", "message": format!("🔤 Kata kunci diblokir: {}", value.trim()) }),
                            );
                        }
                        _ => {}
                    }
                }
                UserEvent::PhyDmRpcReply {
                    tab_id,
                    req_id,
                    response_json,
                } => {
                    if let Some(wv) = app.tab_webviews.get(&tab_id) {
                        let req_json = serde_json::to_string(&req_id).unwrap_or_else(|_| "\"\"".to_string());
                        let js = format!(
                            "window.__PHY_DM_RESOLVE__ && window.__PHY_DM_RESOLVE__({req_json}, {response_json});"
                        );
                        let _ = wv.evaluate_script(&js);
                    }
                }
                UserEvent::OpenContextMenu(p) => {
                    let active_prof = app
                        .state
                        .profiles
                        .iter()
                        .find(|pr| pr.id == app.state.active_profile_id);
                    let accent = active_prof
                        .map(|pr| pr.color.clone())
                        .unwrap_or_else(|| "#6366f1".to_string());
                    let domain = url::Url::parse(&p.page_uri)
                        .ok()
                        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
                        .unwrap_or_default();
                    let pw_count = if domain.is_empty() {
                        0
                    } else {
                        app.passwords
                            .iter()
                            .filter(|pw| {
                                !pw.domain.is_empty()
                                    && (domain == pw.domain
                                        || domain.ends_with(&format!(".{}", pw.domain))
                                        || pw.domain.ends_with(&format!(".{domain}")))
                            })
                            .count()
                    };
                    let is_bookmarked = app.state.tabs.iter().find(|t| t.id == p.tab_id).is_some_and(|t| {
                        app.state
                            .bookmarks
                            .iter()
                            .any(|b| b.url == p.page_uri && b.profile_id == t.profile_id)
                    });
                    let profiles_list: Vec<Value> = app
                        .state
                        .profiles
                        .iter()
                        .filter(|pr| !pr.is_ephemeral && pr.id != app.state.active_profile_id)
                        .map(|pr| json!({ "id": pr.id, "name": pr.name }))
                        .collect();
                    let has_lan_peers = !app.lan_share.peers().is_empty();

                    let payload = json!({
                        "tab_id": p.tab_id,
                        "page_uri": p.page_uri,
                        "frame_uri": p.frame_uri,
                        "is_main_frame": p.is_main_frame,
                        "link_uri": p.link_uri,
                        "src_uri": p.src_uri,
                        "selection_text": p.selection_text,
                        "is_editable": p.is_editable,
                        "screen_x": p.screen_x,
                        "screen_y": p.screen_y,
                        "theme": app.state.settings.theme,
                        "accent": accent,
                        "password_count": pw_count,
                        "is_bookmarked": is_bookmarked,
                        "profiles": profiles_list,
                        "has_lan_peers": has_lan_peers,
                    });
                    if let Some(wv) = &ctx_wv {
                        pending_ctx_payload = Some(payload.clone());
                        let js = format!(
                            "window.__PHY_SHOW_CTX__ && window.__PHY_SHOW_CTX__({payload});"
                        );
                        let _ = wv.evaluate_script(&js);
                    }
                }
                UserEvent::CtxIpc(raw) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                        let cmd = val.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
                        if cmd == "ready" {
                            if let Some(payload) = pending_ctx_payload.take() {
                                if let Some(wv) = &ctx_wv {
                                    let js = format!(
                                        "window.__PHY_SHOW_CTX__ && window.__PHY_SHOW_CTX__({payload});"
                                    );
                                    let _ = wv.evaluate_script(&js);
                                }
                            }
                        } else if cmd == "close" {
                            ctx_window.set_visible(false);
                        } else if cmd == "resize" {
                            let w = val.get("width").and_then(|v| v.as_f64()).unwrap_or(280.0).clamp(220.0, 360.0);
                            let h = val.get("height").and_then(|v| v.as_f64()).unwrap_or(300.0).clamp(80.0, 720.0);
                            let sx = val.get("screen_x").and_then(|v| v.as_i64()).unwrap_or(200) as i32;
                            let sy = val.get("screen_y").and_then(|v| v.as_i64()).unwrap_or(200) as i32;
                            let scale = ctx_window.scale_factor();
                            let pw = (w * scale).round() as i32;
                            let ph = (h * scale).round() as i32;
                            let mut fx = sx;
                            let mut fy = sy;
                            if let Some(mon) = window.current_monitor().or_else(|| window.primary_monitor()) {
                                let mp = mon.position();
                                let ms = mon.size();
                                if fx + pw > mp.x + ms.width as i32 - 8 {
                                    fx = (sx - pw).max(mp.x + 8);
                                }
                                if fy + ph > mp.y + ms.height as i32 - 8 {
                                    fy = (sy - ph).max(mp.y + 8);
                                }
                            }
                            unsafe {
                                use windows::Win32::Foundation::HWND;
                                use windows::Win32::UI::WindowsAndMessaging::{
                                    SetWindowPos, HWND_TOPMOST, SWP_NOACTIVATE,
                                };
                                let _ = SetWindowPos(
                                    HWND(ctx_window.hwnd() as _),
                                    HWND_TOPMOST,
                                    fx,
                                    fy,
                                    pw,
                                    ph,
                                    SWP_NOACTIVATE,
                                );
                            }
                            if let Some(wv) = &ctx_wv {
                                apply_webview_physical_bounds(wv, 0, 0, pw, ph, None);
                            }
                            last_ctx_shown = Instant::now();
                            ctx_window.set_visible(true);
                            ctx_window.set_focus();
                        } else if cmd == "action" {
                            ctx_window.set_visible(false);
                            let tab_id = val.get("tab_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let action = val.get("action").and_then(|v| v.as_str()).unwrap_or("");
                            let value = val.get("value").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let extra = val.get("extra").and_then(|v| v.as_str()).unwrap_or("").to_string();

                            match action {
                                "back" => {
                                    if let Some(wv) = app.tab_webviews.get(&tab_id) {
                                        let _ = wv.evaluate_script("window.history.back();");
                                    }
                                }
                                "forward" => {
                                    if let Some(wv) = app.tab_webviews.get(&tab_id) {
                                        let _ = wv.evaluate_script("window.history.forward();");
                                    }
                                }
                                "reload" => {
                                    if let Some(wv) = app.tab_webviews.get(&tab_id) {
                                        let _ = wv.evaluate_script("window.location.reload();");
                                    }
                                }
                                "bookmark" => {
                                    if let Some(tab) = app.state.tabs.iter().find(|t| t.id == tab_id).cloned() {
                                        app.handle_shell_command(
                                            ShellCommand::ToggleBookmark {
                                                title: tab.title,
                                                url: tab.url,
                                                profile_id: tab.profile_id,
                                                favicon: tab.favicon,
                                            },
                                            &window,
                                            &shell_wv,
                                            &proxy,
                                        );
                                    }
                                }
                                "inspect" => {
                                    if let Some(wv) = app.tab_webviews.get(&tab_id) {
                                        if wv.is_devtools_open() {
                                            wv.close_devtools();
                                        } else {
                                            wv.open_devtools();
                                        }
                                    }
                                }
                                "copy_text" => {
                                    set_clipboard_text(&value);
                                    app.push_event(&shell_wv, json!({ "type": "toast", "message": "📋 Disalin ke clipboard" }));
                                }
                                "paste" => {
                                    if let Some(wv) = app.tab_webviews.get(&tab_id) {
                                        let _ = wv.evaluate_script("document.execCommand('paste');");
                                    }
                                }
                                "open_tab" => {
                                    let _ = app.create_tab(&window, &proxy, None, Some(value), None, None);
                                    app.push_state(&shell_wv);
                                }
                                "open_isolated" => {
                                    let _ = app.create_tab(&window, &proxy, None, Some(value), Some(true), None);
                                    app.push_state(&shell_wv);
                                }
                                "open_in_profile" => {
                                    let _ = app.create_tab(&window, &proxy, Some(extra), Some(value), Some(false), None);
                                    app.push_state(&shell_wv);
                                }
                                "search_selection" => {
                                    let _ = app.create_tab(&window, &proxy, None, Some(value), None, None);
                                    app.push_state(&shell_wv);
                                }
                                "autofill" => {
                                    let domain = url::Url::parse(&value)
                                        .ok()
                                        .and_then(|u| u.host_str().map(|h| h.to_ascii_lowercase()))
                                        .unwrap_or_default();
                                    let tab_prof = app
                                        .state
                                        .tabs
                                        .iter()
                                        .find(|t| t.id == tab_id)
                                        .map(|t| t.profile_id.clone())
                                        .unwrap_or_default();
                                    let entry = app
                                        .passwords
                                        .iter()
                                        .filter(|pw| {
                                            !pw.domain.is_empty()
                                                && (domain == pw.domain
                                                    || domain.ends_with(&format!(".{}", pw.domain))
                                                    || pw.domain.ends_with(&format!(".{domain}")))
                                        })
                                        .find(|pw| pw.profile_id == tab_prof)
                                        .or_else(|| {
                                            app.passwords.iter().find(|pw| {
                                                !pw.domain.is_empty()
                                                    && (domain == pw.domain
                                                        || domain.ends_with(&format!(".{}", pw.domain)))
                                            })
                                        })
                                        .cloned();
                                    if let Some(e) = entry {
                                        if let Some(wv) = app.tab_webviews.get(&tab_id) {
                                            let js = build_autofill_script(&e.username, &e.password);
                                            let _ = wv.evaluate_script(&js);
                                            app.push_event(&shell_wv, json!({ "type": "toast", "message": format!("🔑 Autofill: {}", e.username) }));
                                        }
                                    }
                                }
                                "lan_send_url" | "lan_send_text" => {
                                    if let Some(peer) = app.lan_share.peers().into_iter().next() {
                                        app.lan_share.send_note(peer.ip, peer.tcp_port, peer.name, value);
                                    }
                                }
                                "allow_domain" => {
                                    if !is_system_url(&value) {
                                        app.blocker.add_whitelist(&value);
                                        app.blocker.sanitize_pending();
                                        app.blocker.save(app.storage.base_dir());
                                        app.push_state(&shell_wv);
                                        app.push_event(&shell_wv, json!({ "type": "toast", "message": "✅ Domain diizinkan (Whitelist)" }));
                                    }
                                }
                                other => {
                                    let _ = proxy.send_event(UserEvent::WebContextAction {
                                        tab_id,
                                        action: other.to_string(),
                                        value,
                                    });
                                }
                            }
                        }
                    }
                }
                UserEvent::ShowFloatingPanel {
                    kind,
                    x,
                    y,
                    align_right,
                    payload,
                } => {
                    float_host.set_opacity_percent(app.state.settings.floating_opacity);
                    float_host.show_panel(&window, &kind, x, y, align_right, payload);
                }
                UserEvent::HideFloatingPanel { kind } => {
                    if let Some(closed_kind) = float_host.hide(kind.as_deref()) {
                        if matches!(closed_kind.as_str(), "quick_menu" | "blocker") {
                            app.push_event(
                                &shell_wv,
                                json!({ "type": "floating_panel_closed", "kind": closed_kind }),
                            );
                        }
                    }
                }
                UserEvent::UpdateFloatingPanel { kind, payload } => {
                    float_host.update_live_payload(&kind, payload);
                }
                UserEvent::MigratePanelCookies {
                    panel_id,
                    url,
                    cookies,
                } => {
                    app.ensure_panel_webview(&window, &panel_id);
                    if let Some(panel_wv) = app.panel_webviews.get(&panel_id) {
                        let applied = apply_cookies_to_webview(panel_wv, &cookies);
                        let _ = panel_wv.load_url(&url);
                        let msg = if applied > 0 {
                            format!("✅ Dipindahkan ke Web Global ({applied} cookie login dibawa)")
                        } else {
                            "✅ Dipindahkan ke Web Global".to_string()
                        };
                        app.push_event(&shell_wv, json!({ "type": "toast", "message": msg }));
                    }
                }
                UserEvent::FavBookThumbCaptured { data_url } => {
                    app.push_event(
                        &shell_wv,
                        json!({
                            "type": "favbook_thumb_captured",
                            "data_url": data_url
                        }),
                    );
                }
                UserEvent::BookmarkThumbCaptured {
                    bookmark_id,
                    data_url,
                } => {
                    let stored = app.storage.save_favbook_thumb(&format!("bm_{bookmark_id}"), &data_url);
                    if let Some(bm) = app.state.bookmarks.iter_mut().find(|b| b.id == bookmark_id) {
                        bm.thumbnail = stored;
                    }
                    app.save_all();
                    app.push_bookmarks_state(&shell_wv);
                }
                UserEvent::TabAudioChanged { tab_id, is_playing } => {
                    let mut changed_muted = None;
                    if let Some(t) = app.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                        if t.is_playing_audio != is_playing {
                            t.is_playing_audio = is_playing;
                            changed_muted = Some(t.is_muted);
                        }
                    }
                    if let Some(is_muted) = changed_muted {
                        app.push_event(
                            &shell_wv,
                            json!({
                                "type": "tab_audio_update",
                                "tab_id": tab_id,
                                "is_playing_audio": is_playing,
                                "is_muted": is_muted,
                            }),
                        );
                    }
                }
                UserEvent::FloatIpc(raw) => {
                    if let Ok(val) = serde_json::from_str::<Value>(&raw) {
                        let cmd = val.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
                        match cmd {
                            "ready" => {
                                float_host.mark_ready();
                            }
                            "measured" => {
                                let kind = val.get("kind").and_then(|v| v.as_str()).unwrap_or("");
                                let w = val.get("width").and_then(|v| v.as_f64()).unwrap_or(280.0);
                                let h = val.get("height").and_then(|v| v.as_f64()).unwrap_or(200.0);
                                let ax = val.get("anchor_x").and_then(|v| v.as_i64()).unwrap_or(100) as i32;
                                let ay = val.get("anchor_y").and_then(|v| v.as_i64()).unwrap_or(100) as i32;
                                let align_right = val.get("align_right").and_then(|v| v.as_bool()).unwrap_or(false);
                                let interactive = val.get("interactive").and_then(|v| v.as_bool()).unwrap_or(false);
                                float_host.apply_measured_bounds(
                                    &window,
                                    kind,
                                    w,
                                    h,
                                    ax,
                                    ay,
                                    align_right,
                                    interactive,
                                );
                            }
                            "close" => {
                                let kind = val.get("kind").and_then(|v| v.as_str());
                                if let Some(closed_kind) = float_host.hide(kind) {
                                    app.push_event(
                                        &shell_wv,
                                        json!({ "type": "floating_panel_closed", "kind": closed_kind }),
                                    );
                                }
                            }
                            "toast" => {
                                let msg = val.get("message").and_then(|v| v.as_str()).unwrap_or("");
                                if !msg.is_empty() {
                                    app.push_event(
                                        &shell_wv,
                                        json!({ "type": "toast", "message": msg }),
                                    );
                                }
                            }
                            "shell_cmd" => {
                                if let Some(payload) = val.get("payload") {
                                    if let Ok(shell_cmd) = serde_json::from_value::<ShellCommand>(payload.clone()) {
                                        app.handle_shell_command(shell_cmd, &window, &shell_wv, &proxy);
                                    }
                                }
                                if let Some(toast_msg) = val.get("toast").and_then(|v| v.as_str()) {
                                    if !toast_msg.is_empty() {
                                        app.push_event(
                                            &shell_wv,
                                            json!({ "type": "toast", "message": toast_msg }),
                                        );
                                    }
                                }
                                if float_host.is_visible() {
                                    match float_host.active_kind() {
                                        Some("quick_menu") => {
                                            float_host.update_live_payload("quick_menu", app.quick_menu_payload());
                                        }
                                        Some("blocker") => {
                                            float_host.update_live_payload("blocker", app.blocker_payload());
                                        }
                                        _ => {}
                                    }
                                }
                            }
                            _ => {}
                        }
                    }
                }
            },
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Focused(false),
                ..
            } if window_id == float_host.window_id() => {
                if float_host.should_hide_on_blur() {
                    if let Some(closed_kind) = float_host.hide(None) {
                        app.push_event(
                            &shell_wv,
                            json!({ "type": "floating_panel_closed", "kind": closed_kind }),
                        );
                    }
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Focused(false),
                ..
            } if window_id == ctx_window.id() => {
                if last_ctx_shown.elapsed() >= Duration::from_millis(300) {
                    ctx_window.set_visible(false);
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Focused(false),
                ..
            } if window_id == window.id() => {
                if is_foreground_other_process() {
                    if let Some(closed_kind) = float_host.hide(None) {
                        app.push_event(
                            &shell_wv,
                            json!({ "type": "floating_panel_closed", "kind": closed_kind }),
                        );
                    }
                    if let Some(aid) = app.state.active_tab_id.clone() {
                        app.trigger_auto_pip_for_tab(&aid);
                    }
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Focused(true),
                ..
            } if window_id == window.id() => {
                if last_ctx_shown.elapsed() >= Duration::from_millis(300) {
                    ctx_window.set_visible(false);
                }
                if let Some(aid) = app.state.active_tab_id.clone() {
                    app.exit_auto_pip_for_tab(&aid);
                }
            }
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if app.state.settings.clear_history_on_exit {
                    app.state.history.clear();
                }
                app.save_all();
                app.blocker.save_if_dirty(app.storage.base_dir());
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Resized(size),
                ..
            } if window_id == float_host.window_id() => {
                float_host.on_resized(size.width, size.height);
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Resized(size),
                ..
            } if window_id == ctx_window.id() => {
                if size.width > 0 && size.height > 0 {
                    if let Some(wv) = &ctx_wv {
                        apply_webview_physical_bounds(
                            wv,
                            0,
                            0,
                            size.width as i32,
                            size.height as i32,
                            None,
                        );
                    }
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Resized(size),
                ..
            } if window_id == window.id() => {
                if float_host.is_visible() {
                    if let Some(closed_kind) = float_host.hide(None) {
                        app.push_event(
                            &shell_wv,
                            json!({ "type": "floating_panel_closed", "kind": closed_kind }),
                        );
                    }
                }
                if size.width > 0 && size.height > 0 {
                    on_main_window_geometry_changed(&window, &shell_wv, &mut app, &proxy);
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::ScaleFactorChanged { .. },
                ..
            } if window_id == window.id() => {
                if float_host.is_visible() {
                    if let Some(closed_kind) = float_host.hide(None) {
                        app.push_event(
                            &shell_wv,
                            json!({ "type": "floating_panel_closed", "kind": closed_kind }),
                        );
                    }
                }
                on_main_window_geometry_changed(&window, &shell_wv, &mut app, &proxy);
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Moved(_),
                ..
            } if window_id == window.id() => {
                if float_host.is_visible() {
                    if let Some(closed_kind) = float_host.hide(None) {
                        app.push_event(
                            &shell_wv,
                            json!({ "type": "floating_panel_closed", "kind": closed_kind }),
                        );
                    }
                }
                app.notify_active_webview_moved(&shell_wv);
            }
            _ => {}
        }
    });
}

fn webview_can_go_back(wv: &WebView) -> bool {
    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return false;
        };
        let mut can = windows::Win32::Foundation::BOOL(0);
        core.CanGoBack(&mut can).is_ok() && can.as_bool()
    }
}

fn webview_go_back(wv: &WebView) -> bool {
    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return false;
        };
        core.GoBack().is_ok()
    }
}

fn copy_cookies_for_panel(
    src_wv: &WebView,
    panel_id: String,
    target_url: String,
    proxy: EventLoopProxy<UserEvent>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, COREWEBVIEW2_COOKIE_SAME_SITE_KIND,
    };
    use webview2_com::{take_pwstr, GetCookiesCompletedHandler};
    use windows::core::{Interface, HSTRING, PWSTR};
    use windows::Win32::Foundation::BOOL;

    unsafe {
        let Ok(core) = src_wv.controller().CoreWebView2() else {
            return;
        };
        let Ok(core2) = core.cast::<ICoreWebView2_2>() else {
            return;
        };
        let Ok(cm) = core2.CookieManager() else {
            return;
        };
        let url_for_cb = target_url.clone();
        let handler = GetCookiesCompletedHandler::create(Box::new(move |err, list| {
            let mut cookies = Vec::new();
            if err.is_ok() {
                if let Some(list) = list {
                    let mut count = 0u32;
                    if list.Count(&mut count).is_ok() {
                        for i in 0..count {
                            if let Ok(c) = list.GetValueAtIndex(i) {
                                let mut name_p = PWSTR::null();
                                let mut val_p = PWSTR::null();
                                let mut dom_p = PWSTR::null();
                                let mut path_p = PWSTR::null();
                                let _ = c.Name(&mut name_p);
                                let _ = c.Value(&mut val_p);
                                let _ = c.Domain(&mut dom_p);
                                let _ = c.Path(&mut path_p);
                                let name = take_pwstr(name_p);
                                let value = take_pwstr(val_p);
                                let domain = take_pwstr(dom_p);
                                let path = take_pwstr(path_p);
                                let mut expires = -1.0f64;
                                let _ = c.Expires(&mut expires);
                                let mut http_only = BOOL(0);
                                let _ = c.IsHttpOnly(&mut http_only);
                                let mut secure = BOOL(0);
                                let _ = c.IsSecure(&mut secure);
                                let mut same_site = COREWEBVIEW2_COOKIE_SAME_SITE_KIND(0);
                                let _ = c.SameSite(&mut same_site);
                                cookies.push(MigratedCookie {
                                    name,
                                    value,
                                    domain,
                                    path,
                                    expires,
                                    is_http_only: http_only.as_bool(),
                                    is_secure: secure.as_bool(),
                                    same_site: same_site.0,
                                });
                            }
                        }
                    }
                }
            }
            let _ = proxy.send_event(UserEvent::MigratePanelCookies {
                panel_id,
                url: url_for_cb,
                cookies,
            });
            Ok(())
        }));
        let _ = cm.GetCookies(&HSTRING::from(target_url), &handler);
    }
}

fn apply_cookies_to_webview(dst_wv: &WebView, cookies: &[MigratedCookie]) -> usize {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_2, COREWEBVIEW2_COOKIE_SAME_SITE_KIND,
    };
    use windows::core::{Interface, HSTRING};
    use windows::Win32::Foundation::BOOL;

    let mut applied = 0usize;
    unsafe {
        let Ok(core) = dst_wv.controller().CoreWebView2() else {
            return 0;
        };
        let Ok(core2) = core.cast::<ICoreWebView2_2>() else {
            return 0;
        };
        let Ok(cm) = core2.CookieManager() else {
            return 0;
        };
        for c in cookies {
            if let Ok(cookie) = cm.CreateCookie(
                &HSTRING::from(&c.name),
                &HSTRING::from(&c.value),
                &HSTRING::from(&c.domain),
                &HSTRING::from(&c.path),
            ) {
                if c.expires > 0.0 {
                    let _ = cookie.SetExpires(c.expires);
                }
                let _ = cookie.SetIsHttpOnly(BOOL::from(c.is_http_only));
                let _ = cookie.SetIsSecure(BOOL::from(c.is_secure));
                let _ = cookie.SetSameSite(COREWEBVIEW2_COOKIE_SAME_SITE_KIND(c.same_site));
                if cm.AddOrUpdateCookie(&cookie).is_ok() {
                    applied += 1;
                }
            }
        }
    }
    applied
}

pub(crate) fn capture_tab_preview_jpeg(wv: &WebView, proxy: EventLoopProxy<UserEvent>) {
    use base64::Engine;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG;
    use webview2_com::CapturePreviewCompletedHandler;
    use windows::Win32::System::Com::STREAM_SEEK_SET;
    use windows::Win32::UI::Shell::SHCreateMemStream;

    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let Some(stream) = SHCreateMemStream(None) else {
            return;
        };
        let stream_clone = stream.clone();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |err| {
            if err.is_ok() && stream_clone.Seek(0, STREAM_SEEK_SET, None).is_ok() {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 16384];
                loop {
                    let mut read_bytes = 0u32;
                    let hr = stream_clone.Read(
                        chunk.as_mut_ptr() as *mut core::ffi::c_void,
                        chunk.len() as u32,
                        Some(&mut read_bytes),
                    );
                    if hr.is_err() || read_bytes == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..read_bytes as usize]);
                    if buf.len() > 4 * 1024 * 1024 {
                        break;
                    }
                }
                if !buf.is_empty() {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
                    let data_url = format!("data:image/jpeg;base64,{b64}");
                    let _ = proxy.send_event(UserEvent::FavBookThumbCaptured { data_url });
                }
            }
            Ok(())
        }));
        let _ = core.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
            &stream,
            &handler,
        );
    }
}

pub(crate) fn capture_bookmark_preview_jpeg(
    wv: &WebView,
    bookmark_id: String,
    proxy: EventLoopProxy<UserEvent>,
) {
    use base64::Engine;
    use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG;
    use webview2_com::CapturePreviewCompletedHandler;
    use windows::Win32::System::Com::STREAM_SEEK_SET;
    use windows::Win32::UI::Shell::SHCreateMemStream;

    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let Some(stream) = SHCreateMemStream(None) else {
            return;
        };
        let stream_clone = stream.clone();
        let handler = CapturePreviewCompletedHandler::create(Box::new(move |err| {
            if err.is_ok() && stream_clone.Seek(0, STREAM_SEEK_SET, None).is_ok() {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 16384];
                loop {
                    let mut read_bytes = 0u32;
                    let hr = stream_clone.Read(
                        chunk.as_mut_ptr() as *mut core::ffi::c_void,
                        chunk.len() as u32,
                        Some(&mut read_bytes),
                    );
                    if hr.is_err() || read_bytes == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..read_bytes as usize]);
                    if buf.len() > 4 * 1024 * 1024 {
                        break;
                    }
                }
                if !buf.is_empty() {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
                    let data_url = format!("data:image/jpeg;base64,{b64}");
                    let _ = proxy.send_event(UserEvent::BookmarkThumbCaptured {
                        bookmark_id,
                        data_url,
                    });
                }
            }
            Ok(())
        }));
        let _ = core.CapturePreview(
            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_JPEG,
            &stream,
            &handler,
        );
    }
}

fn attach_webview_audio_listener(
    wv: &WebView,
    tab_id: String,
    proxy: EventLoopProxy<UserEvent>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_8;
    use webview2_com::IsDocumentPlayingAudioChangedEventHandler;
    use windows::core::Interface;
    use windows::Win32::Foundation::BOOL;

    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let Ok(core8) = core.cast::<ICoreWebView2_8>() else {
            return;
        };
        let mut token = std::mem::zeroed();
        let handler = IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
            if let Some(wv_sender) = sender {
                if let Ok(wv8) = wv_sender.cast::<ICoreWebView2_8>() {
                    let mut playing = BOOL(0);
                    let _ = wv8.IsDocumentPlayingAudio(&mut playing);
                    let _ = proxy.send_event(UserEvent::TabAudioChanged {
                        tab_id: tab_id.clone(),
                        is_playing: playing.as_bool(),
                    });
                }
            }
            Ok(())
        }));
        let _ = core8.add_IsDocumentPlayingAudioChanged(&handler, &mut token);
    }
}

fn attach_webview_nav_guard(wv: &WebView, proxy: EventLoopProxy<UserEvent>) {
    use webview2_com::{take_pwstr, NavigationStartingEventHandler};
    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let mut token = std::mem::zeroed();
        let handler = NavigationStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            if !adblock::is_enabled() || adblock::get_level() < 2 {
                return Ok(());
            }
            let mut uri_pw = windows::core::PWSTR::null();
            if args.Uri(&mut uri_pw).is_err() {
                return Ok(());
            }
            let uri = take_pwstr(uri_pw);
            if (uri.starts_with("http://") || uri.starts_with("https://"))
                && adblock::should_block_url(&uri)
            {
                let _ = args.SetCancel(true);
                adblock::record_blocked();
                let _ = proxy.send_event(UserEvent::LanEvent(LanEvent::Toast(
                    "🛡️ Redirect iklan diblokir".to_string(),
                )));
            }
            Ok(())
        }));
        let _ = core.add_NavigationStarting(&handler, &mut token);
    }
}

fn is_foreground_other_process() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    unsafe {
        let fg = GetForegroundWindow();
        if fg.0.is_null() {
            return false;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(fg, Some(&mut pid));
        pid != 0 && pid != std::process::id()
    }
}
