use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewExtWindows};

use crate::{UserEvent, WebContextPayload};

pub fn attach_webview_context_menu(
    wv: &WebView,
    tab_id: String,
    proxy: EventLoopProxy<UserEvent>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_11;
    use webview2_com::{take_pwstr, ContextMenuRequestedEventHandler};
    use windows::core::Interface;
    use windows::Win32::Foundation::{BOOL, POINT};
    use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let Ok(core11) = core.cast::<ICoreWebView2_11>() else {
            return;
        };

        let mut token = std::mem::zeroed();
        let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            // Suppress default Edge/Windows menu so our modern glassmorphism menu opens
            let _ = args.SetHandled(true);

            let target = args.ContextMenuTarget()?;

            let mut page_pw = windows::core::PWSTR::null();
            let _ = target.PageUri(&mut page_pw);
            let page_uri = take_pwstr(page_pw);

            let mut is_main = BOOL(1);
            let _ = target.IsRequestedForMainFrame(&mut is_main);
            let mut frame_uri = String::new();
            let mut f_pw = windows::core::PWSTR::null();
            if target.FrameUri(&mut f_pw).is_ok() {
                frame_uri = take_pwstr(f_pw);
            }

            let mut has_link = BOOL(0);
            let _ = target.HasLinkUri(&mut has_link);
            let mut link_uri = String::new();
            if has_link.as_bool() {
                let mut l_pw = windows::core::PWSTR::null();
                if target.LinkUri(&mut l_pw).is_ok() {
                    link_uri = take_pwstr(l_pw);
                }
            }

            let mut has_src = BOOL(0);
            let _ = target.HasSourceUri(&mut has_src);
            let mut src_uri = String::new();
            if has_src.as_bool() {
                let mut src_pw = windows::core::PWSTR::null();
                if target.SourceUri(&mut src_pw).is_ok() {
                    src_uri = take_pwstr(src_pw);
                }
            }

            let mut has_sel = BOOL(0);
            let _ = target.HasSelection(&mut has_sel);
            let mut sel_text = String::new();
            if has_sel.as_bool() {
                let mut s_pw = windows::core::PWSTR::null();
                if target.SelectionText(&mut s_pw).is_ok() {
                    sel_text = take_pwstr(s_pw);
                }
            }

            let mut is_editable = BOOL(0);
            let _ = target.IsEditable(&mut is_editable);

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);

            let _ = proxy.send_event(UserEvent::OpenContextMenu(WebContextPayload {
                tab_id: tab_id.clone(),
                page_uri,
                frame_uri,
                is_main_frame: is_main.as_bool(),
                link_uri,
                src_uri,
                selection_text: sel_text,
                is_editable: is_editable.as_bool(),
                screen_x: pt.x,
                screen_y: pt.y,
            }));

            Ok(())
        }));
        let _ = core11.add_ContextMenuRequested(&handler, &mut token);
    }
}

pub fn set_clipboard_text(text: &str) {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes_len = wide.len() * 2;
    unsafe {
        if OpenClipboard(None).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, bytes_len) {
            let ptr = GlobalLock(hmem) as *mut u16;
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
                let _ = GlobalUnlock(hmem);
                // CF_UNICODETEXT = 13
                let _ = SetClipboardData(13, HANDLE(hmem.0));
            }
        }
        let _ = CloseClipboard();
    }
}

pub fn set_clipboard_rgba(rgba: &[u8], width: u32, height: u32) -> bool {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Graphics::Gdi::{BITMAPINFOHEADER, BI_RGB};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};

    if width == 0 || height == 0 {
        return false;
    }
    let expected = (width as usize)
        .saturating_mul(height as usize)
        .saturating_mul(4);
    if rgba.len() < expected {
        return false;
    }

    let hdr_size = std::mem::size_of::<BITMAPINFOHEADER>();
    let total_size = hdr_size + expected;
    let hdr = BITMAPINFOHEADER {
        biSize: hdr_size as u32,
        biWidth: width as i32,
        biHeight: height as i32, // positive = bottom-up DIB
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        biSizeImage: expected as u32,
        biXPelsPerMeter: 0,
        biYPelsPerMeter: 0,
        biClrUsed: 0,
        biClrImportant: 0,
    };

    unsafe {
        if OpenClipboard(None).is_err() {
            return false;
        }
        let _ = EmptyClipboard();
        let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, total_size) else {
            let _ = CloseClipboard();
            return false;
        };
        let ptr = GlobalLock(hmem) as *mut u8;
        if ptr.is_null() {
            let _ = CloseClipboard();
            return false;
        }
        std::ptr::copy_nonoverlapping(&hdr as *const BITMAPINFOHEADER as *const u8, ptr, hdr_size);
        let dst = ptr.add(hdr_size);
        let stride = (width as usize) * 4;
        for y in 0..(height as usize) {
            let src_row = &rgba[((height as usize - 1 - y) * stride)..((height as usize - y) * stride)];
            let dst_row = std::slice::from_raw_parts_mut(dst.add(y * stride), stride);
            for x in (0..stride).step_by(4) {
                // RGBA -> BGRA
                dst_row[x] = src_row[x + 2];
                dst_row[x + 1] = src_row[x + 1];
                dst_row[x + 2] = src_row[x];
                dst_row[x + 3] = src_row[x + 3];
            }
        }
        let _ = GlobalUnlock(hmem);
        const CF_DIB: u32 = 8;
        let ok = SetClipboardData(CF_DIB, HANDLE(hmem.0)).is_ok();
        let _ = CloseClipboard();
        ok
    }
}

