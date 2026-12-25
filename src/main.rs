#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod blocker;
mod crypto;
mod download_bridge;
mod extensions;
mod lan_share;
mod logger;
mod models;
mod native_menu;
mod ram;
mod scripts;
mod storage;
mod vpn_proxy;

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::Utc;
use serde_json::{json, Value};
use tao::{
    dpi::{LogicalSize, PhysicalPosition},
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::{Icon, Window, WindowBuilder},
};
use uuid::Uuid;
use wry::{
    dpi::{PhysicalPosition as WryPhysicalPosition, PhysicalSize as WryPhysicalSize},
    MemoryUsageLevel, Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
    WebViewExtWindows,
};

use crate::blocker::{is_system_url, BlockDecision, BlockerEngine};
use crate::crypto::generate_strong_password;
use crate::extensions::{
    build_extensions_init_script, load_extensions, load_unpacked_from_folder, pick_folder_dialog,
    save_extensions,
};
use crate::lan_share::{open_path_in_shell, pick_file_dialog, LanEvent, LanShareService};
use crate::models::{
    Bookmark, GlobalNote, HistoryItem, InstalledExtension, PasswordEntry, PendingPasswordPrompt,
    PersistedState, PinnedApp, Profile, ShellCommand, TabInfo, ViewportLayout,
};
use crate::native_menu::{
    attach_webview_context_menu, set_clipboard_text, show_native_bookmark_menu,
    show_native_profile_menu, show_native_tab_menu,
};
use crate::scripts::{build_autofill_script, tab_init_script};
use crate::storage::Storage;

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
    PhyDmRpcReply {
        tab_id: String,
        req_id: String,
        response_json: String,
    },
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
}

