#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod blocker;
mod crypto;
mod extensions;
mod lan_share;
mod models;
mod ram;
mod scripts;
mod storage;
mod vpn_proxy;

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chrono::Utc;
use serde_json::{json, Value};
use tao::{
    dpi::LogicalSize,
    event::{Event, StartCause, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy},
    platform::windows::WindowExtWindows,
    window::{Icon, Window, WindowBuilder},
};
use uuid::Uuid;
use wry::{
    dpi::{LogicalPosition, LogicalSize as WryLogicalSize},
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
    Bookmark, HistoryItem, InstalledExtension, PasswordEntry, PendingPasswordPrompt,
    PersistedState, PinnedApp, Profile, ShellCommand, TabInfo, ViewportLayout,
};
use crate::scripts::{build_autofill_script, tab_init_script};
use crate::storage::Storage;

#[derive(Debug)]
enum UserEvent {
    ShellIpc(String),
    TabIpc(String),
    TabTitleChanged { tab_id: String, title: String },
    TabNewWindow { tab_id: String, url: String },
    LanEvent(LanEvent),
}

struct BrowserApp {
    storage: Storage,
    state: PersistedState,
    passwords: Vec<PasswordEntry>,
    pending_password: Option<PendingPasswordPrompt>,
    layout: ViewportLayout,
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
    lan_share: LanShareService,
    extensions: Vec<InstalledExtension>,
    blocker: BlockerEngine,
}

impl BrowserApp {
    fn new(proxy: EventLoopProxy<UserEvent>) -> Self {
        let storage = Storage::new();
        let state = storage.load_state();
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
                width: 992.0,
                height: 750.0,
                content_visible: false,
            },
            web_contexts: HashMap::new(),
            session_lru: Vec::new(),
            tab_webviews: HashMap::new(),
            last_sleep_check: Instant::now(),
            last_ram_check: Instant::now() - Duration::from_secs(10),
            vpn_adapter_shared,
            local_proxy_port,
            lan_share,
            extensions,
            blocker,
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
        match self.blocker.check_url(url) {
            BlockDecision::Blocked(reason) => {
                self.blocker.save(self.storage.base_dir());
                self.close_tab(window, proxy, tab_id);
                self.push_event(
                    shell_wv,
                    json!({ "type": "toast", "message": format!("🚫 Tab ditutup oleh Blocker ({reason})") }),
                );
                true
            }
            BlockDecision::Pending | BlockDecision::Allow => {
                self.blocker.save(self.storage.base_dir());
                false
            }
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
            .filter(|t| !is_system_url(&t.url))
            .map(|t| (t.id.clone(), t.url.clone()))
            .collect();
        let mut closed = 0usize;
        for (tid, url) in candidates {
            if matches!(self.blocker.check_url(&url), BlockDecision::Blocked(_)) {
                self.close_tab(window, proxy, &tid);
                closed += 1;
            }
        }
        self.blocker.save(self.storage.base_dir());
        if closed > 0 {
            self.push_event(
                shell_wv,
                json!({ "type": "toast", "message": format!("🚫 {closed} tab cocok aturan blokir ditutup otomatis") }),
            );
        }
        closed
    }

