use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DEFAULT_UA: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadTask {
    pub id: String,
    pub download_id: String,
    pub title: String,
    pub filename: String,
    pub file_path: String,
    pub url: String,
    pub quality: String,
    pub status: String,
    pub progress: f64,
    pub speed: String,
    pub eta: String,
    pub total_bytes: u64,
    pub downloaded_bytes: u64,
    pub error_message: String,
    pub created_at: String,
    #[serde(skip)]
    pub child_pid: Option<u32>,
    #[serde(default)]
    pub referer: String,
    #[serde(default)]
    pub proxy: String,
    #[serde(default)]
    pub out_template: PathBuf,
    #[serde(default)]
    pub is_audio: bool,
}

struct StreamSession {
    file_path: PathBuf,
    file: File,
    bytes_written: u64,
}

static DOWNLOADS: OnceLock<Mutex<Vec<DownloadTask>>> = OnceLock::new();
static STREAMS: OnceLock<Mutex<HashMap<String, StreamSession>>> = OnceLock::new();

fn downloads_db_path() -> PathBuf {
    let base = dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("PhyBrowser");
    let _ = fs::create_dir_all(&base);
    base.join("downloads.json")
}

fn persist_downloads_locked(list: &[DownloadTask]) {
    let path = downloads_db_path();
    if let Ok(json) = serde_json::to_string_pretty(list) {
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, &json).is_ok() {
            if fs::rename(&tmp, &path).is_err() {
                let _ = fs::write(&path, &json);
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}

fn downloads_store() -> &'static Mutex<Vec<DownloadTask>> {
    DOWNLOADS.get_or_init(|| {
        let path = downloads_db_path();
        let mut loaded: Vec<DownloadTask> = fs::read_to_string(&path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default();
        for t in &mut loaded {
            if t.status == "downloading" || t.status == "merging" {
                t.status = "paused".to_string();
                t.speed.clear();
                t.eta.clear();
            }
        }
        Mutex::new(loaded)
    })
}

fn streams_store() -> &'static Mutex<HashMap<String, StreamSession>> {
    STREAMS.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn sanitize_filename(name: &str) -> String {
    let mut out = String::with_capacity(name.len().min(120));
    let mut last_space = false;
    for ch in name.chars() {
        let mapped = match ch {
            '\\' | '/' | '*' | '?' | ':' | '"' | '<' | '>' | '|' | '%' | '\r' | '\n' | '\t' => '_',
            '\u{2013}' | '\u{2014}' | '\u{2212}' => '-',
            c if c.is_ascii_graphic() || c == ' ' => c,
            _ => continue,
        };
        if mapped == ' ' {
            if !last_space {
                out.push(' ');
                last_space = true;
            }
        } else {
            out.push(mapped);
            last_space = false;
        }
        if out.len() >= 100 {
            break;
        }
    }
    let trimmed = out.trim_matches(|c| c == ' ' || c == '.' || c == '_');
    if trimmed.is_empty() {
        "Video_Stream".to_string()
    } else {
        trimmed.to_string()
    }
}

pub fn output_dir() -> PathBuf {
    let base = dirs::download_dir()
        .or_else(|| dirs::home_dir().map(|h| h.join("Downloads")))
        .unwrap_or_else(|| PathBuf::from("."));
    let dir = base.join("PhyBrowser");
    let _ = fs::create_dir_all(&dir);
    dir
}

pub fn find_binary(name: &str) -> Option<PathBuf> {
    let exe_name = if name.ends_with(".exe") {
        name.to_string()
    } else {
        format!("{name}.exe")
    };
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(cur_exe) = std::env::current_exe() {
        if let Some(dir) = cur_exe.parent() {
            candidates.push(dir.join("bin").join(&exe_name));
            candidates.push(dir.join(&exe_name));
        }
    }
    if let Some(local) = dirs::data_local_dir() {
        candidates.push(local.join("PhyBrowser").join("bin").join(&exe_name));
        candidates.push(
            local
                .join("Programs")
                .join("PhyDownloadManager")
                .join("bin")
                .join(&exe_name),
        );
    }
    if let Some(home) = dirs::home_dir() {
        candidates.push(
            home.join("Projects")
                .join("PhyDownloadManager")
                .join("bin")
                .join(&exe_name),
        );
        candidates.push(
            home.join("Projects")
                .join("PhyDownloadManger-Rust")
                .join("dist")
                .join("PhyDownloadManager")
                .join("bin")
                .join(&exe_name),
        );
    }
    for cand in candidates {
        if cand.exists() {
            return Some(cand);
        }
    }
    // Check PATH
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let p = dir.join(&exe_name);
            if p.exists() {
                return Some(p);
            }
        }
    }
    None
}

