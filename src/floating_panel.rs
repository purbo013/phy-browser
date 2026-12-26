use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tao::dpi::LogicalSize;
use tao::event_loop::{EventLoop, EventLoopProxy};
use tao::platform::windows::{WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Window, WindowBuilder, WindowId};
use wry::{WebContext, WebView, WebViewBuilder, WebViewBuilderExtWindows};

use crate::logger;
use crate::win32_layout::apply_webview_physical_bounds;
use crate::UserEvent;

pub(crate) struct FloatingPanelHost {
    window: Window,
    webview: Option<WebView>,
    ready: bool,
    visible: bool,
    active_kind: Option<String>,
    pending_show: Option<Value>,
    last_shown: Instant,
}

impl FloatingPanelHost {
    pub(crate) fn new(
        event_loop: &EventLoop<UserEvent>,
        main_window: &Window,
        shell_context: &mut WebContext,
        shell_args: &str,
        proxy: EventLoopProxy<UserEvent>,
    ) -> Self {
        let window = WindowBuilder::new()
            .with_title("PhyBrowser Floating Panel")
            .with_decorations(false)
            .with_visible(false)
            .with_skip_taskbar(true)
            .with_owner_window(main_window.hwnd())
            .with_inner_size(LogicalSize::new(376.0, 560.0))
            .build(event_loop)
            .expect("Failed to create floating panel window");

        configure_tool_window_style(&window, true);
        apply_dwm_rounded_corners(&window);

        let html = include_str!("ui/floating_panel.html");
        let ipc_proxy = proxy;
        let webview = match WebViewBuilder::with_web_context(shell_context)
            .with_html(html)
            .with_background_color((17, 20, 28, 255))
            .with_additional_browser_args(shell_args)
            .with_ipc_handler(move |req| {
                let _ = ipc_proxy.send_event(UserEvent::FloatIpc(req.body().to_string()));
            })
            .build(&window)
        {
            Ok(wv) => Some(wv),
            Err(e) => {
                logger::log_error("FLOAT_WEBVIEW", &format!("{e:?}"));
                None
            }
        };

        Self {
            window,
            webview,
            ready: false,
            visible: false,
            active_kind: None,
            pending_show: None,
            last_shown: Instant::now() - Duration::from_secs(10),
        }
    }

    pub(crate) fn window_id(&self) -> WindowId {
        self.window.id()
    }

    pub(crate) fn is_visible(&self) -> bool {
        self.visible
    }

    pub(crate) fn active_kind(&self) -> Option<&str> {
        self.active_kind.as_deref()
    }

    pub(crate) fn mark_ready(&mut self) {
        self.ready = true;
        if let Some(payload) = self.pending_show.take() {
            self.eval_show(&payload);
        }
    }

    pub(crate) fn show_panel(
        &mut self,
        main_window: &Window,
        kind: &str,
        anchor_client_x: f64,
        anchor_client_y: f64,
        align_right: bool,
        payload: Value,
    ) {
        let scale = main_window.scale_factor().max(0.5);
        let (screen_x, screen_y) = client_css_to_screen_physical(
            main_window,
            anchor_client_x,
            anchor_client_y,
            scale,
        );
        let max_h = main_window
            .inner_size()
            .height as f64
            / scale
            - 72.0;

        let msg = json!({
            "kind": kind,
            "anchor_x": screen_x,
            "anchor_y": screen_y,
            "align_right": align_right,
            "max_h": max_h.max(240.0),
            "payload": payload,
        });

        self.active_kind = Some(kind.to_string());
        if self.ready {
            self.eval_show(&msg);
        } else {
            self.pending_show = Some(msg);
        }
    }

    pub(crate) fn update_live_payload(&self, kind: &str, payload: Value) {
        if !self.visible || self.active_kind.as_deref() != Some(kind) {
            return;
        }
        if let Some(wv) = &self.webview {
            let js = format!(
                "window.__PHY_FLOAT_UPDATE__ && window.__PHY_FLOAT_UPDATE__({payload});"
            );
            let _ = wv.evaluate_script(&js);
        }
    }

