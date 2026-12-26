use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use tao::platform::windows::WindowExtWindows;
use tao::window::{Icon, Window};
use wry::{WebView, WebViewExtWindows};

use crate::models::ViewportLayout;

type RegionKey = (i32, i32, Vec<(i32, i32, i32, i32, bool)>, i32);
static LAST_WEBVIEW_RGN: OnceLock<Mutex<HashMap<isize, RegionKey>>> = OnceLock::new();

pub(crate) fn compute_content_physical_bounds(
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

pub(crate) fn shell_bg_for_theme(theme: &str) -> (u8, u8, u8, u8) {
    match theme.to_ascii_lowercase().as_str() {
        "light" => (241, 245, 249, 255),
        "tokyo-night" => (22, 22, 30, 255),
        "catppuccin" => (24, 24, 37, 255),
        "nord" => (36, 41, 51, 255),
        "rose-pine" => (25, 23, 36, 255),
        "emerald" => (7, 20, 18, 255),
        "amoled" => (0, 0, 0, 255),
        _ => (11, 13, 18, 255),
    }
}

pub(crate) fn window_client_physical_size(window: &Window) -> (i32, i32) {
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
pub(crate) fn ensure_clipsiblings(wv: &WebView) {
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
pub(crate) fn apply_webview_physical_bounds(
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
pub(crate) fn apply_webview_region(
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
        let hwnd_key = container_hwnd.0 as isize;
        let cache = LAST_WEBVIEW_RGN.get_or_init(|| Mutex::new(HashMap::new()));

        if cutouts.is_empty() {
            let had_rgn = cache
                .lock()
                .map(|mut map| map.remove(&hwnd_key).is_some())
                .unwrap_or(true);
            if had_rgn {
                let _ = SetWindowRgn(container_hwnd, HRGN::default(), true);
            }
            return;
        }

        let new_key: RegionKey = (w, h, cutouts.to_vec(), corner_radius);
        if let Ok(map) = cache.lock() {
            if map.get(&hwnd_key) == Some(&new_key) {
                return;
            }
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
                    // Use unclamped bounds so edges extending outside the viewport
                    // stay straight instead of rounding at the viewport boundary.
                    CreateRoundRectRgn(l, t, right, b, r, r)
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
        } else if let Ok(mut map) = cache.lock() {
            if map.len() > 64 {
                map.clear();
            }
            map.insert(hwnd_key, new_key);
        }
    }
}

pub(crate) fn sync_shell_webview_bounds(window: &Window, shell_wv: &WebView) {
    let (cw, ch) = window_client_physical_size(window);
    if cw > 0 && ch > 0 {
        let hwnd_bottom = windows::Win32::UI::WindowsAndMessaging::HWND_BOTTOM;
        apply_webview_physical_bounds(shell_wv, 0, 0, cw, ch, Some(hwnd_bottom));
    }
}

pub(crate) fn load_window_icon() -> Option<Icon> {
    let rgba = include_bytes!("../assets/icon_64.rgba").to_vec();
    Icon::from_rgba(rgba, 64, 64).ok()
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
            panel_rect: None,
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
            panel_rect: None,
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
            panel_rect: None,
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
            panel_rect: None,
            content_visible: true,
        };
        let (x, y, w, h) =
            compute_content_physical_bounds(&stale_layout, 1920, 992, 1.25, true).unwrap();
        assert_eq!((x, y), (360, 103));
        assert_eq!(x + w, 1920);
        assert_eq!(y + h, 992);
    }

    #[test]
    fn test_shell_html_bundle_integrity() {
        let html = crate::build_shell_html();
        assert!(!html.contains("/*__PHY_CSS__*/"));
        assert!(!html.contains("/*__PHY_JS__*/"));
        assert!(html.contains("send({ cmd: 'init' })"));
    }
}