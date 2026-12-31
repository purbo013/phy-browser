/// Generates the lightweight initialization script injected into every tab WebView.
/// Handles:
/// - Live title / URL / favicon reporting (including SPA navigations)
/// - Login form credential detection for Chrome-style "Save Password?" prompts
/// - Global browser keyboard shortcuts forwarding
/// - Optional lightweight cosmetic ad-blocking
pub fn tab_init_script(
    tab_id: &str,
    adblock_enabled: bool,
    adblock_level: u8,
    region: &str,
    floating_video_grab: bool,
) -> String {
    let tab_id_json = serde_json::to_string(tab_id).unwrap_or_else(|_| "\"\"".to_string());
    let adblock_flag = if adblock_enabled { "true" } else { "false" };
    let adblock_lvl = adblock_level.clamp(1, 3);
    let region_json = serde_json::to_string(region).unwrap_or_else(|_| "\"auto\"".to_string());
    let grab_flag = if floating_video_grab { "true" } else { "false" };

    format!(
        r#"(function() {{
  if (window.__PHY_TAB_INIT__) return;
  window.__PHY_TAB_INIT__ = true;
  const TAB_ID = {tab_id_json};
  let ADBLOCK = {adblock_flag};
  let ADBLOCK_LEVEL = {adblock_lvl};
  let FLOATING_VIDEO_GRAB = {grab_flag};
  const INITIAL_REGION = {region_json};

  const REGION_PRESETS = {{
    JP: {{ lat: 35.6762, lng: 139.6503, tz: 'Asia/Tokyo', offset: -540, lang: 'ja-JP', langs: ['ja-JP', 'ja', 'en-US', 'en'] }},
    ID: {{ lat: -6.2088, lng: 106.8456, tz: 'Asia/Jakarta', offset: -420, lang: 'id-ID', langs: ['id-ID', 'id', 'en-US', 'en'] }},
    SG: {{ lat: 1.3521, lng: 103.8198, tz: 'Asia/Singapore', offset: -480, lang: 'en-SG', langs: ['en-SG', 'en-US', 'en'] }},
    US: {{ lat: 40.7128, lng: -74.0060, tz: 'America/New_York', offset: 300, lang: 'en-US', langs: ['en-US', 'en'] }},
    GB: {{ lat: 51.5074, lng: -0.1278, tz: 'Europe/London', offset: 0, lang: 'en-GB', langs: ['en-GB', 'en'] }},
    DE: {{ lat: 52.5200, lng: 13.4050, tz: 'Europe/Berlin', offset: -60, lang: 'de-DE', langs: ['de-DE', 'de', 'en-US', 'en'] }},
    KR: {{ lat: 37.5665, lng: 126.9780, tz: 'Asia/Seoul', offset: -540, lang: 'ko-KR', langs: ['ko-KR', 'ko', 'en-US', 'en'] }},
    AU: {{ lat: -33.8688, lng: 151.2093, tz: 'Australia/Sydney', offset: -600, lang: 'en-AU', langs: ['en-AU', 'en'] }}
  }};

  const __origGeo = navigator.geolocation ? {{
    getCurrentPosition: navigator.geolocation.getCurrentPosition.bind(navigator.geolocation),
    watchPosition: navigator.geolocation.watchPosition.bind(navigator.geolocation)
  }} : null;
  const __origGetTzOffset = Date.prototype.getTimezoneOffset;
  const __origDateTimeFormat = Intl.DateTimeFormat;
  const __origLangDesc = Object.getOwnPropertyDescriptor(Navigator.prototype, 'language');
  const __origLangsDesc = Object.getOwnPropertyDescriptor(Navigator.prototype, 'languages');

  window.__PHY_APPLY_REGION__ = function(code) {{
    try {{
      const p = REGION_PRESETS[code];
      if (!p) {{
        if (__origGeo && navigator.geolocation) {{
          navigator.geolocation.getCurrentPosition = __origGeo.getCurrentPosition;
          navigator.geolocation.watchPosition = __origGeo.watchPosition;
        }}
        Date.prototype.getTimezoneOffset = __origGetTzOffset;
        Intl.DateTimeFormat = __origDateTimeFormat;
        if (__origLangDesc) Object.defineProperty(Navigator.prototype, 'language', __origLangDesc);
        if (__origLangsDesc) Object.defineProperty(Navigator.prototype, 'languages', __origLangsDesc);
        return;
      }}
      if (navigator.geolocation) {{
        const makePos = () => ({{
          coords: {{
            latitude: p.lat,
            longitude: p.lng,
            accuracy: 25,
            altitude: null,
            altitudeAccuracy: null,
            heading: null,
            speed: null
          }},
          timestamp: Date.now()
        }});
        navigator.geolocation.getCurrentPosition = function(ok) {{
          if (typeof ok === 'function') setTimeout(() => ok(makePos()), 10);
        }};
        navigator.geolocation.watchPosition = function(ok) {{
          if (typeof ok === 'function') setTimeout(() => ok(makePos()), 10);
          return 1;
        }};
      }}
      Date.prototype.getTimezoneOffset = function() {{ return p.offset; }};
      const OrigDTF = __origDateTimeFormat;
      function WrappedDTF(locales, options) {{
        const opts = Object.assign({{}}, options || {{}});
        if (!opts.timeZone) opts.timeZone = p.tz;
        return new OrigDTF(locales || p.lang, opts);
      }}
      WrappedDTF.prototype = OrigDTF.prototype;
      WrappedDTF.supportedLocalesOf = OrigDTF.supportedLocalesOf.bind(OrigDTF);
      Intl.DateTimeFormat = WrappedDTF;
      Object.defineProperty(Navigator.prototype, 'language', {{ get: () => p.lang, configurable: true }});
      Object.defineProperty(Navigator.prototype, 'languages', {{ get: () => p.langs, configurable: true }});
    }} catch (_) {{}}
  }};

  if (INITIAL_REGION && INITIAL_REGION !== 'auto') {{
    window.__PHY_APPLY_REGION__(INITIAL_REGION);
  }}

  function post(payload) {{
    try {{
      if (window.ipc && typeof window.ipc.postMessage === 'function') {{
        window.ipc.postMessage(JSON.stringify(Object.assign({{ tab_id: TAB_ID }}, payload)));
      }}
    }} catch (_) {{}}
  }}

  // ---- Chrome Extension Runtime Shim for Phy Download Manager ----
  const __phyDmCbs = new Map();
  const __phyDmFrameSources = new Map();
  let __phyDmSeq = 0;
  window.__PHY_DM_RESOLVE__ = function(reqId, resp) {{
    const cb = __phyDmCbs.get(reqId);
    if (cb) {{
      __phyDmCbs.delete(reqId);
      try {{ cb(resp); }} catch (_) {{}}
      return;
    }}
    const srcWin = __phyDmFrameSources.get(reqId);
    if (srcWin) {{
      __phyDmFrameSources.delete(reqId);
      try {{ srcWin.postMessage({{ __phy_dm_rpc_resp: true, req_id: reqId, resp }}, '*'); }} catch (_) {{}}
    }}
  }};
  if (window === window.top) {{
    window.addEventListener('message', (e) => {{
      const d = e && e.data;
      if (d && d.__phy_dm_rpc_req && d.req_id) {{
        if (e.source) __phyDmFrameSources.set(d.req_id, e.source);
        post({{ type: 'phy_dm_rpc', req_id: d.req_id, payload: d.payload || {{}} }});
      }}
    }});
  }} else {{
    window.addEventListener('message', (e) => {{
      const d = e && e.data;
      if (d && d.__phy_dm_rpc_resp && d.req_id) {{
        const cb = __phyDmCbs.get(d.req_id);
        if (cb) {{
          __phyDmCbs.delete(d.req_id);
          try {{ cb(d.resp); }} catch (_) {{}}
        }}
      }}
    }});
  }}
  if (typeof window.chrome === 'undefined') window.chrome = {{}};
  if (!window.chrome.runtime) window.chrome.runtime = {{}};
  if (!window.chrome.runtime.id) window.chrome.runtime.id = 'phybrowser-ext';
  if (!window.chrome.runtime.onMessage) window.chrome.runtime.onMessage = {{ addListener: () => {{}} }};
  if (!window.chrome.runtime.getURL) {{
    window.chrome.runtime.getURL = function(p) {{
      if (String(p || '').includes('icon')) {{
        return "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24'><path d='M19.35 10.04A7.49 7.49 0 0 0 12 4C9.11 4 6.6 5.64 5.35 8.04A5.994 5.994 0 0 0 0 14c0 3.31 2.69 6 6 6h13c2.76 0 5-2.24 5-5 0-2.64-2.05-4.78-4.65-4.96z' fill='%23f59e0b'/><circle cx='12' cy='15' r='5' fill='%2316a34a'/><path d='M12 12.2v4.6m-2-1.8 2 2 2-2' stroke='%23ffffff' stroke-width='1.7' stroke-linecap='round' stroke-linejoin='round' fill='none'/></svg>";
      }}
      return '';
    }};
  }}
  if (!window.chrome.runtime.sendMessage) {{
    window.chrome.runtime.sendMessage = function(msg, cb) {{
      const reqId = 'dm_' + (++__phyDmSeq) + '_' + Math.round(Math.random() * 1e6) + '_' + Date.now();
      if (typeof cb === 'function') __phyDmCbs.set(reqId, cb);
      if (window === window.top && window.ipc && typeof window.ipc.postMessage === 'function') {{
        post({{ type: 'phy_dm_rpc', req_id: reqId, payload: msg || {{}} }});
      }} else {{
        try {{
          window.top.postMessage({{ __phy_dm_rpc_req: true, req_id: reqId, payload: msg || {{}} }}, '*');
        }} catch (_) {{}}
      }}
    }};
  }}

  // Lightweight fetch/XHR media stream sniffer (catches .m3u8/.mpd/.mp4 + #EXTM3U responses inside embed iframes like voe.sx)
  (function() {{
    const seen = new Set();
    const sendMedia = (abs, kind) => {{
      try {{
        if (!abs || !abs.startsWith('http') || seen.has(abs)) return;
        seen.add(abs);
        if (window.chrome && window.chrome.runtime && window.chrome.runtime.sendMessage) {{
          window.chrome.runtime.sendMessage({{
            type: 'REGISTER_DOM_MEDIA',
            items: [{{ url: abs, title: document.title || '', referer: location.href, kind: kind || undefined }}]
          }});
        }}
      }} catch (_) {{}}
    }};
    const reportUrl = (raw) => {{
      try {{
        if (!raw || typeof raw !== 'string') return;
        const abs = raw.startsWith('http') ? raw : new URL(raw, location.href).href;
        const low = abs.toLowerCase();
        const clean = low.split('#')[0].split('?')[0];
        if (/\.(ts|m4s|vtt|srt|key|png|jpe?g|webp|gif|svg|js|css)$/.test(clean)) return;
        if (!/(\.m3u8(\/|$)|\.mpd(\/|$)|\.mp4(\/|$)|\.webm(\/|$)|master\.m3u8|playlist\.m3u8|index-v1)/.test(low)) return;
        sendMedia(abs, low.includes('m3u8') || low.includes('index-v1') ? 'HLS' : (low.includes('mpd') ? 'DASH' : 'MP4'));
      }} catch (_) {{}}
    }};
    try {{
      const origFetch = window.fetch;
      if (typeof origFetch === 'function') {{
        window.fetch = function(input) {{
          const reqUrl = typeof input === 'string' ? input : (input && input.url);
          try {{ reportUrl(reqUrl); }} catch (_) {{}}
          const p = origFetch.apply(this, arguments);
          try {{
            p.then((res) => {{
              try {{
                if (!res || !res.headers) return;
                const ct = String(res.headers.get('content-type') || '').toLowerCase();
                const finalUrl = res.url || reqUrl || '';
                if (!finalUrl.startsWith('http')) return;
                if (ct.includes('mpegurl')) {{ sendMedia(finalUrl, 'HLS'); return; }}
                if (ct.includes('dash+xml')) {{ sendMedia(finalUrl, 'DASH'); return; }}
                if (ct.startsWith('video/') && !ct.includes('mp2t')) {{ sendMedia(finalUrl, 'MP4'); return; }}
                const cl = Number(res.headers.get('content-length') || 0);
                const cleanUrl = finalUrl.toLowerCase().split('#')[0].split('?')[0];
                if ((cl === 0 || cl < 524288) && !/\.(js|css|png|jpe?g|webp|gif|svg|ico|woff2?|ts|m4s|vtt|srt|html?)$/.test(cleanUrl)) {{
                  res.clone().text().then((txt) => {{
                    if (txt && txt.slice(0, 64).trim().startsWith('#EXTM3U')) {{
                      const isMaster = txt.includes('#EXT-X-STREAM-INF');
                      sendMedia(finalUrl, isMaster ? 'HLS_MASTER' : 'HLS');
                    }}
                  }}).catch(() => {{}});
                }}
              }} catch (_) {{}}
            }}).catch(() => {{}});
          }} catch (_) {{}}
          return p;
        }};
      }}
    }} catch (_) {{}}
    try {{
      const origOpen = XMLHttpRequest.prototype.open;
      XMLHttpRequest.prototype.open = function(method, url) {{
        this.__phyUrl = typeof url === 'string' ? url : String(url || '');
        try {{ reportUrl(this.__phyUrl); }} catch (_) {{}}
        return origOpen.apply(this, arguments);
      }};
      const origSend = XMLHttpRequest.prototype.send;
      XMLHttpRequest.prototype.send = function() {{
        try {{
          this.addEventListener('load', function() {{
            try {{
              const finalUrl = this.responseURL || this.__phyUrl || '';
              if (!finalUrl || !finalUrl.startsWith('http')) return;
              const ct = String(this.getResponseHeader('content-type') || '').toLowerCase();
              if (ct.includes('mpegurl')) {{
                sendMedia(finalUrl, 'HLS');
                return;
              }}
              if (ct.includes('dash+xml')) {{
                sendMedia(finalUrl, 'DASH');
                return;
              }}
              if ((!this.responseType || this.responseType === 'text') && typeof this.responseText === 'string') {{
                const head = this.responseText.slice(0, 64).trim();
                if (head.startsWith('#EXTM3U')) {{
                  const isMaster = this.responseText.includes('#EXT-X-STREAM-INF');
                  sendMedia(finalUrl, isMaster ? 'HLS_MASTER' : 'HLS');
                }}
              }} else if (this.responseType === 'arraybuffer' && this.response && this.response.byteLength > 6 && this.response.byteLength < 524288) {{
                try {{
                  const txt = new TextDecoder().decode(this.response.slice(0, Math.min(2048, this.response.byteLength)));
                  if (txt.trim().startsWith('#EXTM3U')) {{
                    const isMaster = txt.includes('#EXT-X-STREAM-INF');
                    sendMedia(finalUrl, isMaster ? 'HLS_MASTER' : 'HLS');
                  }}
                }} catch (_) {{}}
              }}
            }} catch (_) {{}}
          }}, {{ once: true }});
        }} catch (_) {{}}
        return origSend.apply(this, arguments);
      }};
    }} catch (_) {{}}
  }})();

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
  if (document.head || document.documentElement) applyModernScrollbar();
  window.addEventListener('load', () => {{ reportMeta(true); applyModernScrollbar(); }});
  setInterval(() => {{ if (!document.hidden) reportMeta(false); }}, 2500);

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

  // ---- Inline Credential Autocomplete (Profile-Scoped) ----
  (function() {{
    let dropdown = null;
    let activeInput = null;
    let cachedItems = [];
    let filteredItems = [];
    let selIdx = -1;
    let cachedDomain = '';
    let cacheTime = 0;

    function isLoginField(el) {{
      if (!el || el.tagName !== 'INPUT' || el.disabled || el.readOnly) return false;
      const t = String(el.type || 'text').toLowerCase();
      if (t === 'password') return true;
      if (t === 'email') return true;
      const ac = String(el.getAttribute('autocomplete') || '').toLowerCase();
      if (ac.includes('username') || ac.includes('email') || ac.includes('current-password')) return true;
      const hint = (String(el.name || '') + ' ' + String(el.id || '') + ' ' + String(el.placeholder || '')).toLowerCase();
      if (/(user|mail|login|account|akun|uid|uname|email)/.test(hint)) return true;
      if (t === 'text') {{
        const form = el.closest ? el.closest('form') : null;
        if (form && form.querySelector('input[type="password"]')) return true;
      }}
      return false;
    }}

    function setNativeVal(el, val) {{
      if (!el) return;
      try {{
        const setter = Object.getOwnPropertyDescriptor(window.HTMLInputElement.prototype, 'value')?.set;
        if (setter) setter.call(el, val);
        else el.value = val;
        el.dispatchEvent(new Event('input', {{ bubbles: true, composed: true }}));
        el.dispatchEvent(new Event('change', {{ bubbles: true, composed: true }}));
      }} catch (_) {{}}
    }}

    function fillCredential(targetInput, item) {{
      const scope = (targetInput && targetInput.closest && targetInput.closest('form')) || document;
      const pw = scope.querySelector('input[type="password"]') || document.querySelector('input[type="password"]');
      const user = (targetInput && String(targetInput.type || '').toLowerCase() !== 'password')
        ? targetInput
        : (scope.querySelector('input[type="email"], input[autocomplete="username"], input[name*="mail" i], input[name*="user" i], input[name*="login" i], input[type="text"]')
          || document.querySelector('input[type="email"], input[autocomplete="username"], input[name*="mail" i], input[name*="user" i], input[name*="login" i]'));
      if (user && item.username && item.username !== '(akun)') setNativeVal(user, item.username);
      if (pw && item.password) setNativeVal(pw, item.password);
      hideDropdown();
    }}

    function hideDropdown() {{
      if (dropdown && dropdown.parentNode) dropdown.parentNode.removeChild(dropdown);
      dropdown = null;
      activeInput = null;
      selIdx = -1;
    }}

    function renderDropdown(input, items) {{
      if (!input || !document.body) return;
      const q = (String(input.type || '').toLowerCase() === 'password') ? '' : String(input.value || '').trim().toLowerCase();
      filteredItems = items.filter((it) => !q || (it.username || '').toLowerCase().includes(q));
      if (!filteredItems.length) {{
        hideDropdown();
        return;
      }}
      if (selIdx >= filteredItems.length) selIdx = 0;

      if (!dropdown) {{
        dropdown = document.createElement('div');
        dropdown.id = '__phy_cred_dropdown';
        dropdown.style.cssText = [
          'position:fixed', 'z-index:2147483647', 'min-width:230px', 'max-width:340px',
          'max-height:220px', 'overflow-y:auto', 'background:rgba(15,23,42,0.97)',
          'backdrop-filter:blur(12px)', '-webkit-backdrop-filter:blur(12px)',
          'border:1px solid rgba(56,189,248,0.35)', 'border-radius:10px',
          'box-shadow:0 12px 32px rgba(0,0,0,0.55)', 'padding:4px',
          'font-family:Inter,-apple-system,BlinkMacSystemFont,Segoe UI,Roboto,sans-serif',
          'color:#f1f5f9', 'box-sizing:border-box'
        ].join(';');
        document.body.appendChild(dropdown);
      }}

      const r = input.getBoundingClientRect();
      const w = Math.max(230, Math.min(340, r.width));
      const top = (r.bottom + 4 + 180 > window.innerHeight && r.top > 180)
        ? Math.max(8, r.top - 160)
        : Math.min(window.innerHeight - 80, r.bottom + 4);
      dropdown.style.left = Math.max(8, Math.min(window.innerWidth - w - 8, r.left)) + 'px';
      dropdown.style.top = top + 'px';
      dropdown.style.width = w + 'px';

      while (dropdown.firstChild) dropdown.removeChild(dropdown.firstChild);

      const hdr = document.createElement('div');
      hdr.textContent = '🔑 Akun Tersimpan (Profil Ini)';
      hdr.style.cssText = 'padding:4px 8px 5px;font-size:10.5px;font-weight:700;color:#38bdf8;border-bottom:1px solid rgba(148,163,184,0.14);margin-bottom:3px';
      dropdown.appendChild(hdr);

      filteredItems.forEach((it, idx) => {{
        const row = document.createElement('div');
        row.style.cssText = [
          'display:flex', 'align-items:center', 'justify-content:space-between', 'gap:8px',
          'padding:6px 8px', 'border-radius:7px', 'cursor:pointer', 'font-size:12px',
          'background:' + (idx === selIdx ? 'rgba(2,132,199,0.35)' : 'transparent')
        ].join(';');
        row.addEventListener('mouseenter', () => {{
          selIdx = idx;
          row.style.background = 'rgba(2,132,199,0.35)';
        }});
        row.addEventListener('mouseleave', () => {{
          if (selIdx !== idx) row.style.background = 'transparent';
        }});
        row.addEventListener('mousedown', (ev) => {{
          ev.preventDefault();
          ev.stopPropagation();
          fillCredential(input, it);
        }});

        const left = document.createElement('div');
        left.style.cssText = 'display:flex;flex-direction:column;min-width:0';
        const u = document.createElement('span');
        u.textContent = it.username || '(akun)';
        u.style.cssText = 'font-weight:600;color:#f8fafc;white-space:nowrap;overflow:hidden;text-overflow:ellipsis';
        const sub = document.createElement('span');
        sub.textContent = '••••••••  •  ' + (it.domain || '');
        sub.style.cssText = 'font-size:10.5px;color:#94a3b8;white-space:nowrap;overflow:hidden;text-overflow:ellipsis';
        left.appendChild(u);
        left.appendChild(sub);

        const fillTag = document.createElement('span');
        fillTag.textContent = 'Isi';
        fillTag.style.cssText = 'flex-shrink:0;font-size:10.5px;font-weight:700;color:#e0f2fe;background:#0284c7;border-radius:999px;padding:2px 8px';

        row.appendChild(left);
        row.appendChild(fillTag);
        dropdown.appendChild(row);
      }});
    }}

    function queryAndShow(input) {{
      if (!isLoginField(input)) return;
      activeInput = input;
      const dom = location.hostname || location.host || '';
      if (!dom) return;
      const now = Date.now();
      if (dom === cachedDomain && now - cacheTime < 4000) {{
        if (cachedItems.length) renderDropdown(input, cachedItems);
        return;
      }}
      if (!(window.chrome && window.chrome.runtime && window.chrome.runtime.sendMessage)) return;
      window.chrome.runtime.sendMessage({{ type: 'GET_SAVED_LOGINS', domain: dom }}, (resp) => {{
        if (!resp || !resp.success || !Array.isArray(resp.items)) return;
        cachedDomain = dom;
        cacheTime = Date.now();
        cachedItems = resp.items;
        if (activeInput === input && cachedItems.length > 0) {{
          renderDropdown(input, cachedItems);
        }}
      }});
    }}

    document.addEventListener('focusin', (e) => {{
      if (isLoginField(e.target)) queryAndShow(e.target);
      else if (dropdown && !dropdown.contains(e.target)) hideDropdown();
    }}, true);

    document.addEventListener('input', (e) => {{
      if (activeInput && e.target === activeInput && cachedItems.length > 0) {{
        renderDropdown(activeInput, cachedItems);
      }}
    }}, true);

    document.addEventListener('keydown', (e) => {{
      if (!dropdown || !activeInput || !filteredItems.length) return;
      if (e.key === 'ArrowDown') {{
        e.preventDefault();
        selIdx = (selIdx + 1) % filteredItems.length;
        renderDropdown(activeInput, cachedItems);
      }} else if (e.key === 'ArrowUp') {{
        e.preventDefault();
        selIdx = (selIdx - 1 + filteredItems.length) % filteredItems.length;
        renderDropdown(activeInput, cachedItems);
      }} else if (e.key === 'Enter' && selIdx >= 0 && filteredItems[selIdx]) {{
        e.preventDefault();
        fillCredential(activeInput, filteredItems[selIdx]);
      }} else if (e.key === 'Escape') {{
        hideDropdown();
      }}
    }}, true);

    document.addEventListener('mousedown', (e) => {{
      if (dropdown && e.target !== activeInput && !dropdown.contains(e.target)) hideDropdown();
    }}, true);
    window.addEventListener('scroll', hideDropdown, true);
    window.addEventListener('resize', hideDropdown);
  }})();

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
      else if (k === 'f' && !e.shiftKey) {{ e.preventDefault(); post({{ type: 'shortcut', action: 'find_in_page' }}); }}
      else if (k === 'b' && !e.shiftKey) {{ e.preventDefault(); post({{ type: 'shortcut', action: 'toggle_sidebar' }}); }}
      else if (k === 'b' && e.shiftKey) {{ e.preventDefault(); post({{ type: 'shortcut', action: 'toggle_bmbar' }}); }}
    }}
    if (e.altKey && !e.ctrlKey && e.key.toLowerCase() === 'p') {{
      e.preventDefault();
      if (window.__PHY_TOGGLE_PIP__) window.__PHY_TOGGLE_PIP__();
    }}
  }}, true);

  // ---- Middle-click on links opens in a new tab ----
  document.addEventListener('mousedown', (e) => {{
    if (e.button !== 1) return;
    const a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
    if (a && a.href && !a.href.startsWith('javascript:')) {{
      e.preventDefault();
    }}
  }}, true);
  document.addEventListener('auxclick', (e) => {{
    if (e.button !== 1) return;
    const a = e.target && e.target.closest ? e.target.closest('a[href]') : null;
    if (a && a.href && !a.href.startsWith('javascript:')) {{
      e.preventDefault();
      e.stopPropagation();
      post({{ type: 'open_new_tab', url: a.href }});
    }}
  }}, true);

  // ---- Multi-Level Cosmetic Ad-Blocker (1: Standard, 2: Aggressive, 3: Strict) ----
  let __phyAdObserver = null;
  let __phyAdSweepTimer = 0;
  const __origWinOpen = window.open;

  const __adDomainRx = /(doubleclick|googlesyndication|imasdk\.googleapis\.com|2mdn\.net|fwmrm\.net|spotx|aniview|connatix|primis\.tech|vidoomy|stickyadstv|lkqd|adnxs|exoclick|exosrv|realsrv|exdynsrv|magsrv|adsterra|taboola|outbrain|trafficjunky|juicyads|tsyndicate|adtng|popads|propeller|adcash|hilltopads|clickadu|plugrush|trafficstars|adskeeper|mgid|traffichaus|thaudray|xlirdr|xlivrdr|mnaspm|contentabc|mbsrv2|twinrdsrv|crakrevenue|awempire|bngpt|stripst|jerkmate|chaturbate|stripchat|bongacams|livejasmin|cam4|streamate)/i;

  window.open = function(url, name, specs) {{
    if (ADBLOCK && ADBLOCK_LEVEL >= 2) {{
      const u = String(url || '').trim();
      if (!u || u === 'about:blank' || __adDomainRx.test(u)) {{
        return null;
      }}
    }}
    return __origWinOpen.apply(window, arguments);
  }};

  const IAB_SIZES = new Set([
    '300x250', '300x600', '160x600', '728x90', '970x90', '970x250',
    '320x50', '320x100', '300x100', '468x60', '250x250', '336x280', '120x600'
  ]);

  function hideAdNode(el) {{
    if (!el || el === document.body || el === document.documentElement) return;
    if (el.dataset && el.dataset.phyAdHidden) return;
    if (el.dataset) el.dataset.phyAdHidden = '1';
    el.style.setProperty('display', 'none', 'important');
    el.style.setProperty('visibility', 'hidden', 'important');
    el.style.setProperty('height', '0', 'important');
    el.style.setProperty('min-height', '0', 'important');
    el.style.setProperty('max-height', '0', 'important');
    el.style.setProperty('overflow', 'hidden', 'important');
    el.style.setProperty('pointer-events', 'none', 'important');
  }}

  function sweepDynamicAds() {{
    if (!ADBLOCK) return;
    try {{
      // 1. Auto-skip / fast-forward video ads (YouTube & generic HTML5 video ad players)
      const adPlayer = document.querySelector('#movie_player.ad-showing, .html5-video-player.ad-showing, .html5-video-player.ad-interrupting');
      if (adPlayer) {{
        const adVid = adPlayer.querySelector('video');
        if (adVid) {{
          try {{
            adVid.muted = true;
            if (Number.isFinite(adVid.duration) && adVid.duration > 0) {{
              adVid.currentTime = adVid.duration;
            }}
            adVid.playbackRate = 16;
          }} catch (_) {{}}
        }}
      }}
      const skipBtns = document.querySelectorAll(
        '.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern, .ytp-ad-overlay-close-button, [class*="skip-ad" i], [class*="skipAd" i], #skip-ad, .ad-skip'
      );
      skipBtns.forEach((b) => {{ try {{ if (b.offsetParent !== null) b.click(); }} catch (_) {{}} }});

      // 2. Hide ad iframes (by ad domain OR standard IAB banner size at level >= 2)
      document.querySelectorAll('iframe').forEach((f) => {{
        const s = (f.src || '') + ' ' + (f.id || '') + ' ' + (f.className || '') + ' ' + (f.name || '');
        if (__adDomainRx.test(s)) {{
          hideAdNode(f);
          return;
        }}
        if (ADBLOCK_LEVEL < 2) return;
        const r = f.getBoundingClientRect();
        const key = `${{Math.round(r.width)}}x${{Math.round(r.height)}}`;
        if (IAB_SIZES.has(key)) {{
          let sameOrigin = false;
          try {{ sameOrigin = !f.src || new URL(f.src, location.href).hostname === location.hostname; }} catch (_) {{}}
          if (!sameOrigin || /ad|banner|exo|promo|sponsor|vast/i.test(s)) {{
            hideAdNode(f);
          }}
        }}
      }});

      // 3. Neutralize transparent click-hijack ad links/overlays safely (never touch video/player controls)
      if (ADBLOCK_LEVEL < 2) return;
      document.querySelectorAll('a[href]').forEach((a) => {{
        const href = a.href || '';
        const clsId = ((a.className || '') + ' ' + (a.id || '')).toLowerCase();
        if (/(vjs-|jw-|plyr|ytp-|control|play|pause|seek|mute|fullscreen)/i.test(clsId)) return;
        if (a.querySelector('video, button, input, svg, img')) return;
        const isAdHref = __adDomainRx.test(href);
        let isTrapOverlay = false;
        if (!isAdHref && ADBLOCK_LEVEL >= 3) {{
          const st = getComputedStyle(a);
          if (st.position === 'fixed' || st.position === 'absolute') {{
            const r = a.getBoundingClientRect();
            const txt = (a.textContent || '').trim();
            if (r.width >= 200 && r.height >= 140 && txt.length === 0 && (st.opacity === '0' || st.backgroundColor === 'rgba(0, 0, 0, 0)' || st.backgroundColor === 'transparent')) {{
              isTrapOverlay = true;
            }}
          }}
        }}
        if (isAdHref || isTrapOverlay) {{
          const box = isAdHref
            ? (a.closest('aside, .ad, [class*="ad-"], [id*="ad-"], [class*="ads-"], [id*="ads-"], [class*="banner"], [class*="promo"], [class*="sponsor"], [class*="exo"]') || a)
            : a;
          if (box && !box.querySelector('video, button, input')) hideAdNode(box);
        }}
      }});

      // 4. Level 3 Strict: hide label-marked ad boxes ("Advertising", "Sponsored", "Remove Ads")
      if (ADBLOCK_LEVEL >= 3) {{
        const labelRx = /^(advertising|advertisement|sponsored|ads by\b|remove ads|iklan)$/i;
        document.querySelectorAll('span, p, small, div, a').forEach((el) => {{
          if (el.childElementCount > 1) return;
          const txt = (el.textContent || '').trim();
          if (txt.length < 3 || txt.length > 26 || !labelRx.test(txt)) return;
          let target = el.parentElement;
          for (let i = 0; i < 3 && target && target !== document.body; i++) {{
            const r = target.getBoundingClientRect();
            if (target.querySelector('video, main, article')) break;
            if ((r.width > 0 && r.width <= 480) || (r.height > 0 && r.height <= 360)) {{
              hideAdNode(target);
              return;
            }}
            target = target.parentElement;
          }}
        }});
      }}
    }} catch (_) {{}}
  }}

  function applyAdblock() {{
    try {{
      const existing = document.getElementById('__phy_adblock_css');
      if (!ADBLOCK) {{
        if (existing) existing.remove();
        if (__phyAdObserver) {{ __phyAdObserver.disconnect(); __phyAdObserver = null; }}
        document.querySelectorAll('[data-phy-ad-hidden]').forEach((el) => {{
          delete el.dataset.phyAdHidden;
          el.style.removeProperty('display');
          el.style.removeProperty('visibility');
          el.style.removeProperty('height');
          el.style.removeProperty('min-height');
          el.style.removeProperty('max-height');
          el.style.removeProperty('overflow');
          el.style.removeProperty('pointer-events');
        }});
        return;
      }}
      const l1 = `
        ins.adsbygoogle,
        iframe[src*="doubleclick.net"],
        iframe[src*="googlesyndication.com"],
        iframe[src*="adnxs.com"],
        iframe[src*="exoclick.com"],
        iframe[src*="adsterra.com"],
        iframe[src*="taboola.com"],
        iframe[src*="outbrain.com"],
        div[id^="google_ads_iframe"],
        div[data-ad-slot],
        [id^="taboola-"], [id^="outbrain_widget"],
        .ad-banner, .ad-container, .sponsored-ad,
        .video-ad, .video-ads, .ytp-ad-module, .ytp-ad-overlay-container,
        .vjs-ad-playing .vjs-ad-overlay, .ima-ad-container
      `;
      const l2 = `
        , iframe[src*="exosrv"], iframe[src*="realsrv"], iframe[src*="exdynsrv"],
        iframe[src*="magsrv"], iframe[src*="trafficjunky"], iframe[src*="juicyads"],
        iframe[src*="tsyndicate"], iframe[src*="adtng"], iframe[src*="popads"],
        iframe[src*="propeller"], iframe[src*="adcash"], iframe[src*="hilltopads"],
        iframe[src*="clickadu"], iframe[src*="trafficstars"], iframe[src*="plugrush"],
        iframe[src*="traffichaus"], iframe[src*="mnaspm"], iframe[src*="xlirdr"],
        iframe[src*="xlivrdr"], iframe[src*="contentabc"], iframe[src*="twinrdsrv"],
        iframe[width="300"][height="250"], iframe[width="300"][height="600"],
        iframe[width="160"][height="600"], iframe[width="728"][height="90"],
        iframe[width="970"][height="250"], iframe[width="320"][height="50"],
        iframe[width="468"][height="60"],
        [data-zoneid], [data-ad-unit], [data-ad-client], [data-ad-region],
        [id*="exoclick"], [id*="juicyads"], [id*="trafficjunky"],
        [id^="exo"], [class*="exo-"], .exo-ipp,
        #ad-footer, #ad-header, #ad-sidebar, #ad-right, #ad-left, #ad-top, #ad-bottom,
        #video-ad, #video-sponsor-links, .video-sponsor, .thumb-ad,
        .ad-footer, .ad-header, .ad-sidebar, .ad-right, .ad-left, .ad-top, .ad-bottom,
        .ad-block, .ad-wrapper, .ad-holder, .ad-zone,
        .ads-box, .ads-container, .ads-wrapper, .ads-sidebar, .ads-banner,
        .advertising, .advertisement, .remove-ads,
        .sidebar-ad, .side-ad, [class*="ad-sidebar"], [id*="ad-sidebar"],
        .ad-overlay, .ad-sticky, .sticky-ad, .floating-ad, .ad-popup
      `;
      const l3 = `
        , aside[class*="ad" i], aside[id*="ad" i],
        [id^="ads_"], [id^="ad_"], [class^="ad-"], [class^="ads-"],
        [class*="-ad-"], [id*="-ad-"], [class*="_ad_"], [id*="_ad_"],
        div[class*="banner-ad" i], div[id*="banner-ad" i],
        div[class*="ad-box" i], div[id*="ad-box" i],
        div[class*="ad-wrap" i], div[id*="ad-wrap" i],
        div[class*="ad-slot" i], div[id*="ad-slot" i],
        div[class*="ad-unit" i], div[id*="ad-unit" i],
        div[class*="ad-space" i], div[id*="ad-space" i],
        div[class*="promo-banner" i], div[class*="sponsor-banner" i],
        iframe[src*="ads"], iframe[src*="banner"], iframe[src*="syndication"],
        iframe[src*="traffic"], iframe[src*="promo"], iframe[src*="sponsor"],
        a[href*="exoclick"], a[href*="juicyads"], a[href*="trafficjunky"],
        a[href*="tsyndicate"], a[href*="chaturbate"], a[href*="stripchat"],
        a[href*="bongacams"], a[href*="livejasmin"], a[href*="jerkmate"]
      `;
      let selectors = l1;
      if (ADBLOCK_LEVEL >= 2) selectors += l2;
      if (ADBLOCK_LEVEL >= 3) selectors += l3;

      const style = existing || document.createElement('style');
      style.id = '__phy_adblock_css';
      style.textContent = selectors + ` {{
        display: none !important;
        visibility: hidden !important;
        height: 0 !important;
        min-height: 0 !important;
        max-height: 0 !important;
        overflow: hidden !important;
        pointer-events: none !important;
      }}`;
      const mount = document.head || document.documentElement;
      if (!existing && mount) mount.appendChild(style);

      sweepDynamicAds();
      const obsRoot = document.body || document.documentElement;
      if (!__phyAdObserver && obsRoot) {{
        __phyAdObserver = new MutationObserver(() => {{
          if (document.hidden || __phyAdSweepTimer) return;
          __phyAdSweepTimer = setTimeout(() => {{
            __phyAdSweepTimer = 0;
            if (!document.hidden) sweepDynamicAds();
          }}, 250);
        }});
        __phyAdObserver.observe(obsRoot, {{ childList: true, subtree: true }});
      }}
    }} catch (_) {{}}
  }}

  if (ADBLOCK && (document.head || document.documentElement)) {{
    applyAdblock();
  }}
  window.addEventListener('load', () => {{
    if (ADBLOCK) applyAdblock();
  }});

  window.__PHY_SET_ADBLOCK__ = function(enabled, level) {{
    ADBLOCK = !!enabled;
    ADBLOCK_LEVEL = Math.max(1, Math.min(3, Number(level) || 1));
    applyAdblock();
  }};

  // ---- Floating Video Player (Picture-in-Picture, Auto-PiP & Grab Video) ----
  let __phyLastVidState = '';
  let __phyActiveVideo = null;
  let __phyVidBar = null;
  let __phyPipBtn = null;
  let __phyGrabBtn = null;
  let __phyPipHoverVideo = null;
  let __phyPipHideTimer = 0;

  window.__PHY_SET_VIDEO_GRAB__ = function(on) {{
    FLOATING_VIDEO_GRAB = !!on;
    if (__phyGrabBtn) {{
      const hasExtPanel = !!document.querySelector('.idm-video-panel');
      __phyGrabBtn.style.display = (FLOATING_VIDEO_GRAB && !hasExtPanel) ? 'inline-flex' : 'none';
    }}
    if (!FLOATING_VIDEO_GRAB && __phyVidBar && !__phyPipHoverVideo) {{
      __phyVidBar.style.display = 'none';
    }} else if (FLOATING_VIDEO_GRAB) {{
      scanVideoOverlay();
    }}
    if (window === window.top) {{
      document.querySelectorAll('iframe').forEach((f) => {{
        try {{
          if (f.contentWindow) f.contentWindow.postMessage({{ __phy_set_video_grab: FLOATING_VIDEO_GRAB }}, '*');
        }} catch (_) {{}}
      }});
    }}
  }};

  if (window !== window.top) {{
    window.addEventListener('message', (e) => {{
      const d = e && e.data;
      if (d && typeof d.__phy_set_video_grab === 'boolean') {{
        window.__PHY_SET_VIDEO_GRAB__(d.__phy_set_video_grab);
      }}
    }});
  }}

  if (window === window.top) {{
    window.addEventListener('message', (e) => {{
      const d = e && e.data;
      if (!d) return;
      if (d.__phy_grab_video) {{
        post({{
          type: 'phydm_grab_video',
          url: d.url || location.href,
          page_url: d.page_url || location.href,
          title: d.title || document.title || ''
        }});
      }} else if (d.__phy_iframe_has_video) {{
        window.__phyChildHasVideoBar = true;
        if (__phyVidBar && !__phyPipHoverVideo) __phyVidBar.style.display = 'none';
      }}
    }});
  }}

  function collectVideos() {{
    const list = Array.from(document.querySelectorAll('video'));
    document.querySelectorAll('iframe').forEach((f) => {{
      try {{
        if (f.contentDocument) {{
          list.push(...Array.from(f.contentDocument.querySelectorAll('video')));
        }}
      }} catch (_) {{}}
    }});
    return list;
  }}

  function findBestVideo(requirePlaying) {{
    const vids = collectVideos().filter((v) => {{
      if (!v || v.readyState < 1) return false;
      if (requirePlaying && (v.paused || v.ended)) return false;
      const r = v.getBoundingClientRect();
      return r.width >= 120 && r.height >= 80;
    }});
    if (!vids.length) {{
      if (__phyActiveVideo && (!requirePlaying || (!__phyActiveVideo.paused && !__phyActiveVideo.ended))) {{
        return __phyActiveVideo;
      }}
      return null;
    }}
    vids.sort((a, b) => {{
      const ra = a.getBoundingClientRect();
      const rb = b.getBoundingClientRect();
      return (rb.width * rb.height) - (ra.width * ra.height);
    }});
    return vids[0];
  }}

  function reportVideoState() {{
    const playing = !!findBestVideo(true);
    const inPip = !!document.pictureInPictureElement;
    const key = `${{playing ? 1 : 0}}:${{inPip ? 1 : 0}}`;
    if (key === __phyLastVidState) return;
    __phyLastVidState = key;
    post({{ type: 'video_state', playing, in_pip: inPip }});
  }}

  window.__PHY_ENTER_PIP__ = function() {{
    try {{
      if (document.pictureInPictureElement) return true;
      const v = findBestVideo(true) || findBestVideo(false);
      if (!v || typeof v.requestPictureInPicture !== 'function') return false;
      v.disablePictureInPicture = false;
      const p = v.requestPictureInPicture();
      if (p && typeof p.catch === 'function') p.catch(() => {{}});
      return true;
    }} catch (_) {{
      return false;
    }}
  }};

  window.__PHY_EXIT_PIP__ = function() {{
    try {{
      if (document.pictureInPictureElement && typeof document.exitPictureInPicture === 'function') {{
        const p = document.exitPictureInPicture();
        if (p && typeof p.catch === 'function') p.catch(() => {{}});
      }}
    }} catch (_) {{}}
  }};

  window.__PHY_TOGGLE_PIP__ = function() {{
    if (document.pictureInPictureElement) {{
      window.__PHY_EXIT_PIP__();
    }} else {{
      window.__PHY_ENTER_PIP__();
    }}
  }};

  function ensurePipButton() {{
    if (__phyVidBar || !document.body) return __phyVidBar;
    const bar = document.createElement('div');
    bar.id = '__phy_pip_bar';
    bar.style.cssText = [
      'position:fixed', 'z-index:2147483646', 'display:none',
      'align-items:center', 'gap:6px', 'pointer-events:auto', 'user-select:none'
    ].join(';');

    const baseBtnCss = [
      'display:inline-flex', 'align-items:center', 'gap:5px', 'padding:5px 10px',
      'border-radius:999px', 'border:1px solid rgba(255,255,255,0.22)',
      'background:rgba(15,23,42,0.88)', 'color:#f8fafc',
      'font:600 12px/1.2 system-ui,Segoe UI,sans-serif',
      'cursor:pointer', 'box-shadow:0 6px 18px rgba(0,0,0,0.45)',
      'backdrop-filter:blur(8px)', 'transition:background .14s ease, transform .14s ease',
      'user-select:none'
    ].join(';');

    const btn = document.createElement('button');
    btn.id = '__phy_pip_btn';
    btn.type = 'button';
    btn.textContent = '⧉ Mini Player';
    btn.title = 'Putar video melayang (Picture-in-Picture • Alt+P)';
    btn.style.cssText = baseBtnCss;
    btn.addEventListener('mouseenter', () => {{ btn.style.background = 'rgba(99,102,241,0.94)'; }});
    btn.addEventListener('mouseleave', () => {{ btn.style.background = 'rgba(15,23,42,0.88)'; }});
    btn.addEventListener('click', (e) => {{
      e.preventDefault();
      e.stopPropagation();
      const target = __phyPipHoverVideo || findBestVideo(true) || findBestVideo(false);
      if (document.pictureInPictureElement) {{
        window.__PHY_EXIT_PIP__();
      }} else if (target && typeof target.requestPictureInPicture === 'function') {{
        target.disablePictureInPicture = false;
        const p = target.requestPictureInPicture();
        if (p && typeof p.catch === 'function') p.catch(() => {{}});
      }}
    }});

    let __phyGrabDismissed = false;
    let __phyGrabMenuOpen = false;
    let __phyGrabDragOff = null;
    let __phyGrabJustDragged = false;
    const __phyProbeCache = Object.create(null);

    const grab = document.createElement('div');
    grab.id = '__phy_grab_btn';
    grab.style.cssText = [
      'position:relative', 'display:' + (FLOATING_VIDEO_GRAB ? 'inline-flex' : 'none'),
      'align-items:center', 'height:32px', 'padding:3px 6px 3px 4px',
      'border-radius:9999px', 'background:rgba(15,23,42,0.88)',
      'backdrop-filter:blur(12px) saturate(160%)', '-webkit-backdrop-filter:blur(12px) saturate(160%)',
      'border:1px solid rgba(148,163,184,0.28)',
      'box-shadow:0 8px 24px rgba(0,0,0,0.45), inset 0 1px 0 rgba(255,255,255,0.08)',
      'font-family:Inter,-apple-system,BlinkMacSystemFont,Segoe UI,Roboto,sans-serif',
      'box-sizing:border-box', 'user-select:none', 'cursor:pointer', 'pointer-events:auto'
    ].join(';');
    grab.addEventListener('mouseenter', () => {{
      grab.style.borderColor = 'rgba(56,189,248,0.55)';
      grab.style.boxShadow = '0 10px 28px rgba(2,132,199,0.35), inset 0 1px 0 rgba(255,255,255,0.15)';
    }});
    grab.addEventListener('mouseleave', () => {{
      grab.style.borderColor = 'rgba(148,163,184,0.28)';
      grab.style.boxShadow = '0 8px 24px rgba(0,0,0,0.45), inset 0 1px 0 rgba(255,255,255,0.08)';
    }});

    const dragHandle = document.createElement('div');
    dragHandle.title = 'Geser posisi tombol';
    dragHandle.style.cssText = 'display:inline-flex;align-items:center;justify-content:center;width:16px;height:22px;margin-left:2px;color:#64748b;cursor:grab;border-radius:6px;flex-shrink:0';
    const grip = document.createElement('span');
    grip.textContent = '⋮⋮';
    grip.style.cssText = 'font-size:12px;line-height:1;letter-spacing:-1px;font-weight:700';
    dragHandle.appendChild(grip);

    dragHandle.addEventListener('mousedown', (e) => {{
      e.preventDefault();
      e.stopPropagation();
      const startX = e.clientX;
      const startY = e.clientY;
      const rect = bar.getBoundingClientRect();
      const origLeft = rect.left;
      const origTop = rect.top;
      let moved = false;
      const onMove = (ev) => {{
        const dx = ev.clientX - startX;
        const dy = ev.clientY - startY;
        if (Math.abs(dx) > 3 || Math.abs(dy) > 3) moved = true;
        if (moved) {{
          const nl = Math.max(8, Math.min(window.innerWidth - 180, origLeft + dx));
          const nt = Math.max(8, Math.min(window.innerHeight - 40, origTop + dy));
          bar.style.left = nl + 'px';
          bar.style.top = nt + 'px';
          grab.dataset.dragged = '1';
        }}
      }};
      const onUp = () => {{
        document.removeEventListener('mousemove', onMove);
        document.removeEventListener('mouseup', onUp);
        if (moved) {{
          __phyGrabJustDragged = true;
          setTimeout(() => {{ __phyGrabJustDragged = false; }}, 80);
        }}
      }};
      document.addEventListener('mousemove', onMove);
      document.addEventListener('mouseup', onUp);
    }});

    const mainBtn = document.createElement('div');
    mainBtn.title = 'Unduh video ini dengan Phy Download Manager';
    mainBtn.style.cssText = 'display:flex;align-items:center;gap:7px;padding:0 8px 0 3px;height:100%;cursor:pointer';
    const iconBox = document.createElement('div');
    iconBox.style.cssText = 'width:20px;height:20px;display:flex;align-items:center;justify-content:center;flex-shrink:0';
    const iconImg = document.createElement('img');
    iconImg.alt = 'Download';
    iconImg.style.cssText = 'width:20px;height:20px;object-fit:contain;display:block';
    iconImg.src = (window.chrome && window.chrome.runtime && window.chrome.runtime.getURL)
      ? window.chrome.runtime.getURL('icons/icon48.png') : '';
    iconBox.appendChild(iconImg);
    const labelSpan = document.createElement('span');
    labelSpan.textContent = 'Download';
    labelSpan.style.cssText = 'font-size:12px;font-weight:600;color:#f8fafc;letter-spacing:0.1px;white-space:nowrap';
    mainBtn.appendChild(iconBox);
    mainBtn.appendChild(labelSpan);

    const divider = document.createElement('div');
    divider.style.cssText = 'width:1px;height:14px;background:rgba(148,163,184,0.25);margin:0 3px;flex-shrink:0';

    const btnHelp = document.createElement('button');
    btnHelp.type = 'button';
    btnHelp.textContent = '?';
    btnHelp.title = 'Bantuan / Informasi';
    btnHelp.style.cssText = 'width:20px;height:20px;border:none;background:transparent;color:#94a3b8;font-size:12px;font-weight:700;cursor:pointer;border-radius:50%;display:inline-flex;align-items:center;justify-content:center;padding:0';

    const btnClose = document.createElement('button');
    btnClose.type = 'button';
    btnClose.textContent = '×';
    btnClose.title = 'Tutup panel ini';
    btnClose.style.cssText = 'width:20px;height:20px;border:none;background:transparent;color:#94a3b8;font-size:14px;font-weight:700;cursor:pointer;border-radius:50%;display:inline-flex;align-items:center;justify-content:center;padding:0';

    const menu = document.createElement('div');
    menu.style.cssText = [
      'position:absolute', 'top:38px', 'right:0', 'min-width:265px', 'max-width:320px',
      'background:rgba(15,23,42,0.96)', 'backdrop-filter:blur(16px)', '-webkit-backdrop-filter:blur(16px)',
      'border:1px solid rgba(148,163,184,0.25)', 'border-radius:12px',
      'box-shadow:0 16px 40px rgba(0,0,0,0.6)', 'color:#f1f5f9',
      'overflow:hidden', 'display:none', 'z-index:2147483647', 'text-align:left'
    ].join(';');

    const mHeader = document.createElement('div');
    mHeader.style.cssText = 'display:flex;align-items:center;justify-content:space-between;padding:9px 12px;background:rgba(30,41,59,0.75);border-bottom:1px solid rgba(148,163,184,0.16);font-size:11.5px;font-weight:700';
    const mhL = document.createElement('span');
    mhL.textContent = 'Resolusi Video:';
    const mhR = document.createElement('span');
    mhR.textContent = '(PhyBrowser)';
    mhR.style.cssText = 'font-size:9.5px;color:#38bdf8;font-weight:600';
    mHeader.appendChild(mhL);
    mHeader.appendChild(mhR);

    const mFilename = document.createElement('div');
    mFilename.style.cssText = 'padding:7px 12px 4px;font-size:11px;color:#38bdf8;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;display:none';

    const mList = document.createElement('div');
    mList.style.cssText = 'max-height:260px;overflow-y:auto;padding:4px 0';

    menu.appendChild(mHeader);
    menu.appendChild(mFilename);
    menu.appendChild(mList);

    function getTargetVideoUrl() {{
      const target = __phyPipHoverVideo || findBestVideo(true) || findBestVideo(false);
      try {{
        const s = target ? (target.currentSrc || target.src || '') : '';
        if (s && (s.startsWith('http://') || s.startsWith('https://'))) return s;
      }} catch (_) {{}}
      if (__phyHoverIframe && __phyHoverIframe.src && __phyHoverIframe.src.startsWith('http')) {{
        return __phyHoverIframe.src;
      }}
      return location.href;
    }}

    function showStandaloneDownloadPopup(downloadId, title, qualityLabel) {{
      if (!document.body || !downloadId) return;
      let stack = document.getElementById('__phy_dl_stack');
      if (!stack) {{
        stack = document.createElement('div');
        stack.id = '__phy_dl_stack';
        stack.style.cssText = 'position:fixed;right:16px;bottom:16px;z-index:2147483647;display:flex;flex-direction:column;gap:8px;max-width:340px;font-family:Inter,-apple-system,BlinkMacSystemFont,Segoe UI,Roboto,sans-serif';
        document.body.appendChild(stack);
      }}
      const card = document.createElement('div');
      card.style.cssText = 'width:320px;background:rgba(15,23,42,0.96);backdrop-filter:blur(14px);border:1px solid rgba(56,189,248,0.35);border-radius:12px;box-shadow:0 12px 32px rgba(0,0,0,0.55);color:#f1f5f9;padding:10px 12px;box-sizing:border-box';

      const head = document.createElement('div');
      head.style.cssText = 'display:flex;align-items:center;justify-content:space-between;gap:8px;margin-bottom:6px';
      const titleEl = document.createElement('div');
      titleEl.textContent = (title || 'Video') + (qualityLabel ? ' (' + qualityLabel + ')' : '');
      titleEl.style.cssText = 'font-size:12px;font-weight:600;color:#f8fafc;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;flex:1';
      const closeBtn = document.createElement('button');
      closeBtn.type = 'button';
      closeBtn.textContent = '×';
      closeBtn.style.cssText = 'border:none;background:transparent;color:#94a3b8;font-size:15px;font-weight:700;cursor:pointer;padding:0 4px';
      head.appendChild(titleEl);
      head.appendChild(closeBtn);

      const barBg = document.createElement('div');
      barBg.style.cssText = 'width:100%;height:7px;border-radius:999px;background:rgba(148,163,184,0.2);overflow:hidden;margin-bottom:6px';
      const barFill = document.createElement('div');
      barFill.style.cssText = 'width:2%;height:100%;background:linear-gradient(90deg,#0284c7,#38bdf8);border-radius:999px;transition:width 0.25s ease';
      barBg.appendChild(barFill);

      const meta = document.createElement('div');
      meta.style.cssText = 'display:flex;align-items:center;justify-content:space-between;font-size:11px;color:#94a3b8;margin-bottom:8px';
      const statusTxt = document.createElement('span');
      statusTxt.textContent = 'Memulai unduhan...';
      const pctTxt = document.createElement('span');
      pctTxt.textContent = '0%';
      pctTxt.style.cssText = 'color:#38bdf8;font-weight:700';
      meta.appendChild(statusTxt);
      meta.appendChild(pctTxt);

      const actions = document.createElement('div');
      actions.style.cssText = 'display:flex;align-items:center;justify-content:flex-end;gap:6px';
      const mkAct = (label, bg) => {{
        const b = document.createElement('button');
        b.type = 'button';
        b.textContent = label;
        b.style.cssText = 'padding:4px 9px;border-radius:6px;border:1px solid rgba(148,163,184,0.25);background:' + bg + ';color:#f8fafc;font-size:11px;font-weight:600;cursor:pointer';
        return b;
      }};
      const btnOpen = mkAct('▶ Buka', 'rgba(22,163,74,0.85)');
      btnOpen.style.display = 'none';
      const btnPause = mkAct('⏸ Jeda', 'rgba(202,138,4,0.85)');
      const btnFolder = mkAct('📂 Folder', 'rgba(30,41,59,0.9)');
      const btnStop = mkAct('⏹ Stop', 'rgba(185,28,28,0.85)');
      actions.appendChild(btnOpen);
      actions.appendChild(btnPause);
      actions.appendChild(btnFolder);
      actions.appendChild(btnStop);

      card.appendChild(head);
      card.appendChild(barBg);
      card.appendChild(meta);
      card.appendChild(actions);
      stack.appendChild(card);

      let timer = 0;
      let isPaused = false;
      const cleanup = () => {{
        if (timer) {{ clearInterval(timer); timer = 0; }}
        if (card.parentNode) card.parentNode.removeChild(card);
      }};
      closeBtn.addEventListener('click', (e) => {{ e.stopPropagation(); cleanup(); }});
      btnPause.addEventListener('click', (e) => {{
        e.stopPropagation();
        if (isPaused) {{
          isPaused = false;
          btnPause.textContent = '⏸ Jeda';
          btnPause.style.background = 'rgba(202,138,4,0.85)';
          statusTxt.textContent = 'Melanjutkan unduhan...';
          window.chrome.runtime.sendMessage({{ type: 'RESUME_DOWNLOAD', download_id: downloadId }});
        }} else {{
          isPaused = true;
          btnPause.textContent = '▶ Lanjut';
          btnPause.style.background = 'rgba(2,132,199,0.9)';
          statusTxt.textContent = 'Dijeda';
          window.chrome.runtime.sendMessage({{ type: 'PAUSE_DOWNLOAD', download_id: downloadId }});
        }}
      }});
      btnFolder.addEventListener('click', (e) => {{
        e.stopPropagation();
        window.chrome.runtime.sendMessage({{ type: 'OPEN_FOLDER', download_id: downloadId }});
      }});
      btnOpen.addEventListener('click', (e) => {{
        e.stopPropagation();
        window.chrome.runtime.sendMessage({{ type: 'OPEN_FILE', download_id: downloadId }});
      }});
      btnStop.addEventListener('click', (e) => {{
        e.stopPropagation();
        window.chrome.runtime.sendMessage({{ type: 'STOP_DOWNLOAD', download_id: downloadId }}, () => cleanup());
      }});

      timer = setInterval(() => {{
        if (!(window.chrome && window.chrome.runtime && window.chrome.runtime.sendMessage)) return;
        window.chrome.runtime.sendMessage({{ type: 'GET_DOWNLOAD_STATUS', download_id: downloadId }}, (resp) => {{
          if (!resp || !resp.success || !resp.item) return;
          const it = resp.item;
          const pct = Math.max(0, Math.min(100, Number(it.progress || 0)));
          barFill.style.width = pct.toFixed(1) + '%';
          pctTxt.textContent = Math.round(pct) + '%';
          if (it.status === 'paused') {{
            isPaused = true;
            btnPause.textContent = '▶ Lanjut';
            btnPause.style.background = 'rgba(2,132,199,0.9)';
            statusTxt.textContent = 'Dijeda';
          }} else if (it.status === 'merging') {{
            statusTxt.textContent = 'Menggabungkan video & audio...';
          }} else if (it.status === 'completed') {{
            barFill.style.background = 'linear-gradient(90deg,#16a34a,#22c55e)';
            statusTxt.textContent = 'Selesai • Downloads\\PhyBrowser';
            pctTxt.style.color = '#4ade80';
            btnOpen.style.display = 'inline-block';
            btnPause.style.display = 'none';
            btnStop.style.display = 'none';
            if (timer) {{ clearInterval(timer); timer = 0; }}
          }} else if (it.status === 'error') {{
            barFill.style.background = '#ef4444';
            statusTxt.textContent = it.error_message || 'Gagal mengunduh';
            statusTxt.style.color = '#f87171';
            btnPause.textContent = '▶ Coba Lagi';
            btnPause.style.background = 'rgba(2,132,199,0.9)';
            isPaused = true;
            btnStop.textContent = 'Tutup';
          }} else if (it.status === 'cancelled') {{
            cleanup();
          }} else {{
            isPaused = false;
            btnPause.textContent = '⏸ Jeda';
            btnPause.style.background = 'rgba(202,138,4,0.85)';
            const parts = [];
            if (it.speed) parts.push(it.speed);
            if (it.eta) parts.push('ETA ' + it.eta);
            statusTxt.textContent = parts.length ? parts.join(' • ') : 'Mengunduh...';
          }}
        }});
      }}, 700);
    }}

    function triggerOptionDownload(opt, title, fallbackTargetUrl) {{
      __phyGrabMenuOpen = false;
      menu.style.display = 'none';
      const cleanName = String(title || document.title || 'video').replace(/[\\/*?:"<>|]/g, '_').slice(0, 80) + '.mp4';
      const msg = opt.bridge_url ? {{
        type: 'BRIDGE_DOWNLOAD',
        url: opt.bridge_url,
        filename: cleanName,
        referrer: opt.referer || location.href
      }} : opt.direct_url ? {{
        type: 'DIRECT_VIDEO_DOWNLOAD',
        url: opt.direct_url,
        filename: cleanName,
        referrer: opt.referer || location.href
      }} : {{
        type: 'DOWNLOAD_MEDIA',
        url: opt.stream_url || fallbackTargetUrl,
        format_id: opt.format_id || 'bestvideo+bestaudio/b/best',
        title: title || document.title || 'Web Video',
        referer: opt.referer || location.href
      }};
      if (window.chrome && window.chrome.runtime && window.chrome.runtime.sendMessage) {{
        window.chrome.runtime.sendMessage(msg, (resp) => {{
          if (resp && resp.success) {{
            labelSpan.textContent = '✓ Mengunduh';
            setTimeout(() => {{ labelSpan.textContent = 'Download'; }}, 1500);
            const dlId = resp.data && resp.data.download_id;
            if (dlId) {{
              showStandaloneDownloadPopup(dlId, title || document.title || 'Video', opt.height || 'Auto');
            }}
          }} else {{
            post({{
              type: 'phydm_grab_video',
              url: msg.url,
              page_url: location.href,
              title: title || document.title || ''
            }});
          }}
        }});
      }}
    }}

    function renderQualityOptions(options, title, targetUrl) {{
      while (mList.firstChild) mList.removeChild(mList.firstChild);
      if (title) {{
        mFilename.textContent = title;
        mFilename.style.display = 'block';
      }} else {{
        mFilename.style.display = 'none';
      }}
      options.forEach((opt) => {{
        const row = document.createElement('div');
        row.style.cssText = 'display:flex;align-items:center;justify-content:space-between;gap:10px;padding:7px 12px;cursor:pointer;border-bottom:1px solid rgba(148,163,184,0.08);transition:background 0.12s';
        row.addEventListener('mouseenter', () => {{ row.style.background = 'rgba(14,116,144,0.35)'; }});
        row.addEventListener('mouseleave', () => {{ row.style.background = 'transparent'; }});

        const left = document.createElement('div');
        left.style.cssText = 'display:flex;flex-direction:column;gap:3px;min-width:0';
        const lbl = document.createElement('span');
        lbl.textContent = opt.label || opt.height || 'Video';
        lbl.style.cssText = 'font-size:12px;font-weight:500;color:#f1f5f9;white-space:nowrap;overflow:hidden;text-overflow:ellipsis';
        left.appendChild(lbl);
        if (opt.recommended) {{
          const rec = document.createElement('span');
          rec.textContent = '★ Rekomendasi';
          rec.style.cssText = 'display:inline-block;width:fit-content;font-size:10px;font-weight:600;color:#34d399;background:rgba(16,185,129,0.14);border:1px solid rgba(16,185,129,0.4);border-radius:999px;padding:1px 7px';
          left.appendChild(rec);
        }}

        const badge = document.createElement('span');
        badge.textContent = opt.height || 'Auto';
        badge.style.cssText = 'flex-shrink:0;font-size:11px;font-weight:700;color:#e0f2fe;background:#0284c7;border-radius:999px;padding:2px 9px';

        row.appendChild(left);
        row.appendChild(badge);
        row.addEventListener('click', (ev) => {{
          ev.stopPropagation();
          triggerOptionDownload(opt, title, targetUrl);
        }});
        mList.appendChild(row);
      }});
    }}

    function showStatusMsg(text, targetUrl, isError) {{
      while (mList.firstChild) mList.removeChild(mList.firstChild);
      const wrap = document.createElement('div');
      wrap.style.cssText = 'padding:12px;text-align:center;font-size:11.5px;color:' + (isError ? '#f87171' : '#94a3b8');
      const sp = document.createElement('div');
      sp.textContent = text;
      wrap.appendChild(sp);
      if (isError) {{
        const btns = document.createElement('div');
        btns.style.cssText = 'display:flex;gap:6px;justify-content:center;margin-top:8px';
        const retry = document.createElement('button');
        retry.type = 'button';
        retry.textContent = 'Coba Lagi';
        retry.style.cssText = 'padding:4px 10px;font-size:11px;border:1px solid rgba(148,163,184,0.35);border-radius:6px;background:rgba(30,41,59,0.9);color:#f1f5f9;cursor:pointer';
        retry.addEventListener('click', (ev) => {{
          ev.stopPropagation();
          delete __phyProbeCache[targetUrl];
          fetchPhyDmQualities();
        }});
        const directBtn = document.createElement('button');
        directBtn.type = 'button';
        directBtn.textContent = 'Kirim Langsung';
        directBtn.style.cssText = 'padding:4px 10px;font-size:11px;border:none;border-radius:6px;background:#0284c7;color:#fff;font-weight:600;cursor:pointer';
        directBtn.addEventListener('click', (ev) => {{
          ev.stopPropagation();
          triggerOptionDownload({{ format_id: 'bestvideo+bestaudio/b/best' }}, document.title || 'Web Video', targetUrl);
        }});
        btns.appendChild(retry);
        btns.appendChild(directBtn);
        wrap.appendChild(btns);
      }}
      mList.appendChild(wrap);
    }}

    function fetchPhyDmQualities() {{
      const targetUrl = getTargetVideoUrl();
      if (__phyProbeCache[targetUrl]) {{
        renderQualityOptions(__phyProbeCache[targetUrl].options, __phyProbeCache[targetUrl].title, targetUrl);
        return;
      }}
      mFilename.style.display = 'none';
      showStatusMsg('Memeriksa resolusi yang tersedia...', targetUrl, false);
      if (!(window.chrome && window.chrome.runtime && window.chrome.runtime.sendMessage)) {{
        showStatusMsg('Bridge PhyDM tidak tersedia di frame ini.', targetUrl, true);
        return;
      }}
      window.chrome.runtime.sendMessage({{
        type: 'PROBE_MEDIA',
        url: targetUrl,
        referer: location.href
      }}, (resp) => {{
        if (resp && resp.success && resp.data && resp.data.success && Array.isArray(resp.data.options) && resp.data.options.length > 0) {{
          __phyProbeCache[targetUrl] = resp.data;
          renderQualityOptions(resp.data.options, resp.data.title, targetUrl);
          return;
        }}
        window.chrome.runtime.sendMessage({{ type: 'GET_SNIFFED_MEDIA' }}, (sniffResp) => {{
          const items = (sniffResp && sniffResp.success && Array.isArray(sniffResp.items)) ? sniffResp.items : [];
          if (items.length > 0) {{
            const hlsFirst = items.find((m) => m.kind === 'HLS_MASTER')
              || items.find((m) => m.kind === 'HLS' || (m.url && m.url.toLowerCase().includes('.m3u8')));
            const buildSniffOpts = () => {{
              const opts = [];
              items.slice(0, 8).forEach((m, idx) => {{
                const isStream = m.kind && (m.kind.includes('HLS') || m.kind.includes('DASH'));
                if (isStream) {{
                  opts.push({{
                    label: 'Stream #' + (idx + 1) + ' (' + m.kind + ')',
                    height: m.kind,
                    format_id: 'bestvideo+bestaudio/b/best',
                    stream_url: m.url,
                    referer: m.referer || location.href
                  }});
                }} else {{
                  opts.push({{
                    label: 'Direct Video #' + (idx + 1) + ' (MP4)',
                    height: 'MP4',
                    format_id: 'direct',
                    direct_url: m.url,
                    referer: m.referer || location.href
                  }});
                }}
              }});
              return opts;
            }};
            if (hlsFirst && hlsFirst.url && hlsFirst.url !== targetUrl) {{
              window.chrome.runtime.sendMessage({{
                type: 'PROBE_MEDIA',
                url: hlsFirst.url,
                referer: hlsFirst.referer || targetUrl || location.href
              }}, (hlsResp) => {{
                if (hlsResp && hlsResp.success && hlsResp.data && hlsResp.data.success && Array.isArray(hlsResp.data.options) && hlsResp.data.options.length > 0) {{
                  const opts = hlsResp.data.options.map((o) => Object.assign({{}}, o, {{
                    stream_url: hlsFirst.url,
                    referer: hlsFirst.referer || targetUrl || location.href
                  }}));
                  __phyProbeCache[targetUrl] = {{ title: document.title || hlsResp.data.title || 'Web Video', options: opts }};
                  renderQualityOptions(opts, document.title || hlsResp.data.title || 'Web Video', hlsFirst.url);
                }} else {{
                  renderQualityOptions(buildSniffOpts(), document.title || 'Web Video', hlsFirst.url);
                }}
              }});
            }} else {{
              renderQualityOptions(buildSniffOpts(), document.title || 'Web Video', items[0].url || targetUrl);
            }}
          }} else {{
            const reason = (resp && resp.offline)
              ? 'Engine unduhan belum siap'
              : ((resp && resp.data && resp.data.error) || (resp && resp.error) || 'Putar video dulu 1-2 detik lalu klik Coba Lagi agar stream tertangkap');
            showStatusMsg(reason, targetUrl, true);
          }}
        }});
      }});
    }}

    mainBtn.addEventListener('click', (e) => {{
      e.preventDefault();
      e.stopPropagation();
      if (__phyGrabJustDragged) return;
      __phyGrabMenuOpen = !__phyGrabMenuOpen;
      menu.style.display = __phyGrabMenuOpen ? 'block' : 'none';
      if (__phyGrabMenuOpen) {{
        fetchPhyDmQualities();
      }}
    }});

    btnHelp.addEventListener('click', (e) => {{
      e.preventDefault();
      e.stopPropagation();
      __phyGrabMenuOpen = true;
      menu.style.display = 'block';
      mFilename.textContent = 'Phy Download Manager Integration';
      mFilename.style.display = 'block';
      showStatusMsg('Klik Download untuk memilih resolusi video (Auto / 4K / 1080p / 720p / Bridge) dan mengirim ke PhyDM.', getTargetVideoUrl(), false);
    }});

    btnClose.addEventListener('click', (e) => {{
      e.preventDefault();
      e.stopPropagation();
      __phyGrabDismissed = true;
      grab.dataset.dismissed = '1';
      __phyGrabMenuOpen = false;
      menu.style.display = 'none';
      grab.style.display = 'none';
    }});

    document.addEventListener('click', (e) => {{
      if (__phyGrabMenuOpen && !grab.contains(e.target)) {{
        __phyGrabMenuOpen = false;
        menu.style.display = 'none';
      }}
    }});

    grab.appendChild(dragHandle);
    grab.appendChild(mainBtn);
    grab.appendChild(divider);
    grab.appendChild(btnHelp);
    grab.appendChild(btnClose);
    grab.appendChild(menu);

    bar.addEventListener('mouseenter', () => {{
      if (__phyPipHideTimer) {{ clearTimeout(__phyPipHideTimer); __phyPipHideTimer = 0; }}
    }});
    bar.addEventListener('mouseleave', () => {{
      scheduleHidePipBtn();
    }});

    bar.appendChild(btn);
    bar.appendChild(grab);
    document.body.appendChild(bar);
    __phyPipBtn = btn;
    __phyGrabBtn = grab;
    __phyVidBar = bar;
    return bar;
  }}

  let __phyHoverIframe = null;

  function scheduleHidePipBtn(delayMs) {{
    if (__phyPipHideTimer) clearTimeout(__phyPipHideTimer);
    __phyPipHideTimer = setTimeout(() => {{
      __phyPipHideTimer = 0;
      if (FLOATING_VIDEO_GRAB && (__phyPipHoverVideo || __phyHoverIframe)) return;
      if (__phyVidBar) __phyVidBar.style.display = 'none';
    }}, delayMs || 1400);
  }}

  function positionPipBtn(video) {{
    const bar = ensurePipButton();
    if (!bar || !video) return;
    const r = video.getBoundingClientRect();
    if (r.width < 180 || r.height < 110 || r.bottom < 0 || r.top > window.innerHeight) {{
      if (!__phyHoverIframe) bar.style.display = 'none';
      return;
    }}
    __phyPipHoverVideo = video;
    __phyHoverIframe = null;
    if (window !== window.top) {{
      try {{ window.top.postMessage({{ __phy_iframe_has_video: true }}, '*'); }} catch (_) {{}}
    }}
    if (__phyPipBtn) {{
      __phyPipBtn.style.display = 'inline-flex';
      __phyPipBtn.textContent = document.pictureInPictureElement === video ? '✕ Tutup Mini Player' : '⧉ Mini Player';
    }}
    if (__phyGrabBtn) {{
      const hasExtPanel = !!document.querySelector('.idm-video-panel');
      __phyGrabBtn.style.display = (FLOATING_VIDEO_GRAB && !hasExtPanel) ? 'inline-flex' : 'none';
    }}
    bar.style.left = Math.max(8, Math.min(window.innerWidth - 230, r.left + 12)) + 'px';
    bar.style.top = Math.max(8, Math.min(window.innerHeight - 40, r.top + 12)) + 'px';
    bar.style.display = 'inline-flex';
    if (__phyPipHideTimer) {{ clearTimeout(__phyPipHideTimer); __phyPipHideTimer = 0; }}
  }}

  function positionIframeGrabBtn(iframe) {{
    if (!FLOATING_VIDEO_GRAB || window !== window.top || window.__phyChildHasVideoBar) return;
    const bar = ensurePipButton();
    if (!bar || !iframe) return;
    const r = iframe.getBoundingClientRect();
    if (r.width < 320 || r.height < 200 || r.bottom < 0 || r.top > window.innerHeight) {{
      return;
    }}
    __phyPipHoverVideo = null;
    __phyHoverIframe = iframe;
    if (__phyPipBtn) __phyPipBtn.style.display = 'none';
    if (__phyGrabBtn) {{
      if (__phyGrabBtn.dataset.dismissed === '1') return;
      __phyGrabBtn.style.display = 'inline-flex';
    }}
    if (!__phyGrabBtn || __phyGrabBtn.dataset.dragged !== '1') {{
      const pw = (bar.offsetWidth && bar.offsetWidth > 80) ? bar.offsetWidth : 168;
      bar.style.left = Math.max(8, Math.min(window.innerWidth - pw - 10, r.right - pw - 10)) + 'px';
      bar.style.top = Math.max(8, Math.min(window.innerHeight - 40, r.top + 10)) + 'px';
    }}
    bar.style.display = 'inline-flex';
  }}

  function findBestPlayerIframe() {{
    if (window !== window.top) return null;
    const frames = Array.from(document.getElementsByTagName('iframe'));
    let best = null;
    let bestArea = 0;
    for (const f of frames) {{
      const s = (f.src || '').toLowerCase();
      if (!s || s.startsWith('about:') || /doubleclick|googlesyndication|recaptcha|hcaptcha|turnstile|facebook\.com\/plugins/.test(s)) continue;
      const r = f.getBoundingClientRect();
      if (r.width < 320 || r.height < 200 || r.bottom < 40 || r.top > window.innerHeight - 40) continue;
      const area = r.width * r.height;
      if (area > bestArea) {{
        bestArea = area;
        best = f;
      }}
    }}
    return best;
  }}

  function scanVideoOverlay() {{
    if (document.visibilityState === 'hidden') return;
    const v = findBestVideo(true) || findBestVideo(false);
    if (v && (FLOATING_VIDEO_GRAB || !v.paused)) {{
      positionPipBtn(v);
      return;
    }}
    if (FLOATING_VIDEO_GRAB && window === window.top && !window.__phyChildHasVideoBar) {{
      const f = findBestPlayerIframe();
      if (f) {{
        positionIframeGrabBtn(f);
        return;
      }}
    }}
    if (__phyVidBar && !__phyPipHideTimer) {{
      __phyVidBar.style.display = 'none';
      __phyPipHoverVideo = null;
      __phyHoverIframe = null;
    }}
  }}
  setInterval(scanVideoOverlay, 1200);

  function wireVideoElement(v) {{
    if (!v || v.tagName !== 'VIDEO') return;
    try {{
      v.disablePictureInPicture = false;
      if ('autoPictureInPicture' in v) v.autoPictureInPicture = true;
    }} catch (_) {{}}
  }}

  document.addEventListener('play', (e) => {{
    if (e.target && e.target.tagName === 'VIDEO') {{
      __phyActiveVideo = e.target;
      wireVideoElement(e.target);
      try {{
        if ('mediaSession' in navigator && navigator.mediaSession.setActionHandler) {{
          navigator.mediaSession.setActionHandler('enterpictureinpicture', () => {{
            window.__PHY_ENTER_PIP__();
          }});
        }}
      }} catch (_) {{}}
      reportVideoState();
      if (FLOATING_VIDEO_GRAB) {{
        positionPipBtn(e.target);
        scheduleHidePipBtn(2500);
      }}
    }}
  }}, true);
  document.addEventListener('playing', (e) => {{
    if (e.target && e.target.tagName === 'VIDEO') {{
      __phyActiveVideo = e.target;
      wireVideoElement(e.target);
      reportVideoState();
    }}
  }}, true);
  document.addEventListener('pause', (e) => {{
    if (e.target && e.target.tagName === 'VIDEO') setTimeout(reportVideoState, 120);
  }}, true);
  document.addEventListener('ended', (e) => {{
    if (e.target && e.target.tagName === 'VIDEO') setTimeout(reportVideoState, 120);
  }}, true);
  document.addEventListener('enterpictureinpicture', () => reportVideoState(), true);
  document.addEventListener('leavepictureinpicture', () => reportVideoState(), true);

  let __phyPipLastScan = 0;
  document.addEventListener('mousemove', (e) => {{
    const t = e.target;
    if (t === __phyVidBar || t === __phyPipBtn || t === __phyGrabBtn) return;
    let vid = (t && t.tagName === 'VIDEO') ? t : null;
    if (!vid) {{
      const now = performance.now();
      if (now - __phyPipLastScan < 80) return;
      __phyPipLastScan = now;
      if (!document.getElementsByTagName('video').length && !document.getElementsByTagName('iframe').length) return;
      const vids = collectVideos();
      for (const v of vids) {{
        const r = v.getBoundingClientRect();
        if (r.width >= 180 && r.height >= 110 && e.clientX >= r.left && e.clientX <= r.right && e.clientY >= r.top && e.clientY <= r.bottom) {{
          vid = v;
          break;
        }}
      }}
    }}
    if (vid && vid.readyState >= 1) {{
      positionPipBtn(vid);
      scheduleHidePipBtn();
    }}
  }}, {{ passive: true }});

  // ---- Sleek Modern Scrollbar for Web Pages ----
  function applyModernScrollbar() {{
    try {{
      const css = `
        *, *::before, *::after {{
          scrollbar-width: auto !important;
          scrollbar-color: auto !important;
        }}
        ::-webkit-scrollbar, *::-webkit-scrollbar {{
          width: 5px !important;
          height: 5px !important;
        }}
        ::-webkit-scrollbar-track, *::-webkit-scrollbar-track {{
          background: transparent !important;
        }}
        ::-webkit-scrollbar-thumb, *::-webkit-scrollbar-thumb {{
          background: rgba(148, 163, 184, 0.34) !important;
          border-radius: 999px !important;
          border: none !important;
        }}
        ::-webkit-scrollbar-thumb:hover, *::-webkit-scrollbar-thumb:hover {{
          background: rgba(148, 163, 184, 0.62) !important;
        }}
        ::-webkit-scrollbar-corner, *::-webkit-scrollbar-corner {{
          background: transparent !important;
        }}
        ::-webkit-scrollbar-button, *::-webkit-scrollbar-button {{
          display: none !important;
          width: 0 !important;
          height: 0 !important;
        }}
      `;
      if (!window.__PHY_SB_SHEET__ && typeof CSSStyleSheet !== 'undefined' && document.adoptedStyleSheets) {{
        try {{
          const sheet = new CSSStyleSheet();
          sheet.replaceSync(css);
          document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
          window.__PHY_SB_SHEET__ = true;
        }} catch (_) {{}}
      }}
      if (document.getElementById('__phy_scrollbar_css')) return;
      const mount = document.head || document.documentElement;
      if (!mount) return;
      const style = document.createElement('style');
      style.id = '__phy_scrollbar_css';
      style.textContent = css;
      mount.appendChild(style);
    }} catch (_) {{}}
  }}

  // ---- Compact Clipboard Image Upload Modal (when clicking <input type="file"> with an image in clipboard) ----
  (function() {{
    const origInputClick = HTMLInputElement.prototype.click;
    const bypassSet = new WeakSet();
    let activeModal = null;

    function acceptsImage(input) {{
      if (!input || input.tagName !== 'INPUT' || input.type !== 'file') return false;
      if (input.disabled || input.webkitdirectory) return false;
      const acc = String(input.getAttribute('accept') || '').trim().toLowerCase();
      if (!acc || acc.includes('*/*') || acc.includes('image')) return true;
      return /\.(png|jpe?g|webp|gif|bmp|avif)\b/.test(acc);
    }}

    function triggerNativePicker(input) {{
      bypassSet.add(input);
      try {{
        origInputClick.call(input);
      }} finally {{
        setTimeout(() => bypassSet.delete(input), 120);
      }}
    }}

    function closeModal() {{
      if (activeModal && activeModal.parentNode) {{
        activeModal.parentNode.removeChild(activeModal);
      }}
      activeModal = null;
    }}

    function injectClipboardImage(input, dataUrl, mime) {{
      const applyBlob = (blob) => {{
        try {{
          if (!blob) {{
            triggerNativePicker(input);
            return;
          }}
          const file = new File([blob], 'clipboard-' + Date.now() + '.png', {{
            type: 'image/png',
            lastModified: Date.now()
          }});
          const dt = new DataTransfer();
          dt.items.add(file);
          input.files = dt.files;
          input.dispatchEvent(new Event('input', {{ bubbles: true, composed: true }}));
          input.dispatchEvent(new Event('change', {{ bubbles: true, composed: true }}));
        }} catch (_) {{
          triggerNativePicker(input);
        }}
      }};

      if (mime === 'image/png') {{
        fetch(dataUrl).then((r) => r.blob()).then(applyBlob).catch(() => triggerNativePicker(input));
        return;
      }}

      // Convert BMP (CF_DIB) to universal PNG via offscreen canvas
      const img = new Image();
      img.onload = () => {{
        try {{
          const c = document.createElement('canvas');
          c.width = img.naturalWidth || img.width || 1;
          c.height = img.naturalHeight || img.height || 1;
          const ctx = c.getContext('2d');
          ctx.drawImage(img, 0, 0);
          c.toBlob((blob) => applyBlob(blob), 'image/png');
        }} catch (_) {{
          triggerNativePicker(input);
        }}
      }};
      img.onerror = () => triggerNativePicker(input);
      img.src = dataUrl;
    }}

    function openClipboardUploadModal(input, clip) {{
      closeModal();
      const mount = document.body || document.documentElement;
      if (!mount) {{
        triggerNativePicker(input);
        return;
      }}

      const overlay = document.createElement('div');
      overlay.id = '__phy_clip_upload_modal';
      overlay.style.cssText = [
        'position:fixed', 'inset:0', 'z-index:2147483647',
        'background:rgba(5,8,16,0.52)', 'backdrop-filter:blur(5px)', '-webkit-backdrop-filter:blur(5px)',
        'display:flex', 'align-items:center', 'justify-content:center',
        'font-family:Inter,-apple-system,BlinkMacSystemFont,Segoe UI,Roboto,sans-serif'
      ].join(';');

      const card = document.createElement('div');
      card.style.cssText = [
        'width:308px', 'max-width:92vw', 'background:rgba(15,23,42,0.97)',
        'border:1px solid rgba(148,163,184,0.28)', 'border-radius:14px',
        'box-shadow:0 20px 50px rgba(0,0,0,0.65)', 'color:#f1f5f9',
        'padding:14px', 'box-sizing:border-box', 'display:flex', 'flex-direction:column', 'gap:10px'
      ].join(';');

      const head = document.createElement('div');
      head.style.cssText = 'display:flex;align-items:center;justify-content:space-between;gap:8px';
      const title = document.createElement('div');
      title.textContent = '📋 Upload Gambar';
      title.style.cssText = 'font-size:13.5px;font-weight:700;color:#f8fafc';
      const xBtn = document.createElement('button');
      xBtn.type = 'button';
      xBtn.textContent = '×';
      xBtn.style.cssText = 'width:24px;height:24px;border:none;border-radius:6px;background:rgba(148,163,184,0.14);color:#cbd5e1;font-size:16px;font-weight:700;cursor:pointer;line-height:1';
      xBtn.onclick = () => closeModal();
      head.appendChild(title);
      head.appendChild(xBtn);

      const previewBox = document.createElement('div');
      previewBox.style.cssText = 'position:relative;width:100%;height:142px;border-radius:10px;background:rgba(2,6,23,0.75);border:1px solid rgba(148,163,184,0.18);display:flex;align-items:center;justify-content:center;overflow:hidden';
      const previewImg = document.createElement('img');
      previewImg.src = clip.data_url;
      previewImg.alt = 'Clipboard preview';
      previewImg.style.cssText = 'max-width:100%;max-height:100%;object-fit:contain;display:block';
      previewBox.appendChild(previewImg);

      if (clip.width && clip.height) {{
        const dim = document.createElement('span');
        dim.textContent = clip.width + ' × ' + clip.height;
        dim.style.cssText = 'position:absolute;right:6px;bottom:6px;padding:2px 7px;border-radius:999px;background:rgba(15,23,42,0.85);border:1px solid rgba(148,163,184,0.28);font-size:10px;font-weight:600;color:#38bdf8';
        previewBox.appendChild(dim);
      }}

      const btnPaste = document.createElement('button');
      btnPaste.type = 'button';
      btnPaste.textContent = '📋 Pakai Gambar Clipboard';
      btnPaste.style.cssText = 'width:100%;padding:9px 12px;border:none;border-radius:9px;background:linear-gradient(135deg,#0284c7,#2563eb);color:#fff;font-size:12.5px;font-weight:700;cursor:pointer;box-shadow:0 4px 14px rgba(37,99,235,0.35)';
      btnPaste.onclick = () => {{
        closeModal();
        injectClipboardImage(input, clip.data_url, clip.mime || 'image/bmp');
      }};

      const btnBrowse = document.createElement('button');
      btnBrowse.type = 'button';
      btnBrowse.textContent = '📁 Pilih File dari Komputer';
      btnBrowse.style.cssText = 'width:100%;padding:8px 12px;border:1px solid rgba(148,163,184,0.28);border-radius:9px;background:rgba(30,41,59,0.88);color:#e2e8f0;font-size:12.5px;font-weight:600;cursor:pointer';
      btnBrowse.onclick = () => {{
        closeModal();
        triggerNativePicker(input);
      }};

      card.appendChild(head);
      card.appendChild(previewBox);
      card.appendChild(btnPaste);
      card.appendChild(btnBrowse);
      overlay.appendChild(card);

      overlay.addEventListener('click', (ev) => {{
        if (ev.target === overlay) closeModal();
      }});
      const onEsc = (ev) => {{
        if (ev.key === 'Escape') {{
          closeModal();
          document.removeEventListener('keydown', onEsc, true);
        }}
      }};
      document.addEventListener('keydown', onEsc, true);

      mount.appendChild(overlay);
      activeModal = overlay;
    }}

    function handleFileInputIntent(input) {{
      if (!(window.chrome && window.chrome.runtime && window.chrome.runtime.sendMessage)) {{
        triggerNativePicker(input);
        return;
      }}
      let done = false;
      const fallbackTimer = setTimeout(() => {{
        if (!done) {{
          done = true;
          triggerNativePicker(input);
        }}
      }}, 350);
      window.chrome.runtime.sendMessage({{ type: 'GET_CLIPBOARD_IMAGE' }}, (resp) => {{
        if (done) return;
        done = true;
        clearTimeout(fallbackTimer);
        if (resp && resp.success && resp.has_image && resp.data_url) {{
          openClipboardUploadModal(input, resp);
        }} else {{
          triggerNativePicker(input);
        }}
      }});
    }}

    document.addEventListener('click', (e) => {{
      const t = e.target;
      if (!t || t.tagName !== 'INPUT' || t.type !== 'file') return;
      if (bypassSet.has(t)) return;
      if (!acceptsImage(t)) return;
      e.preventDefault();
      e.stopPropagation();
      handleFileInputIntent(t);
    }}, true);

    HTMLInputElement.prototype.click = function() {{
      if (this && this.type === 'file' && !bypassSet.has(this) && acceptsImage(this)) {{
        handleFileInputIntent(this);
        return;
      }}
      return origInputClick.apply(this, arguments);
    }};
  }})();
}})();"#
    )
}