fn clean_ytdlp_error(stderr: &str) -> String {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if let Some(err_line) = lines.iter().rev().find(|l| l.contains("ERROR:")) {
        return (*err_line).to_string();
    }
    lines
        .iter()
        .rev()
        .find(|l| !l.starts_with("Deprecated Feature:"))
        .copied()
        .unwrap_or("Gagal memeriksa media")
        .to_string()
}

fn build_base_ytdlp(ytdlp: &Path) -> Command {
    let mut cmd = Command::new(ytdlp);
    cmd.creation_flags(CREATE_NO_WINDOW);
    if let Some(ff) = find_binary("ffmpeg") {
        cmd.arg("--ffmpeg-location").arg(ff);
    }
    if find_binary("node").is_some() {
        cmd.arg("--js-runtimes").arg("node");
    }
    cmd
}

fn format_bytes(bytes: u64) -> String {
    if bytes == 0 {
        return String::new();
    }
    const UNITS: [&str; 4] = ["B", "KB", "MB", "GB"];
    let mut val = bytes as f64;
    let mut idx = 0usize;
    while val >= 1024.0 && idx < UNITS.len() - 1 {
        val /= 1024.0;
        idx += 1;
    }
    format!("{val:.1} {}", UNITS[idx])
}

/// Probes a video URL using local `yt-dlp.exe` and returns PhyDM-compatible resolution options.
pub fn probe_media(url: &str, referer: &str, proxy: &str) -> Value {
    let Some(ytdlp) = find_binary("yt-dlp") else {
        return json!({
            "success": false,
            "error": "yt-dlp.exe tidak ditemukan di folder bin atau PATH."
        });
    };

    let run_probe = |no_cert_check: bool| -> Result<(bool, String, String), String> {
        let mut cmd = build_base_ytdlp(&ytdlp);
        cmd.args(["--dump-single-json", "--no-warnings", "--no-playlist"]);
        cmd.args(["--user-agent", DEFAULT_UA]);
        if !referer.trim().is_empty() {
            cmd.args(["--referer", referer.trim()]);
        }
        if !proxy.trim().is_empty() {
            cmd.args(["--proxy", proxy.trim()]);
        }
        if no_cert_check {
            cmd.arg("--no-check-certificates");
        }
        cmd.arg(url);
        let out = cmd.output().map_err(|e| format!("Gagal menjalankan yt-dlp: {e}"))?;
        let stdout = String::from_utf8_lossy(&out.stdout).to_string();
        let stderr = String::from_utf8_lossy(&out.stderr).to_string();
        Ok((out.status.success(), stdout, stderr))
    };

    let (ok, stdout, stderr) = match run_probe(false) {
        Ok((false, _, err))
            if err.contains("CERTIFICATE_VERIFY_FAILED")
                || err.contains("Hostname mismatch")
                || err.to_ascii_uppercase().contains("SSL") =>
        {
            match run_probe(true) {
                Ok(r) => r,
                Err(e) => return json!({ "success": false, "error": e }),
            }
        }
        Ok(r) => r,
        Err(e) => return json!({ "success": false, "error": e }),
    };

    if !ok {
        return json!({
            "success": false,
            "error": clean_ytdlp_error(&stderr)
        });
    }

    let data: Value = match serde_json::from_str(&stdout) {
        Ok(v) => v,
        Err(e) => {
            return json!({
                "success": false,
                "error": format!("Gagal membaca metadata video: {e}")
            });
        }
    };

    let raw_title = data
        .get("title")
        .and_then(|v| v.as_str())
        .unwrap_or("Video");
    let clean_title = sanitize_filename(raw_title);
    let duration = data.get("duration").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64;
    let formats = data
        .get("formats")
        .and_then(|v| v.as_array())
        .cloned()
        .unwrap_or_default();

    // Deduplicate best format per video height
    let mut by_height: HashMap<u64, u64> = HashMap::new();
    let mut has_audio = false;
    for f in &formats {
        let ext = f.get("ext").and_then(|v| v.as_str()).unwrap_or("");
        let proto = f.get("protocol").and_then(|v| v.as_str()).unwrap_or("");
        if ext == "mhtml" || proto == "mhtml" {
            continue;
        }
        let acodec = f.get("acodec").and_then(|v| v.as_str()).unwrap_or("none");
        if acodec != "none" {
            has_audio = true;
        }
        let vcodec = f.get("vcodec").and_then(|v| v.as_str()).unwrap_or("none");
        if vcodec == "none" {
            continue;
        }
        let h = f.get("height").and_then(|v| v.as_u64()).unwrap_or(0);
        if h < 144 {
            continue;
        }
        let sz = f
            .get("filesize")
            .or_else(|| f.get("filesize_approx"))
            .and_then(|v| v.as_u64())
            .unwrap_or(0);
        let entry = by_height.entry(h).or_insert(0);
        if sz > *entry {
            *entry = sz;
        }
    }

    let mut heights: Vec<(u64, u64)> = by_height.into_iter().collect();
    heights.sort_by(|a, b| b.0.cmp(&a.0));

    let mut options: Vec<Value> = Vec::new();
    let best_h = heights.first().map(|(h, _)| *h).unwrap_or(0);
    let best_label = if best_h > 0 {
        format!("Kualitas Terbaik ({best_h}p / Auto)")
    } else {
        "Kualitas Terbaik (Auto)".to_string()
    };
    options.push(json!({
        "label": best_label,
        "height": "Auto",
        "format_id": "bestvideo+bestaudio/b/best",
        "type": "video",
        "recommended": heights.is_empty(),
    }));

    for (h, sz) in &heights {
        let tag = match *h {
            2160.. => "4K",
            1440..=2159 => "2K",
            1080..=1439 => "Full HD",
            720..=1079 => "HD",
            _ => "SD",
        };
        let sz_str = format_bytes(*sz);
        let label = if sz_str.is_empty() {
            format!("{h}p ({tag})")
        } else {
            format!("{h}p ({tag}) • ~{sz_str}")
        };
        let recommended = *h == 1080 || (best_h < 1080 && *h == best_h);
        options.push(json!({
            "label": label,
            "height": format!("{h}p"),
            "format_id": format!("bestvideo[height<={h}]+bestaudio/best[height<={h}]/best"),
            "type": "video",
            "recommended": recommended,
        }));
    }

    if has_audio {
        options.push(json!({
            "label": "Audio Saja (MP3)",
            "height": "MP3",
            "format_id": "bestaudio/best",
            "type": "audio",
            "recommended": false,
        }));
    }

    json!({
        "success": true,
        "title": clean_title,
        "duration": duration,
        "options": options
    })
}

