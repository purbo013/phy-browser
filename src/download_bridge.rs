use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

use serde_json::json;
use tao::event_loop::EventLoopProxy;
use wry::WebView;

use crate::{media_engine, LanEvent, UserEvent};

#[derive(Clone)]
struct SniffedMediaEntry {
    url: String,
    title: String,
    referer: String,
    kind: String,
}

static SNIFFED_MEDIA: OnceLock<Mutex<VecDeque<SniffedMediaEntry>>> = OnceLock::new();

fn sniffed_store() -> &'static Mutex<VecDeque<SniffedMediaEntry>> {
    SNIFFED_MEDIA.get_or_init(|| Mutex::new(VecDeque::with_capacity(64)))
}

pub fn record_sniffed_media_with_kind(raw_url: &str, title: &str, referer: &str, kind: &str) {
    if !raw_url.starts_with("http") {
        return;
    }
    let lower = raw_url.to_ascii_lowercase();
    let clean = lower
        .split('#')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    let file = clean.rsplit('/').next().unwrap_or("");
    if file == "init.mp4"
        || file.starts_with("seg-")
        || file.starts_with("segment-")
        || file.starts_with("chunk-")
        || file.starts_with("frag-")
        || file.starts_with("init-")
        || file.starts_with("index-a")
        || file.starts_with("audio")
        || clean.contains("/audio/")
        || clean.contains("-a1.m3u8")
        || clean.contains("_a1.m3u8")
        || clean.contains("audio.m3u8")
    {
        return;
    }
    let effective_kind = if kind == "HLS"
        && (lower.contains("master.m3u8") || lower.contains("playlist.m3u8"))
    {
        "HLS_MASTER"
    } else {
        kind
    };
    if let Ok(mut guard) = sniffed_store().lock() {
        if let Some(existing) = guard.iter_mut().find(|it| it.url == raw_url) {
            if existing.referer.is_empty() && !referer.is_empty() {
                existing.referer = referer.to_string();
            }
            if existing.title.is_empty() && !title.is_empty() {
                existing.title = title.to_string();
            }
            if effective_kind == "HLS_MASTER" {
                existing.kind = "HLS_MASTER".to_string();
            }
            return;
        }
        if guard.len() >= 60 {
            guard.pop_front();
        }
        guard.push_back(SniffedMediaEntry {
            url: raw_url.to_string(),
            title: title.to_string(),
            referer: referer.to_string(),
            kind: effective_kind.to_string(),
        });
    }
}

pub fn record_sniffed_media(raw_url: &str, title: &str, referer: &str) {
    let lower = raw_url.to_ascii_lowercase();
    let clean = lower
        .split('#')
        .next()
        .unwrap_or("")
        .split('?')
        .next()
        .unwrap_or("");
    let file = clean.rsplit('/').next().unwrap_or("");
    if file.ends_with(".ts")
        || file.ends_with(".m4s")
        || file.ends_with(".vtt")
        || file.ends_with(".srt")
        || file.ends_with(".key")
        || file.ends_with(".jpg")
        || file.ends_with(".jpeg")
        || file.ends_with(".png")
        || file.ends_with(".webp")
        || file.ends_with(".js")
        || file.ends_with(".css")
    {
        return;
    }
    let is_hls = clean.ends_with(".m3u8")
        || lower.contains(".m3u8")
        || lower.contains("index-v1");
    let is_dash = clean.ends_with(".mpd") || clean.contains(".mpd/");
    let is_video = clean.ends_with(".mp4")
        || clean.ends_with(".webm")
        || clean.ends_with(".mkv")
        || clean.ends_with(".mov");
    if !is_hls && !is_dash && !is_video {
        return;
    }
    let kind = if is_hls {
        "HLS"
    } else if is_dash {
        "DASH"
    } else {
        "MP4"
    };
    record_sniffed_media_with_kind(raw_url, title, referer, kind);
}