impl BrowserApp {
    fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let storage = Storage::new();
        logger::init(storage.base_dir().to_path_buf());
        let state = storage.load_state();
        adblock::set_enabled(state.settings.adblock_enabled);
        let passwords = storage.load_passwords();
        let extensions = load_extensions(storage.base_dir());
        let blocker = BlockerEngine::load(storage.base_dir());
        let vpn_adapter_shared = Arc::new(RwLock::new(state.settings.vpn_adapter.clone()));
        let local_proxy_port = vpn_proxy::start_local_proxy(Arc::clone(&vpn_adapter_shared)).ok();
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
            Some(p.to_string())
        } else {
            None
        }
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
            "history": self.state.history,
            "notes": self.state.notes,
            "passwords": self.passwords,
            "settings": self.state.settings,
            "pending_password": self.pending_password,
            "extensions": self.extensions,
            "blocker": self.blocker.config,
        });
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        if let Err(e) = shell_wv.evaluate_script(&js) {
            logger::log_error("SHELL_EVAL", &format!("{e:?}"));
        }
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
            &self.state.settings.region,
        );
        let ext_js = build_extensions_init_script(&self.extensions);
        if !ext_js.is_empty() {
            init_js.push('\n');
            init_js.push_str(&ext_js);
        }
        let rect = self.content_rect(window);

        let effective_proxy = self.effective_proxy_server();
        let prof_dns = self
            .state
            .profiles
            .iter()
            .find(|p| p.id == tab.profile_id)
            .map(|p| p.dns_provider.clone())
            .unwrap_or_default();

        let effective_proxy = if effective_proxy.is_none() && !prof_dns.trim().is_empty() {
            let port_opt = if let Some(&p) = self.dns_proxies.get(&prof_dns) {
                Some(p)
            } else if let Ok(port) = vpn_proxy::start_dns_proxy(prof_dns.clone()) {
                self.dns_proxies.insert(prof_dns.clone(), port);
                Some(port)
            } else {
                None
            };
            port_opt.map(|p| format!("http://127.0.0.1:{p}"))
        } else {
            effective_proxy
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
            "--disable-gpu-shader-disk-cache --disk-cache-size=33554432 --media-cache-size=16777216 --renderer-process-limit=4",
        );
        if let Some(proxy_val) = effective_proxy {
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

        if let Ok(wv) = builder.build_as_child(window) {
            ensure_clipsiblings(&wv);
            if let Some((x, y, w, h)) = self.content_physical_bounds(window) {
                apply_webview_physical_bounds(&wv, x, y, w, h, None);
            }
            let _ = wv.zoom(tab.zoom_level);
            attach_webview_context_menu(&wv, tab.id.clone(), proxy.clone());
            adblock::attach_webview_adblocker(&wv);
            download_bridge::attach_webview_download_handler(&wv, proxy.clone());
            self.tab_webviews.insert(tab.id.clone(), wv);
            if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                t.is_sleeping = false;
                t.last_active_at = Utc::now().timestamp();
            }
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
                let _ = wv.set_memory_usage_level(MemoryUsageLevel::Low);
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

    fn sleep_tab(&mut self, tab_id: &str) {
        if self.state.active_tab_id.as_deref() == Some(tab_id) {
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

    fn handle_shell_command(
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
            ShellCommand::UpdateLayout {
                x,
                y,
                width,
                height,
                vw,
                vh,
                cutouts,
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
                        content_visible,
                    };
                    self.layout_pending_resize = false;
                } else if width > 0.0 && height > 0.0 {
                    self.layout.x = x;
                    self.layout.y = y;
                    self.layout.width = width;
                    self.layout.height = height;
                    self.layout.cutouts = cutouts;
                    self.layout.content_visible = content_visible;
                    self.layout_pending_resize = false;
                } else {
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
                let tid = self.create_tab(window, proxy, profile_id, url, isolated, session_id);
                if let Some(t_url) = self.state.tabs.iter().find(|t| t.id == tid).map(|t| t.url.clone()) {
                    let _ = self.enforce_blocker_for_tab(window, proxy, shell_wv, &tid, &t_url);
                }
                self.push_tabs_state(shell_wv);
            }
            ShellCommand::ActivateTab { tab_id } => {
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.last_active_at = Utc::now().timestamp();
                    let pid = tab.profile_id.clone();
                    self.state.active_tab_id = Some(tab_id);
                    self.state.active_profile_id = pid;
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
                let choice = show_native_tab_menu(window.hwnd(), tab.is_pinned, can_sleep);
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
                    self.state.bookmarks.remove(pos);
                } else {
                    self.state.bookmarks.insert(
                        0,
                        Bookmark {
                            id: Uuid::new_v4().to_string(),
                            profile_id,
                            title,
                            url,
                            favicon,
                            folder: "General".to_string(),
                            created_at: Utc::now().to_rfc3339(),
                        },
                    );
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
                self.state.bookmarks.retain(|b| b.id != bookmark_id);
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::SaveNote {
                id,
                title,
                content,
                pinned,
            } => {
                let now = Utc::now().to_rfc3339();
                if let Some(nid) = id {
                    if let Some(existing) = self.state.notes.iter_mut().find(|n| n.id == nid) {
                        existing.title = title;
                        existing.content = content;
                        if let Some(p) = pinned {
                            existing.pinned = p;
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
                            pinned: pinned.unwrap_or(false),
                            updated_at: now,
                        },
                    );
                    self.state.notes.sort_by(|a, b| b.pinned.cmp(&a.pinned));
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
                self.state.notes.sort_by(|a, b| b.pinned.cmp(&a.pinned));
                self.save_all();
                self.push_state(shell_wv);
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
                self.push_state(shell_wv);
            }
            ShellCommand::ClearHistory => {
                self.state.history.clear();
                self.save_all();
                self.push_state(shell_wv);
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
                let new_region = settings.region.clone();
                adblock::set_enabled(settings.adblock_enabled);
                settings.vault_passcode_hash = self.state.settings.vault_passcode_hash.clone();
                if let Ok(mut g) = self.vpn_adapter_shared.write() {
                    *g = settings.vpn_adapter.clone();
                }
                vpn_proxy::clear_adapter_cache();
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
                if region_changed {
                    let region_js = format!(
                        "if(window.__PHY_APPLY_REGION__) window.__PHY_APPLY_REGION__({});",
                        serde_json::to_string(&new_region).unwrap_or_else(|_| "\"auto\"".to_string())
                    );
                    for wv in self.tab_webviews.values() {
                        let _ = wv.evaluate_script(&region_js);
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
                let p = proxy.clone();
                std::thread::spawn(move || {
                    let msg = match vpn_proxy::set_adapter_metric_high(&adapter_name) {
                        Ok(()) => format!("Metric '{adapter_name}' diatur ke 500! Aplikasi Windows lain tetap memakai internet normal."),
                        Err(e) => e,
                    };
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
        }
    }

    fn handle_tab_ipc(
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

                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    if !title.is_empty() && tab.title != title {
                        tab.title = title.to_string();
                        changed = true;
                    }
                    if !url.is_empty() && tab.url != url {
                        tab.url = url.to_string();
                        profile_id_for_hist = Some(tab.profile_id.clone());
                        changed = true;
                    }
                    if !favicon.is_empty() && tab.favicon != favicon {
                        tab.favicon = favicon.to_string();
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
                    changed = true;
                }
                if changed {
                    self.push_state(shell_wv);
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
                        self.push_state(shell_wv);
                    }
                    "new_isolated_tab" => {
                        let _ = self.create_tab(window, proxy, None, None, Some(true), None);
                        self.push_state(shell_wv);
                    }
                    "close_tab" => {
                        if let Some(aid) = self.state.active_tab_id.clone() {
                            self.close_tab(window, proxy, &aid);
                            self.push_state(shell_wv);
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
                    self.push_state(shell_wv);
                }
            }
            "phy_dm_rpc" => {
                let req_id = val.get("req_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                let payload = val.get("payload").cloned().unwrap_or_else(|| json!({}));
                if !req_id.is_empty() {
                    download_bridge::handle_rpc_async(
                        tab_id.to_string(),
                        req_id,
                        payload,
                        proxy.clone(),
                    );
                }
            }
            _ => {}
        }
    }
}

fn compute_content_physical_bounds(
    layout: &ViewportLayout,
    client_w: i32,
    client_h: i32,
    scale_factor: f64,
    pending_resize: bool,
) -> Option<(i32, i32, i32, i32)> {
    if client_w <= 0 || client_h <= 0 {
        return None;
    }
    let scale = scale_factor.max(0.5);
    let use_ratio = !pending_resize && layout.vw > 0.0 && layout.vh > 0.0;

    let (px, py) = if use_ratio {
        (
            ((layout.x / layout.vw) * client_w as f64).round() as i32,
            ((layout.y / layout.vh) * client_h as f64).round() as i32,
        )
    } else {
        (
            (layout.x * scale).round() as i32,
            (layout.y * scale).round() as i32,
        )
    };

    let right_flush = layout.vw <= 0.0 || (layout.x + layout.width) >= (layout.vw - 1.5);
    let bottom_flush = layout.vh <= 0.0 || (layout.y + layout.height) >= (layout.vh - 1.5);

    let pr = if right_flush {
        client_w
    } else if use_ratio {
        (((layout.x + layout.width) / layout.vw) * client_w as f64).round() as i32
    } else {
        ((layout.x + layout.width) * scale).round() as i32
    };

    let pb = if bottom_flush {
        client_h
    } else if use_ratio {
        (((layout.y + layout.height) / layout.vh) * client_h as f64).round() as i32
    } else {
        ((layout.y + layout.height) * scale).round() as i32
    };

    let px = px.clamp(0, (client_w - 1).max(0));
    let py = py.clamp(0, (client_h - 1).max(0));
    let pw = (pr - px).max(1);
    let ph = (pb - py).max(1);
    Some((px, py, pw, ph))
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

fn dns_args_for_profile(provider: &str) -> Option<&'static str> {
    match provider.trim() {
        "cloudflare" => Some("--dns-over-https-mode=automatic --dns-over-https-templates=https://cloudflare-dns.com/dns-query"),
        "google" => Some("--dns-over-https-mode=automatic --dns-over-https-templates=https://dns.google/dns-query"),
        "quad9" => Some("--dns-over-https-mode=automatic --dns-over-https-templates=https://dns.quad9.net/dns-query"),
        "adguard" => Some("--dns-over-https-mode=automatic --dns-over-https-templates=https://dns.adguard-dns.com/dns-query"),
        "opendns" => Some("--dns-over-https-mode=automatic --dns-over-https-templates=https://doh.opendns.com/dns-query"),
        _ => None,
    }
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

fn shell_bg_for_theme(theme: &str) -> (u8, u8, u8, u8) {
    if theme.eq_ignore_ascii_case("light") {
        (241, 245, 249, 255)
    } else {
        (11, 13, 18, 255)
    }
}

fn window_client_physical_size(window: &Window) -> (i32, i32) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::GetClientRect;

    let mut rc = RECT::default();
    let ok = unsafe { GetClientRect(HWND(window.hwnd() as _), &mut rc).is_ok() };
    if ok {
        (rc.right - rc.left, rc.bottom - rc.top)
    } else {
        let sz = window.inner_size();
        (sz.width as i32, sz.height as i32)
    }
}

/// Ensures `WS_CLIPSIBLINGS` is set on a child `WRY_WEBVIEW` container HWND so sibling
/// WebViews (`shell_wv` and `tab_wv`) never paint over or steal hit-testing from each other.
fn ensure_clipsiblings(wv: &WebView) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_STYLE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_CLIPSIBLINGS,
    };

    unsafe {
        let mut container_hwnd = HWND::default();
        if wv.controller().ParentWindow(&mut container_hwnd).is_ok() && !container_hwnd.is_invalid()
        {
            let style = GetWindowLongW(container_hwnd, GWL_STYLE);
            let clip = WS_CLIPSIBLINGS.0 as i32;
            if (style & clip) == 0 {
                let _ = SetWindowLongW(container_hwnd, GWL_STYLE, style | clip);
                let _ = SetWindowPos(
                    container_hwnd,
                    HWND::default(),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    }
}

/// Synchronously sizes the WebView2 container HWND first (without `SWP_ASYNCWINDOWPOS`),
/// then updates `ICoreWebView2Controller::SetBounds` so Chromium's widget never clips or lags
/// behind the parent container on maximize, fullscreen, or DPI changes.
fn apply_webview_physical_bounds(
    wv: &WebView,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    z_insert_after: Option<windows::Win32::Foundation::HWND>,
) {
    use windows::Win32::Foundation::{HWND, RECT};
    use windows::Win32::UI::WindowsAndMessaging::{SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER};

    let w = width.max(1);
    let h = height.max(1);
    let controller = wv.controller();
    unsafe {
        let mut container_hwnd = HWND::default();
        if controller.ParentWindow(&mut container_hwnd).is_ok() && !container_hwnd.is_invalid() {
            let (hwnd_after, flags) = match z_insert_after {
                Some(after) => (after, SWP_NOACTIVATE),
                None => (HWND::default(), SWP_NOACTIVATE | SWP_NOZORDER),
            };
            let _ = SetWindowPos(container_hwnd, hwnd_after, x, y, w, h, flags);
        }
        let _ = controller.SetBounds(RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        });
        let _ = controller.NotifyParentWindowPositionChanged();
    }
}

/// Punches out floating-panel cutouts from the active `tab_wv` container HWND using
/// `SetWindowRgn` so `tab_wv` keeps its full width (zero page reflow) while floating
/// `shell_wv` panels (floating sidebar / Tab Blocker) stay visible and clickable on top.
fn apply_webview_region(
    wv: &WebView,
    width: i32,
    height: i32,
    cutouts: &[(i32, i32, i32, i32, bool)],
    corner_radius: i32,
) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, HRGN, RGN_DIFF,
    };

    let w = width.max(1);
    let h = height.max(1);
    unsafe {
        let mut container_hwnd = HWND::default();
        if wv.controller().ParentWindow(&mut container_hwnd).is_err() || container_hwnd.is_invalid()
        {
            return;
        }
        if cutouts.is_empty() {
            let _ = SetWindowRgn(container_hwnd, HRGN::default(), true);
            return;
        }
        let rgn = CreateRectRgn(0, 0, w, h);
        if rgn.is_invalid() {
            return;
        }
        let r = corner_radius.max(0);
        for &(l, t, right, b, sharp) in cutouts {
            let cl = l.max(0);
            let ct = t.max(0);
            let cr = right.min(w);
            let cb = b.min(h);
            if cr > cl && cb > ct {
                let hole = if !sharp && r > 0 {
                    CreateRoundRectRgn(cl, ct, cr, cb, r, r)
                } else {
                    CreateRectRgn(cl, ct, cr, cb)
                };
                if !hole.is_invalid() {
                    let _ = CombineRgn(rgn, rgn, hole, RGN_DIFF);
                    let _ = DeleteObject(hole);
                }
            }
        }
        if SetWindowRgn(container_hwnd, rgn, true) == 0 {
            let _ = DeleteObject(rgn);
        }
    }
}

fn sync_shell_webview_bounds(window: &Window, shell_wv: &WebView) {
    let (cw, ch) = window_client_physical_size(window);
    if cw > 0 && ch > 0 {
        let hwnd_bottom = windows::Win32::UI::WindowsAndMessaging::HWND_BOTTOM;
        apply_webview_physical_bounds(shell_wv, 0, 0, cw, ch, Some(hwnd_bottom));
    }
}

fn build_shell_html() -> String {
    let html = include_str!("ui/index.html");
    let css = include_str!("ui/styles.css");
    let js = include_str!("ui/app.js");
    let icon_png = include_bytes!("../assets/icon_64.png");
    let icon_uri = format!("data:image/png;base64,{}", B64.encode(icon_png));

    html.replace("/*__PHY_CSS__*/", css)
        .replace("/*__PHY_JS__*/", js)
        .replace("__PHY_ICON_URI__", &icon_uri)
}

fn load_window_icon() -> Option<Icon> {
    let rgba = include_bytes!("../assets/icon_64.rgba").to_vec();
    Icon::from_rgba(rgba, 64, 64).ok()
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
                Event::UserEvent(UserEvent::CtxIpc(_)) => "CtxIpc".to_string(),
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
                        Ok(cmd) => app.handle_shell_command(cmd, &window, &shell_wv, &proxy),
                        Err(e) => logger::log_error("SHELL_IPC", &format!("Invalid cmd ({e}): {body}")),
                    }
                }
                UserEvent::TabIpc(body) => {
                    app.handle_tab_ipc(&body, &window, &shell_wv, &proxy);
                }
                UserEvent::TabTitleChanged { tab_id, title } => {
                    if let Some(tab) = app.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                        if tab.custom_title.is_none() && !title.is_empty() && tab.title != title {
                            tab.title = title;
                            app.mark_dirty();
                            app.push_tabs_state(&shell_wv);
                        }
                    }
                }
                UserEvent::TabNewWindow { tab_id, url } => {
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
                        "phydm_download_link" => {
                            if value.starts_with("http") {
                                download_bridge::send_download_async(
                                    value,
                                    None,
                                    String::new(),
                                    proxy.clone(),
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
                        "block_keyword" => {
                            if app.blocker.add_keyword(&value) {
                                let _ = app.sweep_open_tabs_against_blocker(&window, &proxy, &shell_wv);
                                app.blocker.save(app.storage.base_dir());
                                app.push_state(&shell_wv);
                                app.push_event(
                                    &shell_wv,
                                    json!({ "type": "toast", "message": format!("🔤 Kata kunci diblokir: {}", value.trim()) }),
                                );
                            }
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
            },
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
                event: WindowEvent::Focused(true),
                ..
            } if window_id == window.id() => {
                if last_ctx_shown.elapsed() >= Duration::from_millis(300) {
                    ctx_window.set_visible(false);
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
                if size.width > 0 && size.height > 0 {
                    on_main_window_geometry_changed(&window, &shell_wv, &mut app, &proxy);
                }
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::ScaleFactorChanged { .. },
                ..
            } if window_id == window.id() => {
                on_main_window_geometry_changed(&window, &shell_wv, &mut app, &proxy);
            }
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Moved(_),
                ..
            } if window_id == window.id() => {
                app.notify_active_webview_moved(&shell_wv);
            }
            _ => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bounds_minimized_returns_none() {
        let layout = ViewportLayout {
            x: 288.0,
            y: 82.0,
            width: 1052.0,
            height: 758.0,
            vw: 1340.0,
            vh: 840.0,
            cutouts: Vec::new(),
            content_visible: true,
        };
        assert_eq!(compute_content_physical_bounds(&layout, 0, 0, 1.25, false), None);
    }

    #[test]
    fn test_bounds_125_dpi_maximized_fills_right_and_bottom() {
        let layout = ViewportLayout {
            x: 288.0,
            y: 82.0,
            width: 1248.0,
            height: 711.6,
            vw: 1536.0,
            vh: 793.6,
            cutouts: Vec::new(),
            content_visible: true,
        };
        let (x, y, w, h) =
            compute_content_physical_bounds(&layout, 1920, 992, 1.25, false).unwrap();
        assert_eq!(x, 360);
        assert!((102..=103).contains(&y));
        assert_eq!(x + w, 1920);
        assert_eq!(y + h, 992);
    }

    #[test]
    fn test_bounds_fractional_175_dpi_snaps_flush_with_no_gap() {
        // 1920 / 1.75 = 1097.1428... CSS px; rounded/subpixel rect.width leaves < 1.5px
        let layout = ViewportLayout {
            x: 288.0,
            y: 82.0,
            width: 809.0,
            height: 500.0,
            vw: 1097.14,
            vh: 582.86,
            cutouts: Vec::new(),
            content_visible: true,
        };
        let (x, y, w, h) =
            compute_content_physical_bounds(&layout, 1920, 1020, 1.75, false).unwrap();
        assert_eq!(x + w, 1920);
        assert_eq!(y + h, 1020);
    }

    #[test]
    fn test_bounds_pending_resize_immediately_stretches_to_new_client_size() {
        // Window just maximized from 1675x1050 to 1920x992 before shell IPC arrived
        let stale_layout = ViewportLayout {
            x: 288.0,
            y: 82.0,
            width: 1052.0,
            height: 758.0,
            vw: 1340.0,
            vh: 840.0,
            cutouts: Vec::new(),
            content_visible: true,
        };
        let (x, y, w, h) =
            compute_content_physical_bounds(&stale_layout, 1920, 992, 1.25, true).unwrap();
        assert_eq!((x, y), (360, 103));
        assert_eq!(x + w, 1920);
        assert_eq!(y + h, 992);
    }
}