/// Reads an image currently stored in the Windows clipboard (PNG or CF_DIB)
/// and returns `(mime, base64_data, width, height)` for instant upload modal preview & injection.
pub fn get_clipboard_image() -> Option<(String, String, u32, u32)> {
    use base64::Engine;
    use windows::core::w;
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};

    const CF_DIB: u32 = 8;
    const MAX_BYTES: usize = 25 * 1024 * 1024;

    unsafe {
        let png_fmt = RegisterClipboardFormatW(w!("PNG"));
        let has_png = png_fmt != 0 && IsClipboardFormatAvailable(png_fmt).is_ok();
        let has_dib = IsClipboardFormatAvailable(CF_DIB).is_ok();
        if !has_png && !has_dib {
            return None;
        }
        if OpenClipboard(None).is_err() {
            return None;
        }

        let result = (|| -> Option<(String, String, u32, u32)> {
            if has_png {
                if let Ok(h) = GetClipboardData(png_fmt) {
                    let hmem = HGLOBAL(h.0);
                    let sz = GlobalSize(hmem);
                    if sz >= 24 && sz <= MAX_BYTES {
                        let ptr = GlobalLock(hmem) as *const u8;
                        if !ptr.is_null() {
                            let bytes = std::slice::from_raw_parts(ptr, sz);
                            let (w, h) = if bytes.len() >= 24 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
                                (
                                    u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]),
                                    u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]),
                                )
                            } else {
                                (0, 0)
                            };
                            let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                            let _ = GlobalUnlock(hmem);
                            return Some(("image/png".to_string(), b64, w, h));
                        }
                    }
                }
            }

            if has_dib {
                if let Ok(h) = GetClipboardData(CF_DIB) {
                    let hmem = HGLOBAL(h.0);
                    let sz = GlobalSize(hmem);
                    if sz >= 40 && sz <= MAX_BYTES {
                        let ptr = GlobalLock(hmem) as *const u8;
                        if !ptr.is_null() {
                            let dib = std::slice::from_raw_parts(ptr, sz);
                            let bi_size = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]);
                            let bi_w = i32::from_le_bytes([dib[4], dib[5], dib[6], dib[7]]).unsigned_abs();
                            let bi_h = i32::from_le_bytes([dib[8], dib[9], dib[10], dib[11]]).unsigned_abs();
                            let bi_bit_count = u16::from_le_bytes([dib[14], dib[15]]);
                            let bi_comp = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
                            let bi_clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]);
                            let palette_bytes = if bi_clr_used > 0 {
                                bi_clr_used.saturating_mul(4)
                            } else if bi_bit_count <= 8 {
                                (1u32 << bi_bit_count).saturating_mul(4)
                            } else if bi_size == 40 && bi_comp == 3 {
                                12
                            } else {
                                0
                            };
                            let bf_off = 14u32.saturating_add(bi_size).saturating_add(palette_bytes);
                            let bf_size = 14u32.saturating_add(dib.len() as u32);
                            let mut bmp = Vec::with_capacity(14 + dib.len());
                            bmp.extend_from_slice(b"BM");
                            bmp.extend_from_slice(&bf_size.to_le_bytes());
                            bmp.extend_from_slice(&[0u8; 4]);
                            bmp.extend_from_slice(&bf_off.to_le_bytes());
                            bmp.extend_from_slice(dib);
                            let _ = GlobalUnlock(hmem);
                            let b64 = base64::engine::general_purpose::STANDARD.encode(&bmp);
                            return Some(("image/bmp".to_string(), b64, bi_w, bi_h));
                        }
                    }
                }
            }
            None
        })();

        let _ = CloseClipboard();
        result
    }
}

pub fn show_native_bookmark_menu(hwnd_raw: isize) -> u32 {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, SetForegroundWindow,
        TrackPopupMenu, MF_SEPARATOR, MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
        TPM_TOPALIGN, WM_NULL,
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
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        cmd.0 as u32
    }
}

pub fn show_native_profile_menu(hwnd_raw: isize, can_delete: bool) -> u32 {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, SetForegroundWindow,
        TrackPopupMenu, MF_GRAYED, MF_SEPARATOR, MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, TPM_TOPALIGN, WM_NULL,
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
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        cmd.0 as u32
    }
}

pub fn show_native_tab_menu(
    hwnd_raw: isize,
    is_pinned: bool,
    can_sleep: bool,
    can_move_global: bool,
) -> u32 {
    use windows::core::w;
    use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, PostMessageW, SetForegroundWindow,
        TrackPopupMenu, MF_GRAYED, MF_SEPARATOR, MF_STRING, TPM_LEFTALIGN, TPM_RETURNCMD,
        TPM_RIGHTBUTTON, TPM_TOPALIGN, WM_NULL,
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
        let _ = AppendMenuW(hmenu, MF_STRING, 6, w!("Rename Tab..."));
        let _ = AppendMenuW(hmenu, MF_STRING, 8, w!("🏷️ Atur Grup Tab..."));
        let sleep_flags = if can_sleep {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(hmenu, sleep_flags, 2, w!("Tidurkan Tab (Hemat RAM)"));
        let move_flags = if can_move_global {
            MF_STRING
        } else {
            MF_STRING | MF_GRAYED
        };
        let _ = AppendMenuW(hmenu, move_flags, 7, w!("🌐 Pindah ke Web Global (Bawa Login)"));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, 4, w!("Blokir Domain Tab Ini"));
        let _ = AppendMenuW(hmenu, MF_STRING, 5, w!("Blokir Halaman Tab Ini (URL)"));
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
        let _ = PostMessageW(hwnd, WM_NULL, WPARAM(0), LPARAM(0));
        cmd.0 as u32
    }
}