fn parse_size_to_bytes(s: &str) -> u64 {
    let trimmed = s.trim().trim_start_matches('~');
    let mut num_end = 0usize;
    for (i, ch) in trimmed.char_indices() {
        if ch.is_ascii_digit() || ch == '.' {
            num_end = i + ch.len_utf8();
        } else {
            break;
        }
    }
    let val: f64 = trimmed[..num_end].parse().unwrap_or(0.0);
    let unit = trimmed[num_end..].trim().to_ascii_lowercase();
    let mult = if unit.starts_with("gib") || unit.starts_with("gb") {
        1024.0 * 1024.0 * 1024.0
    } else if unit.starts_with("mib") || unit.starts_with("mb") {
        1024.0 * 1024.0
    } else if unit.starts_with("kib") || unit.starts_with("kb") {
        1024.0
    } else {
        1.0
    };
    (val * mult) as u64
}

fn update_task(id: &str, f: impl FnOnce(&mut DownloadTask)) {
    if let Ok(mut list) = downloads_store().lock() {
        if let Some(t) = list.iter_mut().find(|x| x.id == id) {
            f(t);
        }
    }
}

fn spawn_ytdlp_worker(
    ytdlp: PathBuf,
    id_clone: String,
    url: String,
    format_id: String,
    referer: String,
    proxy: String,
    out_template: PathBuf,
    is_audio: bool,
) {
    std::thread::spawn(move || {
        let mut cmd = build_base_ytdlp(&ytdlp);
        cmd.args([
            "--newline",
            "--continue",
            "--windows-filenames",
            "--no-playlist",
            "--no-warnings",
            "--no-check-certificates",
            "--retries",
            "10",
            "--fragment-retries",
            "20",
            "--file-access-retries",
            "10",
            "--concurrent-fragments",
            "4",
            "--hls-use-mpegts",
        ]);
        cmd.args(["--user-agent", DEFAULT_UA]);
        if !referer.trim().is_empty() {
            cmd.args(["--referer", referer.trim()]);
        }
        if !proxy.trim().is_empty() {
            cmd.args(["--proxy", proxy.trim()]);
        }
        if is_audio {
            cmd.args(["-x", "--audio-format", "mp3"]);
        } else {
            if !format_id.trim().is_empty() && format_id != "direct" && format_id != "bridge" {
                cmd.args(["-f", format_id.trim()]);
            }
            cmd.args(["--merge-output-format", "mp4"]);
        }
        cmd.arg("-o").arg(&out_template);
        cmd.arg(&url);
        cmd.stdout(Stdio::piped());
        cmd.stderr(Stdio::piped());

        let mut child = match cmd.spawn() {
            Ok(c) => c,
            Err(e) => {
                update_task(&id_clone, |t| {
                    t.status = "error".to_string();
                    t.error_message = format!("Gagal menjalankan yt-dlp: {e}");
                });
                return;
            }
        };

        let pid = child.id();
        update_task(&id_clone, |t| t.child_pid = Some(pid));

        let stderr_handle = child.stderr.take().map(|err| {
            std::thread::spawn(move || {
                let mut buf = String::new();
                let mut reader = BufReader::new(err);
                let mut line = String::new();
                while reader.read_line(&mut line).unwrap_or(0) > 0 {
                    buf.push_str(&line);
                    line.clear();
                }
                buf
            })
        });

        if let Some(stdout) = child.stdout.take() {
            let reader = BufReader::new(stdout);
            for line in reader.lines().map_while(Result::ok) {
                let l = line.trim();
                if l.starts_with("[Merger]") || l.starts_with("[ExtractAudio]") {
                    update_task(&id_clone, |t| {
                        t.status = "merging".to_string();
                        t.progress = 99.0;
                    });
                } else if l.starts_with("[download]") && l.contains('%') {
                    let parts: Vec<&str> = l.split_whitespace().collect();
                    let pct = parts
                        .iter()
                        .find(|p| p.ends_with('%'))
                        .and_then(|p| p.trim_end_matches('%').parse::<f64>().ok());
                    let total_sz = parts
                        .iter()
                        .position(|&p| p == "of")
                        .and_then(|i| parts.get(i + 1))
                        .map(|s| parse_size_to_bytes(s));
                    let spd = parts
                        .iter()
                        .position(|&p| p == "at")
                        .and_then(|i| parts.get(i + 1))
                        .map(|s| (*s).to_string());
                    let eta_val = parts
                        .iter()
                        .position(|&p| p == "ETA")
                        .and_then(|i| parts.get(i + 1))
                        .map(|s| (*s).to_string());
                    update_task(&id_clone, |t| {
                        if t.status == "paused" || t.status == "cancelled" {
                            return;
                        }
                        if let Some(p) = pct {
                            t.progress = p.clamp(0.0, 100.0);
                        }
                        if let Some(tb) = total_sz {
                            if tb > 0 {
                                t.total_bytes = tb;
                                t.downloaded_bytes = ((tb as f64) * (t.progress / 100.0)) as u64;
                            }
                        }
                        if let Some(s) = spd {
                            if s != "Unknown" {
                                t.speed = s;
                            }
                        }
                        if let Some(e) = eta_val {
                            if e != "Unknown" {
                                t.eta = e;
                            }
                        }
                    });
                } else if let Some(dest) = l.strip_prefix("[Merger] Merging formats into ") {
                    let clean_dest = dest.trim().trim_matches('"');
                    if !clean_dest.is_empty() {
                        update_task(&id_clone, |t| {
                            t.file_path = clean_dest.to_string();
                            if let Some(name) = Path::new(clean_dest).file_name().and_then(|n| n.to_str()) {
                                t.filename = name.to_string();
                            }
                        });
                    }
                } else if let Some(dest) = l.strip_prefix("[download] Destination: ") {
                    let clean_dest = dest.trim();
                    let lower_dest = clean_dest.to_ascii_lowercase();
                    let is_intermediate = lower_dest.contains(".faudio")
                        || lower_dest.contains(".fhls")
                        || lower_dest.rsplit('.').nth(1).map(|seg| {
                            seg.starts_with('f') && seg.len() >= 2 && seg[1..].chars().all(|c| c.is_ascii_digit())
                        }).unwrap_or(false);
                    if !clean_dest.is_empty() && !is_intermediate {
                        update_task(&id_clone, |t| {
                            t.file_path = clean_dest.to_string();
                            if let Some(name) = Path::new(clean_dest).file_name().and_then(|n| n.to_str()) {
                                t.filename = name.to_string();
                            }
                        });
                    }
                }
            }
        }

        let status = child.wait();
        let stderr_text = stderr_handle
            .and_then(|h| h.join().ok())
            .unwrap_or_default();

        update_task(&id_clone, |t| {
            t.child_pid = None;
            if t.status == "cancelled" || t.status == "paused" {
                return;
            }
            if matches!(status, Ok(s) if s.success()) {
                t.status = "completed".to_string();
                t.progress = 100.0;
                t.speed.clear();
                t.eta = "00:00".to_string();
                if let Ok(meta) = fs::metadata(&t.file_path) {
                    t.total_bytes = meta.len();
                    t.downloaded_bytes = meta.len();
                }
            } else {
                t.status = "error".to_string();
                t.speed.clear();
                t.error_message = clean_ytdlp_error(&stderr_text);
            }
        });
        if let Ok(list) = downloads_store().lock() {
            persist_downloads_locked(&list);
        }
    });
}

