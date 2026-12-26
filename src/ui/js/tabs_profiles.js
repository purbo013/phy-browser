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

    // Zoom label (in Quick Menu)
    const z = tab ? Math.round((tab.zoom_level || 1.0) * 100) : 100;
    if ($('qm-zoom-reset')) $('qm-zoom-reset').textContent = `${z}%`;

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