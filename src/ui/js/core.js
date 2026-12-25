  const state = {
    profiles: [],
    tabs: [],
    active_profile_id: '',
    active_tab_id: null,
    bookmarks: [],
    history: [],
    notes: [],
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
      auto_sleep_minutes: 10,
      max_active_tabs: 5,
      max_active_profiles: 2,
      sleep_other_profiles_on_switch: true,
      sidebar_collapsed: false,
      sidebar_floating: false,
      profile_rail_autohide: false,
      floating_opacity: 78,
      show_bookmarks_bar: true,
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
  };

  const APP_ICON_URI = '__PHY_ICON_URI__';
  const EMOJIS = ['🏠', '💼', '💬', '🚀', '🎨', '🛒', '🎮', '📚', '💳', '🧪', '🌐', '⚡', '🔒', '🦊', '🧠', '🎵'];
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
  });

  window.addEventListener('error', (e) => {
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

  function isContentVisible() {
    if (state.overlay && state.overlay !== 'blocker') return false;
    const tab = getActiveTab();
    if (!tab) return false;
    if (!tab.url || tab.url.startsWith('phy://')) return false;
    return true;
  }

  function syncViewportLayout() {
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
    const phc = $('profile-hover-card');
    if (phc && !phc.classList.contains('hidden')) {
      const pr = phc.getBoundingClientRect();
      if (pr.width > 0 && pr.height > 0) {
        cutouts.push({ x: pr.left, y: pr.top, width: pr.width, height: pr.height });
      }
    }
    const sb = $('tab-sidebar');
    if (sb && sb.classList.contains('floating') && !sb.classList.contains('collapsed') && state.settings.tab_layout !== 'horizontal') {
      const sbRect = sb.getBoundingClientRect();
      if (sbRect.width > 0 && sbRect.height > 0) {
        cutouts.push({ x: sbRect.left, y: sbRect.top, width: sbRect.width, height: sbRect.height });
      }
    }
    const blk = $('view-blocker');
    if (state.overlay === 'blocker' && blk && !blk.classList.contains('hidden')) {
      const blkRect = blk.getBoundingClientRect();
      if (blkRect.width > 0 && blkRect.height > 0) {
        cutouts.push({ x: blkRect.left, y: blkRect.top, width: blkRect.width, height: blkRect.height });
      }
    }
    send({
      cmd: 'update_layout',
      x: rect.left,
      y: rect.top,
      width: Math.max(0, rect.width),
      height: Math.max(0, rect.height),
      vw,
      vh,
      cutouts,
      content_visible: isContentVisible(),
    });
  }

  let _layoutRaf = 0;
  function scheduleViewportLayoutSync() {
    syncViewportLayout();
    if (_layoutRaf) cancelAnimationFrame(_layoutRaf);
    _layoutRaf = requestAnimationFrame(() => {
      _layoutRaf = 0;
      syncViewportLayout();
    });
  }
  window.__PHY_SYNC_LAYOUT__ = scheduleViewportLayoutSync;

  function openOverlay(name) {
    if (name === 'vault' && state.settings.vault_passcode_hash && !state.vaultUnlocked) {
      state.overlay = 'vault-unlock-modal';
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
    renderOverlays();
    syncViewportLayout();
  }

  function closeOverlay() {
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

    // Adblock toggle active state
    $('btn-adblock-toggle').classList.toggle('active', !!state.settings.adblock_enabled);
    $('btn-adblock-toggle').title = state.settings.adblock_enabled
      ? 'Ad-Blocker Aktif (Klik untuk nonaktifkan)'
      : 'Ad-Blocker Nonaktif (Klik untuk aktifkan)';

    // Region selector
    const activeRegion = state.settings.region || 'auto';
    $('region-select').value = activeRegion;
    $('region-select').classList.toggle('spoofed', activeRegion !== 'auto');

    renderProfiles();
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
