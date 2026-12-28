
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
    const folder = ($('bmm-folder') ? $('bmm-folder').value : '').trim() || 'General';
    if (!url) {
      showToast('URL tidak boleh kosong');
      return;
    }
    if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
    send({ cmd: 'update_bookmark', bookmark_id: state.editingBookmarkId, title: title || url, url, folder });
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
  $('btn-devtools').onclick = () => send({ cmd: 'toggle_devtools' });

  $('region-select').onchange = (e) => {
    const region = e.target.value || 'auto';
    const label = e.target.options[e.target.selectedIndex]?.text || region;
    send({ cmd: 'update_settings', settings: { ...state.settings, region } });
    showToast(region === 'auto' ? 'Lokasi dikembalikan ke Asli (Auto)' : `Lokasi diubah ke ${label}`);
  };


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

  // Tab Blocker Floating Drawer (Rendered in anti-aliased Floating Owned WebView)
  $('btn-open-blocker').onclick = (e) => {
    e.stopPropagation();
    if (state.blockerOpen) {
      closeBlockerPanel();
      return;
    }
    hideProfileHoverCard();
    closeQuickMenu();
    closeNetworkMenu();
    closeExtMenu();
    state.blockerOpen = true;
    $('btn-open-blocker').classList.add('active');
    const r = $('btn-open-blocker').getBoundingClientRect();
    send({
      cmd: 'show_floating_panel',
      kind: 'blocker',
      x: Math.round(r.right),
      y: Math.round(r.bottom + 6),
      align_right: true,
      payload: buildBlockerPayload(),
    });
  };
  $('btn-open-ext').onclick = (e) => {
    e.stopPropagation();
    closeQuickMenu();
    closeBlockerPanel();
    closeNetworkMenu();
    const em = $('ext-menu-popover');
    if (!em) return;
    const willOpen = em.classList.contains('hidden');
    if (willOpen) {
      const r = $('btn-open-ext').getBoundingClientRect();
      const topPx = Math.round(r.bottom + 6);
      const rightPx = Math.max(12, Math.round(window.innerWidth - r.right));
      const maxH = Math.max(240, window.innerHeight - topPx - 16);
      em.style.top = `${topPx}px`;
      em.style.right = `${rightPx}px`;
      em.style.maxHeight = `${maxH}px`;
      const body = em.querySelector('.qm-body');
      if (body) body.style.maxHeight = `${Math.max(170, maxH - 64)}px`;
      renderExtensionsPanel();
    }
    em.classList.toggle('hidden', !willOpen);
    $('btn-open-ext').classList.toggle('active', willOpen);
    scheduleViewportLayoutSync();
  };
  if ($('ext-close')) $('ext-close').onclick = closeExtMenu;
  if ($('ext-menu-popover')) $('ext-menu-popover').addEventListener('click', (e) => e.stopPropagation());
  $('btn-open-notes').onclick = () => state.overlay === 'notes' ? closeOverlay() : openOverlay('notes');
  $('btn-open-favbooks').onclick = () => state.overlay === 'favbooks' ? closeOverlay() : openOverlay('favbooks');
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

  // ---- Top-Right Quick Menu Popover (Rendered in anti-aliased Floating Owned WebView) ----
  $('btn-quick-menu').onclick = (e) => {
    e.stopPropagation();
    closeNetworkMenu();
    closeExtMenu();
    if (state.quickMenuOpen) {
      closeQuickMenu();
      return;
    }
    hideProfileHoverCard();
    closeBlockerPanel();
    state.quickMenuOpen = true;
    $('btn-quick-menu').classList.add('active');
    const r = $('btn-quick-menu').getBoundingClientRect();
    send({
      cmd: 'show_floating_panel',
      kind: 'quick_menu',
      x: Math.round(r.right),
      y: Math.round(r.bottom + 6),
      align_right: true,
      payload: buildQuickMenuPayload(),
    });
  };
  if ($('nm-close')) $('nm-close').onclick = closeNetworkMenu;
  if ($('network-menu-popover')) $('network-menu-popover').addEventListener('click', (e) => e.stopPropagation());
  window.addEventListener('click', () => {
    closeQuickMenu();
    closeBlockerPanel();
    closeNetworkMenu();
    closeExtMenu();
    closeBmFolderPopover();
  });

  $('nm-copy-ip').onclick = () => {
    if (lastIpInfo && lastIpInfo.ip) {
      copyText(lastIpInfo.ip);
      showToast(`IP disalin: ${lastIpInfo.ip}`);
    } else {
      showToast('IP belum terdeteksi');
    }
  };
  $('nm-refresh-ip').onclick = () => { checkPublicIp(true); };
  $('nm-region').onchange = (e) => {
    const region = e.target.value || 'auto';
    const label = e.target.options[e.target.selectedIndex]?.text || region;
    send({ cmd: 'update_settings', settings: { ...state.settings, region } });
    showToast(region === 'auto' ? 'Lokasi dikembalikan ke Asli (Auto)' : `Lokasi diubah ke ${label}`);
  };
  $('nm-refresh-adapters').onclick = () => {
    send({ cmd: 'list_network_adapters' });
    showToast('Daftar adapter diperbarui');
  };
  $('nm-vpn-adapter').onchange = () => {
    const vpn_adapter = $('nm-vpn-adapter').value || '';
    send({ cmd: 'update_settings', settings: { ...state.settings, vpn_adapter } });
    showToast(vpn_adapter ? `VPN Adapter diubah ke ${vpn_adapter}` : 'VPN Adapter dinonaktifkan');
  };
  $('nm-set-vpn-metric').onclick = () => {
    const adapter = $('nm-vpn-adapter').value || state.settings.vpn_adapter || '';
    if (!adapter) {
      showToast('Pilih VPN Adapter terlebih dahulu');
      return;
    }
    send({ cmd: 'set_vpn_adapter_metric', adapter_name: adapter });
  };
  $('nm-reset-vpn-metric').onclick = () => {
    const adapter = $('nm-vpn-adapter').value || state.settings.vpn_adapter || '';
    if (!adapter) {
      showToast('Pilih VPN Adapter terlebih dahulu');
      return;
    }
    send({ cmd: 'reset_vpn_adapter_metric', adapter_name: adapter });
  };
  $('nm-proxy-save').onclick = () => {
    const proxy_server = ($('nm-proxy').value || '').trim();
    send({ cmd: 'update_settings', settings: { ...state.settings, proxy_server } });
    showToast(proxy_server ? 'Proxy Server disimpan (restart tab/browser jika perlu)' : 'Proxy Server dinonaktifkan');
  };
  $('nm-proxy').onkeydown = (e) => { if (e.key === 'Enter') $('nm-proxy-save').click(); };
  $('nm-open-profile-dns').onclick = () => {
    closeNetworkMenu();
    $('btn-edit-profile').click();
  };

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

  // Tab Blocker actions now live inside src/ui/floating_panel.html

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
  $('notes-sort').onchange = () => {
    state.noteSort = $('notes-sort').value || 'newest';
    renderNotes();
  };
  $('btn-notes-pinned-only').onclick = () => {
    state.notePinnedOnly = !state.notePinnedOnly;
    renderNotes();
  };
  ['grid', 'list', 'compact'].forEach((v) => {
    const b = $(`btn-notes-view-${v}`);
    if (b) {
      b.onclick = () => {
        state.noteView = v;
        try { localStorage.setItem('phy_notes_view', v); } catch (_) {}
        renderNotes();
      };
    }
  });
  $('note-form-content').oninput = updateNoteFormMeta;
  $('note-form-content').addEventListener('keydown', (e) => {
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter') {
      e.preventDefault();
      $('note-form-save').click();
    }
  });
  $('btn-add-note').onclick = () => {
    state.editingNoteId = null;
    state.selectedNoteColor = '';
    $('note-modal-title').textContent = '📝 Tambah Catatan';
    $('note-form-title').value = '';
    $('note-form-tags').value = '';
    $('note-form-content').value = '';
    if (typeof populateNoteProfileSelect === 'function') populateNoteProfileSelect(state.active_profile_id || '');
    renderNoteColorPicker();
    updateNoteFormMeta();
    $('note-form').classList.remove('hidden');
    $('note-form-title').focus();
  };
  const closeNoteModal = () => {
    state.editingNoteId = null;
    $('note-form').classList.add('hidden');
  };
  $('note-form-cancel').onclick = closeNoteModal;
  $('note-form-close').onclick = closeNoteModal;
  $('note-form').addEventListener('click', (e) => {
    if (e.target === $('note-form')) closeNoteModal();
  });
  $('btn-note-insert-url').onclick = () => {
    const tab = getActiveTab();
    if (!tab || !tab.url || tab.url.startsWith('phy://')) {
      showToast('Tidak ada URL tab aktif');
      return;
    }
    const ta = $('note-form-content');
    const prefix = ta.value && !ta.value.endsWith('\n') ? '\n' : '';
    ta.value += `${prefix}${tab.url}`;
    updateNoteFormMeta();
    ta.focus();
  };
  $('note-form-save').onclick = () => {
    const title = ($('note-form-title').value || '').trim();
    const content = ($('note-form-content').value || '').trim();
    const tags = ($('note-form-tags').value || '')
      .split(',')
      .map((s) => s.trim().replace(/^#+/, ''))
      .filter(Boolean);
    if (!content && !title) {
      showToast('Isi catatan tidak boleh kosong');
      return;
    }
    send({
      cmd: 'save_note',
      id: state.editingNoteId || null,
      title: title || 'Catatan',
      content,
      tags,
      color: state.selectedNoteColor || '',
      profile_id: ($('note-form-profile') && $('note-form-profile').value) || '',
    });
    state.editingNoteId = null;
    $('note-form').classList.add('hidden');
    showToast('Catatan global disimpan');
  };

  // Favorite Book listeners
  $('favbooks-search').oninput = () => { state.favBookPage = 1; renderFavoriteBooks(); };
  $('favbooks-prev').onclick = () => {
    if ((state.favBookPage || 1) > 1) {
      state.favBookPage = (state.favBookPage || 1) - 1;
      renderFavoriteBooks();
      $('view-favbooks').scrollTop = 0;
    }
  };
  $('favbooks-next').onclick = () => {
    state.favBookPage = (state.favBookPage || 1) + 1;
    renderFavoriteBooks();
    $('view-favbooks').scrollTop = 0;
  };
  $('favbooks-sort').onchange = () => {
    state.favBookSort = $('favbooks-sort').value || 'newest';
    state.favBookPage = 1;
    renderFavoriteBooks();
  };
  $('btn-favbooks-pinned-only').onclick = () => {
    state.favBookPinnedOnly = !state.favBookPinnedOnly;
    state.favBookPage = 1;
    renderFavoriteBooks();
  };
  $('btn-favbooks-view-grid').onclick = () => { state.favBookView = 'grid'; renderFavoriteBooks(); };
  $('btn-favbooks-view-list').onclick = () => { state.favBookView = 'list'; renderFavoriteBooks(); };
  $('btn-add-favbook').onclick = () => {
    const tab = getActiveTab();
    const hasHttp = tab && tab.url && tab.url.startsWith('http');
    const prefill = hasHttp
      ? { title: tab.title || '', url: tab.url, favicon: tab.favicon || '', profile_id: tab.profile_id || state.active_profile_id || '' }
      : { profile_id: state.active_profile_id || '' };
    openFavoriteBookModal(null, prefill);
    if (hasHttp) send({ cmd: 'capture_tab_thumbnail', tab_id: tab.id });
  };
  const closeFavBookModal = () => {
    state.editingFavBookId = null;
    $('favbook-form').classList.add('hidden');
  };
  $('favbook-form-close').onclick = closeFavBookModal;
  $('favbook-form-cancel').onclick = closeFavBookModal;
  $('favbook-form').addEventListener('click', (e) => {
    if (e.target === $('favbook-form')) closeFavBookModal();
  });
  $('btn-favbook-use-active').onclick = () => {
    const tab = getActiveTab();
    if (!tab || !tab.url || tab.url.startsWith('phy://')) {
      showToast('Tidak ada URL tab aktif');
      return;
    }
    if (!$('favbook-form-title').value.trim()) $('favbook-form-title').value = tab.title || '';
    $('favbook-form-url').value = tab.url;
    state.favBookPendingFavicon = tab.favicon || '';
    if ($('favbook-form-profile')) $('favbook-form-profile').value = tab.profile_id || state.active_profile_id || '';
    send({ cmd: 'capture_tab_thumbnail', tab_id: tab.id });
  };
  if ($('btn-favbook-recapture')) {
    $('btn-favbook-recapture').onclick = () => {
      const tab = getActiveTab();
      if (!tab || !tab.url || !tab.url.startsWith('http')) {
        showToast('Tidak ada halaman web aktif untuk diambil preview');
        return;
      }
      send({ cmd: 'capture_tab_thumbnail', tab_id: tab.id });
      showToast('Mengambil gambar highlight...');
    };
  }
  if ($('btn-favbook-clear-thumb')) {
    $('btn-favbook-clear-thumb').onclick = () => {
      if (typeof setFavBookModalThumb === 'function') setFavBookModalThumb('');
    };
  }
  $('favbook-form-save').onclick = () => {
    const title = ($('favbook-form-title').value || '').trim();
    let url = ($('favbook-form-url').value || '').trim();
    const artist = ($('favbook-form-artist').value || '').trim();
    const notes = ($('favbook-form-notes').value || '').trim();
    const tags = ($('favbook-form-tags').value || '')
      .split(',')
      .map((s) => s.trim().replace(/^#+/, ''))
      .filter(Boolean);
    if (!url) {
      showToast('URL konten wajib diisi');
      $('favbook-form-url').focus();
      return;
    }
    if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
    const normUrl = (u) => String(u || '').trim().replace(/\/+$/, '').toLowerCase();
    const dup = (state.favorite_books || []).find((f) => f.id !== state.editingFavBookId && normUrl(f.url) === normUrl(url));
    if (dup) {
      showToast(`⚠️ Link sudah ada di Favorite Book: "${dup.title || dup.url}"`);
      $('favbook-form-url').focus();
      $('favbook-form-url').select();
      return;
    }
    send({
      cmd: 'save_favorite_book',
      id: state.editingFavBookId || null,
      title: title || url,
      url,
      artist,
      tags,
      notes,
      favicon: state.favBookPendingFavicon || '',
      thumbnail: state.favBookPendingThumb || '',
      profile_id: ($('favbook-form-profile') && $('favbook-form-profile').value) || '',
    });
    state.editingFavBookId = null;
    $('favbook-form').classList.add('hidden');
    showToast('Disimpan ke Favorite Book!');
  };

  // Vault UI actions
  $('vault-search').oninput = () => { state.vaultPage = 1; renderVault(); };
  $('vault-prev').onclick = () => {
    if ((state.vaultPage || 1) > 1) {
      state.vaultPage = (state.vaultPage || 1) - 1;
      renderVault();
      $('view-vault').scrollTop = 0;
    }
  };
  $('vault-next').onclick = () => {
    state.vaultPage = (state.vaultPage || 1) + 1;
    renderVault();
    $('view-vault').scrollTop = 0;
  };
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
  $('bm-search').oninput = () => { state.bmPage = 1; renderBookmarks(); };
  if ($('bm-sort')) $('bm-sort').onchange = () => { state.bmSort = $('bm-sort').value; state.bmPage = 1; renderBookmarks(); };
  if ($('btn-bm-view-grid')) $('btn-bm-view-grid').onclick = () => { state.bmView = 'grid'; renderBookmarks(); };
  if ($('btn-bm-view-list')) $('btn-bm-view-list').onclick = () => { state.bmView = 'list'; renderBookmarks(); };
  if ($('bm-prev')) $('bm-prev').onclick = () => { if ((state.bmPage || 1) > 1) { state.bmPage -= 1; renderBookmarks(); $('view-bookmarks').scrollTop = 0; } };
  if ($('bm-next')) $('bm-next').onclick = () => { state.bmPage = (state.bmPage || 1) + 1; renderBookmarks(); $('view-bookmarks').scrollTop = 0; };
  if ($('btn-import-bm-html')) {
    $('btn-import-bm-html').onclick = () => {
      const targetProf = (state.bmFilter && state.bmFilter !== 'all') ? state.bmFilter : state.active_profile_id;
      send({ cmd: 'import_bookmarks_html', profile_id: targetProf || '' });
    };
  }
  if ($('btn-phydm-status')) {
    $('btn-phydm-status').onclick = () => send({ cmd: 'trigger_phy_dm_grab' });
  }

  // Find in Page (Ctrl+F)
  window.openFindBar = () => {
    const bar = $('find-bar');
    if (!bar) return;
    bar.classList.remove('hidden');
    scheduleViewportLayoutSync(true);
    setTimeout(() => { $('find-input').focus(); $('find-input').select(); }, 10);
  };
  const closeFindBar = () => {
    const bar = $('find-bar');
    if (!bar || bar.classList.contains('hidden')) return;
    bar.classList.add('hidden');
    if ($('find-count')) $('find-count').textContent = '0 hasil';
    send({ cmd: 'find_in_page', query: '', forward: true, clear: true });
    scheduleViewportLayoutSync(true);
  };
  if ($('find-input')) {
    $('find-input').oninput = () => send({ cmd: 'find_in_page', query: $('find-input').value, forward: true, clear: false });
    $('find-input').onkeydown = (e) => {
      if (e.key === 'Enter') {
        e.preventDefault();
        send({ cmd: 'find_in_page', query: $('find-input').value, forward: !e.shiftKey, clear: false });
      } else if (e.key === 'Escape') {
        e.preventDefault();
        closeFindBar();
      }
    };
  }
  if ($('find-next')) $('find-next').onclick = () => send({ cmd: 'find_in_page', query: $('find-input').value, forward: true, clear: false });
  if ($('find-prev')) $('find-prev').onclick = () => send({ cmd: 'find_in_page', query: $('find-input').value, forward: false, clear: false });
  if ($('find-close')) $('find-close').onclick = closeFindBar;

  // Tab Group Modal
  window.renderTabGroupColors = () => {
    const wrap = $('tgm-colors');
    if (!wrap) return;
    wrap.innerHTML = '';
    for (const col of COLORS) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'color-opt' + (state.selectedTabGroupColor === col ? ' selected' : '');
      b.style.background = col;
      b.onclick = () => { state.selectedTabGroupColor = col; renderTabGroupColors(); };
      wrap.appendChild(b);
    }
  };
  if ($('tgm-save')) {
    $('tgm-save').onclick = () => {
      if (!state.editingTabGroupId) return;
      send({
        cmd: 'set_tab_group',
        tab_id: state.editingTabGroupId,
        group_name: ($('tgm-name').value || '').trim(),
        group_color: state.selectedTabGroupColor || '#6366f1',
      });
      closeOverlay();
    };
  }
  if ($('tgm-clear')) {
    $('tgm-clear').onclick = () => {
      if (!state.editingTabGroupId) return;
      send({ cmd: 'set_tab_group', tab_id: state.editingTabGroupId, group_name: '', group_color: '' });
      closeOverlay();
    };
  }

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
    const folder = ($('bm-form-folder') ? $('bm-form-folder').value : '').trim() || 'General';
    const profile_id = $('bm-form-profile').value || state.active_profile_id;
    if (!url) {
      showToast('URL bookmark wajib diisi');
      return;
    }
    if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
    send({ cmd: 'toggle_bookmark', title: title || url, url, profile_id, folder });
    $('bm-form-title').value = '';
    $('bm-form-url').value = '';
    if ($('bm-form-folder')) $('bm-form-folder').value = '';
    $('add-bm-form').classList.add('hidden');
    showToast('Bookmark disimpan!');
  };

  $('hist-search').oninput = () => { state.histPage = 1; renderHistory(); };
  $('hist-prev').onclick = () => {
    if ((state.histPage || 1) > 1) {
      state.histPage = (state.histPage || 1) - 1;
      renderHistory();
      $('view-history').scrollTop = 0;
    }
  };
  $('hist-next').onclick = () => {
    state.histPage = (state.histPage || 1) + 1;
    renderHistory();
    $('view-history').scrollTop = 0;
  };
  $('btn-clear-history').onclick = () => { state.histPage = 1; send({ cmd: 'clear_history' }); showToast('Riwayat dihapus'); };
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

  if ($('set-floating-opacity')) {
    $('set-floating-opacity').oninput = () => {
      const v = Math.max(40, Math.min(100, parseInt($('set-floating-opacity').value || '92', 10)));
      if ($('set-floating-opacity-val')) $('set-floating-opacity-val').textContent = `${v}%`;
    };
  }
  ['set-theme', 'set-tab-layout', 'set-sidebar-floating', 'set-profile-rail-autohide', 'set-floating-opacity', 'set-bookmarks-bar', 'set-floating-video-grab', 'set-homepage', 'set-default-zoom', 'set-region', 'set-vpn-adapter', 'set-proxy', 'set-search-engine', 'set-adblock', 'set-dnt', 'set-save-pw', 'set-clear-history-exit', 'set-restore', 'set-autosleep', 'set-max-tabs', 'set-max-profiles', 'set-sleep-other-profiles'].forEach((id) => {
    if ($(id)) $(id).onchange = pushSettingsUpdate;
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
  $('btn-reset-vpn-metric').onclick = () => {
    const adapter = $('set-vpn-adapter').value;
    if (!adapter) {
      showToast('Pilih VPN Adapter terlebih dahulu');
      return;
    }
    send({ cmd: 'reset_vpn_adapter_metric', adapter_name: adapter });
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
  if ($('btn-export-backup')) {
    $('btn-export-backup').onclick = () => send({ cmd: 'export_backup' });
  }
  if ($('btn-import-backup')) {
    $('btn-import-backup').onclick = () => send({ cmd: 'import_backup' });
  }

  $('cmd-input').oninput = renderCmdPalette;
  $('cmd-input').onkeydown = (e) => {
    if (e.key === 'Enter') {
      const first = $('cmd-results') && $('cmd-results').querySelector('.cmd-item');
      if (first) first.click();
    }
  };

  // Global Sidebar Web Panels listeners
  $('btn-add-web-panel').onclick = () => openWebPanelModal(null);
  $('wp-btn-reload').onclick = () => send({ cmd: 'reload_web_panel' });
  $('wp-btn-open-tab').onclick = () => send({ cmd: 'open_web_panel_in_tab' });
  $('wp-btn-close').onclick = () => send({ cmd: 'close_web_panel' });
  $('wp-btn-edit').onclick = () => {
    const wp = (state.web_panels || []).find((p) => p.id === state.active_web_panel_id);
    if (wp) openWebPanelModal(wp);
  };
  document.querySelectorAll('[data-wp-preset]').forEach((btn) => {
    btn.onclick = () => {
      const [name, url, icon] = (btn.getAttribute('data-wp-preset') || '').split('|');
      $('wpm-name').value = name || '';
      $('wpm-url').value = url || '';
      selectWebPanelIcon(icon || '');
    };
  });
  $('wpm-save').onclick = () => {
    const title = ($('wpm-name').value || '').trim();
    let url = ($('wpm-url').value || '').trim();
    const icon = ($('wpm-icon').value || '').trim();
    if (!url) {
      showToast('URL website wajib diisi');
      $('wpm-url').focus();
      return;
    }
    if (!/^https?:\/\//i.test(url)) url = 'https://' + url;
    send({ cmd: 'save_web_panel', id: state.editingWebPanelId || null, title: title || url, url, icon });
    state.editingWebPanelId = null;
    closeOverlay();
    showToast('Web Panel global disimpan!');
  };
  $('wpm-url').onkeydown = (e) => { if (e.key === 'Enter') $('wpm-save').click(); };
  $('wpm-delete').onclick = () => {
    if (!state.editingWebPanelId) return;
    send({ cmd: 'delete_web_panel', panel_id: state.editingWebPanelId });
    state.editingWebPanelId = null;
    closeOverlay();
    showToast('Web Panel dihapus');
  };
  (() => {
    const handle = $('wp-resize-handle');
    const drawer = $('web-panel-drawer');
    if (!handle || !drawer) return;
    let dragging = false;
    handle.addEventListener('mousedown', (e) => {
      e.preventDefault();
      dragging = true;
    });
    window.addEventListener('mousemove', (e) => {
      if (!dragging) return;
      const rect = drawer.getBoundingClientRect();
      const nextW = Math.max(280, Math.min(window.innerWidth * 0.72, e.clientX - rect.left));
      drawer.style.setProperty('--wp-width', `${Math.round(nextW)}px`);
      scheduleViewportLayoutSync();
    });
    window.addEventListener('mouseup', () => { dragging = false; });
  })();

  // Global keyboard shortcuts inside Shell UI
  window.addEventListener('keydown', (e) => {
    if (e.key === 'Escape') {
      if (state.quickMenuOpen) {
        closeQuickMenu();
        return;
      }
      if (state.blockerOpen) {
        closeBlockerPanel();
        return;
      }
      const nm = $('network-menu-popover');
      if (nm && !nm.classList.contains('hidden')) {
        closeNetworkMenu();
        return;
      }
      const em = $('ext-menu-popover');
      if (em && !em.classList.contains('hidden')) {
        closeExtMenu();
        return;
      }
      if (state.overlay) {
        closeOverlay();
        return;
      }
    }
    if (e.ctrlKey && !e.altKey) {
      const k = e.key.toLowerCase();
      if (k === 't' && !e.shiftKey) { e.preventDefault(); closeOverlay(); send({ cmd: 'new_tab', isolated: false }); }
      else if (k === 't' && e.shiftKey) { e.preventDefault(); closeOverlay(); send({ cmd: 'new_tab', isolated: true }); showToast('Tab Terisolasi baru dibuka (sesi & cookie terpisah)'); }
      else if (k === 'w') { e.preventDefault(); if (state.active_tab_id) send({ cmd: 'close_tab', tab_id: state.active_tab_id }); }
      else if (k === 'l') { e.preventDefault(); $('url-input').focus(); $('url-input').select(); }
      else if (k === 'k') { e.preventDefault(); state.overlay === 'cmd-palette' ? closeOverlay() : openOverlay('cmd-palette'); }
      else if (k === 'f' && !e.shiftKey) { e.preventDefault(); if (typeof openFindBar === 'function') openFindBar(); }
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