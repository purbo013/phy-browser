/// Generates the lightweight initialization script injected into every tab WebView.
/// Handles:
/// - Live title / URL / favicon reporting (including SPA navigations)
/// - Login form credential detection for Chrome-style "Save Password?" prompts
/// - Global browser keyboard shortcuts forwarding
/// - Optional lightweight cosmetic ad-blocking
pub fn tab_init_script(tab_id: &str, adblock_enabled: bool) -> String {
    let tab_id_json = serde_json::to_string(tab_id).unwrap_or_else(|_| "\"\"".to_string());
    let adblock_flag = if adblock_enabled { "true" } else { "false" };

    format!(
        r#"(function() {{
  if (window.__PHY_TAB_INIT__) return;
  window.__PHY_TAB_INIT__ = true;
  const TAB_ID = {tab_id_json};
  const ADBLOCK = {adblock_flag};

  function post(payload) {{
    try {{
      if (window.ipc && typeof window.ipc.postMessage === 'function') {{
        window.ipc.postMessage(JSON.stringify(Object.assign({{ tab_id: TAB_ID }}, payload)));
      }}
    }} catch (_) {{}}
  }}

  function getFavicon() {{
    try {{
      const icons = document.querySelectorAll('link[rel*="icon"]');
      for (const el of icons) {{
        if (el.href) return el.href;
      }}
      if (location.origin && location.origin !== 'null') {{
        return location.origin + '/favicon.ico';
      }}
    }} catch (_) {{}}
    return '';
  }}

  let lastTitle = '';
  let lastUrl = '';
  function reportMeta(force) {{
    const title = document.title || location.hostname || 'Tab';
    const url = location.href || '';
    if (!force && title === lastTitle && url === lastUrl) return;
    lastTitle = title;
    lastUrl = url;
    post({{ type: 'meta', title, url, favicon: getFavicon() }});
  }}

  // Watch title & SPA route changes
  const origPush = history.pushState;
  history.pushState = function() {{
    const r = origPush.apply(this, arguments);
    setTimeout(() => reportMeta(false), 60);
    return r;
  }};
  const origReplace = history.replaceState;
  history.replaceState = function() {{
    const r = origReplace.apply(this, arguments);
    setTimeout(() => reportMeta(false), 60);
    return r;
  }};
  window.addEventListener('popstate', () => setTimeout(() => reportMeta(false), 60));
  window.addEventListener('hashchange', () => setTimeout(() => reportMeta(false), 60));
  window.addEventListener('DOMContentLoaded', () => {{
    reportMeta(true);
    const titleEl = document.querySelector('title');
    if (titleEl) {{
      new MutationObserver(() => reportMeta(false)).observe(titleEl, {{ childList: true, characterData: true, subtree: true }});
    }}
    if (ADBLOCK) applyAdblock();
    applyModernScrollbar();
  }});
  window.addEventListener('load', () => reportMeta(true));
  setInterval(() => reportMeta(false), 1800);

  // ---- Password Capture (Chrome-style Save Password detection) ----
  let lastCapturedKey = '';
  function extractCredentials(root) {{
    const scope = root && root.querySelectorAll ? root : document;
    const pwInputs = Array.from(scope.querySelectorAll('input[type="password"]')).filter(i => i.value && i.value.length >= 2);
    if (!pwInputs.length) return null;
    const pw = pwInputs[0].value;
    let user = '';
    const candidates = Array.from(scope.querySelectorAll(
      'input[type="email"], input[type="text"], input[type="tel"], input[autocomplete="username"], input[name*="user" i], input[name*="mail" i], input[name*="login" i]'
    )).filter(i => i.value && i.value.trim().length > 0 && i !== pwInputs[0]);
    if (candidates.length) {{
      user = candidates[0].value.trim();
    }} else {{
      // Fallback: check whole document
      const allUsers = Array.from(document.querySelectorAll('input[type="email"], input[autocomplete="username"], input[name*="mail" i], input[name*="user" i]'))
        .filter(i => i.value && i.value.trim().length > 0);
      if (allUsers.length) user = allUsers[0].value.trim();
    }}
    return {{ username: user || '(akun)', password: pw }};
  }}

  function maybeCapture(root) {{
    try {{
      const creds = extractCredentials(root);
      if (!creds) return;
      const key = location.hostname + '|' + creds.username + '|' + creds.password;
      if (key === lastCapturedKey) return;
      lastCapturedKey = key;
      post({{
        type: 'password_capture',
        domain: location.hostname || location.host || '',
        url: location.href || '',
        username: creds.username,
        password: creds.password
      }});
    }} catch (_) {{}}
  }}

  document.addEventListener('submit', (e) => {{
    maybeCapture(e.target);
  }}, true);

  document.addEventListener('click', (e) => {{
    const btn = e.target && e.target.closest ? e.target.closest('button, input[type="submit"], [role="button"]') : null;
    if (btn) {{
      const form = btn.closest ? btn.closest('form') : null;
      maybeCapture(form || document);
    }}
  }}, true);

  document.addEventListener('keydown', (e) => {{
    if (e.key === 'Enter' && e.target && e.target.tagName === 'INPUT') {{
      const form = e.target.closest ? e.target.closest('form') : null;
      maybeCapture(form || document);
    }}
    // Forward browser shortcuts to PhyBrowser shell
    if (e.ctrlKey && !e.altKey) {{
      const k = e.key.toLowerCase();
      if (k === 't' && !e.shiftKey) {{ e.preventDefault(); post({{ type: 'shortcut', action: 'new_tab' }}); }}
      else if (k === 't' && e.shiftKey) {{ e.preventDefault(); post({{ type: 'shortcut', action: 'new_isolated_tab' }}); }}
      else if (k === 'w') {{ e.preventDefault(); post({{ type: 'shortcut', action: 'close_tab' }}); }}
      else if (k === 'l') {{ e.preventDefault(); post({{ type: 'shortcut', action: 'focus_url' }}); }}
      else if (k === 'k') {{ e.preventDefault(); post({{ type: 'shortcut', action: 'command_palette' }}); }}
      else if (k === 'b' && !e.shiftKey) {{ e.preventDefault(); post({{ type: 'shortcut', action: 'toggle_sidebar' }}); }}
      else if (k === 'b' && e.shiftKey) {{ e.preventDefault(); post({{ type: 'shortcut', action: 'toggle_bmbar' }}); }}
    }}
  }}, true);

  // ---- Lightweight Cosmetic Ad-Blocker ----
  function applyAdblock() {{
    try {{
      if (document.getElementById('__phy_adblock_css')) return;
      const style = document.createElement('style');
      style.id = '__phy_adblock_css';
      style.textContent = `
        ins.adsbygoogle,
        iframe[src*="doubleclick.net"],
        iframe[src*="googlesyndication.com"],
        iframe[src*="adnxs.com"],
        div[id^="google_ads_iframe"],
        div[data-ad-slot],
        .ad-banner, .ad-container, .sponsored-ad {{
          display: none !important;
          visibility: hidden !important;
          height: 0 !important;
          min-height: 0 !important;
        }}
      `;
      (document.head || document.documentElement).appendChild(style);
    }} catch (_) {{}}
  }}

  // ---- Sleek Modern Scrollbar for Web Pages ----
  function applyModernScrollbar() {{
    try {{
      if (document.getElementById('__phy_scrollbar_css')) return;
      const style = document.createElement('style');
      style.id = '__phy_scrollbar_css';
      style.textContent = `
        ::-webkit-scrollbar {{
          width: 8px;
          height: 8px;
        }}
        ::-webkit-scrollbar-track {{
          background: transparent;
        }}
        ::-webkit-scrollbar-thumb {{
          background: rgba(130, 140, 160, 0.35);
          border-radius: 99px;
          border: 2px solid transparent;
          background-clip: content-box;
        }}
        ::-webkit-scrollbar-thumb:hover {{
          background: rgba(130, 140, 160, 0.65);
          border: 1px solid transparent;
          background-clip: content-box;
        }}
        ::-webkit-scrollbar-corner {{
          background: transparent;
        }}
        ::-webkit-scrollbar-button {{
          display: none;
          width: 0;
          height: 0;
        }}
      `;
      (document.head || document.documentElement).appendChild(style);
    }} catch (_) {{}}
  }}
}})();"#
    )
}

/// Builds a React/Vue/Angular-compatible autofill script to securely populate
/// login credentials in the active tab WebView.
pub fn build_autofill_script(username: &str, password: &str) -> String {
    let user_json = serde_json::to_string(username).unwrap_or_else(|_| "\"\"".to_string());
    let pass_json = serde_json::to_string(password).unwrap_or_else(|_| "\"\"".to_string());

    format!(
        r#"(function() {{
  const USERNAME = {user_json};
  const PASSWORD = {pass_json};

  function setNativeValue(el, val) {{
    if (!el) return;
    el.focus();
    const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')?.set;
    if (setter) setter.call(el, val);
    else el.value = val;
    el.dispatchEvent(new Event('input', {{ bubbles: true }}));
    el.dispatchEvent(new Event('change', {{ bubbles: true }}));
  }}

  const pw = document.querySelector('input[type="password"]');
  const user = document.querySelector(
    'input[type="email"], input[autocomplete="username"], input[name*="mail" i], input[name*="user" i], input[name*="login" i], input[type="text"]'
  );

  if (user && USERNAME && USERNAME !== '(akun)') setNativeValue(user, USERNAME);
  if (pw && PASSWORD) setNativeValue(pw, PASSWORD);
}})();"#
    )
}
