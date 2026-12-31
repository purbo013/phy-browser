  const state = {
    profiles: [],
    tabs: [],
    active_profile_id: '',
    active_tab_id: null,
    bookmarks: [],
    history: [],
    notes: [],
    favorite_books: [],
    web_panels: [],
    active_web_panel_id: null,
    passwords: [],
    extensions: [],
    blocker: {
      enabled: true,
      default_mode: 'domain',
      blocked: [],
      whitelist: [],
      keywords: [],
      pending: [],
    },
    blkTab: 'domain',
    blkPendPage: 1,
    blkListPage: 1,
    settings: {
      theme: 'dark',
      tab_layout: 'vertical',
      search_engine: 'google',
      adblock_enabled: true,
      adblock_level: 1,
      ntp_wallpaper: '',
      auto_pip: true,
      auto_sleep_minutes: 10,
      max_active_tabs: 5,
      max_active_profiles: 2,
      sleep_other_profiles_on_switch: true,
      sidebar_collapsed: false,
      sidebar_floating: false,
      profile_rail_autohide: false,
      floating_opacity: 92,
      show_bookmarks_bar: true,
      disable_cache: false,
      restore_session: true,
      ask_save_password: true,
      isolate_per_tab: false,
      dnt_enabled: true,
      region: 'auto',
      proxy_server: '',
      vpn_adapter: '',
    },
    pending_password: null,
    overlay: null, // null | 'vault' | 'bookmarks' | 'history' | 'settings' | 'profile-modal' | 'cmd-palette'
    editingProfileId: null,
    deletingProfileId: null,
    switchingProfileId: null,
    draggingProfileId: null,
    editingPasswordId: null,
    editingBookmarkId: null,
    editingNoteId: null,
    editingFavBookId: null,
    editingWebPanelId: null,
    ctxBookmark: null,
    lan: {
      device_name: '',
      tcp_port: 45889,
      has_pin: false,
      peers: [],
      items: [],
      selectedPeerKey: '',
      unread: false,
    },
    selectedEmoji: '🚀',
    selectedColor: '#6366f1',
    revealedPwIds: new Set(),
    quickMenuOpen: false,
    blockerOpen: false,
  };

  const APP_ICON_URI = '__PHY_ICON_URI__';
  const EMOJIS = [
    '🏠', '💼', '💬', '🚀', '🎨', '🛒', '🎮', '📚',
    '💳', '🧪', '🌐', '⚡', '🔒', '🦊', '🧠', '🎵',
    '🎬', '📷', '🎧', '💻', '📱', '🖥️', '⚙️', '🛠️',
    '🔥', '⭐', '💎', '👑', '🌸', '🍀', '🌙', '☀️',
    '🐱', '🐶', '🐼', '🐯', '🦁', '🐉', '🦋', '🦉',
    '🎯', '🏆', '🎭', '✈️', '☕', '🍕', '🛡️', '👾',
  ];
  const COLORS = ['#6366f1', '#10b981', '#ec4899', '#f59e0b', '#06b6d4', '#8b5cf6', '#ef4444', '#14b8a6', '#f97316', '#3b82f6'];

  const $ = (id) => document.getElementById(id);

  function send(cmdObj) {
    try {
      window.ipc.postMessage(JSON.stringify(cmdObj));
    } catch (e) {
      console.error('IPC error:', e);
    }
  }

  window.addEventListener('error', (e) => {
    try {
      const el = document.getElementById('toast');
      if (el) {
        el.textContent = 'UI Error: ' + (e.message || 'unknown');
        el.classList.remove('hidden');
      }
    } catch (_) {}
    send({
      cmd: 'log_js_error',
      message: e.message || String(e),
      source: e.filename || '',
      line: e.lineno || 0,
    });
  });
  window.addEventListener('unhandledrejection', (e) => {
    send({
      cmd: 'log_js_error',
      message: String(e.reason || 'Unhandled promise rejection'),
      source: 'promise',
      line: 0,
    });
  });

  function showToast(msg) {
    const el = $('toast');
    el.textContent = msg;
    el.classList.remove('hidden');
    clearTimeout(showToast._t);
    showToast._t = setTimeout(() => el.classList.add('hidden'), 2400);
  }

  function copyText(text) {
    if (!text) return;
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).catch(() => fallbackCopy(text));
    } else {
      fallbackCopy(text);
    }
  }

  function fallbackCopy(text) {
    const ta = document.createElement('textarea');
    ta.value = text;
    ta.style.position = 'fixed';
    ta.style.opacity = '0';
    document.body.appendChild(ta);
    ta.focus();
    ta.select();
    try { document.execCommand('copy'); } catch (_) {}
    document.body.removeChild(ta);
  }

  function escapeHtml(s) {
    return String(s || '')
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');
  }

  function extractDomain(url) {
    try {
      if (!url || url.startsWith('phy://')) return '';
      return new URL(url).hostname;
    } catch {
      return '';
    }
  }

  function getMonogramParts(name) {
    const clean = (name || 'P').trim();
    const first = (clean.charAt(0) || 'P').toUpperCase();
    const second = clean.length >= 2 ? clean.charAt(1).toLowerCase() : '';
    return { first, second };
  }

  function getProfileDisplayIcon(prof) {
    if (!prof) return 'P';
    if (prof.icon && prof.icon.trim() !== '') return prof.icon;
    const { first, second } = getMonogramParts(prof.name);
    return first + second;
  }

  function getProfileIconHtml(prof) {
    if (!prof) return 'P';
    if (prof.icon && prof.icon.trim() !== '') return escapeHtml(prof.icon);
    const { first, second } = getMonogramParts(prof.name);
    return `<span class="mono-badge"><span class="mono-first">${escapeHtml(first)}</span>${second ? `<span class="mono-second">${escapeHtml(second)}</span>` : ''}</span>`;
  }

  function getActiveProfile() {
    return state.profiles.find((p) => p.id === state.active_profile_id) || state.profiles[0] || null;
  }

  function getActiveTab() {
    return state.tabs.find((t) => t.id === state.active_tab_id) || null;
  }

  const MODAL_OVERLAYS = new Set([
    'profile-modal',
    'cmd-palette',
    'bookmark-modal',
    'bm-folder-modal',
    'delete-profile-modal',
    'switch-profile-modal',
    'vault-unlock-modal',
    'web-panel-modal',
    'tab-group-modal',
  ]);

  function isContentVisible() {
    if (state.overlay && state.overlay !== 'blocker' && !MODAL_OVERLAYS.has(state.overlay)) return false;
    const tab = getActiveTab();
    if (!tab) return false;
    if (!tab.url || tab.url.startsWith('phy://')) return false;
    return true;
  }

  let _lastLayoutKey = '';
  function syncViewportLayout(force) {
    const host = $('viewport-host');
    if (!host) return;
    const vw = window.innerWidth;
    const vh = window.innerHeight;
    if (vw <= 0 || vh <= 0) return;
    const rect = host.getBoundingClientRect();
    const cutouts = [];
    const rail = $('profile-rail');
    if (state.settings.profile_rail_autohide && rail && rail.classList.contains('rail-open')) {
      const rw = rail.offsetWidth || 56;
      if (rw > 0 && vh > 0) {
        cutouts.push({ x: 0, y: 0, width: rw, height: vh, sharp: true });
      }
    }
    const pushRoundedCutout = (el) => {
      if (!el || el.classList.contains('hidden')) return;
      const r = el.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        cutouts.push({ x: r.left - 1, y: r.top - 1, width: r.width + 2, height: r.height + 2 });
      }
    };
    const sb = $('tab-sidebar');
    if (sb && sb.classList.contains('floating') && !sb.classList.contains('collapsed') && state.settings.tab_layout !== 'horizontal') {
      pushRoundedCutout(sb);
    }
    pushRoundedCutout($('network-menu-popover'));
    pushRoundedCutout($('ext-menu-popover'));
    pushRoundedCutout($('bm-folder-popover'));
    pushRoundedCutout($('bm-ctx-menu'));
    const omniDd = $('omnibox-dropdown');
    if (omniDd && !omniDd.classList.contains('hidden')) {
      const omni = $('omnibox-wrap');
      if (omni) {
        const or = omni.getBoundingClientRect();
        if (or.width > 0) {
          omniDd.style.left = `${Math.round(or.left)}px`;
          omniDd.style.top = `${Math.round(or.bottom + 6)}px`;
          omniDd.style.width = `${Math.round(or.width)}px`;
        }
      }
      pushRoundedCutout(omniDd);
    }
    if (state.overlay && MODAL_OVERLAYS.has(state.overlay)) {
      const mEl = $(`view-${state.overlay}`);
      if (mEl && !mEl.classList.contains('hidden')) {
        if (state.overlay === 'cmd-palette') {
          const omni = $('omnibox-wrap');
          const card = mEl.querySelector('.cmd-card');
          if (omni && card) {
            const or = omni.getBoundingClientRect();
            if (or.width > 0) {
              card.style.left = `${Math.round(or.left)}px`;
              card.style.top = `${Math.round(or.bottom + 6)}px`;
              card.style.width = `${Math.round(or.width)}px`;
            }
          }
        }
        pushRoundedCutout(mEl.querySelector('.modal-card, .palette-card, .cmd-card'));
      }
    }
    let panel_rect = null;
    const wpDrawer = $('web-panel-drawer');
    const wpVp = $('web-panel-viewport');
    const showPanel = state.active_web_panel_id && wpDrawer && !wpDrawer.classList.contains('hidden') && wpVp && (!state.overlay || state.overlay === 'blocker' || MODAL_OVERLAYS.has(state.overlay));
    if (showPanel) {
      const pr = wpVp.getBoundingClientRect();
      if (pr.width > 1 && pr.height > 1) {
        panel_rect = { x: pr.left, y: pr.top, width: pr.width, height: pr.height, sharp: true };
      }
    }
    const payload = {
      cmd: 'update_layout',
      x: rect.left,
      y: rect.top,
      width: Math.max(0, rect.width),
      height: Math.max(0, rect.height),
      vw,
      vh,
      cutouts,
      panel_rect,
      content_visible: isContentVisible(),
    };
    const key = JSON.stringify(payload);
    if (!force && key === _lastLayoutKey) return;
    _lastLayoutKey = key;
    send(payload);
  }

  let _layoutRaf = 0;
  function scheduleViewportLayoutSync(force) {
    if (force) {
      if (_layoutRaf) {
        cancelAnimationFrame(_layoutRaf);
        _layoutRaf = 0;
      }
      syncViewportLayout(true);
      return;
    }
    if (_layoutRaf) return;
    _layoutRaf = requestAnimationFrame(() => {
      _layoutRaf = 0;
      syncViewportLayout(false);
    });
  }
  window.__PHY_SYNC_LAYOUT__ = () => scheduleViewportLayoutSync(false);

  function openOverlay(name) {
    if (name === 'vault' && state.settings.vault_passcode_hash && !state.vaultUnlocked) {
      state.overlay = 'vault-unlock-modal';
      send({ cmd: 'set_content_blur', blurred: true });
      renderOverlays();
      syncViewportLayout();
      if ($('vum-pass-input')) {
        $('vum-pass-input').value = '';
        setTimeout(() => $('vum-pass-input').focus(), 30);
      }
      if ($('vum-pass-error')) {
        $('vum-pass-error').classList.add('hidden');
        $('vum-pass-error').textContent = '';
      }
      return;
    }
    state.overlay = name;
    send({ cmd: 'set_content_blur', blurred: MODAL_OVERLAYS.has(name) });
    if (name === 'history') send({ cmd: 'request_history' });
    if (name === 'favbooks') send({ cmd: 'request_favorite_books' });
    if (name === 'bookmarks') send({ cmd: 'request_bookmarks' });
    if (name === 'cmd-palette') {
      if (!(state.favorite_books || []).length) send({ cmd: 'request_favorite_books' });
      send({ cmd: 'request_bookmarks' });
    }
    renderOverlays();
    syncViewportLayout();
    setTimeout(() => scheduleViewportLayoutSync(false), 240);
  }

  function closeOverlay() {
    if (state.overlay && MODAL_OVERLAYS.has(state.overlay)) {
      send({ cmd: 'set_content_blur', blurred: false });
    }
    state.overlay = null;
    state.vaultUnlocked = false;
    renderOverlays();
    syncViewportLayout();
  }

  function renderAll() {
    const prof = getActiveProfile();
    const tab = getActiveTab();

    // Theme & dynamic profile accent
    document.documentElement.setAttribute('data-theme', state.settings.theme || 'dark');
    if (prof) {
      document.documentElement.style.setProperty('--accent', prof.color);
      document.documentElement.style.setProperty('--accent-soft', hexToRgba(prof.color, 0.16));
    }

    const railAutoHide = !!state.settings.profile_rail_autohide;
    $('app').classList.toggle('rail-autohide', railAutoHide);
    $('profile-rail').classList.toggle('autohide', railAutoHide);
    $('profile-rail-hotzone').classList.toggle('hidden', !railAutoHide);
    if (!railAutoHide) $('profile-rail').classList.remove('rail-open');

    // Tab Layout: vertical (sidebar) vs horizontal (top strip)
    const isHorizontal = state.settings.tab_layout === 'horizontal';
    const isFloating = !isHorizontal && !!state.settings.sidebar_floating;
    $('horizontal-tabbar').classList.toggle('hidden', !isHorizontal);
    $('tab-sidebar').classList.toggle('floating', isFloating);
    $('tab-sidebar').classList.toggle('collapsed', isHorizontal || !!state.settings.sidebar_collapsed);
    $('btn-toggle-sidebar').classList.toggle('hidden', isHorizontal);

    // Bookmarks bar toggle
    const showBmBar = state.settings.show_bookmarks_bar !== false;
    $('bookmarks-bar').classList.toggle('hidden', !showBmBar);

    applyNtpWallpaper();
    renderQuickMenu();
    renderBlockerFloating();
    if (typeof renderNetworkMenu === 'function') renderNetworkMenu();
    if (typeof renderIpPill === 'function') renderIpPill();

    // Region selector
    const activeRegion = state.settings.region || 'auto';
    $('region-select').value = activeRegion;
    $('region-select').classList.toggle('spoofed', activeRegion !== 'auto');

    renderProfiles();
    if (typeof renderWebPanels === 'function') renderWebPanels();
    renderSidebar(prof, tab);
    if (isHorizontal) renderHorizontalTabbar(prof, tab);
    if (showBmBar) renderBookmarksBar(prof);
    renderTopbar(prof, tab);
    renderSavePasswordBanner();
    renderOverlays();
    syncViewportLayout();
  }

  function renderTabsOnly() {
    const prof = getActiveProfile();
    const tab = getActiveTab();
    const isHorizontal = state.settings.tab_layout === 'horizontal';
    renderSidebar(prof, tab);
    if (isHorizontal) renderHorizontalTabbar(prof, tab);
    renderTopbar(prof, tab);
    if (!state.overlay && (!tab || !tab.url || tab.url.startsWith('phy://'))) {
      renderOverlays();
    }
    scheduleViewportLayoutSync();
  }

  function hexToRgba(hex, alpha) {
    const h = (hex || '#6366f1').replace('#', '');
    if (h.length !== 6) return `rgba(99,102,241,${alpha})`;
    const r = parseInt(h.slice(0, 2), 16);
    const g = parseInt(h.slice(2, 4), 16);
    const b = parseInt(h.slice(4, 6), 16);
    return `rgba(${r},${g},${b},${alpha})`;
  }

  const NTP_WALLPAPER_PRESETS = {
    'preset:aurora': 'radial-gradient(circle at 20% 20%, rgba(59,130,246,0.55), transparent 55%), radial-gradient(circle at 80% 80%, rgba(168,85,247,0.5), #0f172a 75%)',
    'preset:ocean': 'linear-gradient(135deg, #0b132b 0%, #1c2541 48%, #0e7490 100%)',
    'preset:sunset': 'linear-gradient(135deg, #1e1b4b 0%, #9d174d 52%, #ea580c 100%)',
    'preset:emerald': 'linear-gradient(135deg, #052e16 0%, #065f46 50%, #0f172a 100%)',
    'preset:midnight': 'radial-gradient(circle at 75% 25%, rgba(99,102,241,0.5), transparent 52%), linear-gradient(160deg, #090d16 0%, #1e1b4b 100%)',
  };

  function applyNtpWallpaper() {
    const ntp = $('view-newtab');
    if (!ntp) return;
    const wp = (state.settings.ntp_wallpaper || '').trim();
    if (!wp) {
      ntp.style.backgroundImage = '';
      ntp.classList.remove('has-wallpaper');
      return;
    }
    if (NTP_WALLPAPER_PRESETS[wp]) {
      ntp.style.backgroundImage = NTP_WALLPAPER_PRESETS[wp];
      ntp.classList.add('has-wallpaper');
    } else {
      const safeUrl = wp.replace(/["'()\\\r\n]/g, '');
      ntp.style.backgroundImage = `url("${safeUrl}")`;
      ntp.classList.add('has-wallpaper');
    }
  }

  function buildQuickMenuPayload() {
    const prof = getActiveProfile();
    const tab = getActiveTab();
    return {
      theme: state.settings.theme || 'dark',
      accent: (prof && prof.color) || '#6366f1',
      settings: state.settings,
      adblock_blocked: Number(state.adblock_blocked || 0),
      zoom_pct: tab ? Math.round((tab.zoom_level || 1.0) * 100) : 100,
    };
  }

  function renderQuickMenu() {
    if (!state.quickMenuOpen) return;
    send({
      cmd: 'update_floating_panel',
      kind: 'quick_menu',
      payload: buildQuickMenuPayload(),
    });
  }

  function closeQuickMenu() {
    if (!state.quickMenuOpen) return;
    state.quickMenuOpen = false;
    if ($('btn-quick-menu')) $('btn-quick-menu').classList.remove('active');
    send({ cmd: 'hide_floating_panel', kind: 'quick_menu' });
  }

  function buildBlockerPayload() {
    const prof = getActiveProfile();
    return {
      theme: state.settings.theme || 'dark',
      accent: (prof && prof.color) || '#6366f1',
      active_profile_id: state.active_profile_id || '',
      active_profile_name: prof ? prof.name : 'Profil',
      profile_blocker_enabled: !prof || prof.blocker_enabled !== false,
      blocker: state.blocker || { enabled: true, default_mode: 'domain', blocked: [], whitelist: [], keywords: [], pending: [] },
    };
  }

  function renderBlockerFloating() {
    if (!state.blockerOpen) return;
    send({
      cmd: 'update_floating_panel',
      kind: 'blocker',
      payload: buildBlockerPayload(),
    });
  }

  function closeBlockerPanel() {
    if (!state.blockerOpen) return;
    state.blockerOpen = false;
    if ($('btn-open-blocker')) $('btn-open-blocker').classList.remove('active');
    send({ cmd: 'hide_floating_panel', kind: 'blocker' });
  }

  function closeNetworkMenu() {
    const nm = $('network-menu-popover');
    if (nm && !nm.classList.contains('hidden')) {
      nm.classList.add('hidden');
      if ($('btn-ip-check')) $('btn-ip-check').classList.remove('active');
      scheduleViewportLayoutSync();
    }
  }

  function closeExtMenu() {
    const em = $('ext-menu-popover');
    if (em && !em.classList.contains('hidden')) {
      em.classList.add('hidden');
      if ($('btn-open-ext')) $('btn-open-ext').classList.remove('active');
      scheduleViewportLayoutSync();
    }
  }

  function renderNetworkMenu() {
    if ($('nm-region')) $('nm-region').value = state.settings.region || 'auto';
    if ($('nm-proxy') && document.activeElement !== $('nm-proxy')) {
      $('nm-proxy').value = state.settings.proxy_server || '';
    }
    if ($('nm-vpn-adapter')) {
      $('nm-vpn-adapter').value = state.settings.vpn_adapter || '';
    }
    const prof = getActiveProfile();
    if ($('nm-dns-label')) {
      const dns = (prof && prof.dns_provider) ? prof.dns_provider : '';
      const dnsLabels = {
        '': 'Auto (System)',
        cloudflare: 'Cloudflare (1.1.1.1)',
        google: 'Google (8.8.8.8)',
        quad9: 'Quad9 (9.9.9.9)',
        adguard: 'AdGuard DNS',
        opendns: 'OpenDNS',
      };
      $('nm-dns-label').textContent = `DNS Profil (${prof ? prof.name : '-'}): ${dnsLabels[dns] || dns}`;
    }
  }
