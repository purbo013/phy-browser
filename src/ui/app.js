(() => {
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

  function hexToRgba(hex, alpha) {
    const h = (hex || '#6366f1').replace('#', '');
    if (h.length !== 6) return `rgba(99,102,241,${alpha})`;
    const r = parseInt(h.slice(0, 2), 16);
    const g = parseInt(h.slice(2, 4), 16);
    const b = parseInt(h.slice(4, 6), 16);
    return `rgba(${r},${g},${b},${alpha})`;
  }

  let phcTimer = 0;
  function hideProfileHoverCard() {
    if (phcTimer) { clearTimeout(phcTimer); phcTimer = 0; }
    const card = $('profile-hover-card');
    if (card && !card.classList.contains('hidden')) {
      card.classList.add('hidden');
      scheduleViewportLayoutSync();
    }
  }

  function showProfileHoverCard(p, anchorEl) {
    if (!p || !anchorEl || state.draggingProfileId) return;
    if (phcTimer) clearTimeout(phcTimer);
    phcTimer = setTimeout(() => {
      phcTimer = 0;
      if (state.draggingProfileId) return;
      const card = $('profile-hover-card');
      if (!card) return;
      const isLocked = !!p.pin_hash;
      const tabs = state.tabs.filter((t) => t.profile_id === p.id);
      const pins = p.pinned_apps || [];
      const emails = (p.emails || []).filter((e) => e && e.trim() !== '');
      card.style.setProperty('--phc-color', p.color || '#6366f1');

      const emailsHtml = emails.length
        ? `<div class="phc-emails">${emails.map((em) => `<div class="phc-email-pill" title="${escapeHtml(em)}">📧 ${escapeHtml(em)}</div>`).join('')}</div>`
        : '';

      let bodyHtml = '';
      if (isLocked) {
        bodyHtml = `${emailsHtml}<div class="phc-empty">🔒 Terkunci PIN • ${pins.length} Pin • ${tabs.length} Tab Aktif</div>`;
      } else {
        const pinsHtml = pins.length
          ? `<div>
              <div class="phc-sec-lbl">Pinned Apps (${pins.length})</div>
              <div class="phc-pins">${pins.slice(0, 6).map((a) => `
                <div class="phc-pin-chip">
                  <img src="${escapeHtml(getPinnedFavicon(a))}" onerror="this.src='${APP_ICON_URI}'" />
                  <span>${escapeHtml(getPinnedDomainLabel(a))}</span>
                </div>`).join('')}
              </div>
            </div>`
          : '';

        const latestTabs = [...tabs]
          .sort((a, b) => (b.last_active_at || 0) - (a.last_active_at || 0))
          .slice(0, 4);
        const tabsHtml = latestTabs.length
          ? `<div>
              <div class="phc-sec-lbl">Tab Terakhir</div>
              <div class="phc-tabs">${latestTabs.map((t) => {
                const fav = (t.favicon && t.favicon.trim()) ? t.favicon.trim() : APP_ICON_URI;
                const title = t.custom_title || t.title || extractDomain(t.url) || 'Tab Baru';
                const isActive = t.id === state.active_tab_id;
                return `<div class="phc-tab-row${isActive ? ' active' : ''}">
                  <img src="${escapeHtml(fav)}" onerror="this.src='${APP_ICON_URI}'" />
                  <span class="phc-tab-title">${escapeHtml(title)}</span>
                  ${t.is_sleeping ? '<span title="Sleeping">💤</span>' : ''}
                </div>`;
              }).join('')}</div>
            </div>`
          : `<div class="phc-empty">Belum ada tab terbuka</div>`;
        bodyHtml = `${emailsHtml}${pinsHtml}${tabsHtml}`;
      }

      card.innerHTML = `
        <div class="phc-head">
          <div class="phc-prof">
            <span class="phc-dot"></span>
            <span class="phc-name">${escapeHtml(p.name)}${isLocked ? ' 🔒' : ''}</span>
          </div>
          <span class="phc-count">${tabs.length} tab</span>
        </div>
        ${bodyHtml}
      `;

      const ar = anchorEl.getBoundingClientRect();
      const railRect = $('profile-rail').getBoundingClientRect();
      card.style.left = `${Math.max(62, Math.round(railRect.right + 8))}px`;
      card.style.top = '8px';
      card.classList.remove('hidden');
      const ch = card.offsetHeight || 160;
      const top = Math.max(8, Math.min(window.innerHeight - ch - 10, Math.round(ar.top)));
      card.style.top = `${top}px`;
      scheduleViewportLayoutSync();
    }, 90);
  }

  function renderProfiles() {
    const container = $('profile-list');
    container.innerHTML = '';
    const visibleProfiles = state.profiles.filter((p) => !p.is_ephemeral);

    for (const p of visibleProfiles) {
      const count = state.tabs.filter((t) => t.profile_id === p.id).length;
      const isInitial = !p.icon || p.icon.trim() === '';
      const btn = document.createElement('button');
      btn.className = 'profile-pill' + (p.id === state.active_profile_id ? ' active' : '') + (isInitial ? ' is-initial' : '');
      btn.style.setProperty('--p-color', p.color);
      btn.draggable = true;
      btn.innerHTML = `${getProfileIconHtml(p)}${p.pin_hash ? '<span class="profile-lock-dot" title="Terkunci PIN">🔒</span>' : ''}${count > 0 ? `<span class="profile-count-dot">${count}</span>` : ''}`;
      btn.onmouseenter = () => showProfileHoverCard(p, btn);
      btn.onmouseleave = () => hideProfileHoverCard();
      btn.onclick = () => {
        hideProfileHoverCard();
        if (p.id === state.active_profile_id) {
          if (state.overlay) closeOverlay();
          return;
        }
        openSwitchProfileModal(p);
      };
      btn.oncontextmenu = (e) => {
        e.preventDefault();
        e.stopPropagation();
        hideProfileHoverCard();
        send({ cmd: 'show_profile_menu', profile_id: p.id });
      };
      btn.ondragstart = (e) => {
        hideProfileHoverCard();
        state.draggingProfileId = p.id;
        btn.classList.add('dragging');
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('text/plain', p.id);
      };
      btn.ondragend = () => {
        state.draggingProfileId = null;
        btn.classList.remove('dragging');
        container.querySelectorAll('.profile-pill').forEach((el) => {
          el.classList.remove('drag-over-top', 'drag-over-bottom');
        });
      };
      btn.ondragover = (e) => {
        if (!state.draggingProfileId || state.draggingProfileId === p.id) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
        const rect = btn.getBoundingClientRect();
        const isTop = e.clientY < rect.top + rect.height / 2;
        btn.classList.toggle('drag-over-top', isTop);
        btn.classList.toggle('drag-over-bottom', !isTop);
      };
      btn.ondragleave = () => {
        btn.classList.remove('drag-over-top', 'drag-over-bottom');
      };
      btn.ondrop = (e) => {
        e.preventDefault();
        btn.classList.remove('drag-over-top', 'drag-over-bottom');
        const fromId = state.draggingProfileId;
        state.draggingProfileId = null;
        if (!fromId || fromId === p.id) return;
        const rect = btn.getBoundingClientRect();
        const insertBefore = e.clientY < rect.top + rect.height / 2;
        const ids = visibleProfiles.map((x) => x.id).filter((id) => id !== fromId);
        let targetIdx = ids.indexOf(p.id);
        if (!insertBefore) targetIdx += 1;
        ids.splice(targetIdx, 0, fromId);
        send({ cmd: 'reorder_profiles', profile_ids: ids });
      };
      container.appendChild(btn);
    }
  }

  function renderSidebar(prof, activeTab) {
    if (prof) {
      $('sidebar-profile-name').textContent = prof.name;
      $('sidebar-profile-sub').textContent = 'Sesi & Cookie Terisolasi';
      $('sidebar-profile-dot').style.background = prof.color;
      $('sidebar-profile-dot').style.boxShadow = `0 0 10px ${prof.color}`;
      const emailsWrap = $('sidebar-profile-emails');
      if (emailsWrap) {
        const emails = (prof.emails || []).filter((e) => e && e.trim() !== '');
        emailsWrap.innerHTML = '';
        emailsWrap.classList.toggle('hidden', emails.length === 0);
        for (const em of emails) {
          const btn = document.createElement('button');
          btn.type = 'button';
          btn.className = 'sidebar-email-pill';
          btn.title = `Klik untuk salin: ${em}`;
          btn.innerHTML = `<span class="sidebar-email-text">📧 ${escapeHtml(em)}</span><span class="sidebar-email-copy">Salin</span>`;
          btn.onclick = () => {
            copyText(em);
            showToast(`Email disalin: ${em}`);
          };
          emailsWrap.appendChild(btn);
        }
      }
    }

    // Pinned Apps
    if (!(state.renamingPinnedId && document.querySelector('#pinned-grid .pinned-rename-inline'))) {
      const pGrid = $('pinned-grid');
      pGrid.innerHTML = '';
      const apps = (prof && prof.pinned_apps) || [];
      for (const app of apps) {
        const domainLabel = getPinnedDomainLabel(app);
        const favSrc = getPinnedFavicon(app);
        const card = document.createElement('div');
        card.className = 'pinned-item';
        card.dataset.pinnedId = app.id;
        card.title = `${domainLabel}\n${app.url}\n(Klik untuk buka • Klik kanan / Double-klik untuk rename)`;
        card.innerHTML = `
          <button class="pinned-del" title="Hapus Pin">×</button>
          <div class="pinned-icon"><img class="pinned-favicon" src="${escapeHtml(favSrc)}" alt="" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" /></div>
          <div class="pinned-title">${escapeHtml(domainLabel)}</div>
        `;
        card.onclick = (e) => {
          if (e.target.closest('.pinned-del')) {
            send({ cmd: 'remove_pinned_app', profile_id: prof.id, app_id: app.id });
            return;
          }
          if (e.target.closest('.pinned-rename-inline')) return;
          if (state.overlay) state.overlay = null;
          send({ cmd: 'new_tab', profile_id: prof.id, url: app.url, isolated: false });
        };
        card.ondblclick = (e) => {
          if (e.target.closest('.pinned-del')) return;
          e.preventDefault();
          e.stopPropagation();
          openRenamePinnedApp(prof.id, app, card);
        };
        card.oncontextmenu = (e) => {
          e.preventDefault();
          e.stopPropagation();
          openRenamePinnedApp(prof.id, app, card);
        };
        pGrid.appendChild(card);
      }
    }

    // Show all tabs belonging to active profile (pinned first)
    const profileTabs = state.tabs.filter((t) => t.profile_id === state.active_profile_id);
    const pinnedTabs = profileTabs.filter((t) => t.is_pinned);
    const normalTabs = profileTabs.filter((t) => !t.is_pinned);
    const displayTabs = [...pinnedTabs, ...normalTabs];

    $('tabs-count-label').textContent = `TABS (${displayTabs.length})`;
    if (state.renamingTabId && document.querySelector('#tab-list .tab-rename-inline')) {
      return;
    }
    const list = $('tab-list');
    list.innerHTML = '';

    let draggingTabId = null;

    function wireTabDrag(el, t, horizontal) {
      el.draggable = true;
      el.ondragstart = (e) => {
        draggingTabId = t.id;
        el.classList.add('dragging');
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('text/plain', t.id);
      };
      el.ondragend = () => {
        draggingTabId = null;
        el.classList.remove('dragging');
        list.querySelectorAll('.drag-over-top, .drag-over-bottom, .drag-over-left, .drag-over-right').forEach((x) => {
          x.classList.remove('drag-over-top', 'drag-over-bottom', 'drag-over-left', 'drag-over-right');
        });
      };
      el.ondragover = (e) => {
        if (!draggingTabId || draggingTabId === t.id) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
        const rect = el.getBoundingClientRect();
        if (horizontal) {
          const isLeft = e.clientX < rect.left + rect.width / 2;
          el.classList.toggle('drag-over-left', isLeft);
          el.classList.toggle('drag-over-right', !isLeft);
        } else {
          const isTop = e.clientY < rect.top + rect.height / 2;
          el.classList.toggle('drag-over-top', isTop);
          el.classList.toggle('drag-over-bottom', !isTop);
        }
      };
      el.ondragleave = () => {
        el.classList.remove('drag-over-top', 'drag-over-bottom', 'drag-over-left', 'drag-over-right');
      };
      el.ondrop = (e) => {
        e.preventDefault();
        el.classList.remove('drag-over-top', 'drag-over-bottom', 'drag-over-left', 'drag-over-right');
        const fromId = draggingTabId;
        draggingTabId = null;
        if (!fromId || fromId === t.id) return;
        const rect = el.getBoundingClientRect();
        const insertBefore = horizontal
          ? e.clientX < rect.left + rect.width / 2
          : e.clientY < rect.top + rect.height / 2;
        const ids = displayTabs.map((x) => x.id).filter((id) => id !== fromId);
        let targetIdx = ids.indexOf(t.id);
        if (!insertBefore) targetIdx += 1;
        ids.splice(targetIdx, 0, fromId);
        send({ cmd: 'reorder_tabs', tab_ids: ids });
      };
    }

    if (pinnedTabs.length > 0) {
      const pRow = document.createElement('div');
      pRow.className = 'pinned-tabs-row';
      for (const t of pinnedTabs) {
        const isAct = activeTab && activeTab.id === t.id;
        const chip = document.createElement('div');
        chip.className = 'pinned-tab-chip' + (isAct ? ' active' : '') + (t.is_sleeping ? ' sleeping' : '');
        chip.title = `${t.title || 'Pinned Tab'}${t.is_isolated ? ' (Terisolasi)' : ''}\nKlik kanan untuk Unpin / Tutup • Seret untuk geser`;
        const favHtml = t.favicon
          ? `<img src="${escapeHtml(t.favicon)}" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />`
          : `<img src="${APP_ICON_URI}" alt="" />`;
        chip.innerHTML = `<div class="tab-favicon">${favHtml}</div>${t.is_isolated ? '<span class="ptab-iso-dot">🔒</span>' : ''}`;
        chip.onclick = () => {
          if (state.overlay) state.overlay = null;
          send({ cmd: 'activate_tab', tab_id: t.id });
        };
        chip.onauxclick = (e) => {
          if (e.button === 1) {
            e.preventDefault();
            send({ cmd: 'close_tab', tab_id: t.id });
          }
        };
        chip.oncontextmenu = (e) => {
          e.preventDefault();
          e.stopPropagation();
          send({ cmd: 'show_tab_menu', tab_id: t.id });
        };
        wireTabDrag(chip, t, true);
        pRow.appendChild(chip);
      }
      list.appendChild(pRow);
    }

    for (const t of normalTabs) {
      const isAct = activeTab && activeTab.id === t.id;
      const item = document.createElement('div');
      item.className = 'tab-item' + (isAct ? ' active' : '') + (t.is_sleeping ? ' sleeping' : '');
      item.title = `${t.title || 'New Tab'} — Seret untuk geser • Klik kanan untuk Pin/Tutup`;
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
      item.onauxclick = (e) => {
        if (e.button === 1) {
          e.preventDefault();
          send({ cmd: 'close_tab', tab_id: t.id });
        }
      };
      item.oncontextmenu = (e) => {
        e.preventDefault();
        e.stopPropagation();
        send({ cmd: 'show_tab_menu', tab_id: t.id });
      };
      item.dataset.tabId = t.id;
      item.ondblclick = (e) => {
        if (e.target.closest('.tab-close')) return;
        e.stopPropagation();
        openRenameTabModal(t.id, t.title || '');
      };
      wireTabDrag(item, t, false);
      list.appendChild(item);
    }
  }

  function renderHorizontalTabbar(prof, activeTab) {
    if (prof) {
      $('htab-profile-name').textContent = prof.name;
      $('htab-profile-dot').style.background = prof.color;
      $('htab-profile-dot').style.boxShadow = `0 0 8px ${prof.color}`;
    }

    const profileTabs = state.tabs.filter((t) => t.profile_id === state.active_profile_id);
    const displayTabs = [
      ...profileTabs.filter((t) => t.is_pinned),
      ...profileTabs.filter((t) => !t.is_pinned),
    ];
    const list = $('htab-list');
    if (state.renamingTabId && list.querySelector('.tab-rename-inline')) {
      return;
    }
    list.innerHTML = '';

    let draggingHTabId = null;

    for (const t of displayTabs) {
      const isAct = activeTab && activeTab.id === t.id;
      const item = document.createElement('div');
      item.className = 'htab-item' + (isAct ? ' active' : '') + (t.is_sleeping ? ' sleeping' : '') + (t.is_pinned ? ' pinned' : '');
      item.draggable = true;
      item.title = `${t.title || 'New Tab'}${t.is_isolated ? ' (Terisolasi)' : ''}${t.is_pinned ? ' • Pinned' : ''}\nSeret untuk geser • Klik kanan untuk Pin/Unpin`;
      const favHtml = t.favicon
        ? `<img src="${escapeHtml(t.favicon)}" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />`
        : `<img src="${APP_ICON_URI}" alt="" />`;

      if (t.is_pinned) {
        item.innerHTML = `
          <div class="tab-favicon">${favHtml}</div>
          ${t.is_isolated ? '<span class="ptab-iso-dot">🔒</span>' : ''}
        `;
      } else {
        item.innerHTML = `
          <div class="tab-favicon">${favHtml}</div>
          ${t.is_isolated ? '<span style="font-size:10px" title="Tab Terisolasi">🔒</span>' : ''}
          <div class="htab-title">${escapeHtml(t.title || 'New Tab')}</div>
          ${t.is_sleeping ? '<span style="font-size:10px" title="Tab Tidur">💤</span>' : ''}
          <button class="htab-close" title="Tutup Tab">✕</button>
        `;
      }

      item.onclick = (e) => {
        if (e.target.closest('.htab-close')) {
          send({ cmd: 'close_tab', tab_id: t.id });
          return;
        }
        if (state.overlay) state.overlay = null;
        send({ cmd: 'activate_tab', tab_id: t.id });
      };
      item.onauxclick = (e) => {
        if (e.button === 1) {
          e.preventDefault();
          send({ cmd: 'close_tab', tab_id: t.id });
        }
      };
      item.oncontextmenu = (e) => {
        e.preventDefault();
        e.stopPropagation();
        send({ cmd: 'show_tab_menu', tab_id: t.id });
      };
      item.dataset.tabId = t.id;
      item.ondblclick = (e) => {
        if (e.target.closest('.htab-close')) return;
        e.stopPropagation();
        openRenameTabModal(t.id, t.title || '');
      };
      item.ondragstart = (e) => {
        draggingHTabId = t.id;
        item.classList.add('dragging');
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('text/plain', t.id);
      };
      item.ondragend = () => {
        draggingHTabId = null;
        item.classList.remove('dragging');
        list.querySelectorAll('.htab-item').forEach((x) => x.classList.remove('drag-over-left', 'drag-over-right'));
      };
      item.ondragover = (e) => {
        if (!draggingHTabId || draggingHTabId === t.id) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
        const rect = item.getBoundingClientRect();
        const isLeft = e.clientX < rect.left + rect.width / 2;
        item.classList.toggle('drag-over-left', isLeft);
        item.classList.toggle('drag-over-right', !isLeft);
      };
      item.ondragleave = () => {
        item.classList.remove('drag-over-left', 'drag-over-right');
      };
      item.ondrop = (e) => {
        e.preventDefault();
        item.classList.remove('drag-over-left', 'drag-over-right');
        const fromId = draggingHTabId;
        draggingHTabId = null;
        if (!fromId || fromId === t.id) return;
        const rect = item.getBoundingClientRect();
        const insertBefore = e.clientX < rect.left + rect.width / 2;
        const ids = displayTabs.map((x) => x.id).filter((id) => id !== fromId);
        let targetIdx = ids.indexOf(t.id);
        if (!insertBefore) targetIdx += 1;
        ids.splice(targetIdx, 0, fromId);
        send({ cmd: 'reorder_tabs', tab_ids: ids });
      };
      list.appendChild(item);
    }
  }

  function renderTopbar(prof, tab) {
    const pillIcon = $('omnibox-profile-icon');
    const pillName = $('omnibox-profile-name');
    if (tab && tab.is_isolated && prof) {
      pillIcon.innerHTML = getProfileIconHtml(prof);
      pillName.textContent = `${prof.name} • 🔒 Tab Unik`;
    } else if (prof) {
      pillIcon.innerHTML = getProfileIconHtml(prof);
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
    $('sp-profile').textContent = prof ? `${getProfileDisplayIcon(prof)} ${prof.name}` : 'Terisolasi';
    $('sp-username').value = p.username || '';
    $('sp-password').value = p.password || '';
  }

  function renderOverlays() {
    const views = ['view-newtab', 'view-vault', 'view-bookmarks', 'view-history', 'view-notes', 'view-lan', 'view-ext', 'view-blocker', 'view-settings', 'view-profile-modal', 'view-cmd-palette', 'view-bookmark-modal', 'view-delete-profile-modal', 'view-switch-profile-modal', 'view-vault-unlock-modal'];
    for (const v of views) $(v).classList.add('hidden');

    // Rail active states
    $('btn-open-blocker').classList.toggle('active', state.overlay === 'blocker');
    $('btn-open-ext').classList.toggle('active', state.overlay === 'ext');
    $('btn-open-notes').classList.toggle('active', state.overlay === 'notes');
    $('btn-open-lan').classList.toggle('active', state.overlay === 'lan');
    $('btn-open-vault').classList.toggle('active', state.overlay === 'vault');
    $('btn-open-bookmarks').classList.toggle('active', state.overlay === 'bookmarks');
    $('btn-open-history').classList.toggle('active', state.overlay === 'history');
    $('btn-open-settings').classList.toggle('active', state.overlay === 'settings');

    if (state.overlay === 'blocker') {
      const tab = getActiveTab();
      if (!tab || !tab.url || tab.url.startsWith('phy://')) {
        $('view-newtab').classList.remove('hidden');
        renderNewTab();
      }
      $('view-blocker').classList.remove('hidden');
      renderBlockerPanel();
    } else if (state.overlay === 'ext') {
      $('view-ext').classList.remove('hidden');
      renderExtensionsPanel();
    } else if (state.overlay === 'notes') {
      $('view-notes').classList.remove('hidden');
      renderNotes();
    } else if (state.overlay === 'lan') {
      state.lan.unread = false;
      $('lan-unread-dot').classList.add('hidden');
      $('view-lan').classList.remove('hidden');
      renderLanPanel();
    } else if (state.overlay === 'vault') {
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
      send({ cmd: 'list_network_adapters' });
    } else if (state.overlay === 'profile-modal') {
      $('view-profile-modal').classList.remove('hidden');
      renderProfileModal();
    } else if (state.overlay === 'cmd-palette') {
      $('view-cmd-palette').classList.remove('hidden');
      renderCmdPalette();
      setTimeout(() => $('cmd-input').focus(), 20);
    } else if (state.overlay === 'bookmark-modal') {
      $('view-bookmark-modal').classList.remove('hidden');
      setTimeout(() => $('bmm-title').focus(), 20);
    } else if (state.overlay === 'delete-profile-modal') {
      $('view-delete-profile-modal').classList.remove('hidden');
      setTimeout(() => $('dpm-confirm-input').focus(), 20);
    } else if (state.overlay === 'switch-profile-modal') {
      $('view-switch-profile-modal').classList.remove('hidden');
      setTimeout(() => $('spm-confirm-btn').focus(), 20);
    } else if (state.overlay === 'vault-unlock-modal') {
      $('view-vault-unlock-modal').classList.remove('hidden');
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
      $('ntp-badge-icon').textContent = getProfileDisplayIcon(prof);
      $('ntp-badge-name').textContent = prof.name;
      $('ntp-apps-profile').textContent = prof.name;

      const grid = $('ntp-apps-grid');
      grid.innerHTML = '';
      for (const app of prof.pinned_apps || []) {
        const domainLabel = getPinnedDomainLabel(app);
        const favSrc = getPinnedFavicon(app);
        const card = document.createElement('div');
        card.className = 'ntp-app-card';
        card.title = `${domainLabel}\n${app.url}`;
        card.innerHTML = `<div class="ic"><img src="${escapeHtml(favSrc)}" alt="" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" /></div><div class="nm">${escapeHtml(domainLabel)}</div>`;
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

  function renderProfileFilterMenu(containerId, itemsList, selectedId, onSelect) {
    const nav = $(containerId);
    if (!nav) return;
    const visibleProfiles = state.profiles.filter((p) => !p.is_ephemeral);
    const validIds = new Set(['all', ...visibleProfiles.map((p) => p.id)]);
    const activeId = validIds.has(selectedId) ? selectedId : 'all';

    nav.innerHTML = '';
    const mkBtn = (id, iconHtml, label, count) => {
      const btn = document.createElement('button');
      btn.className = 'settings-nav-btn' + (activeId === id ? ' active' : '');
      btn.innerHTML = `${iconHtml}<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escapeHtml(label)}</span><span class="prof-menu-count">${count}</span>`;
      btn.onclick = () => onSelect(id);
      nav.appendChild(btn);
    };

    mkBtn('all', '<span>🌐</span>', 'Semua Profil', itemsList.length);
    for (const p of visibleProfiles) {
      const count = itemsList.filter((it) => it.profile_id === p.id).length;
      mkBtn(p.id, getProfileIconHtml(p), p.name, count);
    }
  }

  function renderVault() {
    const q = ($('vault-search').value || '').toLowerCase();
    const currentFilter = state.vaultFilter || 'all';
    renderProfileFilterMenu('vault-profile-menu', state.passwords, currentFilter, (id) => {
      state.vaultFilter = id;
      renderVault();
    });

    // Also populate add-password profile dropdown
    const formProf = $('pw-form-profile');
    formProf.innerHTML = state.profiles.filter((p) => !p.is_ephemeral)
      .map((p) => `<option value="${escapeHtml(p.id)}" ${p.id === state.active_profile_id ? 'selected' : ''}>${escapeHtml(getProfileDisplayIcon(p))} ${escapeHtml(p.name)}</option>`)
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
            ${prof ? `<span class="item-tag">${escapeHtml(getProfileDisplayIcon(prof))} ${escapeHtml(prof.name)}</span>` : ''}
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

  function getPinnedDomainLabel(app) {
    if (app && app.custom_title && app.custom_title.trim() !== '') {
      return app.custom_title.trim();
    }
    const d = extractDomain(app && app.url);
    if (d) return d.replace(/^www\./i, '');
    return (app && app.title) || 'App';
  }

  function openRenamePinnedApp(profileId, app, cardEl) {
    document.querySelectorAll('.pinned-rename-inline').forEach((el) => el.blur());
    const card = cardEl || document.querySelector(`[data-pinned-id="${CSS.escape(app.id)}"]`);
    if (!card) return;
    const titleEl = card.querySelector('.pinned-title');
    if (!titleEl) return;

    state.renamingPinnedId = app.id;
    const currentLabel = getPinnedDomainLabel(app);
    const inp = document.createElement('input');
    inp.type = 'text';
    inp.className = 'pinned-rename-inline';
    inp.value = currentLabel;
    inp.placeholder = 'Kosong = Domain';
    titleEl.replaceWith(inp);

    let finished = false;
    const finish = (save) => {
      if (finished) return;
      finished = true;
      state.renamingPinnedId = null;
      if (save) {
        const nextTitle = (inp.value || '').trim();
        if (nextTitle !== currentLabel || nextTitle === '') {
          send({ cmd: 'rename_pinned_app', profile_id: profileId, app_id: app.id, title: nextTitle });
          showToast(nextTitle ? 'Label pin diperbarui' : 'Label pin dikembalikan ke domain');
        } else {
          renderAll();
        }
      } else {
        renderAll();
      }
    };

    inp.onclick = (e) => e.stopPropagation();
    inp.ondblclick = (e) => e.stopPropagation();
    inp.onmousedown = (e) => e.stopPropagation();
    inp.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') { e.preventDefault(); finish(true); }
      else if (e.key === 'Escape') { e.preventDefault(); finish(false); }
    };
    inp.onblur = () => finish(true);
    setTimeout(() => { inp.focus(); inp.select(); }, 10);
  }

  function getPinnedFavicon(app) {
    const icon = app && app.icon ? app.icon.trim() : '';
    if (icon && /^(https?:\/\/|data:)/i.test(icon)) return icon;
    try {
      const u = new URL(app.url);
      return `${u.origin}/favicon.ico`;
    } catch (_) {
      return APP_ICON_URI;
    }
  }

  function getBookmarkFavicon(bm) {
    if (bm && bm.favicon && bm.favicon.trim() !== '') return bm.favicon;
    try {
      const u = new URL(bm.url);
      return `${u.origin}/favicon.ico`;
    } catch (_) {
      return APP_ICON_URI;
    }
  }

  let draggingBmId = null;

  function reorderLocalBookmark(sourceId, targetId, insertAfter) {
    if (!sourceId || !targetId || sourceId === targetId) return;
    const fromIdx = state.bookmarks.findIndex((b) => b.id === sourceId);
    if (fromIdx === -1) return;
    const [moved] = state.bookmarks.splice(fromIdx, 1);
    const toIdx = state.bookmarks.findIndex((b) => b.id === targetId);
    if (toIdx === -1) {
      state.bookmarks.splice(fromIdx, 0, moved);
      return;
    }
    state.bookmarks.splice(insertAfter ? toIdx + 1 : toIdx, 0, moved);
  }

  function formatBytes(bytes) {
    if (!bytes) return '0 B';
    const units = ['B', 'KB', 'MB', 'GB'];
    let v = bytes;
    let u = 0;
    while (v >= 1024 && u < units.length - 1) {
      v /= 1024;
      u++;
    }
    return `${v.toFixed(u === 0 ? 0 : 1)} ${units[u]}`;
  }

  function getSelectedLanPeer() {
    const peers = state.lan.peers || [];
    if (!peers.length) return null;
    return peers.find((p) => `${p.ip}:${p.tcp_port}` === state.lan.selectedPeerKey) || peers[0];
  }

  function renderLanPanel() {
    $('lan-identity-sub').textContent =
      `Perangkat ini: ${state.lan.device_name || '-'} (Port ${state.lan.tcp_port}) • ${state.lan.has_pin ? '🔒 PIN Aktif' : 'Tanpa PIN'} • Kirim note, gambar, video & file dalam 1 jaringan`;
    if (document.activeElement !== $('lan-dev-name')) {
      $('lan-dev-name').value = state.settings.lan_device_name || state.lan.device_name || '';
    }
    if (document.activeElement !== $('lan-pin-input')) {
      $('lan-pin-input').value = state.settings.lan_pin || '';
    }

    const pList = $('lan-peers-list');
    pList.innerHTML = '';
    const peers = state.lan.peers || [];
    const sel = getSelectedLanPeer();
    if (sel) state.lan.selectedPeerKey = `${sel.ip}:${sel.tcp_port}`;

    if (!peers.length) {
      pList.innerHTML = '<span class="bm-bar-empty">Belum ada PhyBrowser lain terdeteksi di Wi-Fi/LAN ini. Buka PhyBrowser di perangkat lain atau klik "+ Tambah IP Manual / Tailscale".</span>';
    } else {
      for (const p of peers) {
        const key = `${p.ip}:${p.tcp_port}`;
        const chip = document.createElement('button');
        chip.className = 'lan-peer-chip' + (key === state.lan.selectedPeerKey ? ' selected' : '');
        chip.innerHTML = `<span>${p.is_manual ? '🌐' : '💻'}</span><span>${escapeHtml(p.name)}</span><span style="opacity:.65;font-size:10.5px">${escapeHtml(p.ip)}</span>`;
        chip.onclick = () => {
          state.lan.selectedPeerKey = key;
          renderLanPanel();
        };
        pList.appendChild(chip);
      }
    }

    const list = $('lan-items-list');
    const items = state.lan.items || [];
    if (!items.length) {
      list.innerHTML = '<div class="empty-state">Belum ada kiriman note atau file.<br/>Pilih perangkat tujuan di atas lalu kirim catatan, link, gambar, atau video!</div>';
      return;
    }

    list.innerHTML = '';
    for (const it of items) {
      const card = document.createElement('div');
      card.className = 'item-card';
      const isIn = it.direction === 'in';
      const kindIcon = it.kind === 'note' ? '📝' : it.kind === 'image' ? '🖼️' : it.kind === 'video' ? '🎬' : '📄';
      let timeStr = '';
      try {
        timeStr = new Date(it.created_at).toLocaleString('id-ID', { hour: '2-digit', minute: '2-digit', day: '2-digit', month: 'short' });
      } catch (_) {}

      const isUrlNote = it.kind === 'note' && /^https?:\/\/\S+$/i.test((it.text || '').trim());
      card.innerHTML = `
        <div class="item-main">
          <div class="item-title">
            <span>${kindIcon}</span>
            <span class="lan-dir-badge ${isIn ? 'in' : 'out'}">${isIn ? 'Diterima dari' : 'Dikirim ke'} ${escapeHtml(it.peer_name)}</span>
            <span style="font-size:11px;color:var(--text-muted);font-weight:500">${escapeHtml(it.peer_ip)}${timeStr ? ' • ' + timeStr : ''}</span>
          </div>
          ${it.kind === 'note'
            ? `<div class="lan-note-body">${escapeHtml(it.text)}</div>`
            : `<div class="item-sub"><strong>${escapeHtml(it.filename)}</strong> • ${formatBytes(it.size_bytes)}${it.file_path ? ' • ' + escapeHtml(it.file_path) : ''}</div>`
          }
        </div>
        <div class="item-actions">
          ${isUrlNote ? '<button class="btn-primary-sm act-open-url">Buka Link</button>' : ''}
          ${it.kind === 'note' ? '<button class="btn-ghost-sm act-copy">📋 Salin</button>' : ''}
          ${it.file_path ? '<button class="btn-primary-sm act-open-file">Buka File</button>' : ''}
          ${it.file_path ? '<button class="btn-ghost-sm act-open-dir">📁 Folder</button>' : ''}
          <button class="btn-danger-sm act-del">✕</button>
        </div>
      `;

      const openUrlBtn = card.querySelector('.act-open-url');
      if (openUrlBtn) {
        openUrlBtn.onclick = () => {
          closeOverlay();
          send({ cmd: 'new_tab', url: it.text.trim(), isolated: false });
        };
      }
      const copyBtn = card.querySelector('.act-copy');
      if (copyBtn) {
        copyBtn.onclick = () => {
          copyText(it.text);
          showToast('Note disalin!');
        };
      }
      const openFileBtn = card.querySelector('.act-open-file');
      if (openFileBtn) {
        openFileBtn.onclick = () => send({ cmd: 'lan_open_path', path: it.file_path });
      }
      const openDirBtn = card.querySelector('.act-open-dir');
      if (openDirBtn) {
        openDirBtn.onclick = () => {
          const folder = it.file_path.replace(/[\\/][^\\/]+$/, '');
          send({ cmd: 'lan_open_path', path: folder });
        };
      }
      card.querySelector('.act-del').onclick = () => send({ cmd: 'lan_delete_item', item_id: it.id });
      list.appendChild(card);
    }
  }

  function renderBlockerPanel() {
    const blk = state.blocker || { enabled: true, default_mode: 'domain', blocked: [], whitelist: [], keywords: [], pending: [] };
    $('blk-enabled-toggle').checked = blk.enabled !== false;
    $('blk-default-mode').value = blk.default_mode || 'domain';
    const activeProf = (state.profiles || []).find((p) => p.id === state.active_profile_id);
    if ($('blk-profile-name')) $('blk-profile-name').textContent = activeProf ? activeProf.name : 'Profil';
    if ($('blk-profile-toggle')) $('blk-profile-toggle').checked = !activeProf || activeProf.blocker_enabled !== false;

    const pending = blk.pending || [];
    $('blk-pending-count').textContent = String(pending.length);
    const pendPerPage = 5;
    const pendPages = Math.max(1, Math.ceil(pending.length / pendPerPage));
    state.blkPendPage = Math.max(1, Math.min(state.blkPendPage, pendPages));
    $('blk-pend-page').textContent = `${state.blkPendPage}/${pendPages}`;

    const pendList = $('blk-pending-list');
    pendList.innerHTML = '';
    if (!pending.length) {
      pendList.innerHTML = '<span class="bm-bar-empty">Belum ada tab baru terdeteksi.</span>';
    } else {
      const slice = pending.slice((state.blkPendPage - 1) * pendPerPage, state.blkPendPage * pendPerPage);
      for (const p of slice) {
        const row = document.createElement('div');
        row.className = 'blk-pending-row';
        row.innerHTML = `
          <span class="blk-pending-url" title="${escapeHtml(p.url)}">${escapeHtml(p.url)}</span>
          <div class="blk-pending-acts">
            <span class="item-tag" title="Deteksi">${p.hits || 1}x</span>
            <button class="btn-danger-sm act-dom" title="Blokir Domain">Dom</button>
            <button class="btn-ghost-sm act-url" title="Blokir Full URL">URL</button>
            <button class="btn-primary-sm act-allow" title="Izinkan Domain">Allow</button>
            <button class="btn-ghost-sm act-dis" title="Abaikan">✕</button>
          </div>
        `;
        row.querySelector('.act-dom').onclick = () => send({ cmd: 'blocker_block_url', url: p.url, mode: 'domain' });
        row.querySelector('.act-url').onclick = () => send({ cmd: 'blocker_block_url', url: p.url, mode: 'full' });
        row.querySelector('.act-allow').onclick = () => send({ cmd: 'blocker_allow_url', url: p.url });
        row.querySelector('.act-dis').onclick = () => send({ cmd: 'blocker_dismiss_pending', url: p.url });
        pendList.appendChild(row);
      }
    }

    const domainList = (blk.blocked || []).filter((b) => b.mode === 'domain');
    const fullList = (blk.blocked || []).filter((b) => b.mode !== 'domain');
    const kwList = blk.keywords || [];
    const wlList = blk.whitelist || [];

    $('blk-cnt-domain').textContent = String(domainList.length);
    $('blk-cnt-full').textContent = String(fullList.length);
    $('blk-cnt-keyword').textContent = String(kwList.length);
    $('blk-cnt-whitelist').textContent = String(wlList.length);

    document.querySelectorAll('[data-blk-tab]').forEach((b) => {
      b.classList.toggle('active', b.getAttribute('data-blk-tab') === state.blkTab);
    });

    const addInput = $('blk-add-input');
    if (state.blkTab === 'keyword') addInput.placeholder = 'Tambah kata kunci blokir (misal: shorts, /reels) lalu Enter...';
    else if (state.blkTab === 'whitelist') addInput.placeholder = 'Tambah domain whitelist (misal: youtube.com) lalu Enter...';
    else if (state.blkTab === 'full') addInput.placeholder = 'Tambah URL penuh yang diblokir lalu Enter...';
    else addInput.placeholder = 'Tambah domain yang diblokir (misal: facebook.com) lalu Enter...';

    let activeItems = [];
    if (state.blkTab === 'domain') activeItems = domainList.map((x) => ({ type: 'blocked', mode: 'domain', label: x.url, hits: x.hits || 0 }));
    else if (state.blkTab === 'full') activeItems = fullList.map((x) => ({ type: 'blocked', mode: 'full', label: x.url, hits: x.hits || 0 }));
    else if (state.blkTab === 'keyword') activeItems = kwList.map((x) => ({ type: 'keyword', mode: null, label: x.keyword, hits: x.hits || 0 }));
    else activeItems = wlList.map((x) => ({ type: 'whitelist', mode: null, label: x.url, hits: x.hits || 0 }));

    const perPage = 8;
    const totalPages = Math.max(1, Math.ceil(activeItems.length / perPage));
    state.blkListPage = Math.max(1, Math.min(state.blkListPage, totalPages));
    $('blk-list-page').textContent = `${state.blkListPage}/${totalPages}`;

    const rList = $('blk-rules-list');
    if (!activeItems.length) {
      rList.innerHTML = '<div class="empty-state">Daftar masih kosong. Tambahkan rule di atas atau klik dari "Tab Baru Terdeteksi".</div>';
      return;
    }

    rList.innerHTML = '';
    const slice = activeItems.slice((state.blkListPage - 1) * perPage, state.blkListPage * perPage);
    const wrap = document.createElement('div');
    wrap.className = 'blk-table-wrap';
    const table = document.createElement('table');
    table.className = 'blk-table';
    table.innerHTML = `
      <thead>
        <tr>
          <th>Rule</th>
          <th style="width:44px;text-align:center;">Hit</th>
          <th style="width:54px;text-align:right;">Aksi</th>
        </tr>
      </thead>
      <tbody></tbody>
    `;
    const tbody = table.querySelector('tbody');
    for (const item of slice) {
      const tr = document.createElement('tr');
      const icon = item.type === 'whitelist' ? '✅' : item.type === 'keyword' ? '🔤' : '🚫';
      tr.innerHTML = `
        <td class="blk-td-rule" title="${escapeHtml(item.label)}">${icon} ${escapeHtml(item.label)}</td>
        <td class="blk-td-hits">${item.hits}x</td>
        <td class="blk-td-act"><button class="btn-danger-sm act-del">Hapus</button></td>
      `;
      tr.querySelector('.act-del').onclick = () => {
        send({ cmd: 'blocker_remove_entry', list_type: item.type, value: item.label, mode: item.mode });
      };
      tbody.appendChild(tr);
    }
    wrap.appendChild(table);
    rList.appendChild(wrap);
  }

  function renderExtensionsPanel() {
    const list = $('ext-list');
    const items = state.extensions || [];
    if (!items.length) {
      list.innerHTML = '<div class="empty-state">Belum ada extension terpasang.<br/>Klik <strong>"📂 Load Unpacked"</strong> untuk memuat folder extension buatanmu sendiri (berisi <code>manifest.json</code>), atau klik <strong>"+ Userscript"</strong> untuk menambah script JS/CSS kustom.</div>';
      return;
    }
    list.innerHTML = '';
    for (const ext of items) {
      const card = document.createElement('div');
      card.className = 'item-card';
      card.innerHTML = `
        <div class="item-main">
          <div class="item-title">
            <span>${ext.kind === 'unpacked' ? '🧩' : '📜'} ${escapeHtml(ext.name)}</span>
            <span class="item-tag">v${escapeHtml(ext.version || '1.0')}</span>
            <span class="lan-dir-badge ${ext.enabled ? 'in' : 'out'}">${ext.enabled ? 'Aktif' : 'Nonaktif'}</span>
          </div>
          <div class="item-sub">${escapeHtml(ext.description || (ext.folder_path || ext.matches || '*://*/*'))}</div>
        </div>
        <div class="item-actions">
          ${ext.popup_path ? '<button class="btn-ghost-sm act-popup">🪟 Popup</button>' : ''}
          ${ext.kind === 'unpacked' ? '<button class="btn-ghost-sm act-reload" title="Muat ulang manifest & script dari folder">🔄 Reload</button>' : ''}
          <button class="btn-ghost-sm act-toggle">${ext.enabled ? 'Nonaktifkan' : 'Aktifkan'}</button>
          <button class="btn-danger-sm act-del">Hapus</button>
        </div>
      `;
      const popBtn = card.querySelector('.act-popup');
      if (popBtn) popBtn.onclick = () => { closeOverlay(); send({ cmd: 'ext_open_popup', ext_id: ext.id }); };
      const relBtn = card.querySelector('.act-reload');
      if (relBtn) relBtn.onclick = () => send({ cmd: 'ext_reload', ext_id: ext.id });
      card.querySelector('.act-toggle').onclick = () => send({ cmd: 'ext_toggle', ext_id: ext.id });
      card.querySelector('.act-del').onclick = () => {
        send({ cmd: 'ext_remove', ext_id: ext.id });
        showToast('Extension dihapus');
      };
      list.appendChild(card);
    }
  }

  function renderBookmarksBar(prof) {
    const list = $('bm-bar-list');
    list.innerHTML = '';
    const profileId = prof ? prof.id : state.active_profile_id;
    const bms = state.bookmarks.filter((b) => b.profile_id === profileId);

    if (!bms.length) {
      const empty = document.createElement('span');
      empty.className = 'bm-bar-empty';
      empty.textContent = 'Klik ☆ atau seret 🔒 dari address bar ke sini untuk tambah bookmark';
      list.appendChild(empty);
      return;
    }

    for (const bm of bms) {
      const chip = document.createElement('button');
      chip.className = 'bm-chip';
      chip.draggable = true;
      chip.dataset.bmId = bm.id;
      chip.title = `${bm.title}\n${bm.url}\n(Klik untuk buka di tab baru • Seret untuk geser • Klik kanan untuk Edit / Hapus)`;
      const favSrc = getBookmarkFavicon(bm);
      chip.innerHTML = `<img class="bm-favicon" src="${escapeHtml(favSrc)}" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" /><span class="bm-chip-title">${escapeHtml(bm.title)}</span>`;
      chip.onclick = () => {
        hideBmContextMenu();
        closeOverlay();
        send({ cmd: 'new_tab', profile_id: bm.profile_id, url: bm.url, isolated: false });
      };
      chip.onauxclick = (e) => {
        if (e.button === 1) {
          e.preventDefault();
          hideBmContextMenu();
          closeOverlay();
          send({ cmd: 'new_tab', profile_id: bm.profile_id, url: bm.url, isolated: false });
        }
      };
      chip.oncontextmenu = (e) => {
        e.preventDefault();
        e.stopPropagation();
        send({ cmd: 'show_bookmark_menu', bookmark_id: bm.id });
      };
      chip.addEventListener('dragstart', (e) => {
        draggingBmId = bm.id;
        chip.classList.add('dragging');
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('application/x-phy-bm-reorder', bm.id);
      });
      chip.addEventListener('dragend', () => {
        draggingBmId = null;
        chip.classList.remove('dragging');
        list.querySelectorAll('.bm-chip').forEach((el) => el.classList.remove('drag-before', 'drag-after'));
      });
      chip.addEventListener('dragover', (e) => {
        if (!draggingBmId || draggingBmId === bm.id) return;
        e.preventDefault();
        e.stopPropagation();
        e.dataTransfer.dropEffect = 'move';
        const rect = chip.getBoundingClientRect();
        const after = e.clientX > rect.left + rect.width / 2;
        chip.classList.toggle('drag-before', !after);
        chip.classList.toggle('drag-after', after);
      });
      chip.addEventListener('dragleave', () => {
        chip.classList.remove('drag-before', 'drag-after');
      });
      chip.addEventListener('drop', (e) => {
        if (!draggingBmId) return;
        e.preventDefault();
        e.stopPropagation();
        const sourceId = draggingBmId;
        const rect = chip.getBoundingClientRect();
        const insertAfter = e.clientX > rect.left + rect.width / 2;
        chip.classList.remove('drag-before', 'drag-after');
        draggingBmId = null;
        if (sourceId === bm.id) return;
        reorderLocalBookmark(sourceId, bm.id, insertAfter);
        renderBookmarksBar(prof);
        send({
          cmd: 'reorder_bookmark',
          bookmark_id: sourceId,
          target_bookmark_id: bm.id,
          insert_after: insertAfter,
        });
      });
      list.appendChild(chip);
    }
  }

  function showBmContextMenu(x, y, bm) {
    state.ctxBookmark = bm;
    const menu = $('bm-ctx-menu');
    menu.classList.remove('hidden');
    const maxX = window.innerWidth - 195;
    const maxY = window.innerHeight - 130;
    menu.style.left = Math.max(8, Math.min(x, maxX)) + 'px';
    menu.style.top = Math.max(8, Math.min(y, maxY)) + 'px';
  }

  function hideBmContextMenu() {
    $('bm-ctx-menu').classList.add('hidden');
  }

  function openEditBookmarkModal(bm) {
    if (!bm) return;
    state.editingBookmarkId = bm.id;
    $('bmm-title').value = bm.title || '';
    $('bmm-url').value = bm.url || '';
    openOverlay('bookmark-modal');
  }

  function renderBookmarks() {
    const q = ($('bm-search').value || '').toLowerCase();
    const currentFilter = state.bmFilter || 'all';
    const visibleProfiles = state.profiles.filter((p) => !p.is_ephemeral);
    renderProfileFilterMenu('bm-profile-menu', state.bookmarks, currentFilter, (id) => {
      state.bmFilter = id;
      renderBookmarks();
    });

    const formProf = $('bm-form-profile');
    formProf.innerHTML = visibleProfiles
      .map((p) => `<option value="${escapeHtml(p.id)}" ${p.id === state.active_profile_id ? 'selected' : ''}>${escapeHtml(getProfileDisplayIcon(p))} ${escapeHtml(p.name)}</option>`)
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
      const favSrc = getBookmarkFavicon(bm);
      const card = document.createElement('div');
      card.className = 'item-card';
      card.draggable = true;
      card.dataset.bmId = bm.id;
      card.innerHTML = `
        <div class="item-main">
          <div class="item-title">
            <img class="bm-favicon" src="${escapeHtml(favSrc)}" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />
            <span>${escapeHtml(bm.title)}</span>
            ${prof ? `<span class="item-tag">${getProfileIconHtml(prof)} ${escapeHtml(prof.name)}</span>` : ''}
          </div>
          <div class="item-sub">${escapeHtml(bm.url)}</div>
        </div>
        <div class="item-actions">
          <button class="btn-primary-sm act-open">Buka</button>
          <button class="btn-ghost-sm act-edit">✏️</button>
          <button class="btn-danger-sm act-del">Hapus</button>
        </div>
      `;
      card.querySelector('.act-open').onclick = () => {
        closeOverlay();
        send({ cmd: 'new_tab', profile_id: bm.profile_id, url: bm.url, isolated: false });
      };
      card.querySelector('.act-edit').onclick = () => openEditBookmarkModal(bm);
      card.querySelector('.act-del').onclick = () => {
        send({ cmd: 'delete_bookmark', bookmark_id: bm.id });
        showToast('Bookmark dihapus');
      };
      card.addEventListener('dragstart', (e) => {
        draggingBmId = bm.id;
        card.classList.add('dragging');
        e.dataTransfer.effectAllowed = 'move';
        e.dataTransfer.setData('application/x-phy-bm-reorder', bm.id);
      });
      card.addEventListener('dragend', () => {
        draggingBmId = null;
        card.classList.remove('dragging');
        list.querySelectorAll('.item-card').forEach((el) => el.classList.remove('drag-before', 'drag-after'));
      });
      card.addEventListener('dragover', (e) => {
        if (!draggingBmId || draggingBmId === bm.id) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = 'move';
        const rect = card.getBoundingClientRect();
        const after = e.clientY > rect.top + rect.height / 2;
        card.classList.toggle('drag-before', !after);
        card.classList.toggle('drag-after', after);
      });
      card.addEventListener('dragleave', () => {
        card.classList.remove('drag-before', 'drag-after');
      });
      card.addEventListener('drop', (e) => {
        if (!draggingBmId) return;
        e.preventDefault();
        const sourceId = draggingBmId;
        const rect = card.getBoundingClientRect();
        const insertAfter = e.clientY > rect.top + rect.height / 2;
        card.classList.remove('drag-before', 'drag-after');
        draggingBmId = null;
        if (sourceId === bm.id) return;
        reorderLocalBookmark(sourceId, bm.id, insertAfter);
        renderBookmarks();
        send({
          cmd: 'reorder_bookmark',
          bookmark_id: sourceId,
          target_bookmark_id: bm.id,
          insert_after: insertAfter,
        });
      });
      list.appendChild(card);
    }
  }

  function renderNotes() {
    const q = ($('notes-search').value || '').toLowerCase();
    const items = (state.notes || []).filter((n) => {
      if (!q) return true;
      return (n.title || '').toLowerCase().includes(q) || (n.content || '').toLowerCase().includes(q);
    });
    const list = $('notes-list');
    if (!items.length) {
      list.innerHTML = '<div class="empty-state">Belum ada catatan global. Klik "+ Tambah Catatan" untuk membuat catatan yang bisa diakses dari semua profil.</div>';
      return;
    }
    list.innerHTML = '';
    for (const n of items) {
      const card = document.createElement('div');
      card.className = 'item-card';
      card.style.alignItems = 'flex-start';
      let dateStr = '';
      try {
        dateStr = new Date(n.updated_at).toLocaleString('id-ID', { day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' });
      } catch (_) {}
      card.innerHTML = `
        <div class="item-main" style="min-width:0;flex:1">
          <div class="item-title">
            ${n.pinned ? '<span class="item-tag">📌 Pinned</span>' : ''}
            <span>${escapeHtml(n.title || 'Catatan Tanpa Judul')}</span>
            ${dateStr ? `<span class="item-tag">${escapeHtml(dateStr)}</span>` : ''}
          </div>
          <div class="item-sub" style="white-space:pre-wrap;word-break:break-word;margin-top:6px;color:var(--text-primary);font-size:12.5px;line-height:1.45">${escapeHtml(n.content || '')}</div>
        </div>
        <div class="item-actions" style="flex-shrink:0">
          <button class="btn-primary-sm act-copy">📋 Salin</button>
          <button class="btn-ghost-sm act-pin" title="${n.pinned ? 'Lepas Pin' : 'Pin di Atas'}">${n.pinned ? '📌' : '📍'}</button>
          <button class="btn-ghost-sm act-edit">✏️</button>
          <button class="btn-danger-sm act-del">Hapus</button>
        </div>
      `;
      card.querySelector('.act-copy').onclick = () => {
        copyText(n.content || '');
        showToast('Catatan disalin ke clipboard');
      };
      card.querySelector('.act-pin').onclick = () => {
        send({ cmd: 'toggle_pin_note', note_id: n.id });
      };
      card.querySelector('.act-edit').onclick = () => {
        state.editingNoteId = n.id;
        $('note-form-title').value = n.title || '';
        $('note-form-content').value = n.content || '';
        $('note-form').classList.remove('hidden');
        $('note-form-content').focus();
      };
      card.querySelector('.act-del').onclick = () => {
        send({ cmd: 'delete_note', note_id: n.id });
        showToast('Catatan dihapus');
      };
      list.appendChild(card);
    }
  }

  function renderHistory() {
    const q = ($('hist-search').value || '').toLowerCase();
    const currentFilter = state.histFilter || 'all';
    renderProfileFilterMenu('hist-profile-menu', state.history, currentFilter, (id) => {
      state.histFilter = id;
      renderHistory();
    });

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
            ${prof ? `<span class="item-tag">${escapeHtml(getProfileDisplayIcon(prof))} ${escapeHtml(prof.name)}</span>` : ''}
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
    $('set-sidebar-floating').checked = !!state.settings.sidebar_floating;
    $('set-profile-rail-autohide').checked = !!state.settings.profile_rail_autohide;
    $('set-bookmarks-bar').checked = state.settings.show_bookmarks_bar !== false;
    $('set-homepage').value = state.settings.homepage || 'phy://newtab';
    const zoomStr = String(state.settings.default_zoom ?? 1);
    $('set-default-zoom').value = ['0.8', '0.9', '1', '1.1', '1.25', '1.5'].includes(zoomStr) ? zoomStr : '1';
    $('set-region').value = state.settings.region || 'auto';
    $('set-vpn-adapter').value = state.settings.vpn_adapter || '';
    $('set-proxy').value = state.settings.proxy_server || '';
    $('set-search-engine').value = state.settings.search_engine || 'google';
    $('set-adblock').checked = !!state.settings.adblock_enabled;
    $('set-dnt').checked = state.settings.dnt_enabled !== false;
    $('set-save-pw').checked = !!state.settings.ask_save_password;
    $('set-clear-history-exit').checked = !!state.settings.clear_history_on_exit;
    $('set-restore').checked = !!state.settings.restore_session;
    $('set-autosleep').value = state.settings.auto_sleep_minutes ?? 10;
    $('set-max-tabs').value = state.settings.max_active_tabs ?? 5;
    $('set-max-profiles').value = state.settings.max_active_profiles ?? 2;
    $('set-sleep-other-profiles').checked = state.settings.sleep_other_profiles_on_switch !== false;
    const hasVaultPass = !!state.settings.vault_passcode_hash;
    $('set-vault-status-badge').textContent = hasVaultPass ? '🔒 Passcode Aktif' : 'Tanpa Passcode';
    $('set-vault-cur-pass').classList.toggle('hidden', !hasVaultPass);
    $('btn-clear-vault-pass').classList.toggle('hidden', !hasVaultPass);
    $('btn-save-vault-pass').textContent = hasVaultPass ? 'Ubah Passcode' : 'Simpan Passcode';
  }

  function pushSettingsUpdate() {
    const updated = {
      ...state.settings,
      theme: $('set-theme').value,
      tab_layout: $('set-tab-layout').value,
      sidebar_floating: $('set-sidebar-floating').checked,
      profile_rail_autohide: $('set-profile-rail-autohide').checked,
      show_bookmarks_bar: $('set-bookmarks-bar').checked,
      homepage: ($('set-homepage').value || '').trim() || 'phy://newtab',
      default_zoom: parseFloat($('set-default-zoom').value || '1') || 1.0,
      region: $('set-region').value || 'auto',
      vpn_adapter: $('set-vpn-adapter').value || '',
      proxy_server: ($('set-proxy').value || '').trim(),
      search_engine: $('set-search-engine').value,
      isolate_per_tab: false,
      adblock_enabled: $('set-adblock').checked,
      dnt_enabled: $('set-dnt').checked,
      ask_save_password: $('set-save-pw').checked,
      clear_history_on_exit: $('set-clear-history-exit').checked,
      restore_session: $('set-restore').checked,
      auto_sleep_minutes: Math.max(0, parseInt($('set-autosleep').value || '0', 10)),
      max_active_tabs: Math.max(1, parseInt($('set-max-tabs').value || '5', 10)),
      max_active_profiles: Math.max(1, parseInt($('set-max-profiles').value || '2', 10)),
      sleep_other_profiles_on_switch: $('set-sleep-other-profiles').checked,
    };
    send({ cmd: 'update_settings', settings: updated });
    showToast('Pengaturan disimpan');
  }

  function renderProfileModal() {
    const isEdit = !!state.editingProfileId;
    const prof = isEdit ? state.profiles.find((p) => p.id === state.editingProfileId) : null;
    $('pm-title').textContent = isEdit ? `Edit Profil: ${prof ? prof.name : ''}` : 'Tambah Profil Akun Baru';
    $('pm-delete').classList.toggle('hidden', !isEdit || state.profiles.filter((p) => !p.is_ephemeral).length <= 1);
    const hasPin = !!(prof && prof.pin_hash && !state.clearingProfilePin);
    $('pm-pin-badge').classList.toggle('hidden', !hasPin);
    $('pm-clear-pin').classList.toggle('hidden', !hasPin);
    $('pm-pin').placeholder = hasPin
      ? 'PIN aktif — isi 4 angka untuk ganti'
      : '4 angka (kosongkan jika tanpa PIN)';

    const emojiWrap = $('pm-emojis');
    emojiWrap.innerHTML = '';

    // Option: Tanpa Ikon (auto first 2 letters of profile name: e.g. Asuna -> As)
    const { first: pFirst, second: pSecond } = getMonogramParts($('pm-name').value);
    const noIconBtn = document.createElement('button');
    noIconBtn.className = 'emoji-opt no-icon' + (state.selectedEmoji === '' ? ' selected' : '');
    noIconBtn.id = 'pm-no-icon-btn';
    noIconBtn.title = 'Tanpa ikon — otomatis ambil 2 huruf depan (contoh: Asuna → As)';
    noIconBtn.innerHTML = `<span id="pm-no-icon-letter" class="mono-badge"><span class="mono-first">${escapeHtml(pFirst)}</span>${pSecond ? `<span class="mono-second">${escapeHtml(pSecond)}</span>` : ''}</span><span>Tanpa Ikon</span>`;
    noIconBtn.onclick = () => { state.selectedEmoji = ''; renderProfileModal(); };
    emojiWrap.appendChild(noIconBtn);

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
    actions.push({ icon: '⭐', title: 'Tampilkan / Sembunyikan Bookmark Bar', sub: 'Ctrl+Shift+B', run: () => { closeOverlay(); toggleBookmarksBar(); } });
    actions.push({ icon: '🔑', title: 'Buka Password Vault', sub: `${state.passwords.length} tersimpan`, run: () => openOverlay('vault') });
    actions.push({ icon: '💤', title: 'Tidurkan Semua Tab Tidak Aktif', sub: 'Hemat RAM', run: () => { closeOverlay(); send({ cmd: 'sleep_inactive_tabs' }); showToast('Tab tidak aktif ditidurkan'); } });
    actions.push({ icon: '⚙️', title: 'Buka Pengaturan', sub: 'Settings', run: () => openOverlay('settings') });

    for (const p of state.profiles.filter((pr) => !pr.is_ephemeral)) {
      actions.push({
        icon: getProfileDisplayIcon(p),
        title: `Pindah ke Profil: ${p.name}`,
        sub: 'Workspace',
        run: () => {
          if (p.id === state.active_profile_id) { closeOverlay(); return; }
          openSwitchProfileModal(p);
        },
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
    state.clearingProfilePin = false;
    state.selectedEmoji = '🚀';
    state.selectedColor = COLORS[state.profiles.length % COLORS.length];
    $('pm-name').value = '';
    $('pm-emails').value = '';
    $('pm-pin').value = '';
    $('pm-dns').value = '';
    openOverlay('profile-modal');
    setTimeout(() => $('pm-name').focus(), 20);
  };
  $('pm-pin').oninput = () => {
    $('pm-pin').value = ($('pm-pin').value || '').replace(/\D/g, '').slice(0, 4);
    if ($('pm-pin').value.length > 0) state.clearingProfilePin = false;
  };
  $('pm-clear-pin').onclick = () => {
    state.clearingProfilePin = true;
    $('pm-pin').value = '';
    renderProfileModal();
    showToast('PIN akan dihapus saat disimpan');
  };
  $('pm-name').oninput = () => {
    const letterEl = $('pm-no-icon-letter');
    if (letterEl) {
      const { first, second } = getMonogramParts($('pm-name').value);
      letterEl.innerHTML = `<span class="mono-first">${escapeHtml(first)}</span>${second ? `<span class="mono-second">${escapeHtml(second)}</span>` : ''}`;
    }
  };
  $('btn-edit-profile').onclick = () => {
    const prof = getActiveProfile();
    if (!prof) return;
    state.editingProfileId = prof.id;
    state.clearingProfilePin = false;
    state.selectedEmoji = prof.icon ?? '';
    state.selectedColor = prof.color;
    $('pm-name').value = prof.name;
    $('pm-emails').value = (prof.emails || []).join('\n');
    $('pm-pin').value = '';
    $('pm-dns').value = prof.dns_provider || '';
    openOverlay('profile-modal');
  };
  function parseProfileEmails(raw) {
    const seen = new Set();
    const out = [];
    for (const part of String(raw || '').split(/[\n,;]+/)) {
      const s = part.trim();
      if (!s) continue;
      const key = s.toLowerCase();
      if (seen.has(key)) continue;
      seen.add(key);
      out.push(s);
    }
    return out;
  }
  $('pm-save').onclick = () => {
    const name = ($('pm-name').value || '').trim() || 'Profil Baru';
    const emails = parseProfileEmails($('pm-emails').value);
    const rawPin = ($('pm-pin').value || '').trim();
    if (rawPin !== '' && !/^\d{4}$/.test(rawPin)) {
      showToast('PIN harus tepat 4 angka (0-9)');
      $('pm-pin').focus();
      return;
    }
    const dns_provider = $('pm-dns').value || '';
    if (state.editingProfileId) {
      send({
        cmd: 'update_profile',
        profile_id: state.editingProfileId,
        name,
        icon: state.selectedEmoji,
        color: state.selectedColor,
        pin: rawPin || null,
        clear_pin: !!state.clearingProfilePin && rawPin === '',
        emails,
        dns_provider,
      });
    } else {
      send({
        cmd: 'create_profile',
        name,
        icon: state.selectedEmoji,
        color: state.selectedColor,
        pin: rawPin || null,
        emails,
        dns_provider,
      });
    }
    state.clearingProfilePin = false;
    $('pm-pin').value = '';
    closeOverlay();
  };
  function openSwitchProfileModal(targetProf) {
    if (!targetProf) return;
    const currentProf = getActiveProfile();
    state.switchingProfileId = targetProf.id;
    $('spm-from-chip').innerHTML = currentProf
      ? `${getProfileIconHtml(currentProf)} <span>${escapeHtml(currentProf.name)}</span>`
      : '<span>-</span>';
    const toChip = $('spm-to-chip');
    toChip.style.setProperty('--sp-color', targetProf.color || '#6366f1');
    toChip.innerHTML = `${getProfileIconHtml(targetProf)} <span>${escapeHtml(targetProf.name)}</span>`;
    $('spm-target-name').textContent = targetProf.name;

    const locked = !!targetProf.pin_hash;
    $('spm-pin-wrap').classList.toggle('hidden', !locked);
    $('spm-pin-error').classList.add('hidden');
    $('spm-pin-error').textContent = '';
    $('spm-pin-input').value = '';
    $('spm-confirm-btn').textContent = locked ? '🔓 Buka Profil' : 'Ya, Pindah Profil';

    openOverlay('switch-profile-modal');
    if (locked) {
      setTimeout(() => $('spm-pin-input').focus(), 30);
    }
  }

  function submitSwitchOrUnlockProfile() {
    const pid = state.switchingProfileId;
    if (!pid) return;
    const targetProf = state.profiles.find((p) => p.id === pid);
    if (targetProf && targetProf.pin_hash) {
      const pin = ($('spm-pin-input').value || '').trim();
      if (!/^\d{4}$/.test(pin)) {
        $('spm-pin-error').textContent = 'Masukkan 4 angka PIN';
        $('spm-pin-error').classList.remove('hidden');
        $('spm-pin-input').focus();
        return;
      }
      send({ cmd: 'unlock_profile', profile_id: pid, pin });
      return;
    }
    state.switchingProfileId = null;
    closeOverlay();
    send({ cmd: 'switch_profile', profile_id: pid });
  }

  $('spm-pin-input').oninput = () => {
    $('spm-pin-input').value = ($('spm-pin-input').value || '').replace(/\D/g, '').slice(0, 4);
    $('spm-pin-error').classList.add('hidden');
    if ($('spm-pin-input').value.length === 4) {
      submitSwitchOrUnlockProfile();
    }
  };
  $('spm-pin-input').onkeydown = (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      submitSwitchOrUnlockProfile();
    }
  };
  $('spm-confirm-btn').onclick = submitSwitchOrUnlockProfile;

  function openDeleteProfileModal(prof) {
    if (!prof) return;
    if (state.profiles.filter((p) => !p.is_ephemeral).length <= 1) {
      showToast('Minimal harus ada 1 profil aktif');
      return;
    }
    state.deletingProfileId = prof.id;
    $('dpm-profile-name').textContent = prof.name;
    $('dpm-confirm-input').value = '';
    $('dpm-confirm-btn').disabled = true;
    openOverlay('delete-profile-modal');
  }

  $('dpm-confirm-input').oninput = () => {
    const ok = $('dpm-confirm-input').value.trim().toLowerCase() === 'delete';
    $('dpm-confirm-btn').disabled = !ok;
  };
  $('dpm-confirm-input').onkeydown = (e) => {
    if (e.key === 'Enter' && !$('dpm-confirm-btn').disabled) $('dpm-confirm-btn').click();
  };
  $('dpm-confirm-btn').onclick = () => {
    if (!state.deletingProfileId) return;
    if ($('dpm-confirm-input').value.trim().toLowerCase() !== 'delete') return;
    send({ cmd: 'delete_profile', profile_id: state.deletingProfileId });
    state.deletingProfileId = null;
    closeOverlay();
    showToast('Profil beserta seluruh datanya telah dimusnahkan');
  };

  $('pm-delete').onclick = () => {
    if (state.editingProfileId) {
      const prof = state.profiles.find((p) => p.id === state.editingProfileId);
      openDeleteProfileModal(prof);
    }
  };

  $('btn-add-pinned').onclick = () => {
    const prof = getActiveProfile();
    const tab = getActiveTab();
    if (!prof) return;
    if (tab && tab.url && !tab.url.startsWith('phy://')) {
      const domain = getPinnedDomainLabel({ url: tab.url, title: tab.title });
      const favicon = (tab.favicon && tab.favicon.trim()) || getPinnedFavicon({ url: tab.url });
      send({
        cmd: 'add_pinned_app',
        profile_id: prof.id,
        title: domain,
        url: tab.url,
        icon: favicon,
      });
      showToast(`${domain} di-pin ke profil ${prof.name}`);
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
  if ($('btn-collapse-sidebar')) {
    $('btn-collapse-sidebar').onclick = () => $('btn-toggle-sidebar').click();
  }
  function toggleBookmarksBar() {
    const next = !(state.settings.show_bookmarks_bar !== false);
    send({ cmd: 'update_settings', settings: { ...state.settings, show_bookmarks_bar: next } });
    showToast(next ? 'Bookmark Bar ditampilkan' : 'Bookmark Bar disembunyikan');
  }
  $('btn-bmbar-hide').onclick = toggleBookmarksBar;

  // Bookmark context menu & edit modal listeners
  window.addEventListener('click', () => hideBmContextMenu());
  window.addEventListener('blur', () => hideBmContextMenu());
  $('bm-ctx-open').onclick = () => {
    const bm = state.ctxBookmark;
    hideBmContextMenu();
    if (!bm) return;
    closeOverlay();
    send({ cmd: 'new_tab', profile_id: bm.profile_id, url: bm.url, isolated: false });
  };
  $('bm-ctx-edit').onclick = () => {
    const bm = state.ctxBookmark;
    hideBmContextMenu();
    openEditBookmarkModal(bm);
  };
  $('bm-ctx-delete').onclick = () => {
    const bm = state.ctxBookmark;
    hideBmContextMenu();
    if (!bm) return;
    send({ cmd: 'delete_bookmark', bookmark_id: bm.id });
    showToast('Bookmark dihapus');
  };
  $('bmm-save').onclick = () => {
    if (!state.editingBookmarkId) return;
    const title = ($('bmm-title').value || '').trim();
    let url = ($('bmm-url').value || '').trim();
    if (!url) {
      showToast('URL tidak boleh kosong');
      return;
    }
    if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
    send({ cmd: 'update_bookmark', bookmark_id: state.editingBookmarkId, title: title || url, url });
    state.editingBookmarkId = null;
    closeOverlay();
    showToast('Bookmark diperbarui');
  };
  $('bmm-title').onkeydown = (e) => { if (e.key === 'Enter') $('bmm-save').click(); };
  $('bmm-url').onkeydown = (e) => { if (e.key === 'Enter') $('bmm-save').click(); };
  $('bmm-delete').onclick = () => {
    if (!state.editingBookmarkId) return;
    send({ cmd: 'delete_bookmark', bookmark_id: state.editingBookmarkId });
    state.editingBookmarkId = null;
    closeOverlay();
    showToast('Bookmark dihapus');
  };

  // Inline Tab Rename (no overlay, no blank screen, no extra window)
  function openRenameTabModal(tabId, currentTitle) {
    document.querySelectorAll('.tab-rename-inline').forEach((el) => el.blur());
    const tabEl = document.querySelector(`[data-tab-id="${CSS.escape(tabId)}"]`);
    if (!tabEl) return;
    const titleEl = tabEl.querySelector('.tab-title') || tabEl.querySelector('.htab-title');
    if (!titleEl) return;

    state.renamingTabId = tabId;
    const prevDraggable = tabEl.draggable;
    tabEl.draggable = false;
    const inp = document.createElement('input');
    inp.type = 'text';
    inp.className = 'tab-rename-inline';
    inp.value = currentTitle || '';
    inp.placeholder = 'Kosong = Auto';
    titleEl.replaceWith(inp);

    let finished = false;
    const finish = (save) => {
      if (finished) return;
      finished = true;
      state.renamingTabId = null;
      tabEl.draggable = prevDraggable;
      if (save) {
        const nextTitle = (inp.value || '').trim();
        if (nextTitle !== (currentTitle || '').trim() || nextTitle === '') {
          send({ cmd: 'rename_tab', tab_id: tabId, title: nextTitle });
          showToast(nextTitle ? 'Nama tab diperbarui' : 'Nama tab dikembalikan ke otomatis');
        } else {
          renderAll();
        }
      } else {
        renderAll();
      }
    };

    inp.onclick = (e) => e.stopPropagation();
    inp.ondblclick = (e) => e.stopPropagation();
    inp.onmousedown = (e) => e.stopPropagation();
    inp.onkeydown = (e) => {
      e.stopPropagation();
      if (e.key === 'Enter') { e.preventDefault(); finish(true); }
      else if (e.key === 'Escape') { e.preventDefault(); finish(false); }
    };
    inp.onblur = () => finish(true);
    setTimeout(() => { inp.focus(); inp.select(); }, 10);
  }

  // Drag & drop URL from Omnibox (or external) onto Bookmark Bar
  $('omnibox-sec').addEventListener('dragstart', (e) => {
    const tab = getActiveTab();
    const rawUrl = (tab && tab.url && !tab.url.startsWith('phy://')) ? tab.url : ($('url-input').value || '').trim();
    if (!rawUrl) {
      e.preventDefault();
      return;
    }
    const title = (tab && tab.title) ? tab.title : rawUrl;
    e.dataTransfer.effectAllowed = 'copy';
    e.dataTransfer.setData('text/uri-list', rawUrl);
    e.dataTransfer.setData('text/plain', rawUrl);
    e.dataTransfer.setData('application/x-phy-bookmark', JSON.stringify({ title, url: rawUrl }));
  });

  const bmBarEl = $('bookmarks-bar');
  bmBarEl.addEventListener('dragover', (e) => {
    e.preventDefault();
    if (draggingBmId) {
      e.dataTransfer.dropEffect = 'move';
      return;
    }
    e.dataTransfer.dropEffect = 'copy';
    bmBarEl.classList.add('drag-over');
  });
  bmBarEl.addEventListener('dragleave', (e) => {
    if (!bmBarEl.contains(e.relatedTarget)) {
      bmBarEl.classList.remove('drag-over');
    }
  });
  bmBarEl.addEventListener('drop', (e) => {
    e.preventDefault();
    bmBarEl.classList.remove('drag-over');
    if (draggingBmId) {
      const sourceId = draggingBmId;
      draggingBmId = null;
      const profBms = state.bookmarks.filter((b) => b.profile_id === state.active_profile_id);
      const lastBm = profBms[profBms.length - 1];
      if (lastBm && lastBm.id !== sourceId) {
        reorderLocalBookmark(sourceId, lastBm.id, true);
        renderBookmarksBar();
        send({
          cmd: 'reorder_bookmark',
          bookmark_id: sourceId,
          target_bookmark_id: lastBm.id,
          insert_after: true,
        });
      }
      return;
    }
    let title = '';
    let url = '';
    const phyRaw = e.dataTransfer.getData('application/x-phy-bookmark');
    if (phyRaw) {
      try {
        const parsed = JSON.parse(phyRaw);
        title = parsed.title || '';
        url = parsed.url || '';
      } catch (_) {}
    }
    if (!url) {
      url = (e.dataTransfer.getData('text/uri-list') || e.dataTransfer.getData('text/plain') || '').trim().split(/\r?\n/)[0];
    }
    if (!url || url.startsWith('phy://')) {
      showToast('Tidak ada alamat web valid untuk disimpan');
      return;
    }
    if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
    const profId = state.active_profile_id;
    const already = state.bookmarks.some((b) => b.url === url && b.profile_id === profId);
    if (already) {
      showToast('Bookmark sudah ada di profil ini');
      return;
    }
    const tab = getActiveTab();
    const fav = (tab && tab.url === url && tab.favicon) ? tab.favicon : '';
    send({ cmd: 'toggle_bookmark', title: title || extractDomain(url) || url, url, profile_id: profId, favicon: fav });
    showToast('Bookmark ditambahkan ke Bookmark Bar!');
  });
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

  $('region-select').onchange = (e) => {
    const region = e.target.value || 'auto';
    const label = e.target.options[e.target.selectedIndex]?.text || region;
    send({ cmd: 'update_settings', settings: { ...state.settings, region } });
    showToast(region === 'auto' ? 'Lokasi dikembalikan ke Asli (Auto)' : `Lokasi diubah ke ${label}`);
  };

  function countryCodeToFlag(cc) {
    if (!cc || cc.length !== 2) return '🌐';
    const code = cc.toUpperCase();
    return String.fromCodePoint(127397 + code.charCodeAt(0), 127397 + code.charCodeAt(1));
  }

  let checkingIp = false;
  let lastIpInfo = { ip: '', cc: '', country: '', city: '', isp: '', org: '', tz: '' };
  let activeAdapters = [];

  function detectVpnStatus(info) {
    const reasons = [];
    // 1. Check active OS VPN/tunnel adapters
    const vpnAdapterRe = /(vpn|wireguard|wintun|tap|tun\b|warp|proton|nord|mullvad|tailscale|zerotier|openvpn|softether|surfshark|expressvpn|windscribe|psiphon|tor\b|ppp|l2tp|sstp|ikev2)/i;
    const upVpnAdapter = activeAdapters.find((a) => a.is_up && (vpnAdapterRe.test(a.name || '') || vpnAdapterRe.test(a.description || '')));
    if (upVpnAdapter) reasons.push(`Adapter ${upVpnAdapter.name}`);
    if (state.settings.vpn_adapter) {
      const sel = activeAdapters.find((a) => a.name === state.settings.vpn_adapter && a.is_up);
      if (sel && !reasons.length) reasons.push(`Adapter ${sel.name}`);
    }
    // 2. Check ISP/Org datacenter/VPN keywords
    const netText = `${info.isp || ''} ${info.org || ''}`;
    const dcRe = /(vpn|proton|mullvad|nord|surfshark|expressvpn|cloudflare|warp|digitalocean|linode|akamai|vultr|hetzner|ovh|amazon|aws|google cloud|oracle|datacenter|hosting|proxy|m247|leaseweb|choopa|zenlayer|packethub|datacamp|cdn77|tzulo)/i;
    if (netText.trim() && dcRe.test(netText)) reasons.push(`ISP/ASN (${(info.org || info.isp).slice(0, 28)})`);
    // 3. Check country outside ID when not using local ISP
    if (info.cc && info.cc.toUpperCase() !== 'ID' && !reasons.length) {
      reasons.push(`Lokasi luar (${info.cc})`);
    }
    return { isVpn: reasons.length > 0, reasons };
  }

  function renderIpPill() {
    const valEl = $('ip-value');
    const flagEl = $('ip-flag');
    const pillEl = $('btn-ip-check');
    const vpnTag = $('ip-vpn-tag');
    if (!lastIpInfo.ip) return;

    const { ip, cc, country, city, isp, org } = lastIpInfo;
    const { isVpn, reasons } = detectVpnStatus(lastIpInfo);

    const ICON_NET_SVG = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.55a11 11 0 0 1 14.08 0"/><path d="M1.42 9a16 16 0 0 1 21.16 0"/><path d="M8.53 16.11a6 6 0 0 1 6.95 0"/><line x1="12" y1="20" x2="12.01" y2="20"/></svg>';
    const ICON_VPN_SVG = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>';
    flagEl.innerHTML = isVpn ? ICON_VPN_SVG : ICON_NET_SVG;
    valEl.textContent = cc ? cc.toUpperCase() : 'IP';

    vpnTag.classList.toggle('hidden', !isVpn);
    pillEl.classList.toggle('vpn-on', isVpn);

    const loc = [city, country].filter(Boolean).join(', ');
    const net = org || isp || '-';
    pillEl.title =
      `IP Publik: ${ip} (Klik untuk salin)\n` +
      `Lokasi: ${loc || cc || 'Unknown'}\n` +
      `ISP/Org: ${net}\n` +
      `Status: ${isVpn ? 'VPN Terdeteksi (' + reasons.join(', ') + ')' : 'Koneksi Langsung (Non-VPN)'}`;
  }

  async function checkPublicIp(notify = false) {
    if (checkingIp) return;
    checkingIp = true;
    const valEl = $('ip-value');
    const flagEl = $('ip-flag');
    const pillEl = $('btn-ip-check');
    const vpnTag = $('ip-vpn-tag');
    if (notify && !lastIpInfo.ip) valEl.textContent = '...';
    try {
      let ip = '';
      let cc = '';
      let country = '';
      let city = '';
      let isp = '';
      let org = '';
      let tz = '';
      try {
        const res = await fetch('https://ipwho.is/', { cache: 'no-store' });
        const d = await res.json();
        if (d && d.ip) {
          ip = d.ip;
          cc = d.country_code || '';
          country = d.country || cc;
          city = d.city || '';
          isp = (d.connection && d.connection.isp) || '';
          org = (d.connection && d.connection.org) || '';
          tz = (d.timezone && d.timezone.id) || '';
        }
      } catch (_) {}
      if (!ip) {
        try {
          const res2 = await fetch('https://ipapi.co/json/', { cache: 'no-store' });
          const d2 = await res2.json();
          if (d2 && d2.ip) {
            ip = d2.ip;
            cc = d2.country_code || '';
            country = d2.country_name || cc;
            city = d2.city || '';
            isp = d2.org || '';
            org = d2.org || '';
            tz = d2.timezone || '';
          }
        } catch (_) {}
      }
      if (ip) {
        lastIpInfo = { ip, cc, country, city, isp, org, tz };
        renderIpPill();
        if (notify) showToast(`IP: ${ip} (${cc || '?'})`);
      } else {
        lastIpInfo = { ip: '', cc: '', country: '', city: '', isp: '', org: '', tz: '' };
        flagEl.innerHTML = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><line x1="1" y1="1" x2="23" y2="23"/><path d="M16.72 11.06A10.94 10.94 0 0 1 19 12.55"/><path d="M5 12.55a10.94 10.94 0 0 1 5.17-2.39"/><path d="M10.71 5.05A16 16 0 0 1 22.58 9"/><path d="M1.42 9a15.91 15.91 0 0 1 4.7-2.88"/><path d="M8.53 16.11a6 6 0 0 1 6.95 0"/><line x1="12" y1="20" x2="12.01" y2="20"/></svg>';
        valEl.textContent = 'Offline';
        vpnTag.classList.add('hidden');
        pillEl.classList.remove('vpn-on');
      }
    } finally {
      checkingIp = false;
    }
  }
  $('btn-ip-check').onclick = () => {
    if (lastIpInfo.ip) {
      copyText(lastIpInfo.ip);
      showToast(`IP disalin: ${lastIpInfo.ip}`);
      checkPublicIp(false);
    } else {
      checkPublicIp(true);
    }
  };
  setTimeout(() => checkPublicIp(false), 700);
  setInterval(() => checkPublicIp(false), 30000);

  $('btn-bookmark').onclick = () => {
    const tab = getActiveTab();
    if (!tab || !tab.url || tab.url.startsWith('phy://')) return;
    send({ cmd: 'toggle_bookmark', title: tab.title || tab.url, url: tab.url, profile_id: tab.profile_id, favicon: tab.favicon || '' });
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
  $('btn-open-blocker').onclick = () => {
    state.overlay === 'blocker' ? closeOverlay() : openOverlay('blocker');
  };
  $('btn-open-ext').onclick = () => {
    state.overlay === 'ext' ? closeOverlay() : openOverlay('ext');
  };
  $('btn-open-notes').onclick = () => state.overlay === 'notes' ? closeOverlay() : openOverlay('notes');
  $('btn-open-lan').onclick = () => {
    if (state.overlay === 'lan') closeOverlay();
    else {
      send({ cmd: 'lan_refresh_peers' });
      openOverlay('lan');
    }
  };
  $('btn-open-vault').onclick = () => state.overlay === 'vault' ? closeOverlay() : openOverlay('vault');
  $('btn-open-bookmarks').onclick = () => state.overlay === 'bookmarks' ? closeOverlay() : openOverlay('bookmarks');
  $('btn-open-history').onclick = () => state.overlay === 'history' ? closeOverlay() : openOverlay('history');
  $('btn-open-settings').onclick = () => state.overlay === 'settings' ? closeOverlay() : openOverlay('settings');
  $('btn-cmd-palette').onclick = () => state.overlay === 'cmd-palette' ? closeOverlay() : openOverlay('cmd-palette');
  $('btn-ram-monitor').onclick = () => { send({ cmd: 'sleep_inactive_tabs' }); };

  document.querySelectorAll('[data-close-overlay]').forEach((b) => (b.onclick = closeOverlay));
  document.querySelectorAll('.modal-backdrop').forEach((bd) => {
    bd.addEventListener('click', (e) => {
      if (e.target === bd) closeOverlay();
    });
  });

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

  // Tab Blocker actions
  $('blk-enabled-toggle').onchange = () => send({ cmd: 'blocker_toggle_enabled' });
  if ($('blk-profile-toggle')) {
    $('blk-profile-toggle').onchange = () => {
      if (state.active_profile_id) {
        send({ cmd: 'blocker_toggle_profile', profile_id: state.active_profile_id });
      }
    };
  }
  $('blk-default-mode').onchange = (e) => send({ cmd: 'blocker_set_default_mode', mode: e.target.value });
  $('blk-pend-prev').onclick = () => { if (state.blkPendPage > 1) { state.blkPendPage--; renderBlockerPanel(); } };
  $('blk-pend-next').onclick = () => { state.blkPendPage++; renderBlockerPanel(); };
  $('blk-pend-clear').onclick = () => send({ cmd: 'blocker_clear_pending' });
  $('blk-list-prev').onclick = () => { if (state.blkListPage > 1) { state.blkListPage--; renderBlockerPanel(); } };
  $('blk-list-next').onclick = () => { state.blkListPage++; renderBlockerPanel(); };
  document.querySelectorAll('[data-blk-tab]').forEach((b) => {
    b.onclick = () => {
      state.blkTab = b.getAttribute('data-blk-tab');
      state.blkListPage = 1;
      renderBlockerPanel();
    };
  });
  function submitBlockerAdd() {
    const val = ($('blk-add-input').value || '').trim();
    if (!val) return;
    if (state.blkTab === 'keyword') send({ cmd: 'blocker_add_keyword', keyword: val });
    else if (state.blkTab === 'whitelist') send({ cmd: 'blocker_allow_url', url: val });
    else if (state.blkTab === 'full') send({ cmd: 'blocker_block_url', url: val, mode: 'full' });
    else send({ cmd: 'blocker_block_url', url: val, mode: 'domain' });
    $('blk-add-input').value = '';
  }
  $('blk-add-btn').onclick = submitBlockerAdd;
  $('blk-add-input').onkeydown = (e) => { if (e.key === 'Enter') submitBlockerAdd(); };

  // Extensions & Userscripts actions
  $('btn-ext-load-unpacked').onclick = () => send({ cmd: 'ext_pick_unpacked' });
  $('btn-ext-add-us').onclick = () => $('ext-us-form').classList.toggle('hidden');
  $('ext-us-cancel').onclick = () => $('ext-us-form').classList.add('hidden');
  $('ext-us-save').onclick = () => {
    const name = ($('ext-us-name').value || '').trim();
    const matches = ($('ext-us-matches').value || '').trim() || '*://*/*';
    const custom_js = $('ext-us-js').value || '';
    const custom_css = $('ext-us-css').value || '';
    if (!custom_js.trim() && !custom_css.trim()) {
      showToast('Isi JavaScript atau CSS kustom terlebih dahulu');
      return;
    }
    send({ cmd: 'ext_add_userscript', name, matches, custom_js, custom_css });
    $('ext-us-name').value = '';
    $('ext-us-js').value = '';
    $('ext-us-css').value = '';
    $('ext-us-form').classList.add('hidden');
  };

  // LAN Share panel actions
  $('btn-lan-refresh').onclick = () => { send({ cmd: 'lan_refresh_peers' }); showToast('Memindai perangkat di jaringan...'); };
  $('btn-lan-clear').onclick = () => { send({ cmd: 'lan_clear_items' }); showToast('Riwayat LAN Share dibersihkan'); };
  $('btn-lan-save-id').onclick = () => {
    const updated = {
      ...state.settings,
      lan_device_name: ($('lan-dev-name').value || '').trim(),
      lan_pin: ($('lan-pin-input').value || '').trim(),
    };
    send({ cmd: 'update_settings', settings: updated });
    showToast('Identitas & PIN LAN disimpan');
  };
  $('btn-lan-manual-toggle').onclick = () => $('lan-manual-form').classList.toggle('hidden');
  $('btn-lan-manual-add').onclick = () => {
    const ip = ($('lan-manual-ip').value || '').trim();
    const port = parseInt($('lan-manual-port').value || '45889', 10) || 45889;
    const name = ($('lan-manual-name').value || '').trim();
    if (!ip) { showToast('Masukkan alamat IP tujuan'); return; }
    send({ cmd: 'lan_add_manual_peer', ip, port, name: name || undefined });
    state.lan.selectedPeerKey = `${ip}:${port}`;
    $('lan-manual-ip').value = '';
    $('lan-manual-name').value = '';
    $('lan-manual-form').classList.add('hidden');
  };
  $('btn-lan-insert-url').onclick = () => {
    const tab = getActiveTab();
    if (!tab || !tab.url || tab.url.startsWith('phy://')) {
      showToast('Tidak ada URL web aktif');
      return;
    }
    const ta = $('lan-note-input');
    ta.value = ta.value ? `${ta.value}\n${tab.url}` : tab.url;
    ta.focus();
  };
  $('btn-lan-send-note').onclick = () => {
    const peer = getSelectedLanPeer();
    if (!peer) { showToast('Pilih perangkat tujuan dulu'); return; }
    const text = ($('lan-note-input').value || '').trim();
    if (!text) { showToast('Tulis catatan dulu'); return; }
    send({ cmd: 'lan_send_note', target_ip: peer.ip, target_port: peer.tcp_port, target_name: peer.name, text });
    $('lan-note-input').value = '';
  };
  $('btn-lan-send-file').onclick = () => {
    const peer = getSelectedLanPeer();
    if (!peer) { showToast('Pilih perangkat tujuan dulu'); return; }
    send({ cmd: 'lan_pick_and_send_file', target_ip: peer.ip, target_port: peer.tcp_port, target_name: peer.name });
  };
  function sendBrowserFileToPeer(file, peer) {
    if (file.size > 35 * 1024 * 1024) {
      showToast('Untuk file > 35 MB, gunakan tombol "📎 Kirim Video / Gambar / File" agar streaming langsung dari disk');
      return;
    }
    const reader = new FileReader();
    reader.onload = () => {
      const res = String(reader.result || '');
      const b64 = res.includes(',') ? res.split(',')[1] : res;
      send({
        cmd: 'lan_send_bytes',
        target_ip: peer.ip,
        target_port: peer.tcp_port,
        target_name: peer.name,
        filename: file.name || `image_${Date.now()}.png`,
        data_b64: b64,
      });
    };
    reader.readAsDataURL(file);
  }
  $('lan-note-input').addEventListener('paste', (e) => {
    const files = e.clipboardData && e.clipboardData.files;
    if (files && files.length > 0) {
      const peer = getSelectedLanPeer();
      if (!peer) { showToast('Pilih perangkat tujuan dulu'); return; }
      e.preventDefault();
      for (const f of files) sendBrowserFileToPeer(f, peer);
    }
  });
  const lanComp = $('lan-composer');
  lanComp.addEventListener('dragover', (e) => { e.preventDefault(); lanComp.classList.add('drag-over'); });
  lanComp.addEventListener('dragleave', () => lanComp.classList.remove('drag-over'));
  lanComp.addEventListener('drop', (e) => {
    e.preventDefault();
    lanComp.classList.remove('drag-over');
    const files = e.dataTransfer && e.dataTransfer.files;
    if (files && files.length > 0) {
      const peer = getSelectedLanPeer();
      if (!peer) { showToast('Pilih perangkat tujuan dulu'); return; }
      for (const f of files) sendBrowserFileToPeer(f, peer);
    }
  });

  // Global Notes listeners
  $('notes-search').oninput = renderNotes;
  $('btn-add-note').onclick = () => {
    state.editingNoteId = null;
    $('note-form-title').value = '';
    $('note-form-content').value = '';
    $('note-form').classList.toggle('hidden');
    if (!$('note-form').classList.contains('hidden')) {
      $('note-form-content').focus();
    }
  };
  $('note-form-cancel').onclick = () => {
    state.editingNoteId = null;
    $('note-form').classList.add('hidden');
  };
  $('btn-note-insert-url').onclick = () => {
    const tab = getActiveTab();
    if (!tab || !tab.url || tab.url.startsWith('phy://')) {
      showToast('Tidak ada URL tab aktif');
      return;
    }
    const ta = $('note-form-content');
    const prefix = ta.value && !ta.value.endsWith('\n') ? '\n' : '';
    ta.value += `${prefix}${tab.url}`;
    ta.focus();
  };
  $('note-form-save').onclick = () => {
    const title = ($('note-form-title').value || '').trim();
    const content = ($('note-form-content').value || '').trim();
    if (!content && !title) {
      showToast('Isi catatan tidak boleh kosong');
      return;
    }
    send({
      cmd: 'save_note',
      id: state.editingNoteId || null,
      title: title || 'Catatan',
      content,
    });
    state.editingNoteId = null;
    $('note-form').classList.add('hidden');
    showToast('Catatan global disimpan');
  };

  // Vault UI actions
  $('vault-search').oninput = renderVault;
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
  $('btn-clear-history').onclick = () => { send({ cmd: 'clear_history' }); showToast('Riwayat dihapus'); };
  let railHideTimer = 0;
  function showAutoHideRail() {
    if (!state.settings.profile_rail_autohide) return;
    if (railHideTimer) { clearTimeout(railHideTimer); railHideTimer = 0; }
    const rail = $('profile-rail');
    if (!rail.classList.contains('rail-open')) {
      rail.classList.add('rail-open');
      scheduleViewportLayoutSync();
    }
  }
  function scheduleHideAutoHideRail() {
    if (railHideTimer) clearTimeout(railHideTimer);
    railHideTimer = setTimeout(() => {
      railHideTimer = 0;
      hideProfileHoverCard();
      const rail = $('profile-rail');
      if (rail.classList.contains('rail-open')) {
        rail.classList.remove('rail-open');
        scheduleViewportLayoutSync();
      }
    }, 180);
  }
  $('profile-rail-hotzone').addEventListener('mouseenter', showAutoHideRail);
  $('profile-rail').addEventListener('mouseenter', showAutoHideRail);
  $('profile-rail').addEventListener('mouseleave', scheduleHideAutoHideRail);

  ['set-theme', 'set-tab-layout', 'set-sidebar-floating', 'set-profile-rail-autohide', 'set-bookmarks-bar', 'set-homepage', 'set-default-zoom', 'set-region', 'set-vpn-adapter', 'set-proxy', 'set-search-engine', 'set-adblock', 'set-dnt', 'set-save-pw', 'set-clear-history-exit', 'set-restore', 'set-autosleep', 'set-max-tabs', 'set-max-profiles', 'set-sleep-other-profiles'].forEach((id) => {
    $(id).onchange = pushSettingsUpdate;
  });
  document.querySelectorAll('[data-set-tab]').forEach((btn) => {
    btn.onclick = () => {
      const target = btn.getAttribute('data-set-tab');
      document.querySelectorAll('[data-set-tab]').forEach((b) => b.classList.toggle('active', b === btn));
      document.querySelectorAll('.settings-pane').forEach((p) => p.classList.toggle('hidden', p.id !== `set-pane-${target}`));
    };
  });
  function submitVaultUnlock() {
    const code = ($('vum-pass-input').value || '').trim();
    if (!/^\d{4,7}$/.test(code)) {
      $('vum-pass-error').textContent = 'Masukkan 4–7 digit angka';
      $('vum-pass-error').classList.remove('hidden');
      $('vum-pass-input').focus();
      return;
    }
    send({ cmd: 'unlock_vault', passcode: code });
  }
  $('vum-pass-input').oninput = () => {
    $('vum-pass-input').value = ($('vum-pass-input').value || '').replace(/\D/g, '').slice(0, 7);
    $('vum-pass-error').classList.add('hidden');
  };
  $('vum-pass-input').onkeydown = (e) => {
    if (e.key === 'Enter') {
      e.preventDefault();
      submitVaultUnlock();
    }
  };
  $('vum-unlock-btn').onclick = submitVaultUnlock;

  $('set-vault-cur-pass').oninput = () => {
    $('set-vault-cur-pass').value = ($('set-vault-cur-pass').value || '').replace(/\D/g, '').slice(0, 7);
  };
  $('set-vault-new-pass').oninput = () => {
    $('set-vault-new-pass').value = ($('set-vault-new-pass').value || '').replace(/\D/g, '').slice(0, 7);
  };
  $('btn-save-vault-pass').onclick = () => {
    const hasExisting = !!state.settings.vault_passcode_hash;
    const cur = ($('set-vault-cur-pass').value || '').trim();
    const next = ($('set-vault-new-pass').value || '').trim();
    if (hasExisting && !cur) {
      showToast('Masukkan passcode lama terlebih dahulu');
      $('set-vault-cur-pass').focus();
      return;
    }
    if (!/^\d{4,7}$/.test(next)) {
      showToast('Passcode Vault harus 4–7 digit angka');
      $('set-vault-new-pass').focus();
      return;
    }
    send({ cmd: 'set_vault_passcode', current_passcode: cur || null, new_passcode: next, clear: false });
  };
  $('btn-clear-vault-pass').onclick = () => {
    const cur = ($('set-vault-cur-pass').value || '').trim();
    if (!cur) {
      showToast('Masukkan passcode lama untuk menghapus passcode');
      $('set-vault-cur-pass').focus();
      return;
    }
    send({ cmd: 'set_vault_passcode', current_passcode: cur, new_passcode: null, clear: true });
  };

  $('btn-set-open-vault').onclick = () => openOverlay('vault');
  $('btn-set-open-blocker').onclick = () => openOverlay('blocker');
  $('btn-reset-settings').onclick = () => {
    send({
      cmd: 'update_settings',
      settings: {
        ...state.settings,
        theme: 'dark',
        tab_layout: 'vertical',
        search_engine: 'google',
        homepage: 'phy://newtab',
        default_zoom: 1.0,
        adblock_enabled: true,
        dnt_enabled: true,
        ask_save_password: true,
        clear_history_on_exit: false,
        show_bookmarks_bar: true,
        restore_session: true,
        auto_sleep_minutes: 10,
        max_active_tabs: 5,
        max_active_profiles: 2,
        region: 'auto',
      },
    });
    showToast('Pengaturan dikembalikan ke default');
  };
  $('btn-refresh-adapters').onclick = () => {
    send({ cmd: 'list_network_adapters' });
    showToast('Daftar adapter diperbarui');
  };
  $('btn-set-vpn-metric').onclick = () => {
    const adapter = $('set-vpn-adapter').value;
    if (!adapter) {
      showToast('Pilih VPN Adapter terlebih dahulu');
      return;
    }
    send({ cmd: 'set_vpn_adapter_metric', adapter_name: adapter });
  };
  $('btn-clear-profile-data').onclick = () => {
    const prof = getActiveProfile();
    if (!prof) return;
    send({ cmd: 'clear_profile_data', profile_id: prof.id });
    showToast(`Data sesi & cookie profil "${prof.name}" dibersihkan`);
  };
  if ($('btn-open-log')) {
    $('btn-open-log').onclick = () => send({ cmd: 'open_log_file' });
  }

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
      else if (k === 'b' && !e.shiftKey) { e.preventDefault(); $('btn-toggle-sidebar').click(); }
      else if (k === 'b' && e.shiftKey) { e.preventDefault(); toggleBookmarksBar(); }
      else if (k === 'r') { e.preventDefault(); send({ cmd: 'reload' }); }
    }
  });

  // Resize observer to keep native WebView2 child bounds pixel-perfect!
  const ro = new ResizeObserver(() => scheduleViewportLayoutSync());
  ro.observe($('viewport-host'));
  ro.observe(document.documentElement);
  const sidebarEl = $('tab-sidebar');
  if (sidebarEl) {
    sidebarEl.addEventListener('transitionend', (e) => {
      if (e.propertyName === 'width' || e.propertyName === 'transform') scheduleViewportLayoutSync();
    });
  }
  window.addEventListener('resize', scheduleViewportLayoutSync);

  // ---- Rust -> Shell Event Receiver ----
  window.__PHY_RECEIVE__ = function (event) {
    if (!event) return;
    if (event.type === 'state_sync') {
      if (event.profiles !== undefined) state.profiles = event.profiles || [];
      if (event.tabs !== undefined) state.tabs = event.tabs || [];
      if (event.active_profile_id !== undefined) state.active_profile_id = event.active_profile_id || '';
      if (event.active_tab_id !== undefined) state.active_tab_id = event.active_tab_id || null;
      if (event.bookmarks !== undefined) state.bookmarks = event.bookmarks || [];
      if (event.history !== undefined) state.history = event.history || [];
      if (event.notes !== undefined) state.notes = event.notes || [];
      if (event.passwords !== undefined) state.passwords = event.passwords || [];
      if (event.extensions !== undefined) state.extensions = event.extensions || [];
      if (event.blocker !== undefined) state.blocker = event.blocker || state.blocker;
      if (event.settings !== undefined) state.settings = event.settings || state.settings;
      if (event.pending_password !== undefined) state.pending_password = event.pending_password || null;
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
      else if (event.action === 'toggle_bmbar') { toggleBookmarksBar(); }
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
    } else if (event.type === 'edit_bookmark') {
      openEditBookmarkModal(event.bookmark);
    } else if (event.type === 'rename_tab') {
      openRenameTabModal(event.tab_id, event.title);
    } else if (event.type === 'network_adapters') {
      activeAdapters = event.adapters || [];
      renderIpPill();
      const sel = $('set-vpn-adapter');
      if (sel) {
        const current = state.settings.vpn_adapter || '';
        const list = event.adapters || [];
        sel.innerHTML = '<option value="">Nonaktif (Koneksi Normal)</option>';
        let foundCurrent = !current;
        for (const a of list) {
          const opt = document.createElement('option');
          opt.value = a.name;
          const statusTxt = a.is_up ? `Up${a.ipv4 ? ' - ' + a.ipv4 : ''}` : 'Disconnected';
          opt.textContent = `${a.name} (${statusTxt})`;
          if (a.name === current) foundCurrent = true;
          sel.appendChild(opt);
        }
        if (current && !foundCurrent) {
          const opt = document.createElement('option');
          opt.value = current;
          opt.textContent = `${current} (Tersimpan)`;
          sel.appendChild(opt);
        }
        sel.value = current;
      }
    } else if (event.type === 'vault_unlocked') {
      state.vaultUnlocked = true;
      if ($('vum-pass-input')) $('vum-pass-input').value = '';
      openOverlay('vault');
    } else if (event.type === 'vault_passcode_error') {
      const errEl = $('vum-pass-error');
      const inpEl = $('vum-pass-input');
      if (errEl) {
        errEl.textContent = event.message || 'Passcode salah!';
        errEl.classList.remove('hidden');
      }
      if (inpEl) {
        inpEl.value = '';
        inpEl.focus();
      }
    } else if (event.type === 'vault_passcode_updated') {
      if ($('set-vault-cur-pass')) $('set-vault-cur-pass').value = '';
      if ($('set-vault-new-pass')) $('set-vault-new-pass').value = '';
      showToast(event.cleared ? 'Passcode Vault dihapus' : 'Passcode Vault disimpan');
    } else if (event.type === 'profile_unlocked') {
      state.switchingProfileId = null;
      if ($('spm-pin-input')) $('spm-pin-input').value = '';
      if (state.overlay === 'switch-profile-modal') closeOverlay();
    } else if (event.type === 'profile_pin_error') {
      const errEl = $('spm-pin-error');
      const inpEl = $('spm-pin-input');
      if (errEl) {
        errEl.textContent = event.message || 'PIN salah!';
        errEl.classList.remove('hidden');
      }
      if (inpEl) {
        inpEl.value = '';
        inpEl.focus();
      }
    } else if (event.type === 'edit_profile') {
      const prof = event.profile;
      if (prof) {
        state.editingProfileId = prof.id;
        state.clearingProfilePin = false;
        state.selectedEmoji = prof.icon ?? '';
        state.selectedColor = prof.color;
        $('pm-name').value = prof.name;
        $('pm-emails').value = (prof.emails || []).join('\n');
        $('pm-pin').value = '';
        $('pm-dns').value = prof.dns_provider || '';
        openOverlay('profile-modal');
      }
    } else if (event.type === 'confirm_delete_profile') {
      openDeleteProfileModal(event.profile);
    } else if (event.type === 'lan_sync') {
      state.lan.device_name = event.device_name || '';
      state.lan.tcp_port = event.tcp_port || 45889;
      state.lan.has_pin = !!event.has_pin;
      state.lan.peers = event.peers || [];
      state.lan.items = event.items || [];
      if (event.unread && state.overlay !== 'lan') {
        state.lan.unread = true;
        $('lan-unread-dot').classList.remove('hidden');
      }
      if (state.overlay === 'lan') renderLanPanel();
    } else if (event.type === 'toast') {
      showToast(event.message || '');
    }
  };

  send({ cmd: 'init' });
})();
