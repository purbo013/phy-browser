use std::fs;
use std::path::{Path, PathBuf};

use chrono::Utc;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::InstalledExtension;

#[derive(Debug, Deserialize)]
struct ManifestJson {
    #[serde(default)]
    name: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    content_scripts: Vec<ManifestContentScript>,
    #[serde(default)]
    action: Option<ManifestAction>,
    #[serde(default)]
    browser_action: Option<ManifestAction>,
}

#[derive(Debug, Deserialize)]
struct ManifestAction {
    #[serde(default)]
    default_popup: String,
}

#[derive(Debug, Deserialize)]
struct ManifestContentScript {
    #[serde(default)]
    matches: Vec<String>,
    #[serde(default)]
    js: Vec<String>,
    #[serde(default)]
    css: Vec<String>,
    #[serde(default)]
    run_at: String,
}

#[derive(Debug, Serialize)]
struct InjectedRuleMeta<'a> {
    id: &'a str,
    name: &'a str,
    matches: Vec<String>,
    css: String,
    run_at: String,
}

pub fn load_extensions(base_dir: &Path) -> Vec<InstalledExtension> {
    let path = base_dir.join("extensions.json");
    let mut exts: Vec<InstalledExtension> = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default();

    // Standalone PhyBrowser now has its own native video grabber & downloader built-in;
    // remove any previously auto-registered external PhyDM extension to avoid duplicate pills.
    let before = exts.len();
    exts.retain(|e| {
        !(e.name.to_ascii_lowercase().contains("phy download")
            || e.folder_path.to_ascii_lowercase().contains("phydownloadmanager"))
    });
    if exts.len() != before {
        save_extensions(base_dir, &exts);
    }
    exts
}

pub fn save_extensions(base_dir: &Path, exts: &[InstalledExtension]) {
    let path = base_dir.join("extensions.json");
    if let Ok(json) = serde_json::to_string_pretty(exts) {
        let tmp = path.with_extension("tmp");
        if fs::write(&tmp, &json).is_ok() {
            if fs::rename(&tmp, &path).is_err() {
                let _ = fs::write(&path, &json);
                let _ = fs::remove_file(&tmp);
            }
        }
    }
}

pub fn load_unpacked_from_folder(folder: &Path) -> Result<InstalledExtension, String> {
    let manifest_path = folder.join("manifest.json");
    if !manifest_path.exists() {
        return Err("Folder tidak memiliki file manifest.json".to_string());
    }
    let raw = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("Gagal membaca manifest.json: {e}"))?;
    let m: ManifestJson =
        serde_json::from_str(&raw).map_err(|e| format!("Format manifest.json tidak valid: {e}"))?;

    let name = if m.name.trim().is_empty() {
        folder
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("Custom Extension")
            .to_string()
    } else {
        m.name.trim().to_string()
    };

    let popup_rel = m
        .action
        .as_ref()
        .map(|a| a.default_popup.clone())
        .or_else(|| m.browser_action.as_ref().map(|a| a.default_popup.clone()))
        .unwrap_or_default();

    let popup_path = if !popup_rel.trim().is_empty() {
        let p = folder.join(popup_rel.trim());
        if p.exists() {
            p.to_string_lossy().to_string()
        } else {
            String::new()
        }
    } else {
        String::new()
    };

    let mut script_count = 0usize;
    for cs in &m.content_scripts {
        script_count += cs.js.len() + cs.css.len();
    }

    Ok(InstalledExtension {
        id: Uuid::new_v4().to_string(),
        kind: "unpacked".to_string(),
        name,
        version: if m.version.trim().is_empty() {
            "1.0".to_string()
        } else {
            m.version.trim().to_string()
        },
        description: m.description.trim().to_string(),
        folder_path: folder.to_string_lossy().to_string(),
        popup_path,
        matches: "*://*/*".to_string(),
        custom_js: String::new(),
        custom_css: String::new(),
        script_count,
        enabled: true,
        created_at: Utc::now().to_rfc3339(),
    })
}