/// Lightweight initialization script for Global Web Panels (applies sleek modern scrollbar).
pub fn panel_init_script() -> &'static str {
    r#"(function() {
  if (window.__PHY_PANEL_INIT__) return;
  window.__PHY_PANEL_INIT__ = true;
  function applyModernScrollbar() {
    try {
      const css = `
        *, *::before, *::after {
          scrollbar-width: auto !important;
          scrollbar-color: auto !important;
        }
        ::-webkit-scrollbar, *::-webkit-scrollbar {
          width: 5px !important;
          height: 5px !important;
        }
        ::-webkit-scrollbar-track, *::-webkit-scrollbar-track {
          background: transparent !important;
        }
        ::-webkit-scrollbar-thumb, *::-webkit-scrollbar-thumb {
          background: rgba(148, 163, 184, 0.34) !important;
          border-radius: 999px !important;
          border: none !important;
        }
        ::-webkit-scrollbar-thumb:hover, *::-webkit-scrollbar-thumb:hover {
          background: rgba(148, 163, 184, 0.62) !important;
        }
        ::-webkit-scrollbar-corner, *::-webkit-scrollbar-corner {
          background: transparent !important;
        }
        ::-webkit-scrollbar-button, *::-webkit-scrollbar-button {
          display: none !important;
          width: 0 !important;
          height: 0 !important;
        }
      `;
      if (!window.__PHY_SB_SHEET__ && typeof CSSStyleSheet !== 'undefined' && document.adoptedStyleSheets) {
        try {
          const sheet = new CSSStyleSheet();
          sheet.replaceSync(css);
          document.adoptedStyleSheets = [...document.adoptedStyleSheets, sheet];
          window.__PHY_SB_SHEET__ = true;
        } catch (_) {}
      }
      if (document.getElementById('__phy_scrollbar_css')) return;
      const mount = document.head || document.documentElement;
      if (!mount) return;
      const style = document.createElement('style');
      style.id = '__phy_scrollbar_css';
      style.textContent = css;
      mount.appendChild(style);
    } catch (_) {}
  }
  if (document.head || document.documentElement) applyModernScrollbar();
  window.addEventListener('DOMContentLoaded', applyModernScrollbar);
  window.addEventListener('load', applyModernScrollbar);
})();"#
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