pub fn send_download_async(
    url: String,
    filename: Option<String>,
    referrer: String,
    proxy: EventLoopProxy<UserEvent>,
    net_proxy: Option<String>,
) {
    std::thread::spawn(move || {
        let title = filename.unwrap_or_else(|| "File".to_string());
        let res = media_engine::start_download(
            url,
            "direct".to_string(),
            title.clone(),
            referrer,
            net_proxy.unwrap_or_default(),
        );
        let msg = if res.get("success").and_then(|v| v.as_bool()) == Some(true) {
            let name = res
                .get("filename")
                .and_then(|v| v.as_str())
                .unwrap_or(&title);
            format!("📥 Mengunduh di PhyBrowser: {name} (Downloads\\PhyBrowser)")
        } else {
            let err = res
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("Gagal memulai unduhan");
            format!("⚠️ {err}")
        };
        let _ = proxy.send_event(UserEvent::LanEvent(LanEvent::Toast(msg)));
    });
}

pub fn send_media_grab_async(
    url: String,
    title: String,
    proxy: EventLoopProxy<UserEvent>,
    net_proxy: Option<String>,
) {
    std::thread::spawn(move || {
        let res = media_engine::start_download(
            url.clone(),
            "bestvideo+bestaudio/b/best".to_string(),
            if title.trim().is_empty() {
                "Web Video".to_string()
            } else {
                title
            },
            url,
            net_proxy.unwrap_or_default(),
        );
        let msg = if res.get("success").and_then(|v| v.as_bool()) == Some(true) {
            let name = res
                .get("filename")
                .and_then(|v| v.as_str())
                .unwrap_or("Video");
            format!("🎬 Mengunduh video: {name} → Downloads\\PhyBrowser")
        } else {
            let err = res
                .get("error")
                .and_then(|v| v.as_str())
                .unwrap_or("Gagal mengunduh video");
            format!("⚠️ {err}")
        };
        let _ = proxy.send_event(UserEvent::LanEvent(LanEvent::Toast(msg)));
    });
}

/// Standalone mode lets WebView2 handle normal browser file downloads natively.
pub fn attach_webview_download_handler(
    _wv: &WebView,
    _proxy: EventLoopProxy<UserEvent>,
    _net_proxy: Option<String>,
) {
}

