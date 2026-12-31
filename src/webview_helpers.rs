use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewExtWindows};

use crate::adblock;
use crate::lan_share::LanEvent;
use crate::{MigratedCookie, UserEvent};

pub(crate) fn copy_cookies_for_panel(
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

pub(crate) fn apply_cookies_to_webview(dst_wv: &WebView, cookies: &[MigratedCookie]) -> usize {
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

fn capture_preview_jpeg_with<F>(wv: &WebView, on_captured: F)
where
    F: FnOnce(String) + 'static,
{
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
        let mut cb = Some(on_captured);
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
                    if let Some(f) = cb.take() {
                        f(data_url);
                    }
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

pub(crate) fn capture_tab_preview_jpeg(wv: &WebView, proxy: EventLoopProxy<UserEvent>) {
    capture_preview_jpeg_with(wv, move |data_url| {
        let _ = proxy.send_event(UserEvent::FavBookThumbCaptured { data_url });
    });
}

pub(crate) fn capture_bookmark_preview_jpeg(
    wv: &WebView,
    bookmark_id: String,
    proxy: EventLoopProxy<UserEvent>,
) {
    capture_preview_jpeg_with(wv, move |data_url| {
        let _ = proxy.send_event(UserEvent::BookmarkThumbCaptured {
            bookmark_id,
            data_url,
        });
    });
}

pub(crate) fn attach_webview_audio_listener(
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

pub(crate) fn attach_webview_nav_guard(
    wv: &WebView,
    tab_id: String,
    proxy: EventLoopProxy<UserEvent>,
) {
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
            let mut uri_pw = windows::core::PWSTR::null();
            if args.Uri(&mut uri_pw).is_err() {
                return Ok(());
            }
            let uri = take_pwstr(uri_pw);
            if !uri.starts_with("http://") && !uri.starts_with("https://") {
                return Ok(());
            }
            if adblock::is_enabled() && adblock::should_block_url(&uri)
            {
                let _ = args.SetCancel(true);
                adblock::record_blocked();
                let _ = proxy.send_event(UserEvent::LanEvent(LanEvent::Toast(
                    "🛡️ Redirect iklan diblokir".to_string(),
                )));
                return Ok(());
            }
            let _ = proxy.send_event(UserEvent::TabNavigating {
                tab_id: tab_id.clone(),
                url: uri,
            });
            Ok(())
        }));
        let _ = core.add_NavigationStarting(&handler, &mut token);
    }
}

pub(crate) fn apply_webview_disable_cache(wv: &WebView, disabled: bool) {
    use windows::core::w;
    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        if disabled {
            let _ = core.CallDevToolsProtocolMethod(w!("Network.enable"), w!("{}"), None);
            let _ = core.CallDevToolsProtocolMethod(
                w!("Network.setCacheDisabled"),
                w!("{\"cacheDisabled\":true}"),
                None,
            );
        } else {
            let _ = core.CallDevToolsProtocolMethod(
                w!("Network.setCacheDisabled"),
                w!("{\"cacheDisabled\":false}"),
                None,
            );
        }
    }
}

pub(crate) fn is_foreground_other_process() -> bool {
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
