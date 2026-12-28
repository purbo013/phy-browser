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
  let __phyDmSeq = 0;
  window.__PHY_DM_RESOLVE__ = function(reqId, resp) {{
    const cb = __phyDmCbs.get(reqId);
    if (cb) {{
      __phyDmCbs.delete(reqId);
      try {{ cb(resp); }} catch (_) {{}}
    }}
  }};
  if (typeof window.chrome === 'undefined') window.chrome = {{}};
  if (!window.chrome.runtime) window.chrome.runtime = {{}};
  if (!window.chrome.runtime.id) window.chrome.runtime.id = 'phybrowser-ext';
  if (!window.chrome.runtime.onMessage) window.chrome.runtime.onMessage = {{ addListener: () => {{}} }};
  if (!window.chrome.runtime.getURL) {{
    window.chrome.runtime.getURL = function(p) {{
      if (String(p || '').includes('icon')) {{
        return "data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 24 24' fill='none' stroke='%2338bdf8' stroke-width='2.2' stroke-linecap='round' stroke-linejoin='round'><path d='M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4'/><polyline points='7 10 12 15 17 10'/><line x1='12' y1='15' x2='12' y2='3'/></svg>";
      }}
      return '';
    }};
  }}
  if (!window.chrome.runtime.sendMessage) {{
    window.chrome.runtime.sendMessage = function(msg, cb) {{
      const reqId = 'dm_' + (++__phyDmSeq) + '_' + Date.now();
      if (typeof cb === 'function') __phyDmCbs.set(reqId, cb);
      post({{ type: 'phy_dm_rpc', req_id: reqId, payload: msg || {{}} }});
    }};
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

  const __adDomainRx = /(doubleclick|googlesyndication|adnxs|exoclick|exosrv|realsrv|exdynsrv|magsrv|adsterra|taboola|outbrain|trafficjunky|juicyads|tsyndicate|adtng|popads|propeller|adcash|hilltopads|clickadu|plugrush|trafficstars|adskeeper|mgid|traffichaus|thaudray|xlirdr|xlivrdr|mnaspm|contentabc|mbsrv2|twinrdsrv|crakrevenue|awempire|bngpt|stripst|jerkmate|chaturbate|stripchat|bongacams|livejasmin|cam4|streamate)/i;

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
    if (!ADBLOCK || ADBLOCK_LEVEL < 2) return;
    try {{
      // 1. Auto-click video ad skip buttons
      const skipBtns = document.querySelectorAll(
        '.ytp-skip-ad-button, .ytp-ad-skip-button, .ytp-ad-skip-button-modern, [class*="skip-ad" i], [class*="skipAd" i], #skip-ad, .ad-skip'
      );
      skipBtns.forEach((b) => {{ try {{ if (b.offsetParent !== null) b.click(); }} catch (_) {{}} }});

      // 2. Hide ad iframes (by ad domain OR standard IAB banner size)
      document.querySelectorAll('iframe').forEach((f) => {{
        const s = (f.src || '') + ' ' + (f.id || '') + ' ' + (f.className || '') + ' ' + (f.name || '');
        if (__adDomainRx.test(s)) {{
          hideAdNode(f);
          return;
        }}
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
        .ad-banner, .ad-container, .sponsored-ad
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
        .video-ad, .video-ads, .ytp-ad-module, .ytp-ad-overlay-container,
        .vjs-ad-playing .vjs-ad-overlay, .ima-ad-container,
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

      if (ADBLOCK_LEVEL >= 2) {{
        sweepDynamicAds();
        const obsRoot = document.body || document.documentElement;
        if (!__phyAdObserver && obsRoot) {{
          __phyAdObserver = new MutationObserver(() => {{
            if (document.hidden || __phyAdSweepTimer) return;
            __phyAdSweepTimer = setTimeout(() => {{
              __phyAdSweepTimer = 0;
              if (!document.hidden) sweepDynamicAds();
            }}, 400);
          }});
          __phyAdObserver.observe(obsRoot, {{ childList: true, subtree: true }});
        }}
      }} else if (__phyAdObserver) {{
        __phyAdObserver.disconnect();
        __phyAdObserver = null;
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
      __phyGrabBtn.style.display = FLOATING_VIDEO_GRAB ? 'inline-flex' : 'none';
    }}
  }};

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

    const grab = document.createElement('button');
    grab.id = '__phy_grab_btn';
    grab.type = 'button';
    grab.textContent = '⬇ Grab Video';
    grab.title = 'Unduh video ini lewat Phy Download Manager';
    grab.style.cssText = baseBtnCss + ';border-color:rgba(16,185,129,0.5);background:rgba(6,78,59,0.90)';
    grab.style.display = FLOATING_VIDEO_GRAB ? 'inline-flex' : 'none';
    grab.addEventListener('mouseenter', () => {{ grab.style.background = 'rgba(16,185,129,0.95)'; }});
    grab.addEventListener('mouseleave', () => {{ grab.style.background = 'rgba(6,78,59,0.90)'; }});
    grab.addEventListener('click', (e) => {{
      e.preventDefault();
      e.stopPropagation();
      const target = __phyPipHoverVideo || findBestVideo(true) || findBestVideo(false);
      let direct = '';
      try {{
        const s = target ? (target.currentSrc || target.src || '') : '';
        if (s && (s.startsWith('http://') || s.startsWith('https://'))) direct = s;
      }} catch (_) {{}}
      post({{
        type: 'phydm_grab_video',
        url: direct || location.href,
        page_url: location.href,
        title: document.title || ''
      }});
      const prev = grab.textContent;
      grab.textContent = '✓ Dikirim';
      setTimeout(() => {{ grab.textContent = prev; }}, 1200);
    }});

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

  function scheduleHidePipBtn(delayMs) {{
    if (__phyPipHideTimer) clearTimeout(__phyPipHideTimer);
    __phyPipHideTimer = setTimeout(() => {{
      __phyPipHideTimer = 0;
      if (__phyVidBar) __phyVidBar.style.display = 'none';
    }}, delayMs || 1100);
  }}

  function positionPipBtn(video) {{
    const bar = ensurePipButton();
    if (!bar || !video) return;
    const r = video.getBoundingClientRect();
    if (r.width < 180 || r.height < 110 || r.bottom < 0 || r.top > window.innerHeight) {{
      bar.style.display = 'none';
      return;
    }}
    __phyPipHoverVideo = video;
    if (__phyPipBtn) {{
      __phyPipBtn.textContent = document.pictureInPictureElement === video ? '✕ Tutup Mini Player' : '⧉ Mini Player';
    }}
    if (__phyGrabBtn) {{
      __phyGrabBtn.style.display = FLOATING_VIDEO_GRAB ? 'inline-flex' : 'none';
    }}
    bar.style.left = Math.max(8, Math.min(window.innerWidth - 230, r.left + 12)) + 'px';
    bar.style.top = Math.max(8, Math.min(window.innerHeight - 40, r.top + 12)) + 'px';
    bar.style.display = 'inline-flex';
    if (__phyPipHideTimer) {{ clearTimeout(__phyPipHideTimer); __phyPipHideTimer = 0; }}
  }}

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
