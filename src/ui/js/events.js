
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
  function formatLastOpenedInfo(prof, targetTabs) {
    let tsMs = 0;
    if (prof && prof.last_opened_at) {
      const parsed = Date.parse(prof.last_opened_at);
      if (!Number.isNaN(parsed)) tsMs = parsed;
    }
    if (!tsMs && targetTabs && targetTabs.length) {
      const maxSec = Math.max(...targetTabs.map((t) => Number(t.last_active_at) || 0));
      if (maxSec > 0) tsMs = maxSec * 1000;
    }
    if (!tsMs) return 'Belum pernah dibuka';

    const d = new Date(tsMs);
    const dateStr = d.toLocaleString('id-ID', {
      day: '2-digit',
      month: 'short',
      year: 'numeric',
      hour: '2-digit',
      minute: '2-digit',
    });

    const diffSec = Math.max(0, Math.floor((Date.now() - tsMs) / 1000));
    let rel = 'Baru saja';
    if (diffSec >= 60) {
      const mins = Math.floor(diffSec / 60);
      if (mins < 60) {
        rel = `${mins} menit yang lalu`;
      } else {
        const hrs = Math.floor(mins / 60);
        if (hrs < 24) {
          const remMins = mins % 60;
          rel = remMins > 0 ? `${hrs} jam ${remMins} menit yang lalu` : `${hrs} jam yang lalu`;
        } else {
          const days = Math.floor(hrs / 24);
          if (days < 30) {
            rel = `${days} hari yang lalu`;
          } else if (days < 365) {
            const months = Math.floor(days / 30);
            rel = `${months} bulan yang lalu`;
          } else {
            const years = Math.floor(days / 365);
            rel = `${years} tahun yang lalu`;
          }
        }
      }
    }
    return `${dateStr} (${rel})`;
  }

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

    const detailsEl = $('spm-details');
    if (detailsEl) {
      const targetTabs = (state.tabs || []).filter((t) => t.profile_id === targetProf.id);
      const currentTabs = currentProf ? (state.tabs || []).filter((t) => t.profile_id === currentProf.id) : [];
      const pinnedCount = targetTabs.filter((t) => t.is_pinned).length;
      const audioCount = targetTabs.filter((t) => t.is_playing_audio).length;
      const bmCount = (state.bookmarks || []).filter((b) => b.profile_id === targetProf.id).length;
      const pwCount = (state.passwords || []).filter((p) => p.profile_id === targetProf.id).length;
      const netParts = [];
      if (targetProf.dns_provider) netParts.push(`DNS: ${targetProf.dns_provider}`);
      if (targetProf.proxy_server) netParts.push(`Proxy: ${targetProf.proxy_server}`);
      const netInfo = netParts.length ? netParts.join(' • ') : 'Global Default';
      const tabSummary = targetTabs.length
        ? `${targetTabs.length} tab${pinnedCount ? ` (${pinnedCount} pin)` : ''}${audioCount ? ` • 🔊 ${audioCount}` : ''}`
        : '1 tab baru akan dibuat';
      const previewHtml = targetTabs.slice(0, 3).map((t) => {
        const title = escapeHtml(t.title || t.url || 'Tab Baru');
        const dot = t.is_pinned ? '📌' : '📄';
        return `<div class="spm-tab-line">${dot} <span>${title}</span></div>`;
      }).join('');
      const moreHtml = targetTabs.length > 3
        ? `<div class="spm-tab-line" style="color:var(--text-muted)">…dan ${targetTabs.length - 3} tab lainnya</div>`
        : '';

      const lastOpenedText = formatLastOpenedInfo(targetProf, targetTabs);

      detailsEl.innerHTML = `
        <div class="spm-detail-row">
          <span class="spm-detail-label">🕒 Terakhir Dibuka</span>
          <span class="spm-detail-val">${escapeHtml(lastOpenedText)}</span>
        </div>
        <div class="spm-detail-row">
          <span class="spm-detail-label">📑 Tab Tujuan</span>
          <span class="spm-detail-val">${escapeHtml(tabSummary)}</span>
        </div>
        <div class="spm-detail-row">
          <span class="spm-detail-label">💾 Tab Sebelumnya</span>
          <span class="spm-detail-val">${currentTabs.length} tab disimpan aman</span>
        </div>
        <div class="spm-detail-row">
          <span class="spm-detail-label">📦 Data Tersimpan</span>
          <span class="spm-detail-val">⭐ ${bmCount} Bookmark • 🔑 ${pwCount} Akun</span>
        </div>
        <div class="spm-detail-row">
          <span class="spm-detail-label">🌐 Jaringan &amp; Isolasi</span>
          <span class="spm-detail-val">🛡️ Cookie Terpisah • ${escapeHtml(netInfo)}</span>
        </div>
        <div class="spm-detail-row">
          <span class="spm-detail-label">🔐 Keamanan</span>
          <span class="spm-detail-val">${locked ? '🔒 Terkunci PIN 4 angka' : '🔓 Tanpa PIN'}</span>
        </div>
        ${previewHtml ? `<div class="spm-tab-preview">${previewHtml}${moreHtml}</div>` : ''}
      `;
    }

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
  if ($('bmf-save')) {
    const saveBmFolder = () => {
      const meta = state.bmFolderModal || { mode: 'new', oldPath: '', profileId: state.active_profile_id };
      const raw = ($('bmf-name-input') ? $('bmf-name-input').value : '').trim();
      const norm = window.__PHY_NORM_BM_FOLDER__ ? window.__PHY_NORM_BM_FOLDER__(raw) : raw;
      if (!norm) {
        showToast('Nama folder tidak boleh kosong');
        return;
      }
      const pid = meta.profileId || state.active_profile_id;
      if (meta.mode === 'rename' && meta.oldPath) {
        if (norm !== meta.oldPath) {
          const affected = (state.bookmarks || []).filter((b) => {
            if (b.profile_id !== pid) return false;
            const bf = window.__PHY_NORM_BM_FOLDER__ ? window.__PHY_NORM_BM_FOLDER__(b.folder) : (b.folder || '');
            return bf === meta.oldPath || bf.startsWith(meta.oldPath + '/');
          });
          for (const b of affected) {
            const bf = window.__PHY_NORM_BM_FOLDER__ ? window.__PHY_NORM_BM_FOLDER__(b.folder) : (b.folder || '');
            const nextFolder = bf === meta.oldPath ? norm : `${norm}/${bf.slice(meta.oldPath.length + 1)}`;
            send({ cmd: 'update_bookmark', bookmark_id: b.id, title: b.title, url: b.url, folder: nextFolder });
          }
          if (window.__PHY_RENAME_EMPTY_BM_FOLDER__) window.__PHY_RENAME_EMPTY_BM_FOLDER__(meta.oldPath, norm, pid);
          showToast(`Folder diubah menjadi "${norm}"`);
        }
      } else {
        if (window.__PHY_ADD_EMPTY_BM_FOLDER__) window.__PHY_ADD_EMPTY_BM_FOLDER__(norm, pid);
        showToast(`Folder "${norm}" dibuat`);
      }
      closeOverlay();
      renderBookmarksBar(getActiveProfile());
    };
    $('bmf-save').onclick = saveBmFolder;
    if ($('bmf-name-input')) {
      $('bmf-name-input').addEventListener('keydown', (e) => {
        if (e.key === 'Enter') {
          e.preventDefault();
          saveBmFolder();
        }
      });
    }
  }
  $('bmm-save').onclick = () => {
    if (!state.editingBookmarkId) return;
    const title = ($('bmm-title').value || '').trim();
    let url = ($('bmm-url').value || '').trim();
    const rawFolder = ($('bmm-folder') ? $('bmm-folder').value : '').trim();
    const folder = (window.__PHY_NORM_BM_FOLDER__ ? window.__PHY_NORM_BM_FOLDER__(rawFolder) : rawFolder) || 'General';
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
  if ($('btn-disable-cache')) {
    $('btn-disable-cache').onclick = () => {
      const next = !state.settings.disable_cache;
      send({ cmd: 'toggle_disable_cache', enabled: next });
    };
  }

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

  // ---- Omnibox Autocomplete, History, Bookmarks & Search Suggestions ----
  const omniInput = $('url-input');
  const omniDropdown = $('omnibox-dropdown');
  let omniItems = [];
  let omniSelIdx = -1;
  let omniRawQuery = '';
  let omniLastKey = '';

  function looksLikeUrl(s) {
    if (!s || /\s/.test(s)) return false;
    return /^https?:\/\//i.test(s) || /^localhost(:\d+)?(\/|$)/i.test(s) || /^[a-z0-9-]+(\.[a-z0-9-]+)+([/:?#].*)?$/i.test(s);
  }

  function stripProtoWww(url) {
    return String(url || '').replace(/^https?:\/\/(www\.)?/i, '');
  }

  function buildOmniSuggestions(raw) {
    const q = (raw || '').trim();
    const ql = q.toLowerCase();
    const items = [];
    const seenUrls = new Set();
    const addItem = (item) => {
      const key = item.url ? item.url.replace(/\/+$/, '').toLowerCase() : `${item.kind}:${item.label}`;
      if (seenUrls.has(key)) return;
      seenUrls.add(key);
      items.push(item);
    };

    if (q) {
      if (looksLikeUrl(q)) {
        const target = /^https?:\/\//i.test(q) ? q : `https://${q}`;
        addItem({ kind: 'url', title: q, url: target, badge: 'Buka URL', icon: '🌐' });
      } else {
        addItem({ kind: 'search', title: q, url: q, badge: 'Google', icon: '🔍' });
      }
    }

    const activeProfId = state.active_profile_id || '';

    // 1. Open tabs (active profile only)
    for (const t of (state.tabs || [])) {
      if (activeProfId && t.profile_id !== activeProfId) continue;
      if (!t.url || t.url.startsWith('phy://')) continue;
      if (!ql || (t.title || '').toLowerCase().includes(ql) || t.url.toLowerCase().includes(ql)) {
        addItem({ kind: 'tab', tabId: t.id, title: t.title || t.url, url: t.url, favicon: t.favicon || '', badge: 'Tab Terbuka', icon: '📑' });
      }
      if (items.length >= 10) break;
    }

    // 2. Bookmarks (active profile only)
    for (const b of (state.bookmarks || [])) {
      if (activeProfId && b.profile_id && b.profile_id !== activeProfId) continue;
      if (!b.url) continue;
      if (!ql || (b.title || '').toLowerCase().includes(ql) || b.url.toLowerCase().includes(ql)) {
        addItem({ kind: 'bookmark', title: b.title || b.url, url: b.url, favicon: b.favicon || '', badge: 'Bookmark', icon: '⭐' });
      }
      if (items.length >= 10) break;
    }

    // 3. History (newest first, active profile only)
    const hist = (state.history || []).slice().reverse();
    for (const h of hist) {
      if (activeProfId && h.profile_id && h.profile_id !== activeProfId) continue;
      if (!h.url || h.url.startsWith('phy://')) continue;
      if (!ql || (h.title || '').toLowerCase().includes(ql) || h.url.toLowerCase().includes(ql)) {
        addItem({ kind: 'history', title: h.title || h.url, url: h.url, favicon: h.favicon || '', badge: 'Riwayat', icon: '🕒' });
      }
      if (items.length >= 10) break;
    }

    return items.slice(0, 10);
  }

  function renderOmniDropdown(query) {
    if (!omniDropdown) return;
    omniItems = buildOmniSuggestions(query);
    if (!omniItems.length) {
      closeOmniDropdown();
      return;
    }
    if (omniSelIdx >= omniItems.length) omniSelIdx = omniItems.length - 1;
    if (omniSelIdx < 0 && query.trim()) omniSelIdx = 0;

    omniDropdown.innerHTML = '';
    omniItems.forEach((it, idx) => {
      const row = document.createElement('div');
      row.className = 'omni-sug-item' + (idx === omniSelIdx ? ' active' : '');

      const ic = document.createElement('span');
      ic.className = 'omni-sug-icon';
      if (it.favicon) {
        const img = document.createElement('img');
        img.src = it.favicon;
        img.onerror = () => { ic.textContent = it.icon || '🌐'; };
        ic.appendChild(img);
      } else {
        ic.textContent = it.icon || '🌐';
      }

      const main = document.createElement('div');
      main.className = 'omni-sug-main';
      const titleEl = document.createElement('span');
      titleEl.className = 'omni-sug-title';
      titleEl.textContent = it.kind === 'search' ? `Cari "${it.title}"` : it.title;
      const urlEl = document.createElement('span');
      urlEl.className = 'omni-sug-url';
      urlEl.textContent = it.kind === 'search' ? 'Penelusuran Google' : it.url;
      main.appendChild(titleEl);
      main.appendChild(urlEl);

      const badge = document.createElement('span');
      badge.className = 'omni-sug-badge';
      badge.textContent = it.badge || '';

      row.appendChild(ic);
      row.appendChild(main);
      row.appendChild(badge);

      row.addEventListener('mousedown', (e) => {
        e.preventDefault();
        executeOmniItem(it);
      });
      omniDropdown.appendChild(row);
    });

    omniDropdown.classList.remove('hidden');
    syncViewportLayout();
  }

  function closeOmniDropdown() {
    if (!omniDropdown || omniDropdown.classList.contains('hidden')) return;
    omniDropdown.classList.add('hidden');
    omniSelIdx = -1;
    syncViewportLayout();
  }

  function executeOmniItem(it) {
    if (!it) return;
    closeOmniDropdown();
    closeOverlay();
    if (it.kind === 'tab' && it.tabId) {
      send({ cmd: 'switch_tab', id: it.tabId });
    } else {
      send({ cmd: 'navigate', input: it.url || it.title });
    }
    omniInput.blur();
  }

  function tryInlineAutocomplete(typed) {
    if (!typed || /\s/.test(typed) || omniLastKey === 'Backspace' || omniLastKey === 'Delete') return;
    const tl = typed.toLowerCase();
    const activeProfId = state.active_profile_id || '';
    const candidates = [
      ...(state.bookmarks || [])
        .filter((b) => !activeProfId || !b.profile_id || b.profile_id === activeProfId)
        .map((b) => b.url),
      ...(state.history || [])
        .slice()
        .reverse()
        .filter((h) => !activeProfId || !h.profile_id || h.profile_id === activeProfId)
        .map((h) => h.url),
    ];
    for (const rawUrl of candidates) {
      if (!rawUrl || rawUrl.startsWith('phy://')) continue;
      const clean = stripProtoWww(rawUrl);
      if (clean.toLowerCase().startsWith(tl) && clean.length > typed.length) {
        const slash = clean.indexOf('/');
        const hostOnly = slash > 0 ? clean.slice(0, slash + 1) : clean;
        const completion = hostOnly.toLowerCase().startsWith(tl) ? hostOnly : clean;
        omniInput.value = typed + completion.slice(typed.length);
        try { omniInput.setSelectionRange(typed.length, omniInput.value.length); } catch (_) {}
        return;
      }
    }
  }

  window.__PHY_RENDER_OMNIBOX__ = () => {
    if (omniDropdown && !omniDropdown.classList.contains('hidden')) {
      renderOmniDropdown(omniRawQuery || omniInput.value);
    }
  };

  omniInput.addEventListener('focus', (e) => {
    e.target.select();
    omniRawQuery = '';
    omniSelIdx = -1;
    if (!(state.history || []).length) send({ cmd: 'request_history' });
    if (!(state.bookmarks || []).length) send({ cmd: 'request_bookmarks' });
    renderOmniDropdown('');
  });

  omniInput.addEventListener('blur', () => {
    setTimeout(() => closeOmniDropdown(), 120);
  });

  omniInput.addEventListener('input', () => {
    const typed = omniInput.value;
    omniRawQuery = typed;
    omniSelIdx = -1;
    tryInlineAutocomplete(typed);
    renderOmniDropdown(typed);
  });

  omniInput.addEventListener('keydown', (e) => {
    omniLastKey = e.key;
    if (e.key === 'ArrowDown') {
      if (!omniItems.length) return;
      e.preventDefault();
      omniSelIdx = (omniSelIdx + 1) % omniItems.length;
      const sel = omniItems[omniSelIdx];
      if (sel && sel.kind !== 'search') omniInput.value = sel.url;
      else if (sel) omniInput.value = omniRawQuery || sel.title;
      renderOmniDropdown(omniRawQuery || omniInput.value);
      return;
    }
    if (e.key === 'ArrowUp') {
      if (!omniItems.length) return;
      e.preventDefault();
      omniSelIdx = omniSelIdx <= 0 ? omniItems.length - 1 : omniSelIdx - 1;
      const sel = omniItems[omniSelIdx];
      if (sel && sel.kind !== 'search') omniInput.value = sel.url;
      else if (sel) omniInput.value = omniRawQuery || sel.title;
      renderOmniDropdown(omniRawQuery || omniInput.value);
      return;
    }
    if (e.key === 'Tab' && omniItems.length && !omniDropdown.classList.contains('hidden')) {
      e.preventDefault();
      const idx = omniSelIdx >= 0 ? omniSelIdx : 0;
      const sel = omniItems[idx];
      if (sel) {
        omniInput.value = sel.url || sel.title;
        omniRawQuery = omniInput.value;
        renderOmniDropdown(omniRawQuery);
      }
      return;
    }
    if (e.key === 'Escape') {
      if (omniDropdown && !omniDropdown.classList.contains('hidden')) {
        e.preventDefault();
        closeOmniDropdown();
        omniInput.blur();
      }
      return;
    }
    if (e.key === 'Enter') {
      e.preventDefault();
      if (omniSelIdx >= 0 && omniItems[omniSelIdx] && !omniDropdown.classList.contains('hidden')) {
        executeOmniItem(omniItems[omniSelIdx]);
        return;
      }
      const val = omniInput.value.trim();
      if (!val) return;
      closeOmniDropdown();
      closeOverlay();
      send({ cmd: 'navigate', input: val });
      omniInput.blur();
    }
  });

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
  if ($('btn-open-downloads')) $('btn-open-downloads').onclick = () => state.overlay === 'downloads' ? closeOverlay() : openOverlay('downloads');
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

