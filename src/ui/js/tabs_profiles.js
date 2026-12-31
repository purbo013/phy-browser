  let phcTimer = 0;
  let phcVisible = false;
  function hideProfileHoverCard() {
    if (phcTimer) { clearTimeout(phcTimer); phcTimer = 0; }
    if (phcVisible) {
      phcVisible = false;
      send({ cmd: 'hide_floating_panel', kind: 'profile_hover' });
    }
  }

  function showProfileHoverCard(p, anchorEl) {
    if (!p || !anchorEl || state.draggingProfileId || state.quickMenuOpen || state.blockerOpen) return;
    if (phcTimer) clearTimeout(phcTimer);
    phcTimer = setTimeout(() => {
      phcTimer = 0;
      if (state.draggingProfileId || state.quickMenuOpen || state.blockerOpen) return;
      const isLocked = !!p.pin_hash;
      const tabs = state.tabs.filter((t) => t.profile_id === p.id);
      const pins = p.pinned_apps || [];
      const emails = (p.emails || []).filter((e) => e && e.trim() !== '');
      const latestTabs = isLocked
        ? []
        : [...tabs]
            .sort((a, b) => (b.last_active_at || 0) - (a.last_active_at || 0))
            .slice(0, 4)
            .map((t) => ({
              favicon: (t.favicon && t.favicon.trim()) ? t.favicon.trim() : APP_ICON_URI,
              title: t.custom_title || t.title || extractDomain(t.url) || 'Tab Baru',
              active: t.id === state.active_tab_id,
              sleeping: !!t.is_sleeping,
            }));

      const ar = anchorEl.getBoundingClientRect();
      const railRect = $('profile-rail').getBoundingClientRect();
      const anchorX = Math.max(62, Math.round(railRect.right + 8));
      const anchorY = Math.max(8, Math.round(ar.top));

      phcVisible = true;
      send({
        cmd: 'show_floating_panel',
        kind: 'profile_hover',
        x: anchorX,
        y: anchorY,
        align_right: false,
        payload: {
          theme: state.settings.theme || 'dark',
          accent: p.color || '#6366f1',
          name: p.name,
          color: p.color || '#6366f1',
          is_locked: isLocked,
          tab_count: tabs.length,
          pin_count: pins.length,
          emails,
          pins: isLocked
            ? []
            : pins.slice(0, 6).map((a) => ({
                favicon: getPinnedFavicon(a),
                label: getPinnedDomainLabel(a),
              })),
          tabs: latestTabs,
        },
      });
    }, 90);
  }

  function renderProfiles() {
    const container = $('profile-list');
    container.innerHTML = '';
    const visibleProfiles = state.profiles.filter((p) => !p.is_ephemeral);
    const tabCounts = new Map();
    for (const t of state.tabs) {
      tabCounts.set(t.profile_id, (tabCounts.get(t.profile_id) || 0) + 1);
    }

    for (const p of visibleProfiles) {
      const count = tabCounts.get(p.id) || 0;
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
        chip.setAttribute('data-tab-id', t.id);
        chip.title = `${t.title || 'Pinned Tab'}${t.is_isolated ? ' (Terisolasi)' : ''}\nKlik kanan untuk Unpin / Tutup • Seret untuk geser`;
        const favHtml = t.favicon
          ? `<img data-fav-src="${escapeHtml(t.favicon)}" src="${escapeHtml(t.favicon)}" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />`
          : `<img data-fav-src="" src="${APP_ICON_URI}" alt="" />`;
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

    state.collapsedTabGroups = state.collapsedTabGroups || {};
    const renderedGroups = new Set();
    const renderNormalTab = (t, inGroup) => {
      const isAct = activeTab && activeTab.id === t.id;
      const item = document.createElement('div');
      item.className = 'tab-item' + (isAct ? ' active' : '') + (t.is_sleeping ? ' sleeping' : '') + (inGroup ? ' in-group' : '');
      if (inGroup && t.group_color) item.style.setProperty('--group-color', t.group_color);
      item.setAttribute('data-tab-id', t.id);
      item.title = `${t.title || 'New Tab'} — Seret untuk geser • Klik kanan untuk Pin/Tutup`;
      const domain = extractDomain(t.url) || (t.url === 'phy://newtab' ? 'New Tab' : t.url);
      const favHtml = t.favicon
        ? `<img data-fav-src="${escapeHtml(t.favicon)}" src="${escapeHtml(t.favicon)}" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />`
        : `<img data-fav-src="" src="${APP_ICON_URI}" alt="" />`;

      item.innerHTML = `
        <div class="tab-favicon">${favHtml}</div>
        <div class="tab-info">
          <div class="tab-title">${escapeHtml(t.title || 'New Tab')}</div>
          <div class="tab-sub">${t.is_isolated ? '🔒 Terisolasi • ' : ''}${escapeHtml(domain)}</div>
        </div>
        <div class="tab-badges">
          ${(t.is_playing_audio || t.is_muted) ? `<button class="tab-act-btn tab-audio-btn" title="${t.is_muted ? 'Unmute Tab' : 'Mute Tab'}">${t.is_muted ? '🔇' : '🔊'}</button>` : ''}
          ${t.is_sleeping ? '<span class="tab-badge" title="Tab Tidur (Hemat RAM)">💤</span>' : ''}
        </div>
        <div class="tab-actions">
          ${!t.is_sleeping && !t.url.startsWith('phy://') ? '<button class="tab-act-btn sleep" title="Tidurkan Tab (Hemat RAM)">💤</button>' : ''}
          <button class="tab-act-btn close" title="Tutup Tab">✕</button>
        </div>
      `;

      item.onclick = (e) => {
        if (e.target.closest('.tab-audio-btn')) {
          e.stopPropagation();
          send({ cmd: 'toggle_mute_tab', tab_id: t.id });
          return;
        }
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
    };

    for (const t of normalTabs) {
      const gname = (t.group_name || '').trim();
      if (!gname) {
        renderNormalTab(t, false);
        continue;
      }
      if (renderedGroups.has(gname)) continue;
      renderedGroups.add(gname);
      const groupTabs = normalTabs.filter((x) => (x.group_name || '').trim() === gname);
      const collapsed = !!state.collapsedTabGroups[gname];
      const hdr = document.createElement('div');
      hdr.className = 'tab-group-header';
      hdr.innerHTML = `<span class="tab-group-dot" style="background:${escapeHtml(t.group_color || '#6366f1')}"></span><span>${collapsed ? '▸' : '▾'} ${escapeHtml(gname)}</span><span class="tab-group-count">${groupTabs.length}</span>`;
      hdr.onclick = () => {
        state.collapsedTabGroups[gname] = !collapsed;
        renderSidebar(prof, activeTab);
      };
      list.appendChild(hdr);
      if (!collapsed) {
        for (const gt of groupTabs) renderNormalTab(gt, true);
      }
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
        ? `<img data-fav-src="${escapeHtml(t.favicon)}" src="${escapeHtml(t.favicon)}" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />`
        : `<img data-fav-src="" src="${APP_ICON_URI}" alt="" />`;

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

    // Zoom label (in Quick Menu)
    const z = tab ? Math.round((tab.zoom_level || 1.0) * 100) : 100;
    if ($('qm-zoom-reset')) $('qm-zoom-reset').textContent = `${z}%`;

    // Disable Cache topbar pill
    const cacheBtn = $('btn-disable-cache');
    if (cacheBtn) {
      const dc = !!state.settings.disable_cache;
      cacheBtn.classList.toggle('active', dc);
      cacheBtn.setAttribute('aria-checked', dc ? 'true' : 'false');
      cacheBtn.title = dc
        ? 'Disable Cache: ON (Cache dinonaktifkan — Klik untuk aktifkan kembali)'
        : 'Disable Cache: OFF (Klik untuk nonaktifkan cache HTTP)';
    }

    // Bookmark star
    const bmBtn = $('btn-bookmark');
    const isBookmarked = tab && state.bookmarks.some((b) => b.url === tab.url && b.profile_id === tab.profile_id);
    bmBtn.classList.toggle('starred', !!isBookmarked);

    // Tab Blocker pending badge
    const blkBadge = $('blocker-pending-badge');
    const blkBtn = $('btn-open-blocker');
    if (blkBadge && blkBtn) {
      const pendingCount = (state.blocker && Array.isArray(state.blocker.pending)) ? state.blocker.pending.length : 0;
      if (pendingCount > 0) {
        blkBadge.textContent = pendingCount > 99 ? '99+' : String(pendingCount);
        blkBadge.classList.remove('hidden');
        blkBtn.title = `Kelola Tab Blocker (${pendingCount} tab baru terdeteksi)`;
      } else {
        blkBadge.classList.add('hidden');
        blkBtn.title = 'Kelola Tab Blocker (Domain, URL & Kata Kunci)';
      }
    }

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

  const WEB_PANEL_SVG_ICONS = {
    google: { label: 'Google', svg: '<svg viewBox="0 0 24 24"><path fill="#4285F4" d="M21.8 12.2c0-.7-.1-1.4-.2-2H12v3.8h5.5c-.2 1.2-1 2.3-2 3v2.5h3.2c1.9-1.7 3.1-4.3 3.1-7.3z"/><path fill="#34A853" d="M12 22c2.7 0 5-.9 6.7-2.4l-3.2-2.5c-.9.6-2.1 1-3.5 1-2.7 0-5-1.8-5.8-4.3H2.9v2.6C4.6 19.7 8 22 12 22z"/><path fill="#FBBC05" d="M6.2 13.8c-.2-.6-.3-1.2-.3-1.8s.1-1.2.3-1.8V7.6H2.9C2.3 8.9 2 10.4 2 12s.3 3.1.9 4.4l3.3-2.6z"/><path fill="#EA4335" d="M12 5.9c1.5 0 2.8.5 3.8 1.5l2.9-2.9C17 2.9 14.7 2 12 2 8 2 4.6 4.3 2.9 7.6l3.3 2.6c.8-2.5 3.1-4.3 5.8-4.3z"/></svg>' },
    translate: { label: 'Translate', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#60a5fa" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m5 8 6 6"/><path d="m4 14 6-6 2-3"/><path d="M2 5h12"/><path d="M7 2h1"/><path d="m22 22-5-10-5 10"/><path d="M14 18h6"/></svg>' },
    chatgpt: { label: 'ChatGPT', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#10b981" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M12 3a4.5 4.5 0 0 0-3.9 2.2A4.5 4.5 0 0 0 4.5 11a4.5 4.5 0 0 0 2.2 6.5A4.5 4.5 0 0 0 12 21a4.5 4.5 0 0 0 3.9-2.2A4.5 4.5 0 0 0 19.5 13a4.5 4.5 0 0 0-2.2-6.5A4.5 4.5 0 0 0 12 3z"/><circle cx="12" cy="12" r="2.2"/></svg>' },
    gemini: { label: 'Gemini', svg: '<svg viewBox="0 0 24 24"><path fill="#8b5cf6" d="M12 2c.7 5.2 4.8 9.3 10 10-5.2.7-9.3 4.8-10 10-.7-5.2-4.8-9.3-10-10 5.2-.7 9.3-4.8 10-10z"/></svg>' },
    claude: { label: 'Claude', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#f59e0b" stroke-width="2" stroke-linecap="round"><path d="M12 2v20M4.9 4.9l14.2 14.2M2 12h20M4.9 19.1 19.1 4.9"/></svg>' },
    whatsapp: { label: 'WhatsApp', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#22c55e" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 11.5a8.4 8.4 0 0 1-.9 3.8 8.5 8.5 0 0 1-7.6 4.7 8.4 8.4 0 0 1-3.8-.9L3 21l1.9-5.7a8.4 8.4 0 0 1-.9-3.8 8.5 8.5 0 0 1 4.7-7.6 8.4 8.4 0 0 1 3.8-.9h.5a8.5 8.5 0 0 1 8 8v.5z"/></svg>' },
    telegram: { label: 'Telegram', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#38bdf8" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m22 2-7 20-4-9-9-4Z"/><path d="M22 2 11 13"/></svg>' },
    discord: { label: 'Discord', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#818cf8" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M8.5 14.5c.8 0 1.5-.7 1.5-1.5s-.7-1.5-1.5-1.5S7 12.2 7 13s.7 1.5 1.5 1.5z"/><path d="M15.5 14.5c.8 0 1.5-.7 1.5-1.5s-.7-1.5-1.5-1.5-1.5.7-1.5 1.5.7 1.5 1.5 1.5z"/><path d="M18.5 6.5A14 14 0 0 0 14.8 5l-.5 1a13 13 0 0 0-4.6 0l-.5-1a14 14 0 0 0-3.7 1.5C3.3 9.9 2.7 13.2 3 16.5a14 14 0 0 0 4.3 2.2l.9-1.4c-.7-.3-1.4-.6-2-1 .5.3 1 .6 1.6.8a11 11 0 0 0 8.4 0c.6-.2 1.1-.5 1.6-.8-.6.4-1.3.7-2 1l.9 1.4a14 14 0 0 0 4.3-2.2c.4-3.7-.3-7-2.5-10z"/></svg>' },
    gmail: { label: 'Gmail', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#ef4444" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="5" width="18" height="14" rx="2"/><path d="m3 7 9 6 9-6"/></svg>' },
    youtube: { label: 'YouTube', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#ef4444" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="5" width="20" height="14" rx="4"/><polygon points="10 9 16 12 10 15" fill="#ef4444"/></svg>' },
    instagram: { label: 'Instagram', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#ec4899" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="5"/><circle cx="12" cy="12" r="4"/><circle cx="17.5" cy="6.5" r="1" fill="#ec4899"/></svg>' },
    tiktok: { label: 'TikTok', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#f43f5e" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 12a4 4 0 1 0 4 4V4a5 5 0 0 0 5 5"/></svg>' },
    x: { label: 'X / Twitter', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 4l16 16M20 4 4 20"/></svg>' },
    github: { label: 'GitHub', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M9 19c-4.3 1.4-4.3-2.5-6-3m12 5v-3.5c0-1 .1-1.4-.5-2 2.8-.3 5.5-1.4 5.5-6a4.6 4.6 0 0 0-1.3-3.2 4.2 4.2 0 0 0-.1-3.2s-1.1-.3-3.5 1.3a12.3 12.3 0 0 0-6.2 0C6.5 2.8 5.4 3.1 5.4 3.1a4.2 4.2 0 0 0-.1 3.2A4.6 4.6 0 0 0 4 9.5c0 4.6 2.7 5.7 5.5 6-.6.6-.6 1.2-.5 2V21"/></svg>' },
    notion: { label: 'Notion', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="4" y="4" width="16" height="16" rx="2"/><path d="M8 16V8l8 8V8"/></svg>' },
    spotify: { label: 'Spotify', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#22c55e" stroke-width="2" stroke-linecap="round"><circle cx="12" cy="12" r="9"/><path d="M8 10c2.8-.8 5.8-.6 8.5.5"/><path d="M8.5 13c2.3-.6 4.8-.5 7 .4"/><path d="M9 15.8c1.8-.4 3.7-.3 5.4.3"/></svg>' },
    reddit: { label: 'Reddit', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#f97316" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="14" r="7"/><path d="M12 7l2-4 3 1"/><circle cx="9.5" cy="13.5" r="1" fill="#f97316"/><circle cx="14.5" cy="13.5" r="1" fill="#f97316"/><path d="M9.5 16.5c1.5 1 3.5 1 5 0"/></svg>' },
    drive: { label: 'Google Drive', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#eab308" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M9 4h6l6 10-3 5H6l-3-5z"/><path d="M3 14h18"/></svg>' },
    docs: { label: 'Docs', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#3b82f6" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><path d="M14 2v6h6"/><path d="M8 13h8M8 17h6"/></svg>' },
    sheets: { label: 'Sheets', svg: '<svg viewBox="0 0 24 24" fill="none" stroke="#10b981" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="3" width="18" height="18" rx="2"/><path d="M3 9h18M3 15h18M9 3v18"/></svg>' },
  };
  const WEB_PANEL_EMOJIS = [
    '🌐', '🤖', '✨', '💬', '✈️', '📧', '📺', '🎵',
    '🎮', '🛒', '📰', '📚', '📝', '📁', '🔍', '⚡',
    '🔥', '⭐', '❤️', '🎨', '📷', '🎬', '💼', '📊',
    '🛠️', '🔒', '☁️', '🌍', '💡', '🚀', '📌', '🧩',
  ];

  function renderWebPanelIconPicker(selectedIcon) {
    const picker = $('wpm-icon-picker');
    if (!picker) return;
    const current = (selectedIcon || '').trim();
    picker.innerHTML = '';

    const autoBtn = document.createElement('button');
    autoBtn.type = 'button';
    autoBtn.className = 'wpm-icon-opt wpm-icon-auto' + (current === '' ? ' active' : '');
    autoBtn.setAttribute('data-wp-icon', '');
    autoBtn.innerHTML = '<span>🌐</span><span>Favicon Otomatis (Ikuti ikon asli website)</span>';
    autoBtn.onclick = () => selectWebPanelIcon('');
    picker.appendChild(autoBtn);

    const lblWeb = document.createElement('div');
    lblWeb.className = 'wpm-icon-section-lbl';
    lblWeb.textContent = 'Website Populer';
    picker.appendChild(lblWeb);

    const webGrid = document.createElement('div');
    webGrid.className = 'wpm-icon-grid';
    for (const [key, item] of Object.entries(WEB_PANEL_SVG_ICONS)) {
      const val = 'svg:' + key;
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'wpm-icon-opt' + (current === val ? ' active' : '');
      btn.setAttribute('data-wp-icon', val);
      btn.title = item.label;
      btn.innerHTML = item.svg;
      btn.onclick = () => selectWebPanelIcon(val);
      webGrid.appendChild(btn);
    }
    picker.appendChild(webGrid);

    const lblEmoji = document.createElement('div');
    lblEmoji.className = 'wpm-icon-section-lbl';
    lblEmoji.textContent = 'Emoji Pilihan';
    picker.appendChild(lblEmoji);

    const emojiGrid = document.createElement('div');
    emojiGrid.className = 'wpm-icon-grid';
    for (const em of WEB_PANEL_EMOJIS) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'wpm-icon-opt' + (current === em ? ' active' : '');
      btn.setAttribute('data-wp-icon', em);
      btn.textContent = em;
      btn.onclick = () => selectWebPanelIcon(em);
      emojiGrid.appendChild(btn);
    }
    picker.appendChild(emojiGrid);
  }

  function selectWebPanelIcon(val) {
    const clean = (val || '').trim();
    if ($('wpm-icon')) $('wpm-icon').value = clean;
    document.querySelectorAll('#wpm-icon-picker .wpm-icon-opt').forEach((btn) => {
      btn.classList.toggle('active', (btn.getAttribute('data-wp-icon') || '') === clean);
    });
  }

  function renderWebPanels() {
    const list = $('web-panel-list');
    const drawer = $('web-panel-drawer');
    if (!list || !drawer) return;
    const panels = state.web_panels || [];
    const activeId = state.active_web_panel_id || null;
    list.innerHTML = '';
    for (const wp of panels) {
      const btn = document.createElement('button');
      btn.className = 'rail-wp-btn' + (wp.id === activeId ? ' active' : '');
      btn.title = `${wp.title}\n${wp.url}\n(Klik untuk buka/tutup • Klik kanan untuk edit)`;
      const ic = (wp.icon || '').trim();
      if (ic.startsWith('svg:') && WEB_PANEL_SVG_ICONS[ic.slice(4)]) {
        btn.innerHTML = WEB_PANEL_SVG_ICONS[ic.slice(4)].svg;
      } else if (ic) {
        btn.textContent = ic;
      } else {
        const fav = getBookmarkFavicon({ url: wp.url });
        btn.innerHTML = `<img src="${escapeHtml(fav)}" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />`;
      }
      btn.onclick = () => send({ cmd: 'open_web_panel', panel_id: wp.id });
      btn.oncontextmenu = (e) => {
        e.preventDefault();
        openWebPanelModal(wp);
      };
      list.appendChild(btn);
    }

    const activePanel = panels.find((p) => p.id === activeId) || null;
    if (activePanel && (!state.overlay || state.overlay === 'blocker' || MODAL_OVERLAYS.has(state.overlay))) {
      drawer.classList.remove('hidden');
      $('wp-drawer-title').textContent = activePanel.title || activePanel.url;
      const fav = getBookmarkFavicon({ url: activePanel.url });
      $('wp-drawer-icon').src = fav;
    } else {
      drawer.classList.add('hidden');
    }
  }

  function openWebPanelModal(panel) {
    state.editingWebPanelId = panel ? panel.id : null;
    $('wpm-title').textContent = panel ? `✏️ Edit Web Panel: ${panel.title}` : '🧩 Tambah Web Panel Global';
    $('wpm-name').value = panel ? (panel.title || '') : '';
    $('wpm-url').value = panel ? (panel.url || '') : '';
    const ic = panel ? (panel.icon || '') : '';
    $('wpm-icon').value = ic;
    renderWebPanelIconPicker(ic);
    $('wpm-delete').classList.toggle('hidden', !panel);
    openOverlay('web-panel-modal');
    setTimeout(() => $('wpm-name').focus(), 20);
  }

  function renderOverlays() {
    const views = ['view-newtab', 'view-vault', 'view-bookmarks', 'view-history', 'view-downloads', 'view-notes', 'view-favbooks', 'view-lan', 'view-settings', 'view-profile-modal', 'view-cmd-palette', 'view-bookmark-modal', 'view-bm-folder-modal', 'view-delete-profile-modal', 'view-switch-profile-modal', 'view-vault-unlock-modal', 'view-web-panel-modal', 'view-tab-group-modal'];
    for (const v of views) $(v).classList.add('hidden');

    // Rail active states
    $('btn-open-blocker').classList.toggle('active', !!state.blockerOpen);
    $('btn-open-notes').classList.toggle('active', state.overlay === 'notes');
    if ($('btn-open-favbooks')) $('btn-open-favbooks').classList.toggle('active', state.overlay === 'favbooks');
    $('btn-open-lan').classList.toggle('active', state.overlay === 'lan');
    $('btn-open-vault').classList.toggle('active', state.overlay === 'vault');
    $('btn-open-bookmarks').classList.toggle('active', state.overlay === 'bookmarks');
    $('btn-open-history').classList.toggle('active', state.overlay === 'history');
    if ($('btn-open-downloads')) $('btn-open-downloads').classList.toggle('active', state.overlay === 'downloads');
    $('btn-open-settings').classList.toggle('active', state.overlay === 'settings');

    if (state.overlay === 'notes') {
      $('view-notes').classList.remove('hidden');
      renderNotes();
    } else if (state.overlay === 'favbooks') {
      $('view-favbooks').classList.remove('hidden');
      renderFavoriteBooks();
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
    } else if (state.overlay === 'downloads') {
      $('view-downloads').classList.remove('hidden');
      renderDownloads();
      startDownloadsPolling();
    } else if (state.overlay === 'settings') {
      $('view-settings').classList.remove('hidden');
      renderSettings();
      send({ cmd: 'list_network_adapters' });
      send({ cmd: 'scan_browser_profiles' });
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
    } else if (state.overlay === 'bm-folder-modal') {
      $('view-bm-folder-modal').classList.remove('hidden');
      setTimeout(() => $('bmf-name-input').focus(), 20);
    } else if (state.overlay === 'delete-profile-modal') {
      $('view-delete-profile-modal').classList.remove('hidden');
      setTimeout(() => $('dpm-confirm-input').focus(), 20);
    } else if (state.overlay === 'switch-profile-modal') {
      $('view-switch-profile-modal').classList.remove('hidden');
      setTimeout(() => $('spm-confirm-btn').focus(), 20);
    } else if (state.overlay === 'vault-unlock-modal') {
      $('view-vault-unlock-modal').classList.remove('hidden');
    } else if (state.overlay === 'web-panel-modal') {
      $('view-web-panel-modal').classList.remove('hidden');
    } else {
      const tab = getActiveTab();
      if (!tab || !tab.url || tab.url.startsWith('phy://')) {
        $('view-newtab').classList.remove('hidden');
        renderNewTab();
      }
    }
    if (typeof renderWebPanels === 'function') renderWebPanels();
  }