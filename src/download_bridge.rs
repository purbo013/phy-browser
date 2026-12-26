use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

use serde_json::json;
use tao::event_loop::EventLoopProxy;
use wry::{WebView, WebViewExtWindows};

use crate::{LanEvent, UserEvent};

const PHY_DM_ADDR: ([u8; 4], u16) = ([127, 0, 0, 1], 9614);

pub fn is_phydm_online() -> bool {
    TcpStream::connect_timeout(&SocketAddr::from(PHY_DM_ADDR), Duration::from_millis(8)).is_ok()
}

fn http_request(method: &str, path: &str, body: Option<&str>) -> Result<(u16, String), String> {
    let addr = SocketAddr::from(PHY_DM_ADDR);
    let mut stream = TcpStream::connect_timeout(&addr, Duration::from_millis(600))
        .map_err(|_| "Phy Download Manager belum berjalan di 127.0.0.1:9614".to_string())?;
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));

    let payload = body.unwrap_or("");
    let req = if body.is_some() {
        format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:9614\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
            payload.len()
        )
    } else {
        format!("{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:9614\r\nConnection: close\r\n\r\n")
    };

    let _ = stream.write_all(req.as_bytes());
    let _ = stream.flush();

    let mut raw = String::new();
    let _ = stream.read_to_string(&mut raw);
    let status = raw
        .lines()
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or(0);
    let resp_body = raw.split_once("\r\n\r\n").map(|(_, b)| b.to_string()).unwrap_or_default();
    Ok((status, resp_body))
}

pub fn is_running() -> bool {
    matches!(http_request("GET", "/api/version", None), Ok((200..=299, _)))
}