    fn save_all(&self) {
        self.storage.save_state(&self.state);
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
            "passwords": self.passwords,
            "settings": self.state.settings,
            "pending_password": self.pending_password,
            "extensions": self.extensions,
            "blocker": self.blocker.config,
        });
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        let _ = shell_wv.evaluate_script(&js);
    }

    fn push_event(&self, shell_wv: &WebView, payload: Value) {
        let js = format!("window.__PHY_RECEIVE__ && window.__PHY_RECEIVE__({payload});");
        let _ = shell_wv.evaluate_script(&js);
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
        if !force && self.last_ram_check.elapsed() < Duration::from_secs(4) {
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

    fn content_rect(&self) -> Rect {
        Rect {
            position: LogicalPosition::new(self.layout.x, self.layout.y).into(),
            size: WryLogicalSize::new(
                self.layout.width.max(1.0),
                self.layout.height.max(1.0),
            )
            .into(),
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
        let rect = self.content_rect();

        let effective_proxy = self.effective_proxy_server();
        let web_context = self
            .web_contexts
            .entry(session_key)
            .or_insert_with(|| WebContext::new(Some(session_dir)));

        let p_ipc = proxy.clone();
        let p_title = proxy.clone();
        let p_newwin = proxy.clone();
        let tid_title = tab.id.clone();
        let tid_newwin = tab.id.clone();

        let mut browser_args =
            String::from("--disable-gpu-shader-disk-cache --renderer-process-limit=4");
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
            let _ = wv.zoom(tab.zoom_level);
            self.tab_webviews.insert(tab.id.clone(), wv);
            if let Some(t) = self.state.tabs.iter_mut().find(|x| x.id == tab_id) {
                t.is_sleeping = false;
                t.last_active_at = Utc::now().timestamp();
            }
        }
    }

    fn sync_webview_visibility_and_bounds(&mut self, window: &Window, proxy: &EventLoopProxy<UserEvent>) {
        let active_id = self.state.active_tab_id.clone();
        let rect = self.content_rect();

        if self.layout.content_visible {
            if let Some(ref aid) = active_id {
                self.ensure_tab_webview(window, proxy, aid);
                self.enforce_memory_caps();
            }
        }

        for (tid, wv) in &self.tab_webviews {
            let show = self.layout.content_visible && Some(tid.as_str()) == active_id.as_deref();
            if show {
                let _ = wv.set_bounds(rect);
                let _ = wv.set_visible(true);
                let _ = wv.set_memory_usage_level(MemoryUsageLevel::Normal);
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
            .unwrap_or_else(|| "phy://newtab".to_string());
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
            zoom_level: 1.0,
            last_active_at: Utc::now().timestamp(),
            created_at: Utc::now().to_rfc3339(),
        });

        self.state.active_profile_id = target_profile_id;
        self.state.active_tab_id = Some(tab_id.clone());
        self.layout.content_visible = !resolved.starts_with("phy://");
        self.sync_webview_visibility_and_bounds(window, proxy);
        self.save_all();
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
                self.state.active_tab_id = Some(nid);
            } else {
                let _ = self.create_tab(window, proxy, None, None, None, None);
                return;
            }
        }

        self.sync_webview_visibility_and_bounds(window, proxy);
        self.save_all();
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
            self.push_state(shell_wv);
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
                self.push_state(shell_wv);
                self.sync_webview_visibility_and_bounds(window, proxy);
                self.push_ram_stats(shell_wv, true);
                self.push_lan_state(shell_wv, false);
            }
            ShellCommand::UpdateLayout {
                x,
                y,
                width,
                height,
                content_visible,
            } => {
                self.layout = ViewportLayout {
                    x,
                    y,
                    width,
                    height,
                    content_visible,
                };
                self.sync_webview_visibility_and_bounds(window, proxy);
            }
            ShellCommand::SwitchProfile { profile_id } => {
                if self.state.profiles.iter().any(|p| p.id == profile_id) {
                    self.state.active_profile_id = profile_id.clone();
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
                        let _ = self.create_tab(window, proxy, Some(profile_id), None, None, None);
                    }
                    self.sync_webview_visibility_and_bounds(window, proxy);
                    self.save_all();
                    self.push_state(shell_wv);
                }
            }
            ShellCommand::CreateProfile { name, icon, color } => {
                let id = format!("profile_{}", Uuid::new_v4().simple());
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
                            url: "https://www.google.com".to_string(),
                            icon: "🔍".to_string(),
                            session_id: format!("app_{}", Uuid::new_v4().simple()),
                        },
                        PinnedApp {
                            id: Uuid::new_v4().to_string(),
                            title: "Gmail".to_string(),
                            url: "https://mail.google.com".to_string(),
                            icon: "✉️".to_string(),
                            session_id: format!("app_{}", Uuid::new_v4().simple()),
                        },
                    ],
                    created_at: Utc::now().to_rfc3339(),
                });
                self.state.active_profile_id = id.clone();
                let _ = self.create_tab(window, proxy, Some(id), None, None, None);
                self.save_all();
                self.push_state(shell_wv);
            }
            ShellCommand::UpdateProfile {
                profile_id,
                name,
                icon,
                color,
            } => {
                if let Some(p) = self.state.profiles.iter_mut().find(|x| x.id == profile_id) {
                    p.name = name;
                    p.icon = icon;
                    p.color = color;
                }
                self.save_all();
                self.push_state(shell_wv);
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
                self.push_state(shell_wv);
            }
            ShellCommand::ActivateTab { tab_id } => {
                if let Some(tab) = self.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                    tab.last_active_at = Utc::now().timestamp();
                    let pid = tab.profile_id.clone();
                    self.state.active_tab_id = Some(tab_id);
                    self.state.active_profile_id = pid;
                    self.sync_webview_visibility_and_bounds(window, proxy);
                    self.save_all();
                    self.push_state(shell_wv);
                }
            }
            ShellCommand::CloseTab { tab_id } => {
                self.close_tab(window, proxy, &tab_id);
                self.push_state(shell_wv);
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
                self.save_all();
                self.push_state(shell_wv);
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
                self.save_all();
                self.push_state(shell_wv);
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
            ShellCommand::UpdateSettings { settings } => {
                let region_changed = self.state.settings.region != settings.region;
                let new_region = settings.region.clone();
                if let Ok(mut g) = self.vpn_adapter_shared.write() {
                    *g = settings.vpn_adapter.clone();
                }
                vpn_proxy::clear_adapter_cache();
                self.lan_share
                    .update_identity(&settings.lan_device_name, &settings.lan_pin);
                self.state.settings = settings;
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
                let msg = match vpn_proxy::set_adapter_metric_high(&adapter_name) {
                    Ok(()) => format!("Metric '{adapter_name}' diatur ke 500! Aplikasi Windows lain tetap memakai internet normal."),
                    Err(e) => e,
                };
                self.push_event(shell_wv, json!({ "type": "toast", "message": msg }));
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
            _ => {}
        }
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

fn show_native_bookmark_menu(hwnd_raw: isize) -> u32 {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, SetForegroundWindow,
        TrackPopupMenu, MF_SEPARATOR, MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        TPM_TOPALIGN,
    };

    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return 0;
        };
        let _ = AppendMenuW(hmenu, MF_STRING, 1, w!("Buka di Tab Baru"));
        let _ = AppendMenuW(hmenu, MF_STRING, 2, w!("Edit Bookmark..."));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, 3, w!("Hapus Bookmark"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);
        cmd.0 as u32
    }
}