/// Starts a standalone background download via `yt-dlp.exe` and returns `{ success, download_id, filename }`.
pub fn start_download(
    url: String,
    format_id: String,
    title: String,
    referer: String,
    proxy: String,
) -> Value {
    let Some(ytdlp) = find_binary("yt-dlp") else {
        return json!({
            "success": false,
            "error": "yt-dlp.exe tidak ditemukan di folder bin atau PATH."
        });
    };

    let dl_id = Uuid::new_v4().to_string();
    let clean_title = sanitize_filename(if title.trim().is_empty() {
        "Web Video"
    } else {
        &title
    });
    let is_audio = format_id.to_ascii_lowercase().starts_with("bestaudio");
    let ext = if is_audio { "mp3" } else { "mp4" };
    let out_dir = output_dir();
    let has_collision = fs::read_dir(&out_dir)
        .ok()
        .map(|rd| {
            rd.filter_map(|e| e.ok()).any(|e| {
                e.file_name()
                    .to_str()
                    .map(|n| n.starts_with(&clean_title))
                    .unwrap_or(false)
            })
        })
        .unwrap_or(false);
    let unique_base = if has_collision {
        format!("{clean_title}_{}", &dl_id[..6])
    } else {
        clean_title.clone()
    };
    let final_filename = format!("{unique_base}.{ext}");
    let final_path = out_dir.join(&final_filename);
    let out_template = out_dir.join(format!("{unique_base}.%(ext)s"));

    let task = DownloadTask {
        id: dl_id.clone(),
        download_id: dl_id.clone(),
        title: clean_title.clone(),
        filename: final_filename.clone(),
        file_path: final_path.to_string_lossy().to_string(),
        url: url.clone(),
        quality: format_id.clone(),
        status: "downloading".to_string(),
        progress: 0.0,
        speed: String::new(),
        eta: String::new(),
        total_bytes: 0,
        downloaded_bytes: 0,
        error_message: String::new(),
        created_at: Utc::now().to_rfc3339(),
        child_pid: None,
        referer: referer.clone(),
        proxy: proxy.clone(),
        out_template: out_template.clone(),
        is_audio,
    };

    if let Ok(mut list) = downloads_store().lock() {
        if list.len() >= 100 {
            list.remove(0);
        }
        list.push(task);
        persist_downloads_locked(&list);
    }

    spawn_ytdlp_worker(
        ytdlp,
        dl_id.clone(),
        url,
        format_id,
        referer,
        proxy,
        out_template,
        is_audio,
    );

    json!({
        "success": true,
        "download_id": dl_id,
        "filename": final_filename,
        "file_path": final_path.to_string_lossy().to_string(),
    })
}

