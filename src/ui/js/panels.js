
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