/// Builds a JS initialization snippet that applies all enabled extensions & userscripts
/// matching the tab's URL, complete with a lightweight `chrome.storage.local` shim.
pub fn build_extensions_init_script(exts: &[InstalledExtension]) -> String {
    let mut rules_js_entries: Vec<String> = Vec::new();

    let push_rule = |entries: &mut Vec<String>,
                     id: &str,
                     name: &str,
                     matches: Vec<String>,
                     css: String,
                     js: String,
                     run_at: String| {
        let meta = InjectedRuleMeta {
            id,
            name,
            matches,
            css,
            run_at,
        };
        if let Ok(meta_json) = serde_json::to_string(&meta) {
            let fn_src = if js.trim().is_empty() {
                "null".to_string()
            } else {
                // Embed directly as a closure inside the WebView2 init script so page CSP
                // without 'unsafe-eval' never blocks extension execution via new Function().
                format!("function() {{\n{js}\n}}")
            };
            entries.push(format!("Object.assign({meta_json}, {{ fn: {fn_src} }})"));
        }
    };

    for ext in exts {
        if !ext.enabled {
            continue;
        }
        if ext.kind == "userscript" {
            let matches: Vec<String> = ext
                .matches
                .split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect();
            push_rule(
                &mut rules_js_entries,
                &ext.id,
                &ext.name,
                if matches.is_empty() {
                    vec!["*://*/*".to_string()]
                } else {
                    matches
                },
                ext.custom_css.clone(),
                ext.custom_js.clone(),
                "document_idle".to_string(),
            );
        } else if ext.kind == "unpacked" && !ext.folder_path.is_empty() {
            let folder = Path::new(&ext.folder_path);
            let manifest_path = folder.join("manifest.json");
            if let Ok(raw) = fs::read_to_string(&manifest_path) {
                if let Ok(m) = serde_json::from_str::<ManifestJson>(&raw) {
                    for cs in m.content_scripts {
                        let mut css_buf = String::new();
                        for css_rel in &cs.css {
                            if let Ok(c) = fs::read_to_string(folder.join(css_rel)) {
                                css_buf.push_str(&c);
                                css_buf.push('\n');
                            }
                        }
                        let mut js_buf = String::new();
                        for js_rel in &cs.js {
                            if let Ok(j) = fs::read_to_string(folder.join(js_rel)) {
                                js_buf.push_str(&j);
                                js_buf.push_str("\n;\n");
                            }
                        }
                        push_rule(
                            &mut rules_js_entries,
                            &ext.id,
                            &ext.name,
                            if cs.matches.is_empty() {
                                vec!["*://*/*".to_string()]
                            } else {
                                cs.matches
                            },
                            css_buf,
                            js_buf,
                            if cs.run_at.is_empty() {
                                "document_idle".to_string()
                            } else {
                                cs.run_at
                            },
                        );
                    }
                }
            }
        }
    }

    if rules_js_entries.is_empty() {
        return String::new();
    }

    let rules_array = format!("[{}]", rules_js_entries.join(","));

    format!(
        r#"(function() {{
  if (window.__PHY_EXT_INIT__) return;
  window.__PHY_EXT_INIT__ = true;
  const RULES = {rules_array};

  // Lightweight chrome.* shim for self-made content scripts
  if (!window.chrome) window.chrome = {{}};
  if (!window.chrome.runtime) {{
    window.chrome.runtime = {{
      id: 'phybrowser-ext',
      getURL: (p) => p,
      sendMessage: () => Promise.resolve({{}}),
      onMessage: {{ addListener: () => {{}} }},
    }};
  }}
  if (!window.chrome.storage) {{
    window.chrome.storage = {{
      local: {{
        get: (keys, cb) => {{
          const out = {{}};
          try {{
            const list = Array.isArray(keys) ? keys : (typeof keys === 'string' ? [keys] : Object.keys(keys || {{}}));
            for (const k of list) {{
              const raw = localStorage.getItem('__phy_ext_' + k);
              if (raw !== null) out[k] = JSON.parse(raw);
              else if (keys && typeof keys === 'object' && !Array.isArray(keys) && k in keys) out[k] = keys[k];
            }}
          }} catch (_) {{}}
          if (typeof cb === 'function') cb(out);
          return Promise.resolve(out);
        }},
        set: (obj, cb) => {{
          try {{
            for (const [k, v] of Object.entries(obj || {{}})) {{
              localStorage.setItem('__phy_ext_' + k, JSON.stringify(v));
            }}
          }} catch (_) {{}}
          if (typeof cb === 'function') cb();
          return Promise.resolve();
        }},
      }},
    }};
  }}

  function matchPattern(pattern, url) {{
    if (!pattern || pattern === '<all_urls>' || pattern === '*://*/*') return true;
    try {{
      const esc = pattern
        .replace(/[.+?^${{}}()|[\]\\]/g, '\\$&')
        .replace(/\*/g, '.*');
      return new RegExp('^' + esc + '$', 'i').test(url);
    }} catch (_) {{
      return false;
    }}
  }}

  function runRules(phase) {{
    const href = location.href || '';
    if (!href || href.startsWith('about:')) return;
    for (const r of RULES) {{
      const wantStart = r.run_at === 'document_start';
      if ((phase === 'start') !== wantStart) continue;
      if (!r.matches.some((m) => matchPattern(m, href))) continue;
      try {{
        if (r.css && r.css.trim()) {{
          const st = document.createElement('style');
          st.setAttribute('data-phy-ext', r.id);
          st.textContent = r.css;
          (document.head || document.documentElement).appendChild(st);
        }}
        if (typeof r.fn === 'function') {{
          r.fn();
        }}
      }} catch (err) {{
        console.warn('[PhyBrowser Ext]', r.name, err);
      }}
    }}
  }}

  runRules('start');
  if (document.readyState === 'loading') {{
    document.addEventListener('DOMContentLoaded', () => runRules('idle'), {{ once: true }});
  }} else {{
    runRules('idle');
  }}
}})();"#
    )
}

/// Native Windows Folder Picker dialog (`SHBrowseForFolderW`) for selecting an unpacked extension folder.
pub fn pick_folder_dialog(hwnd_raw: isize) -> Option<PathBuf> {
    use windows::core::{w, PWSTR};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::Shell::{
        BROWSEINFOW, BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, SHBrowseForFolderW,
        SHGetPathFromIDListW,
    };

    let mut display_buf = vec![0u16; 260];
    let mut bi = BROWSEINFOW::default();
    bi.hwndOwner = HWND(hwnd_raw as *mut core::ffi::c_void);
    bi.pszDisplayName = PWSTR(display_buf.as_mut_ptr());
    bi.lpszTitle = w!("Pilih Folder Extension (yang berisi manifest.json)");
    bi.ulFlags = BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE;

    unsafe {
        let pidl = SHBrowseForFolderW(&bi);
        if pidl.is_null() {
            return None;
        }
        let mut path_buf = [0u16; 260];
        let ok = SHGetPathFromIDListW(pidl, &mut path_buf).as_bool();
        if ok {
            let end = path_buf
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(path_buf.len());
            let s = String::from_utf16_lossy(&path_buf[..end]);
            if !s.is_empty() {
                return Some(PathBuf::from(s));
            }
        }
    }
    None
}