pub fn pause_download(download_id: &str) -> Value {
    let mut pid_to_kill = None;
    if let Ok(mut list) = downloads_store().lock() {
        if let Some(t) = list.iter_mut().find(|x| x.id == download_id) {
            if t.status == "downloading" || t.status == "merging" {
                t.status = "paused".to_string();
                t.speed.clear();
                t.eta.clear();
                pid_to_kill = t.child_pid.take();
            }
        }
        persist_downloads_locked(&list);
    }
    if let Some(pid) = pid_to_kill {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    json!({ "success": true })
}

pub fn resume_download(download_id: &str) -> Value {
    let Some(ytdlp) = find_binary("yt-dlp") else {
        return json!({ "success": false, "error": "yt-dlp.exe tidak ditemukan" });
    };
    let params = downloads_store().lock().ok().and_then(|mut list| {
        let t = list.iter_mut().find(|x| x.id == download_id)?;
        if t.status == "downloading" || t.status == "merging" || t.status == "completed" {
            return None;
        }
        t.status = "downloading".to_string();
        t.error_message.clear();
        Some((
            t.id.clone(),
            t.url.clone(),
            t.quality.clone(),
            t.referer.clone(),
            t.proxy.clone(),
            t.out_template.clone(),
            t.is_audio,
        ))
    });
    if let Some((id, url, quality, referer, proxy, out_template, is_audio)) = params {
        spawn_ytdlp_worker(ytdlp, id, url, quality, referer, proxy, out_template, is_audio);
        json!({ "success": true })
    } else {
        json!({ "success": false })
    }
}

pub fn delete_download(download_id: &str) -> Value {
    let mut pid_to_kill = None;
    if let Ok(mut list) = downloads_store().lock() {
        if let Some(pos) = list.iter().position(|x| x.id == download_id) {
            pid_to_kill = list[pos].child_pid.take();
            list.remove(pos);
            persist_downloads_locked(&list);
        }
    }
    if let Some(pid) = pid_to_kill {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    json!({ "success": true })
}

pub fn clear_finished_downloads() -> Value {
    if let Ok(mut list) = downloads_store().lock() {
        list.retain(|t| t.status == "downloading" || t.status == "merging" || t.status == "paused");
        persist_downloads_locked(&list);
    }
    json!({ "success": true })
}

pub fn open_downloads_dir() -> Value {
    let dir = output_dir();
    let _ = Command::new("explorer").arg(dir).spawn();
    json!({ "success": true })
}

pub fn get_download_status(download_id: &str) -> Value {
    if let Ok(list) = downloads_store().lock() {
        if let Some(item) = list.iter().find(|x| x.id == download_id) {
            return json!({ "success": true, "item": item });
        }
    }
    json!({ "success": false })
}

pub fn list_downloads() -> Value {
    let items: Vec<DownloadTask> = downloads_store()
        .lock()
        .map(|l| l.iter().rev().cloned().collect())
        .unwrap_or_default();
    json!({ "success": true, "downloads": items })
}

pub fn active_download_count() -> usize {
    downloads_store()
        .lock()
        .map(|l| {
            l.iter()
                .filter(|t| t.status == "downloading" || t.status == "merging")
                .count()
        })
        .unwrap_or(0)
}

pub fn stop_download(download_id: &str) -> Value {
    let mut pid_to_kill = None;
    let mut path_to_del = None;
    if let Ok(mut list) = downloads_store().lock() {
        if let Some(t) = list.iter_mut().find(|x| x.id == download_id) {
            t.status = "cancelled".to_string();
            pid_to_kill = t.child_pid.take();
            path_to_del = Some(t.file_path.clone());
        }
    }
    if let Some(pid) = pid_to_kill {
        let _ = Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
    }
    if let Some(p) = path_to_del {
        let part = format!("{p}.part");
        let _ = fs::remove_file(&part);
    }
    json!({ "success": true })
}

pub fn open_file(download_id: &str) -> Value {
    let path = downloads_store()
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|x| x.id == download_id).map(|x| x.file_path.clone()));
    if let Some(p) = path {
        if Path::new(&p).exists() {
            let _ = Command::new("cmd")
                .args(["/C", "start", "", &p])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn();
            return json!({ "success": true });
        }
    }
    json!({ "success": false })
}

