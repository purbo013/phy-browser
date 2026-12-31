#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod adblock;
mod app_state;
mod blocker;
mod browser_import;
mod crypto;
mod download_bridge;
mod extensions;
mod floating_panel;
mod lan_share;
mod logger;
mod media_engine;
mod models;
mod native_menu;
mod ram;
mod scripts;
mod shell_commands;
mod shell_commands_features;
mod storage;
mod tab_ipc;
mod vpn_proxy;
mod webview_helpers;
mod win32_layout;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, Instant};

use base64::{engine::general_purpose::STANDARD as B64, Engine};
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
    Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows,
};

use crate::blocker::{is_system_url, BlockerEngine};
use crate::floating_panel::FloatingPanelHost;
use crate::lan_share::{LanEvent, LanShareService};
use crate::models::{
    InstalledExtension, PasswordEntry, PendingPasswordPrompt, PersistedState, ShellCommand,
    ViewportLayout,
};
use crate::native_menu::set_clipboard_text;
use crate::scripts::build_autofill_script;
use crate::storage::Storage;
use crate::webview_helpers::{
    apply_cookies_to_webview, capture_bookmark_preview_jpeg, capture_tab_preview_jpeg,
    copy_cookies_for_panel, is_foreground_other_process,
};
use crate::win32_layout::{
    apply_webview_physical_bounds, ensure_clipsiblings, load_window_icon, shell_bg_for_theme,
    sync_shell_webview_bounds, window_client_physical_size,
};

#[derive(Debug)]
pub(crate) enum UserEvent {
    ShellIpc(String),
    TabIpc(String),
    TabTitleChanged { tab_id: String, title: String },
    TabNavigating { tab_id: String, url: String },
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
    RamStatsReady(Value),
    NetworkAdaptersReady(Vec<vpn_proxy::AdapterInfo>),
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
    applied_bounds_cache: Option<(String, i32, i32, i32, i32)>,
    applied_visible_tabs: HashMap<String, bool>,
    last_sleep_check: Instant,
    last_ram_check: Instant,
    ram_probe_in_flight: Arc<AtomicBool>,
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
        include_str!("ui/js/bookmarks.js"),
        "\n",
        include_str!("ui/js/notes_favbooks.js"),
        "\n",
        include_str!("ui/js/downloads.js"),
        "\n",
        include_str!("ui/js/ip_check.js"),
        "\n",
        include_str!("ui/js/events.js"),
        "\n",
        include_str!("ui/js/events_panels.js"),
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


fn acquire_single_instance_or_focus() -> Option<windows::Win32::Foundation::HANDLE> {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    unsafe {
        let Ok(handle) = CreateMutexW(None, false, w!("Local\\PhyBrowser_SingleInstance_Mutex"))
        else {
            return None;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(hwnd) = FindWindowW(None, w!("PhyBrowser — Multi-Account Rust Browser")) {
                if !hwnd.is_invalid() {
                    if IsIconic(hwnd).as_bool() {
                        let _ = ShowWindow(hwnd, SW_RESTORE);
                    }
                    let _ = SetForegroundWindow(hwnd);
                }
            }
            return None;
        }
        Some(handle)
    }
}

fn main() -> wry::Result<()> {
    let Some(_single_instance_guard) = acquire_single_instance_or_focus() else {
        return Ok(());
    };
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

    let startup_instant = Instant::now();
    let heartbeat_ms = Arc::new(AtomicU64::new(0));
    let last_op = Arc::new(Mutex::new(String::from("startup")));
    {
        let hb = Arc::clone(&heartbeat_ms);
        let op = Arc::clone(&last_op);
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(6));
            let now_ms = startup_instant.elapsed().as_millis() as u64;
            let prev_ms = hb.load(Ordering::Relaxed);
            if now_ms.saturating_sub(prev_ms) >= 12_000 {
                let what = op.lock().map(|g| g.clone()).unwrap_or_default();
                if what != "idle" {
                    logger::log_error("MAIN_THREAD_STALL", &format!("Event loop stalled >=12s at: {what}"));
                }
            }
        });
    }

    event_loop.run(move |event, _, control_flow| {
        heartbeat_ms.store(startup_instant.elapsed().as_millis() as u64, Ordering::Relaxed);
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
                Event::UserEvent(UserEvent::TabNavigating { .. }) => "TabNavigating".to_string(),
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
                app.push_ram_stats(&proxy, false);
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
                UserEvent::TabNavigating { tab_id, url } => {
                    let _ = app.enforce_blocker_on_navigation(&window, &proxy, &shell_wv, &tab_id, &url);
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
                    let tid = app.create_tab(&window, &proxy, pid, Some(url.clone()), None, sid);
                    let _ = app.enforce_blocker_for_tab(&window, &proxy, &shell_wv, &tid, &url);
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
                                                folder: None,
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
                UserEvent::RamStatsReady(payload) => {
                    app.push_event(&shell_wv, payload);
                }
                UserEvent::NetworkAdaptersReady(adapters) => {
                    app.push_event(
                        &shell_wv,
                        json!({ "type": "network_adapters", "adapters": adapters }),
                    );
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
        if let Ok(mut g) = last_op.lock() {
            *g = String::from("idle");
        }
    });
}
