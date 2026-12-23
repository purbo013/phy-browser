(() => {
  const state = {
    profiles: [],
    tabs: [],
    active_profile_id: '',
    active_tab_id: null,
    bookmarks: [],
    history: [],
    passwords: [],
    settings: {
      theme: 'dark',
      tab_layout: 'vertical',
      search_engine: 'google',
      adblock_enabled: true,
      auto_sleep_minutes: 10,
      max_active_tabs: 5,
      max_active_profiles: 2,
      sidebar_collapsed: false,
      restore_session: true,
      ask_save_password: true,
      isolate_per_tab: false,
      dnt_enabled: true,
    },
    pending_password: null,
    overlay: null, // null | 'vault' | 'bookmarks' | 'history' | 'settings' | 'profile-modal' | 'cmd-palette'
    editingProfileId: null,
    editingPasswordId: null,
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

  function getActiveProfile() {
    return state.profiles.find((p) => p.id === state.active_profile_id) || state.profiles[0] || null;
  }

  function getActiveTab() {
    return state.tabs.find((t) => t.id === state.active_tab_id) || null;
  }

  function isContentVisible() {
    if (state.overlay) return false;
    const tab = getActiveTab();
    if (!tab) return false;
    if (!tab.url || tab.url.startsWith('phy://')) return false;
    return true;
  }

  function syncViewportLayout() {
    const host = $('viewport-host');
    if (!host) return;
    const rect = host.getBoundingClientRect();
    send({
      cmd: 'update_layout',
      x: Math.round(rect.left),
      y: Math.round(rect.top),
      width: Math.max(0, Math.round(rect.width)),
      height: Math.max(0, Math.round(rect.height)),
      content_visible: isContentVisible(),
    });
  }

  function openOverlay(name) {
    state.overlay = name;
    renderOverlays();
    syncViewportLayout();
  }

  function closeOverlay() {
    state.overlay = null;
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

    // Tab Layout: vertical (sidebar) vs horizontal (top strip)
    const isHorizontal = state.settings.tab_layout === 'horizontal';
    $('horizontal-tabbar').classList.toggle('hidden', !isHorizontal);
    $('tab-sidebar').classList.toggle('collapsed', isHorizontal || !!state.settings.sidebar_collapsed);
    $('btn-toggle-sidebar').classList.toggle('hidden', isHorizontal);

    // Adblock toggle active state
    $('btn-adblock-toggle').classList.toggle('active', !!state.settings.adblock_enabled);
    $('btn-adblock-toggle').title = state.settings.adblock_enabled
      ? 'Ad-Blocker Aktif (Klik untuk nonaktifkan)'
      : 'Ad-Blocker Nonaktif (Klik untuk aktifkan)';

    renderProfiles();
    renderSidebar(prof, tab);
    if (isHorizontal) renderHorizontalTabbar(prof, tab);
    renderTopbar(prof, tab);
    renderSavePasswordBanner();
    renderOverlays();
    syncViewportLayout();
  }

  function hexToRgba(hex, alpha) {
    const h = (hex || '#6366f1').replace('#', '');
    if (h.length !== 6) return `rgba(99,102,241,${alpha})`;
    const r = parseInt(h.slice(0, 2), 16);
    const g = parseInt(h.slice(2, 4), 16);
    const b = parseInt(h.slice(4, 6), 16);
    return `rgba(${r},${g},${b},${alpha})`;
  }

  function renderProfiles() {
    const container = $('profile-list');
    container.innerHTML = '';
    const visibleProfiles = state.profiles.filter((p) => !p.is_ephemeral);

    for (const p of visibleProfiles) {
      const count = state.tabs.filter((t) => t.profile_id === p.id).length;
      const btn = document.createElement('button');
      btn.className = 'profile-pill' + (p.id === state.active_profile_id ? ' active' : '');
      btn.style.setProperty('--p-color', p.color);
      btn.title = `${p.name} (${count} tab) — Sesi Terisolasi`;
      btn.innerHTML = `<span>${escapeHtml(p.icon)}</span>${count > 0 ? `<span class="profile-count-dot">${count}</span>` : ''}`;
      btn.onclick = () => {
        if (state.overlay) state.overlay = null;
        send({ cmd: 'switch_profile', profile_id: p.id });
      };
      container.appendChild(btn);
    }
  }

  function renderSidebar(prof, activeTab) {
    if (prof) {
      $('sidebar-profile-name').textContent = prof.name;
      $('sidebar-profile-sub').textContent = 'Sesi & Cookie Terisolasi Per-Profil';
      $('sidebar-profile-dot').style.background = prof.color;
      $('sidebar-profile-dot').style.boxShadow = `0 0 10px ${prof.color}`;
    }

    // Pinned Apps
    const pGrid = $('pinned-grid');
    pGrid.innerHTML = '';
    const apps = (prof && prof.pinned_apps) || [];
    for (const app of apps) {
      const card = document.createElement('div');
      card.className = 'pinned-item';
      card.title = `${app.title}\n${app.url}`;
      card.innerHTML = `
        <button class="pinned-del" title="Hapus Pin">×</button>
        <div class="pinned-icon">${escapeHtml(app.icon || '🌐')}</div>
        <div class="pinned-title">${escapeHtml(app.title)}</div>
      `;
      card.onclick = (e) => {
        if (e.target.closest('.pinned-del')) {
          send({ cmd: 'remove_pinned_app', profile_id: prof.id, app_id: app.id });
          return;
        }
        if (state.overlay) state.overlay = null;
        send({ cmd: 'new_tab', profile_id: prof.id, url: app.url, isolated: false });
      };
      pGrid.appendChild(card);
    }

    // Show all tabs belonging to active profile
    const displayTabs = state.tabs.filter((t) => t.profile_id === state.active_profile_id);

    $('tabs-count-label').textContent = `TABS (${displayTabs.length})`;
    const list = $('tab-list');
    list.innerHTML = '';

    for (const t of displayTabs) {
      const isAct = activeTab && activeTab.id === t.id;
      const item = document.createElement('div');
      item.className = 'tab-item' + (isAct ? ' active' : '') + (t.is_sleeping ? ' sleeping' : '');
      const domain = extractDomain(t.url) || (t.url === 'phy://newtab' ? 'New Tab' : t.url);
      const favHtml = t.favicon
        ? `<img src="${escapeHtml(t.favicon)}" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />`
        : `<img src="${APP_ICON_URI}" alt="" />`;

      item.innerHTML = `
        <div class="tab-favicon">${favHtml}</div>
        <div class="tab-info">
          <div class="tab-title">${escapeHtml(t.title || 'New Tab')}</div>
          <div class="tab-sub">${t.is_isolated ? '🔒 Terisolasi • ' : ''}${escapeHtml(domain)}</div>
        </div>
        <div class="tab-badges">
          ${t.is_sleeping ? '<span class="tab-badge" title="Tab Tidur (Hemat RAM)">💤</span>' : ''}
        </div>
        <div class="tab-actions">
          ${!t.is_sleeping && !t.url.startsWith('phy://') ? '<button class="tab-act-btn sleep" title="Tidurkan Tab (Hemat RAM)">💤</button>' : ''}
          <button class="tab-act-btn close" title="Tutup Tab">✕</button>
        </div>
      `;

      item.onclick = (e) => {
        if (e.target.closest('.close')) {
          send({ cmd: 'close_tab', tab_id: t.id });
          return;
        }
        if (e.target.closest('.sleep')) {
          send({ cmd: 'sleep_tab', tab_id: t.id });
          showToast('Tab ditidurkan — RAM dibebaskan');
          return;
        }
        if (state.overlay) state.overlay = null;
        send({ cmd: 'activate_tab', tab_id: t.id });
      };
      list.appendChild(item);
    }
  }

  function renderHorizontalTabbar(prof, activeTab) {
    if (prof) {
      $('htab-profile-name').textContent = prof.name;
      $('htab-profile-dot').style.background = prof.color;
      $('htab-profile-dot').style.boxShadow = `0 0 8px ${prof.color}`;
    }

    const displayTabs = state.tabs.filter((t) => t.profile_id === state.active_profile_id);
    const list = $('htab-list');
    list.innerHTML = '';

    for (const t of displayTabs) {
      const isAct = activeTab && activeTab.id === t.id;
      const item = document.createElement('div');
      item.className = 'htab-item' + (isAct ? ' active' : '') + (t.is_sleeping ? ' sleeping' : '');
      item.title = `${t.title || 'New Tab'}${t.is_isolated ? ' (Terisolasi)' : ''}`;
      const favHtml = t.favicon
        ? `<img src="${escapeHtml(t.favicon)}" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />`
        : `<img src="${APP_ICON_URI}" alt="" />`;

      item.innerHTML = `
        <div class="tab-favicon">${favHtml}</div>
        ${t.is_isolated ? '<span style="font-size:10px" title="Tab Terisolasi">🔒</span>' : ''}
        <div class="htab-title">${escapeHtml(t.title || 'New Tab')}</div>
        ${t.is_sleeping ? '<span style="font-size:10px" title="Tab Tidur">💤</span>' : ''}
        <button class="htab-close" title="Tutup Tab">✕</button>
      `;

      item.onclick = (e) => {
        if (e.target.closest('.htab-close')) {
          send({ cmd: 'close_tab', tab_id: t.id });
          return;
        }
        if (state.overlay) state.overlay = null;
        send({ cmd: 'activate_tab', tab_id: t.id });
      };
      list.appendChild(item);
    }
  }

  function renderTopbar(prof, tab) {
    const pillIcon = $('omnibox-profile-icon');
    const pillName = $('omnibox-profile-name');
    if (tab && tab.is_isolated && prof) {
      pillIcon.textContent = prof.icon;
      pillName.textContent = `${prof.name} • 🔒 Tab Unik`;
    } else if (prof) {
      pillIcon.textContent = prof.icon;
      pillName.textContent = prof.name;
    }

    const urlInput = $('url-input');
    if (document.activeElement !== urlInput) {
      urlInput.value = tab && tab.url && !tab.url.startsWith('phy://') ? tab.url : '';
    }

    const isHttps = tab && tab.url && tab.url.startsWith('https://');
    $('omnibox-sec').textContent = isHttps ? '🔒' : tab && tab.url && tab.url.startsWith('http://') ? '⚠️' : '🔍';

    // Zoom label
    const z = tab ? Math.round((tab.zoom_level || 1.0) * 100) : 100;
    $('btn-zoom-reset').textContent = `${z}%`;

    // Bookmark star
    const bmBtn = $('btn-bookmark');
    const isBookmarked = tab && state.bookmarks.some((b) => b.url === tab.url && b.profile_id === tab.profile_id);
    bmBtn.textContent = isBookmarked ? '★' : '☆';
    bmBtn.classList.toggle('starred', !!isBookmarked);

    // Matching saved passwords for current domain
    const domain = tab ? extractDomain(tab.url) : '';
    const matches = domain
      ? state.passwords.filter((p) => p.domain && (domain === p.domain || domain.endsWith('.' + p.domain) || p.domain.endsWith('.' + domain)))
      : [];
    const afBtn = $('btn-autofill-quick');
    if (matches.length > 0) {
      afBtn.classList.remove('hidden');
      $('autofill-count').textContent = String(matches.length);
      afBtn.title = `Autofill ${matches[0].username} (${matches.length} akun tersimpan)`;
      afBtn.onclick = () => {
        // Prefer credential matching current profile
        const preferred = matches.find((m) => m.profile_id === (tab && tab.profile_id)) || matches[0];
        send({ cmd: 'autofill_password', password_id: preferred.id });
        showToast(`Autofill: ${preferred.username}`);
      };
    } else {
      afBtn.classList.add('hidden');
    }
  }

  function renderSavePasswordBanner() {
    const banner = $('save-pw-banner');
    const p = state.pending_password;
    if (!p) {
      banner.classList.add('hidden');
      return;
    }
    banner.classList.remove('hidden');
    $('sp-domain').textContent = p.domain || 'situs ini';
    const prof = state.profiles.find((pr) => pr.id === p.profile_id);
    $('sp-profile').textContent = prof ? `${prof.icon} ${prof.name}` : 'Terisolasi';
    $('sp-username').value = p.username || '';
    $('sp-password').value = p.password || '';
  }

  function renderOverlays() {
    const views = ['view-newtab', 'view-vault', 'view-bookmarks', 'view-history', 'view-settings', 'view-profile-modal', 'view-cmd-palette'];
    for (const v of views) $(v).classList.add('hidden');

    // Rail active states
    $('btn-open-vault').classList.toggle('active', state.overlay === 'vault');
    $('btn-open-bookmarks').classList.toggle('active', state.overlay === 'bookmarks');
    $('btn-open-history').classList.toggle('active', state.overlay === 'history');
    $('btn-open-settings').classList.toggle('active', state.overlay === 'settings');

    if (state.overlay === 'vault') {
      $('view-vault').classList.remove('hidden');
      renderVault();
    } else if (state.overlay === 'bookmarks') {
      $('view-bookmarks').classList.remove('hidden');
      renderBookmarks();
    } else if (state.overlay === 'history') {
      $('view-history').classList.remove('hidden');
      renderHistory();
    } else if (state.overlay === 'settings') {
      $('view-settings').classList.remove('hidden');
      renderSettings();
    } else if (state.overlay === 'profile-modal') {
      $('view-profile-modal').classList.remove('hidden');
      renderProfileModal();
    } else if (state.overlay === 'cmd-palette') {
      $('view-cmd-palette').classList.remove('hidden');
      renderCmdPalette();
      setTimeout(() => $('cmd-input').focus(), 20);
    } else {
      const tab = getActiveTab();
      if (!tab || !tab.url || tab.url.startsWith('phy://')) {
        $('view-newtab').classList.remove('hidden');
        renderNewTab();
      }
    }
  }

  function renderNewTab() {
    const prof = getActiveProfile();
    updateClock();
    if (prof) {
      $('ntp-badge-icon').textContent = prof.icon;
      $('ntp-badge-name').textContent = prof.name;
      $('ntp-apps-profile').textContent = prof.name;

      const grid = $('ntp-apps-grid');
      grid.innerHTML = '';
      for (const app of prof.pinned_apps || []) {
        const card = document.createElement('div');
        card.className = 'ntp-app-card';
        card.innerHTML = `<div class="ic">${escapeHtml(app.icon || '🌐')}</div><div class="nm">${escapeHtml(app.title)}</div>`;
        card.onclick = () => send({ cmd: 'navigate', input: app.url });
        grid.appendChild(card);
      }
    }
    $('stat-profiles').textContent = String(state.profiles.filter((p) => !p.is_ephemeral).length);
    $('stat-tabs').textContent = String(state.tabs.length);
    $('stat-sleeping').textContent = String(state.tabs.filter((t) => t.is_sleeping).length);
    $('stat-passwords').textContent = String(state.passwords.length);
  }

  function updateClock() {
    const now = new Date();
    const hh = String(now.getHours()).padStart(2, '0');
    const mm = String(now.getMinutes()).padStart(2, '0');
    $('ntp-clock').textContent = `${hh}:${mm}`;
    $('ntp-date').textContent = now.toLocaleDateString('id-ID', {
      weekday: 'long', day: 'numeric', month: 'long', year: 'numeric',
    });
  }
  setInterval(updateClock, 15000);

  function renderVault() {
    const q = ($('vault-search').value || '').toLowerCase();
    const filterSel = $('vault-profile-filter');
    const currentFilter = filterSel.value || 'all';
    filterSel.innerHTML = '<option value="all">Semua Profil</option>' +
      state.profiles.filter((p) => !p.is_ephemeral)
        .map((p) => `<option value="${escapeHtml(p.id)}">${escapeHtml(p.icon)} ${escapeHtml(p.name)}</option>`)
        .join('');
    filterSel.value = currentFilter;

    // Also populate add-password profile dropdown
    const formProf = $('pw-form-profile');
    formProf.innerHTML = state.profiles.filter((p) => !p.is_ephemeral)
      .map((p) => `<option value="${escapeHtml(p.id)}" ${p.id === state.active_profile_id ? 'selected' : ''}>${escapeHtml(p.icon)} ${escapeHtml(p.name)}</option>`)
      .join('');

    const list = $('vault-list');
    const items = state.passwords.filter((p) => {
      if (currentFilter !== 'all' && p.profile_id !== currentFilter) return false;
      if (!q) return true;
      return (p.domain || '').toLowerCase().includes(q) || (p.username || '').toLowerCase().includes(q);
    });

    if (!items.length) {
      list.innerHTML = `<div class="empty-state">Belum ada password tersimpan.<br/>Login di situs mana pun untuk munculkan prompt simpan otomatis, atau klik "+ Tambah Password".</div>`;
      return;
    }

    list.innerHTML = '';
    for (const pw of items) {
      const prof = state.profiles.find((pr) => pr.id === pw.profile_id);
      const revealed = state.revealedPwIds.has(pw.id);
      const card = document.createElement('div');
      card.className = 'item-card';
      card.innerHTML = `
        <div class="item-main">
          <div class="item-title">
            <span>🔐 ${escapeHtml(pw.domain)}</span>
            ${prof ? `<span class="item-tag">${escapeHtml(prof.icon)} ${escapeHtml(prof.name)}</span>` : ''}
          </div>
          <div class="item-sub">User: <strong>${escapeHtml(pw.username)}</strong> • Pass: <code>${revealed ? escapeHtml(pw.password) : '••••••••••••'}</code></div>
        </div>
        <div class="item-actions">
          <button class="btn-ghost-sm act-autofill" title="Isi otomatis di tab aktif">⚡ Autofill</button>
          <button class="btn-ghost-sm act-edit" title="Edit">✏️</button>
          <button class="btn-ghost-sm act-reveal">${revealed ? '🙈' : '👁️'}</button>
          <button class="btn-ghost-sm act-copy">📋 Salin</button>
          <button class="btn-danger-sm act-del">Hapus</button>
        </div>
      `;
      card.querySelector('.act-autofill').onclick = () => {
        closeOverlay();
        send({ cmd: 'autofill_password', password_id: pw.id });
        showToast(`Autofill ${pw.username} dijalankan`);
      };
      card.querySelector('.act-edit').onclick = () => {
        state.editingPasswordId = pw.id;
        $('pw-form-domain').value = pw.domain || '';
        $('pw-form-username').value = pw.username || '';
        $('pw-form-password').value = pw.password || '';
        $('pw-form-profile').value = pw.profile_id || state.active_profile_id;
        $('add-pw-form').classList.remove('hidden');
        $('pw-form-username').focus();
      };
      card.querySelector('.act-reveal').onclick = () => {
        if (state.revealedPwIds.has(pw.id)) state.revealedPwIds.delete(pw.id);
        else state.revealedPwIds.add(pw.id);
        renderVault();
      };
      card.querySelector('.act-copy').onclick = () => {
        copyText(pw.password);
        showToast('Password disalin ke clipboard');
      };
      card.querySelector('.act-del').onclick = () => {
        send({ cmd: 'delete_password', password_id: pw.id });
        showToast('Password dihapus');
      };
      list.appendChild(card);
    }
  }

  function renderBookmarks() {
    const q = ($('bm-search').value || '').toLowerCase();
    const filterSel = $('bm-profile-filter');
    const currentFilter = filterSel.value || 'all';
    const visibleProfiles = state.profiles.filter((p) => !p.is_ephemeral);
    filterSel.innerHTML = '<option value="all">Semua Profil</option>' +
      visibleProfiles.map((p) => `<option value="${escapeHtml(p.id)}">${escapeHtml(p.icon)} ${escapeHtml(p.name)}</option>`).join('');
    filterSel.value = currentFilter;

    const formProf = $('bm-form-profile');
    formProf.innerHTML = visibleProfiles
      .map((p) => `<option value="${escapeHtml(p.id)}" ${p.id === state.active_profile_id ? 'selected' : ''}>${escapeHtml(p.icon)} ${escapeHtml(p.name)}</option>`)
      .join('');

    const items = state.bookmarks.filter((b) => {
      if (currentFilter !== 'all' && b.profile_id !== currentFilter) return false;
      if (!q) return true;
      return b.title.toLowerCase().includes(q) || b.url.toLowerCase().includes(q);
    });
    const list = $('bookmarks-list');
    if (!items.length) {
      list.innerHTML = '<div class="empty-state">Belum ada bookmark. Klik ikon ☆ di address bar atau klik "+ Tambah Bookmark".</div>';
      return;
    }
    list.innerHTML = '';
    for (const bm of items) {
      const prof = state.profiles.find((p) => p.id === bm.profile_id);
      const card = document.createElement('div');
      card.className = 'item-card';
      card.innerHTML = `
        <div class="item-main">
          <div class="item-title">
            <span>⭐ ${escapeHtml(bm.title)}</span>
            ${prof ? `<span class="item-tag">${escapeHtml(prof.icon)} ${escapeHtml(prof.name)}</span>` : ''}
          </div>
          <div class="item-sub">${escapeHtml(bm.url)}</div>
        </div>
        <div class="item-actions">
          <button class="btn-primary-sm act-open">Buka</button>
          <button class="btn-danger-sm act-del">Hapus</button>
        </div>
      `;
      card.querySelector('.act-open').onclick = () => {
        closeOverlay();
        send({ cmd: 'new_tab', profile_id: bm.profile_id, url: bm.url, isolated: false });
      };
      card.querySelector('.act-del').onclick = () => {
        send({ cmd: 'delete_bookmark', bookmark_id: bm.id });
        showToast('Bookmark dihapus');
      };
      list.appendChild(card);
    }
  }

  function renderHistory() {
    const q = ($('hist-search').value || '').toLowerCase();
    const filterSel = $('hist-profile-filter');
    const currentFilter = filterSel.value || 'all';
    const visibleProfiles = state.profiles.filter((p) => !p.is_ephemeral);
    filterSel.innerHTML = '<option value="all">Semua Profil</option>' +
      visibleProfiles.map((p) => `<option value="${escapeHtml(p.id)}">${escapeHtml(p.icon)} ${escapeHtml(p.name)}</option>`).join('');
    filterSel.value = currentFilter;

    const items = state.history.filter((h) => {
      if (currentFilter !== 'all' && h.profile_id !== currentFilter) return false;
      if (!q) return true;
      return h.title.toLowerCase().includes(q) || h.url.toLowerCase().includes(q);
    }).slice(0, 120);
    const list = $('history-list');
    if (!items.length) {
      list.innerHTML = '<div class="empty-state">Riwayat browsing masih kosong.</div>';
      return;
    }
    list.innerHTML = '';
    for (const h of items) {
      const prof = state.profiles.find((p) => p.id === h.profile_id);
      let timeStr = '';
      try {
        timeStr = new Date(h.visited_at).toLocaleString('id-ID', { day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' });
      } catch (_) {}
      const card = document.createElement('div');
      card.className = 'item-card';
      card.innerHTML = `
        <div class="item-main">
          <div class="item-title">
            <span>🌐 ${escapeHtml(h.title || h.url)}</span>
            ${prof ? `<span class="item-tag">${escapeHtml(prof.icon)} ${escapeHtml(prof.name)}</span>` : ''}
          </div>
          <div class="item-sub">${escapeHtml(h.url)}${timeStr ? ` • ${timeStr}` : ''}${h.visit_count > 1 ? ` (${h.visit_count}x)` : ''}</div>
        </div>
        <div class="item-actions">
          <button class="btn-ghost-sm act-open">Buka</button>
          <button class="btn-danger-sm act-del">✕</button>
        </div>
      `;
      card.querySelector('.act-open').onclick = () => {
        closeOverlay();
        send({ cmd: 'new_tab', profile_id: h.profile_id, url: h.url, isolated: false });
      };
      card.querySelector('.act-del').onclick = () => {
        send({ cmd: 'delete_history_item', history_id: h.id });
      };
      list.appendChild(card);
    }
  }

  function renderSettings() {
    $('set-theme').value = state.settings.theme || 'dark';
    $('set-tab-layout').value = state.settings.tab_layout || 'vertical';
    $('set-search-engine').value = state.settings.search_engine || 'google';
    $('set-adblock').checked = !!state.settings.adblock_enabled;
    $('set-save-pw').checked = !!state.settings.ask_save_password;
    $('set-restore').checked = !!state.settings.restore_session;
    $('set-autosleep').value = state.settings.auto_sleep_minutes ?? 10;
    $('set-max-tabs').value = state.settings.max_active_tabs ?? 5;
    $('set-max-profiles').value = state.settings.max_active_profiles ?? 2;
  }

  function pushSettingsUpdate() {
    const updated = {
      ...state.settings,
      theme: $('set-theme').value,
      tab_layout: $('set-tab-layout').value,
      search_engine: $('set-search-engine').value,
      isolate_per_tab: false,
      adblock_enabled: $('set-adblock').checked,
      ask_save_password: $('set-save-pw').checked,
      restore_session: $('set-restore').checked,
      auto_sleep_minutes: Math.max(0, parseInt($('set-autosleep').value || '0', 10)),
      max_active_tabs: Math.max(1, parseInt($('set-max-tabs').value || '5', 10)),
      max_active_profiles: Math.max(1, parseInt($('set-max-profiles').value || '2', 10)),
    };
    send({ cmd: 'update_settings', settings: updated });
    showToast('Pengaturan disimpan');
  }

  function renderProfileModal() {
    const isEdit = !!state.editingProfileId;
    const prof = isEdit ? state.profiles.find((p) => p.id === state.editingProfileId) : null;
    $('pm-title').textContent = isEdit ? `Edit Profil: ${prof ? prof.name : ''}` : 'Tambah Profil Akun Baru';
    $('pm-delete').classList.toggle('hidden', !isEdit || state.profiles.filter((p) => !p.is_ephemeral).length <= 1);

    const emojiWrap = $('pm-emojis');
    emojiWrap.innerHTML = '';
    for (const em of EMOJIS) {
      const b = document.createElement('button');
      b.className = 'emoji-opt' + (state.selectedEmoji === em ? ' selected' : '');
      b.textContent = em;
      b.onclick = () => { state.selectedEmoji = em; renderProfileModal(); };
      emojiWrap.appendChild(b);
    }

    const colWrap = $('pm-colors');
    colWrap.innerHTML = '';
    for (const col of COLORS) {
      const b = document.createElement('button');
      b.className = 'color-opt' + (state.selectedColor === col ? ' selected' : '');
      b.style.background = col;
      b.onclick = () => { state.selectedColor = col; renderProfileModal(); };
      colWrap.appendChild(b);
    }
  }

  function renderCmdPalette() {
    const q = ($('cmd-input').value || '').toLowerCase().trim();
    const res = $('cmd-results');
    const actions = [];

    actions.push({ icon: '➕', title: 'New Tab (Profil Aktif)', sub: 'Ctrl+T', run: () => { closeOverlay(); send({ cmd: 'new_tab', isolated: false }); } });
    actions.push({ icon: '🔑', title: 'Buka Password Vault', sub: `${state.passwords.length} tersimpan`, run: () => openOverlay('vault') });
    actions.push({ icon: '💤', title: 'Tidurkan Semua Tab Tidak Aktif', sub: 'Hemat RAM', run: () => { closeOverlay(); send({ cmd: 'sleep_inactive_tabs' }); showToast('Tab tidak aktif ditidurkan'); } });
    actions.push({ icon: '⚙️', title: 'Buka Pengaturan', sub: 'Settings', run: () => openOverlay('settings') });

    for (const p of state.profiles.filter((pr) => !pr.is_ephemeral)) {
      actions.push({
        icon: p.icon,
        title: `Pindah ke Profil: ${p.name}`,
        sub: 'Workspace',
        run: () => { closeOverlay(); send({ cmd: 'switch_profile', profile_id: p.id }); },
      });
    }
    for (const t of state.tabs) {
      actions.push({
        icon: t.is_isolated ? '🔒' : '🗂️',
        title: t.title || 'New Tab',
        sub: extractDomain(t.url) || 'Tab',
        run: () => { closeOverlay(); send({ cmd: 'activate_tab', tab_id: t.id }); },
      });
    }

    const filtered = actions.filter((a) => !q || a.title.toLowerCase().includes(q) || a.sub.toLowerCase().includes(q)).slice(0, 14);
    res.innerHTML = '';
    for (const item of filtered) {
      const div = document.createElement('div');
      div.className = 'cmd-item';
      div.innerHTML = `<span>${item.icon}</span><span>${escapeHtml(item.title)}</span><span class="cmd-item-sub">${escapeHtml(item.sub)}</span>`;
      div.onclick = item.run;
      res.appendChild(div);
    }
  }

  // ---- Wire up Event Listeners ----
  $('btn-home-logo').onclick = () => {
    closeOverlay();
    send({ cmd: 'navigate', input: 'phy://newtab' });
  };
  $('btn-add-profile').onclick = () => {
    state.editingProfileId = null;
    state.selectedEmoji = '🚀';
    state.selectedColor = COLORS[state.profiles.length % COLORS.length];
    $('pm-name').value = '';
    openOverlay('profile-modal');
    setTimeout(() => $('pm-name').focus(), 20);
  };
  $('btn-edit-profile').onclick = () => {
    const prof = getActiveProfile();
    if (!prof) return;
    state.editingProfileId = prof.id;
    state.selectedEmoji = prof.icon;
    state.selectedColor = prof.color;
    $('pm-name').value = prof.name;
    openOverlay('profile-modal');
  };
  $('pm-save').onclick = () => {
    const name = ($('pm-name').value || '').trim() || 'Profil Baru';
    if (state.editingProfileId) {
      send({ cmd: 'update_profile', profile_id: state.editingProfileId, name, icon: state.selectedEmoji, color: state.selectedColor });
    } else {
      send({ cmd: 'create_profile', name, icon: state.selectedEmoji, color: state.selectedColor });
    }
    closeOverlay();
  };
  $('pm-delete').onclick = () => {
    if (state.editingProfileId) {
      send({ cmd: 'delete_profile', profile_id: state.editingProfileId });
      closeOverlay();
    }
  };

  $('btn-add-pinned').onclick = () => {
    const prof = getActiveProfile();
    const tab = getActiveTab();
    if (!prof) return;
    if (tab && tab.url && !tab.url.startsWith('phy://')) {
      const domain = extractDomain(tab.url);
      send({
        cmd: 'add_pinned_app',
        profile_id: prof.id,
        title: (tab.title || domain || 'App').slice(0, 14),
        url: tab.url,
        icon: '🌐',
      });
      showToast('Halaman di-pin ke profil ' + prof.name);
    } else {
      showToast('Buka situs web dulu untuk di-pin!');
    }
  };

  $('btn-new-tab').onclick = () => { closeOverlay(); send({ cmd: 'new_tab', isolated: false }); };
  $('btn-new-isolated-tab').onclick = () => {
    closeOverlay();
    send({ cmd: 'new_tab', isolated: true });
    showToast('Tab Terisolasi baru dibuka (sesi & cookie terpisah)');
  };
  $('btn-h-new-tab').onclick = () => $('btn-new-tab').click();
  $('btn-h-new-isolated').onclick = () => $('btn-new-isolated-tab').click();
  $('htab-profile-chip').onclick = () => $('btn-edit-profile').click();

  $('btn-toggle-sidebar').onclick = () => {
    send({ cmd: 'update_settings', settings: { ...state.settings, sidebar_collapsed: !state.settings.sidebar_collapsed } });
  };
  $('btn-back').onclick = () => send({ cmd: 'go_back' });
  $('btn-forward').onclick = () => send({ cmd: 'go_forward' });
  $('btn-reload').onclick = () => send({ cmd: 'reload' });
  $('btn-zoom-in').onclick = () => send({ cmd: 'zoom', delta: 0.1 });
  $('btn-zoom-out').onclick = () => send({ cmd: 'zoom', delta: -0.1 });
  $('btn-zoom-reset').onclick = () => send({ cmd: 'zoom', delta: 0.0, reset: true });
  $('btn-devtools').onclick = () => send({ cmd: 'toggle_devtools' });

  $('btn-adblock-toggle').onclick = () => {
    const next = !state.settings.adblock_enabled;
    send({ cmd: 'update_settings', settings: { ...state.settings, adblock_enabled: next } });
    showToast(next ? 'Ad-Blocker diaktifkan' : 'Ad-Blocker dinonaktifkan');
  };

  $('btn-bookmark').onclick = () => {
    const tab = getActiveTab();
    if (!tab || !tab.url || tab.url.startsWith('phy://')) return;
    send({ cmd: 'toggle_bookmark', title: tab.title || tab.url, url: tab.url, profile_id: tab.profile_id });
  };

  $('url-input').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') {
      const val = $('url-input').value.trim();
      if (!val) return;
      closeOverlay();
      send({ cmd: 'navigate', input: val });
      $('url-input').blur();
    }
  });
  $('url-input').addEventListener('focus', (e) => e.target.select());

  // NTP listeners
  $('ntp-search-go').onclick = () => {
    const val = $('ntp-search-input').value.trim();
    if (val) send({ cmd: 'navigate', input: val });
  };
  $('ntp-search-input').addEventListener('keydown', (e) => {
    if (e.key === 'Enter') $('ntp-search-go').click();
  });
  $('ntp-btn-vault').onclick = () => openOverlay('vault');
  $('ntp-btn-profile').onclick = () => $('btn-add-profile').click();

  // Rail overlays
  $('btn-open-vault').onclick = () => state.overlay === 'vault' ? closeOverlay() : openOverlay('vault');
  $('btn-open-bookmarks').onclick = () => state.overlay === 'bookmarks' ? closeOverlay() : openOverlay('bookmarks');
  $('btn-open-history').onclick = () => state.overlay === 'history' ? closeOverlay() : openOverlay('history');
  $('btn-open-settings').onclick = () => state.overlay === 'settings' ? closeOverlay() : openOverlay('settings');
  $('btn-cmd-palette').onclick = () => state.overlay === 'cmd-palette' ? closeOverlay() : openOverlay('cmd-palette');
  $('btn-sleep-all').onclick = () => { send({ cmd: 'sleep_inactive_tabs' }); };
  $('btn-ram-monitor').onclick = () => { send({ cmd: 'sleep_inactive_tabs' }); };

  document.querySelectorAll('[data-close-overlay]').forEach((b) => (b.onclick = closeOverlay));

  // Save Password Banner actions
  $('sp-toggle-vis').onclick = () => {
    const inp = $('sp-password');
    inp.type = inp.type === 'password' ? 'text' : 'password';
  };
  $('sp-save').onclick = () => {
    const p = state.pending_password;
    if (!p) return;
    send({
      cmd: 'save_password',
      profile_id: p.profile_id,
      domain: p.domain,
      url: p.url,
      username: $('sp-username').value.trim() || '(akun)',
      password: $('sp-password').value,
    });
    showToast('Password disimpan terenkripsi AES-256!');
  };
  $('sp-dismiss').onclick = () => send({ cmd: 'dismiss_password_prompt' });

  // Vault UI actions
  $('vault-search').oninput = renderVault;
  $('vault-profile-filter').onchange = renderVault;
  $('btn-add-pw').onclick = () => {
    state.editingPasswordId = null;
    $('pw-form-domain').value = '';
    $('pw-form-username').value = '';
    $('pw-form-password').value = '';
    $('add-pw-form').classList.toggle('hidden');
  };
  $('pw-form-cancel').onclick = () => {
    state.editingPasswordId = null;
    $('add-pw-form').classList.add('hidden');
  };
  $('pw-form-gen').onclick = () => send({ cmd: 'generate_password', length: 20 });
  $('btn-gen-pw').onclick = () => send({ cmd: 'generate_password', length: 20 });
  $('btn-regen-pw').onclick = () => send({ cmd: 'generate_password', length: 20 });
  $('btn-copy-gen').onclick = () => {
    copyText($('gen-pw-output').textContent);
    showToast('Password kuat disalin!');
  };
  $('pw-form-save').onclick = () => {
    const domain = $('pw-form-domain').value.trim();
    const username = $('pw-form-username').value.trim();
    const password = $('pw-form-password').value;
    const profile_id = $('pw-form-profile').value || state.active_profile_id;
    if (!domain || !password) {
      showToast('Domain dan password wajib diisi');
      return;
    }
    send({
      cmd: 'save_password',
      id: state.editingPasswordId || undefined,
      profile_id,
      domain,
      url: domain.startsWith('http') ? domain : `https://${domain}`,
      username: username || '(akun)',
      password,
    });
    const wasEdit = !!state.editingPasswordId;
    state.editingPasswordId = null;
    $('pw-form-domain').value = '';
    $('pw-form-username').value = '';
    $('pw-form-password').value = '';
    $('add-pw-form').classList.add('hidden');
    showToast(wasEdit ? 'Password diperbarui!' : 'Password ditambahkan ke Vault!');
  };

  // Bookmarks / History / Settings listeners
  $('bm-search').oninput = renderBookmarks;
  $('bm-profile-filter').onchange = renderBookmarks;
  $('btn-add-bm').onclick = () => {
    const tab = getActiveTab();
    if (tab && tab.url && !tab.url.startsWith('phy://')) {
      $('bm-form-title').value = tab.title || '';
      $('bm-form-url').value = tab.url || '';
    }
    $('add-bm-form').classList.toggle('hidden');
  };
  $('bm-form-cancel').onclick = () => $('add-bm-form').classList.add('hidden');
  $('bm-form-save').onclick = () => {
    const title = $('bm-form-title').value.trim();
    let url = $('bm-form-url').value.trim();
    const profile_id = $('bm-form-profile').value || state.active_profile_id;
    if (!url) {
      showToast('URL bookmark wajib diisi');
      return;
    }
    if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
    send({ cmd: 'toggle_bookmark', title: title || url, url, profile_id });
    $('bm-form-title').value = '';
    $('bm-form-url').value = '';
    $('add-bm-form').classList.add('hidden');
    showToast('Bookmark disimpan!');
  };

  $('hist-search').oninput = renderHistory;
  $('hist-profile-filter').onchange = renderHistory;
  $('btn-clear-history').onclick = () => { send({ cmd: 'clear_history' }); showToast('Riwayat dihapus'); };
  ['set-theme', 'set-tab-layout', 'set-search-engine', 'set-adblock', 'set-save-pw', 'set-restore', 'set-autosleep', 'set-max-tabs', 'set-max-profiles'].forEach((id) => {
    $(id).onchange = pushSettingsUpdate;
  });
  $('btn-clear-profile-data').onclick = () => {
    const prof = getActiveProfile();
    if (!prof) return;
    send({ cmd: 'clear_profile_data', profile_id: prof.id });
    showToast(`Data sesi & cookie profil "${prof.name}" dibersihkan`);
  };

  $('cmd-input').oninput = renderCmdPalette;

  // Global keyboard shortcuts inside Shell UI
  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && state.overlay) {
      closeOverlay();
      return;
    }
    if (e.ctrlKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 't' && !e.shiftKey) { e.preventDefault(); closeOverlay(); send({ cmd: 'new_tab', isolated: false }); }
      else if (k === 't' && e.shiftKey) { e.preventDefault(); closeOverlay(); send({ cmd: 'new_tab', isolated: true }); showToast('Tab Terisolasi baru dibuka (sesi & cookie terpisah)'); }
      else if (k === 'w') { e.preventDefault(); if (state.active_tab_id) send({ cmd: 'close_tab', tab_id: state.active_tab_id }); }
      else if (k === 'l') { e.preventDefault(); $('url-input').focus(); $('url-input').select(); }
      else if (k === 'k') { e.preventDefault(); state.overlay === 'cmd-palette' ? closeOverlay() : openOverlay('cmd-palette'); }
      else if (k === 'b') { e.preventDefault(); $('btn-toggle-sidebar').click(); }
      else if (k === 'r') { e.preventDefault(); send({ cmd: 'reload' }); }
    }
  });

  // Resize observer to keep native WebView2 child bounds pixel-perfect!
  const ro = new ResizeObserver(() => syncViewportLayout());
  ro.observe($('viewport-host'));
  window.addEventListener('resize', syncViewportLayout);

  // ---- Rust -> Shell Event Receiver ----
  window.__PHY_RECEIVE__ = function (event) {
    if (!event) return;
    if (event.type === 'state_sync') {
      state.profiles = event.profiles || [];
      state.tabs = event.tabs || [];
      state.active_profile_id = event.active_profile_id || '';
      state.active_tab_id = event.active_tab_id || null;
      state.bookmarks = event.bookmarks || [];
      state.history = event.history || [];
      state.passwords = event.passwords || [];
      state.settings = event.settings || state.settings;
      state.pending_password = event.pending_password || null;
      renderAll();
    } else if (event.type === 'generated_password') {
      $('gen-pw-output').textContent = event.password;
      $('gen-banner').classList.remove('hidden');
      if (!$('add-pw-form').classList.contains('hidden')) {
        $('pw-form-password').value = event.password;
      }
    } else if (event.type === 'shortcut') {
      if (event.action === 'focus_url') { $('url-input').focus(); $('url-input').select(); }
      else if (event.action === 'command_palette') { openOverlay('cmd-palette'); }
      else if (event.action === 'toggle_sidebar') { $('btn-toggle-sidebar').click(); }
    } else if (event.type === 'ram_stats') {
      const mb = event.total_mb || 0;
      const pill = $('btn-ram-monitor');
      const val = $('ram-value');
      if (pill && val) {
        val.textContent = mb >= 1024 ? `${(mb / 1024).toFixed(2)} GB` : `${mb} MB`;
        pill.classList.remove('warn', 'high');
        if (mb >= 1200) pill.classList.add('high');
        else if (mb >= 500) pill.classList.add('warn');
        pill.title = `Total RAM: ${mb} MB (Shell: ${event.shell_mb || 0} MB • WebView2: ${event.webview_mb || 0} MB • ${event.process_count || 1} proses)\nKlik untuk tidurkan tab latar belakang`;
      }
    } else if (event.type === 'toast') {
      showToast(event.message || '');
    }
  };

  send({ cmd: 'init' });
})();