pub fn open_folder(download_id: &str) -> Value {
    let path = downloads_store()
        .lock()
        .ok()
        .and_then(|l| l.iter().find(|x| x.id == download_id).map(|x| x.file_path.clone()));
    if let Some(p) = path {
        if Path::new(&p).exists() {
            let _ = Command::new("explorer")
                .arg(format!("/select,{p}"))
                .spawn();
            return json!({ "success": true });
        }
    }
    let dir = output_dir();
    let _ = Command::new("explorer").arg(dir).spawn();
    json!({ "success": true })
}

pub fn bridge_stream_init(url: &str, filename: &str) -> Value {
    let dl_id = Uuid::new_v4().to_string();
    let clean = sanitize_filename(filename.strip_suffix(".webm").unwrap_or(filename));
    let final_name = format!("{clean}.webm");
    let path = output_dir().join(&final_name);
    let file = match OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&path)
    {
        Ok(f) => f,
        Err(e) => return json!({ "success": false, "error": e.to_string() }),
    };

    if let Ok(mut map) = streams_store().lock() {
        map.insert(
            dl_id.clone(),
            StreamSession {
                file_path: path.clone(),
                file,
                bytes_written: 0,
            },
        );
    }
    if let Ok(mut list) = downloads_store().lock() {
        list.push(DownloadTask {
            id: dl_id.clone(),
            download_id: dl_id.clone(),
            title: clean,
            filename: final_name,
            file_path: path.to_string_lossy().to_string(),
            url: url.to_string(),
            quality: "MSE".to_string(),
            status: "downloading".to_string(),
            progress: 0.0,
            speed: String::new(),
            eta: String::new(),
            total_bytes: 0,
            downloaded_bytes: 0,
            error_message: String::new(),
            created_at: Utc::now().to_rfc3339(),
            child_pid: None,
            referer: String::new(),
            proxy: String::new(),
            out_template: path.clone(),
            is_audio: false,
        });
    }
    json!({ "success": true, "download_id": dl_id })
}

pub fn bridge_stream_chunk(download_id: &str, bytes: &[u8]) -> Value {
    let mut written = 0u64;
    if let Ok(mut map) = streams_store().lock() {
        if let Some(sess) = map.get_mut(download_id) {
            if sess.file.write_all(bytes).is_ok() {
                sess.bytes_written += bytes.len() as u64;
                written = sess.bytes_written;
            } else {
                return json!({ "success": false });
            }
        } else {
            return json!({ "success": false });
        }
    }
    update_task(download_id, |t| {
        t.downloaded_bytes = written;
        t.total_bytes = written;
    });
    json!({ "success": true })
}

pub fn bridge_stream_complete(download_id: &str) -> Value {
    let mut final_bytes = 0u64;
    if let Ok(mut map) = streams_store().lock() {
        if let Some(mut sess) = map.remove(download_id) {
            let _ = sess.file.flush();
            final_bytes = fs::metadata(&sess.file_path)
                .map(|m| m.len())
                .unwrap_or(sess.bytes_written);
        }
    }
    update_task(download_id, |t| {
        t.status = "completed".to_string();
        t.progress = 100.0;
        t.total_bytes = final_bytes;
        t.downloaded_bytes = final_bytes;
    });
    json!({ "success": true })
}