fn show_native_profile_menu(hwnd_raw: isize, can_delete: bool) -> u32 {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, SetForegroundWindow,
        TrackPopupMenu, MF_GRAYED, MF_SEPARATOR, MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, TPM_TOPALIGN,
    };

    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return 0;
        };
        let _ = AppendMenuW(hmenu, MF_STRING, 1, w!("Edit Profil..."));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let del_flags = if can_delete {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(hmenu, del_flags, 2, w!("Hapus Profil Permanen..."));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);
        cmd.0 as u32
    }
}

fn show_native_tab_menu(hwnd_raw: isize, is_pinned: bool, can_sleep: bool) -> u32 {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, SetForegroundWindow,
        TrackPopupMenu, MF_GRAYED, MF_SEPARATOR, MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, TPM_TOPALIGN,
    };

    unsafe {
        let Ok(hmenu) = CreatePopupMenu() else {
            return 0;
        };
        let pin_label = if is_pinned {
            w!("Unpin Tab")
        } else {
            w!("Pin Tab (Ikon Saja)")
        };
        let _ = AppendMenuW(hmenu, MF_STRING, 1, pin_label);
        let sleep_flags = if can_sleep {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(hmenu, sleep_flags, 2, w!("Tidurkan Tab (Hemat RAM)"));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, 3, w!("Tutup Tab"));

        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);
        cmd.0 as u32
    }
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
    let mut shell_args =
        String::from("--disable-gpu-shader-disk-cache --renderer-process-limit=2");
    if let Some(proxy_val) = app.effective_proxy_server() {
        shell_args.push_str(&format!(" --proxy-server={proxy_val}"));
    }
    let shell_wv = WebViewBuilder::with_web_context(&mut shell_context)
        .with_html(&shell_html)
        .with_devtools(true)
        .with_additional_browser_args(&shell_args)
        .with_ipc_handler(move |req| {
            let _ = shell_proxy.send_event(UserEvent::ShellIpc(req.body().to_string()));
        })
        .build(&window)?;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_secs(4));

        match event {
            Event::NewEvents(StartCause::ResumeTimeReached { .. }) => {
                app.check_auto_sleep(&shell_wv);
                app.push_ram_stats(&shell_wv, false);
            }
            Event::UserEvent(user_ev) => match user_ev {
                UserEvent::ShellIpc(body) => {
                    if let Ok(cmd) = serde_json::from_str::<ShellCommand>(&body) {
                        app.handle_shell_command(cmd, &window, &shell_wv, &proxy);
                    }
                }
                UserEvent::TabIpc(body) => {
                    app.handle_tab_ipc(&body, &window, &shell_wv, &proxy);
                }
                UserEvent::TabTitleChanged { tab_id, title } => {
                    if let Some(tab) = app.state.tabs.iter_mut().find(|t| t.id == tab_id) {
                        if !title.is_empty() && tab.title != title {
                            tab.title = title;
                            app.push_state(&shell_wv);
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
            },
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                app.save_all();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::Resized(_),
                ..
            } => {
                // ResizeObserver in shell UI will send updated exact viewport bounds
            }
            _ => {}
        }
    });
}