pub fn send_download_async(
    url: String,
    filename: Option<String>,
    referrer: String,
    proxy: EventLoopProxy<UserEvent>,
    net_proxy: Option<String>,
) {
    std::thread::spawn(move || {
        let body = json!({
            "url": url,
            "filename": filename,
            "cookies": "",
            "userAgent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            "referrer": referrer,
            "proxy": net_proxy.unwrap_or_default(),
        })
        .to_string();

        let msg = match http_request("POST", "/add-download", Some(&body)) {
            Ok((200..=299, resp)) => {
                let name = serde_json::from_str::<serde_json::Value>(&resp)
                    .ok()
                    .and_then(|v| v.get("filename").and_then(|f| f.as_str()).map(str::to_string))
                    .or(filename)
                    .unwrap_or_else(|| "File".to_string());
                format!("📥 Dikirim ke Phy Download Manager: {name}")
            }
            Ok((code, _)) => format!("⚠️ Phy Download Manager merespons HTTP {code}"),
            Err(e) => format!("⚠️ {e}"),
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
        let body = json!({
            "url": url,
            "format_id": "bestvideo+bestaudio/b/best",
            "title": if title.trim().is_empty() { "Web Video".to_string() } else { title },
            "cookies_txt": "",
            "user_agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            "referer": url,
            "proxy": net_proxy.unwrap_or_default(),
        })
        .to_string();

        let msg = match http_request("POST", "/api/media/download", Some(&body)) {
            Ok((200..=299, _)) => "🎬 Video/Media dikirim ke Phy Download Manager!".to_string(),
            Ok((code, _)) => format!("⚠️ Phy Download Manager merespons HTTP {code}"),
            Err(e) => format!("⚠️ {e}"),
        };
        let _ = proxy.send_event(UserEvent::LanEvent(LanEvent::Toast(msg)));
    });
}

pub fn attach_webview_download_handler(
    wv: &WebView,
    proxy: EventLoopProxy<UserEvent>,
    net_proxy: Option<String>,
) {
    use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2_4;
    use webview2_com::{take_pwstr, DownloadStartingEventHandler};
    use windows::core::Interface;

    unsafe {
        let Ok(core) = wv.controller().CoreWebView2() else {
            return;
        };
        let Ok(core4) = core.cast::<ICoreWebView2_4>() else {
            return;
        };
        let mut token = std::mem::zeroed();
        let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else {
                return Ok(());
            };
            if !is_running() {
                return Ok(());
            }
            let Ok(op) = args.DownloadOperation() else {
                return Ok(());
            };
            let mut uri_pw = windows::core::PWSTR::null();
            if op.Uri(&mut uri_pw).is_err() {
                return Ok(());
            }
            let url = take_pwstr(uri_pw);
            if !url.starts_with("http") {
                return Ok(());
            }
            let mut path_pw = windows::core::PWSTR::null();
            let filename = if args.ResultFilePath(&mut path_pw).is_ok() {
                let p = take_pwstr(path_pw);
                std::path::Path::new(&p)
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(str::to_string)
            } else {
                None
            };

            let _ = args.SetCancel(true);
            let _ = args.SetHandled(true);
            send_download_async(url, filename, String::new(), proxy.clone(), net_proxy.clone());
            Ok(())
        }));
        let _ = core4.add_DownloadStarting(&handler, &mut token);
    }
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
                let body = json!({
                    "url": url,
                    "referer": referer,
                    "user_agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                    "proxy": net_proxy_str,
                })
                .to_string();
                match http_request("POST", "/api/media/probe", Some(&body)) {
                    Ok((200..=299, resp)) => {
                        let data: serde_json::Value =
                            serde_json::from_str(&resp).unwrap_or_else(|_| json!({}));
                        json!({ "success": true, "data": data })
                    }
                    Ok((code, resp)) => json!({ "success": false, "error": format!("HTTP {code}: {resp}") }),
                    Err(e) => json!({ "success": false, "offline": true, "error": e }),
                }
            }
            "DOWNLOAD_MEDIA" | "GRAB_MEDIA" => {
                let body = json!({
                    "url": payload.get("url").and_then(|v| v.as_str()).unwrap_or(""),
                    "format_id": payload.get("format_id").and_then(|v| v.as_str()).unwrap_or("bestvideo+bestaudio/b/best"),
                    "title": payload.get("title").and_then(|v| v.as_str()).unwrap_or("Web Video"),
                    "cookies_txt": "",
                    "user_agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                    "referer": payload.get("referer").and_then(|v| v.as_str()).unwrap_or(""),
                    "proxy": net_proxy_str,
                })
                .to_string();
                match http_request("POST", "/api/media/download", Some(&body)) {
                    Ok((200..=299, resp)) => {
                        let data: serde_json::Value =
                            serde_json::from_str(&resp).unwrap_or_else(|_| json!({}));
                        json!({ "success": true, "data": data })
                    }
                    Ok((code, resp)) => json!({ "success": false, "error": format!("HTTP {code}: {resp}") }),
                    Err(e) => json!({ "success": false, "offline": true, "error": e }),
                }
            }
            "DIRECT_VIDEO_DOWNLOAD" | "BRIDGE_DOWNLOAD" => {
                let raw_url = payload.get("url").and_then(|v| v.as_str()).unwrap_or("");
                let clean_path = raw_url.to_lowercase();
                let path_no_q = clean_path.split('?').next().unwrap_or("");
                let is_hls = payload.get("is_hls").and_then(|v| v.as_bool()).unwrap_or(false)
                    || path_no_q.ends_with(".m3u8")
                    || path_no_q.ends_with(".mpd");

                if is_hls {
                    let raw_title = payload
                        .get("filename")
                        .or_else(|| payload.get("title"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("Web Video");
                    let clean_title = raw_title.strip_suffix(".mp4").unwrap_or(raw_title);
                    let body = json!({
                        "url": raw_url,
                        "format_id": "bestvideo+bestaudio/b/best",
                        "title": clean_title,
                        "cookies_txt": "",
                        "user_agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                        "referer": payload.get("referrer").or_else(|| payload.get("referer")).and_then(|v| v.as_str()).unwrap_or(""),
                        "proxy": net_proxy_str,
                    })
                    .to_string();
                    match http_request("POST", "/api/media/download", Some(&body)) {
                        Ok((200..=299, resp)) => {
                            let data: serde_json::Value =
                                serde_json::from_str(&resp).unwrap_or_else(|_| json!({}));
                            json!({ "success": true, "data": data })
                        }
                        Ok((code, resp)) => json!({ "success": false, "error": format!("HTTP {code}: {resp}") }),
                        Err(e) => json!({ "success": false, "offline": true, "error": e }),
                    }
                } else {
                    let body = json!({
                        "url": raw_url,
                        "filename": payload.get("filename"),
                        "cookies": "",
                        "user_agent": "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
                        "referrer": payload.get("referrer").and_then(|v| v.as_str()).unwrap_or(""),
                        "proxy": net_proxy_str,
                        "auto_start": true,
                    })
                    .to_string();
                    match http_request("POST", "/api/downloads", Some(&body)) {
                        Ok((200..=299, resp)) => {
                            let data: serde_json::Value =
                                serde_json::from_str(&resp).unwrap_or_else(|_| json!({}));
                            json!({ "success": true, "data": data })
                        }
                        Ok((code, resp)) => json!({ "success": false, "error": format!("HTTP {code}: {resp}") }),
                        Err(e) => json!({ "success": false, "offline": true, "error": e }),
                    }
                }
            }
            "GET_DOWNLOAD_STATUS" => {
                let target_id = payload.get("download_id").and_then(|v| v.as_str()).unwrap_or("");
                match http_request("GET", "/api/downloads", None) {
                    Ok((200..=299, resp)) => {
                        let val: serde_json::Value =
                            serde_json::from_str(&resp).unwrap_or_else(|_| json!([]));
                        let arr_opt = val.as_array().or_else(|| val.get("downloads").and_then(|d| d.as_array()));
                        let found = arr_opt.and_then(|arr| {
                            arr.iter().find(|it| {
                                it.get("id").and_then(|v| v.as_str()) == Some(target_id)
                                    || it.get("download_id").and_then(|v| v.as_str()) == Some(target_id)
                            }).cloned()
                        });
                        if let Some(item) = found {
                            json!({ "success": true, "item": item })
                        } else {
                            json!({ "success": false })
                        }
                    }
                    _ => json!({ "success": false }),
                }
            }
            "GET_SNIFFED_MEDIA" => json!({ "success": true, "items": [] }),
            "REGISTER_DOM_MEDIA" => json!({ "success": true }),
            "GET_DOWNLOADS" => match http_request("GET", "/api/downloads", None) {
                Ok((200..=299, resp)) => {
                    let data: serde_json::Value =
                        serde_json::from_str(&resp).unwrap_or_else(|_| json!({}));
                    json!({ "success": true, "data": data })
                }
                _ => json!({ "success": false }),
            },
            "STOP_DOWNLOAD" => {
                let id = payload.get("download_id").and_then(|v| v.as_str()).unwrap_or("");
                let _ = http_request("POST", &format!("/api/downloads/{id}/delete?delete_file=true"), Some("{}"));
                json!({ "success": true })
            }
            "PAUSE_DOWNLOAD" => {
                let id = payload.get("download_id").and_then(|v| v.as_str()).unwrap_or("");
                let _ = http_request("POST", &format!("/api/downloads/{id}/pause"), Some("{}"));
                json!({ "success": true })
            }
            "RESUME_DOWNLOAD" => {
                let id = payload.get("download_id").and_then(|v| v.as_str()).unwrap_or("");
                let _ = http_request("POST", &format!("/api/downloads/{id}/resume"), Some("{}"));
                json!({ "success": true })
            }
            "OPEN_FILE" => {
                let id = payload.get("download_id").and_then(|v| v.as_str()).unwrap_or("");
                let _ = http_request("POST", &format!("/api/downloads/{id}/play"), Some("{}"));
                json!({ "success": true })
            }
            "OPEN_FOLDER" => {
                let id = payload.get("download_id").and_then(|v| v.as_str()).unwrap_or("");
                let _ = http_request("POST", &format!("/api/downloads/{id}/open-folder"), Some("{}"));
                json!({ "success": true })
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