    fn eval_show(&self, msg: &Value) {
        if let Some(wv) = &self.webview {
            let js = format!("window.__PHY_FLOAT_SHOW__ && window.__PHY_FLOAT_SHOW__({msg});");
            let _ = wv.evaluate_script(&js);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn apply_measured_bounds(
        &mut self,
        main_window: &Window,
        kind: &str,
        css_w: f64,
        css_h: f64,
        anchor_screen_x: i32,
        anchor_screen_y: i32,
        align_right: bool,
        interactive: bool,
    ) {
        if self.active_kind.as_deref() != Some(kind) {
            return;
        }
        let scale = main_window.scale_factor().max(0.5);
        let pw = (css_w.clamp(160.0, 520.0) * scale).round() as i32;
        let ph = (css_h.clamp(60.0, 900.0) * scale).round() as i32;

        let mut fx = if align_right {
            anchor_screen_x - pw
        } else {
            anchor_screen_x
        };
        let mut fy = anchor_screen_y;

        if let Some(mon) = main_window
            .current_monitor()
            .or_else(|| main_window.primary_monitor())
        {
            let mp = mon.position();
            let ms = mon.size();
            let min_x = mp.x + 4;
            let min_y = mp.y + 4;
            let max_x = mp.x + ms.width as i32 - pw - 4;
            let max_y = mp.y + ms.height as i32 - ph - 4;
            fx = fx.clamp(min_x, max_x.max(min_x));
            fy = fy.clamp(min_y, max_y.max(min_y));
        }

        configure_tool_window_style(&self.window, !interactive);

        unsafe {
            use windows::Win32::Foundation::HWND;
            use windows::Win32::UI::WindowsAndMessaging::{
                SetWindowPos, ShowWindow, HWND_TOP, SWP_NOACTIVATE, SW_SHOW, SW_SHOWNOACTIVATE,
            };

            let hwnd = HWND(self.window.hwnd() as _);
            let _ = SetWindowPos(hwnd, HWND_TOP, fx, fy, pw, ph, SWP_NOACTIVATE);
            if let Some(wv) = &self.webview {
                apply_webview_physical_bounds(wv, 0, 0, pw, ph, None);
            }
            if interactive {
                let _ = ShowWindow(hwnd, SW_SHOW);
                self.window.set_focus();
            } else {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }

        self.visible = true;
        self.last_shown = Instant::now();
    }

    pub(crate) fn hide(&mut self, kind_filter: Option<&str>) -> Option<String> {
        if let Some(filter) = kind_filter {
            if self.active_kind.as_deref() != Some(filter) {
                return None;
            }
        }
        let prev = self.active_kind.take();
        self.pending_show = None;
        if self.visible {
            unsafe {
                use windows::Win32::Foundation::HWND;
                use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};
                let _ = ShowWindow(HWND(self.window.hwnd() as _), SW_HIDE);
            }
            self.visible = false;
        }
        prev
    }

    pub(crate) fn should_hide_on_blur(&self) -> bool {
        self.visible
            && matches!(self.active_kind.as_deref(), Some("quick_menu" | "blocker"))
            && self.last_shown.elapsed() > Duration::from_millis(240)
    }

    pub(crate) fn on_resized(&self, w: u32, h: u32) {
        if w > 0 && h > 0 {
            if let Some(wv) = &self.webview {
                apply_webview_physical_bounds(wv, 0, 0, w as i32, h as i32, None);
            }
        }
    }

    pub(crate) fn set_opacity_percent(&self, pct: u32) {
        use windows::Win32::Foundation::{COLORREF, HWND};
        use windows::Win32::UI::WindowsAndMessaging::{
            GetWindowLongW, SetLayeredWindowAttributes, SetWindowLongW, GWL_EXSTYLE, LWA_ALPHA,
            WS_EX_LAYERED,
        };

        let clamped = pct.clamp(40, 100);
        let alpha = ((clamped as f64) * 2.55).round().clamp(102.0, 255.0) as u8;
        unsafe {
            let hwnd = HWND(self.window.hwnd() as _);
            let cur = GetWindowLongW(hwnd, GWL_EXSTYLE);
            let layered = WS_EX_LAYERED.0 as i32;
            if (cur & layered) == 0 {
                let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, cur | layered);
            }
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
        }
    }
}

fn client_css_to_screen_physical(
    main_window: &Window,
    client_x: f64,
    client_y: f64,
    scale: f64,
) -> (i32, i32) {
    use windows::Win32::Foundation::{HWND, POINT};
    use windows::Win32::Graphics::Gdi::ClientToScreen;

    let mut pt = POINT {
        x: (client_x * scale).round() as i32,
        y: (client_y * scale).round() as i32,
    };
    unsafe {
        let _ = ClientToScreen(HWND(main_window.hwnd() as _), &mut pt);
    }
    (pt.x, pt.y)
}

fn configure_tool_window_style(window: &Window, pass_through: bool) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongW, SetWindowLongW, SetWindowPos, GWL_EXSTYLE, SWP_FRAMECHANGED,
        SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
        WS_EX_TRANSPARENT,
    };

    unsafe {
        let hwnd = HWND(window.hwnd() as _);
        let cur = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let tool = WS_EX_TOOLWINDOW.0 as i32;
        let pt_flags = (WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0) as i32;
        let next = if pass_through {
            (cur | tool) | pt_flags
        } else {
            (cur | tool) & !pt_flags
        };
        if next != cur {
            let _ = SetWindowLongW(hwnd, GWL_EXSTYLE, next);
            let _ = SetWindowPos(
                hwnd,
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

fn apply_dwm_rounded_corners(window: &Window) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(
            hwnd: isize,
            dwattribute: u32,
            pvattribute: *const std::ffi::c_void,
            cbattribute: u32,
        ) -> i32;
    }

    const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
    const DWMWCP_ROUND: u32 = 2;
    let pref = DWMWCP_ROUND;
    unsafe {
        let _ = DwmSetWindowAttribute(
            window.hwnd(),
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&pref as *const u32).cast(),
            std::mem::size_of::<u32>() as u32,
        );
    }
}