pub fn handle_rpc_async(
    tab_id: String,
    req_id: String,
    payload: serde_json::Value,
    proxy: EventLoopProxy<UserEvent>,
    net_proxy: Option<String>,
) {
    std::thread::spawn(move || {
        let msg_type = payload.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let net_proxy_str = net_proxy.unwrap_or_default();
        let resp_val = match msg_type {
            "PROBE_MEDIA" => {
                let url = payload.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let referer = payload.get("referer").and_then(|v| v.as_str()).unwrap_or("");
                let data = media_engine::probe_media(url, referer, &net_proxy_str);
                let ok = data.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
                if ok {
                    json!({ "success": true, "data": data })
                } else {
                    let err = data
                        .get("error")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Gagal memeriksa resolusi");
                    json!({ "success": false, "error": err, "data": data })
                }
            }
            "DOWNLOAD_MEDIA" | "GRAB_MEDIA" => {
                let url = payload
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let format_id = payload
                    .get("format_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("bestvideo+bestaudio/b/best")
                    .to_string();
                let title = payload
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("Web Video")
                    .to_string();
                let referer = payload
                    .get("referer")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let data = media_engine::start_download(
                    url,
                    format_id,
                    title,
                    referer,
                    net_proxy_str,
                );
                let ok = data.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
                json!({ "success": ok, "data": data })
            }
            "DIRECT_VIDEO_DOWNLOAD" | "BRIDGE_DOWNLOAD" => {
                let raw_url = payload
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let raw_title = payload
                    .get("filename")
                    .or_else(|| payload.get("title"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("Web Video");
                let clean_title = raw_title
                    .strip_suffix(".mp4")
                    .unwrap_or(raw_title)
                    .to_string();
                let referer = payload
                    .get("referrer")
                    .or_else(|| payload.get("referer"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let data = media_engine::start_download(
                    raw_url,
                    "bestvideo+bestaudio/b/best".to_string(),
                    clean_title,
                    referer,
                    net_proxy_str,
                );
                let ok = data.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
                json!({ "success": ok, "data": data })
            }
            "GET_DOWNLOAD_STATUS" => {
                let target_id = payload
                    .get("download_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                media_engine::get_download_status(target_id)
            }
            "GET_SNIFFED_MEDIA" => {
                let mut entries: Vec<SniffedMediaEntry> = sniffed_store()
                    .lock()
                    .map(|g| g.iter().rev().cloned().collect())
                    .unwrap_or_default();
                entries.sort_by_key(|it| match it.kind.as_str() {
                    "HLS_MASTER" => 0,
                    "HLS" => 1,
                    "DASH" => 2,
                    _ => 3,
                });
                let items: Vec<serde_json::Value> = entries
                    .into_iter()
                    .take(20)
                    .map(|it| {
                        json!({
                            "url": it.url,
                            "title": it.title,
                            "referer": it.referer,
                            "kind": it.kind,
                        })
                    })
                    .collect();
                json!({ "success": true, "items": items })
            }
            "REGISTER_DOM_MEDIA" => {
                if let Some(arr) = payload.get("items").and_then(|v| v.as_array()) {
                    for it in arr {
                        let u = it.get("url").and_then(|v| v.as_str()).unwrap_or("");
                        if u.starts_with("http") {
                            let t = it.get("title").and_then(|v| v.as_str()).unwrap_or("");
                            let r = it.get("referer").and_then(|v| v.as_str()).unwrap_or("");
                            if let Some(k) = it.get("kind").and_then(|v| v.as_str()) {
                                record_sniffed_media_with_kind(u, t, r, k);
                            } else {
                                record_sniffed_media(u, t, r);
                            }
                        }
                    }
                }
                json!({ "success": true })
            }
            "CLEAR_SNIFFED_MEDIA" => {
                if let Ok(mut g) = sniffed_store().lock() {
                    g.clear();
                }
                json!({ "success": true })
            }
            "BRIDGE_STREAM_INIT" => {
                let url = payload
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("bridge://mse-stream");
                let filename = payload
                    .get("filename")
                    .and_then(|v| v.as_str())
                    .unwrap_or("video.webm");
                media_engine::bridge_stream_init(url, filename)
            }
            "BRIDGE_STREAM_CHUNK" => {
                let id = payload
                    .get("download_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let b64 = payload
                    .get("chunk_base64")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                use base64::Engine;
                match base64::engine::general_purpose::STANDARD.decode(b64) {
                    Ok(bytes) => media_engine::bridge_stream_chunk(id, &bytes),
                    Err(e) => json!({ "success": false, "error": e.to_string() }),
                }
            }
            "BRIDGE_STREAM_COMPLETE" => {
                let id = payload
                    .get("download_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                media_engine::bridge_stream_complete(id)
            }
            "GET_DOWNLOADS" => media_engine::list_downloads(),
            "PAUSE_DOWNLOAD" => {
                let id = payload
                    .get("download_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                media_engine::pause_download(id)
            }
            "RESUME_DOWNLOAD" => {
                let id = payload
                    .get("download_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                media_engine::resume_download(id)
            }
            "STOP_DOWNLOAD" => {
                let id = payload
                    .get("download_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                media_engine::stop_download(id)
            }
            "DELETE_DOWNLOAD" => {
                let id = payload
                    .get("download_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                media_engine::delete_download(id)
            }
            "CLEAR_FINISHED_DOWNLOADS" => media_engine::clear_finished_downloads(),
            "OPEN_FILE" => {
                let id = payload
                    .get("download_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                media_engine::open_file(id)
            }
            "OPEN_FOLDER" => {
                let id = payload
                    .get("download_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                media_engine::open_folder(id)
            }
            "GET_CLIPBOARD_IMAGE" => {
                if let Some((mime, b64, w, h)) = crate::native_menu::get_clipboard_image() {
                    json!({
                        "success": true,
                        "has_image": true,
                        "mime": mime,
                        "data_url": format!("data:{mime};base64,{b64}"),
                        "width": w,
                        "height": h,
                    })
                } else {
                    json!({ "success": true, "has_image": false })
                }
            }
            _ => json!({ "success": false }),
        };
        let _ = proxy.send_event(UserEvent::PhyDmRpcReply {
            tab_id,
            req_id,
            response_json: resp_val.to_string(),
        });
    });
}
