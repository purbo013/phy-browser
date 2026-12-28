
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

  function renderDomainFilterMenu(containerId, itemsList, getDomainFn, currentDomain, onSelect) {
    const domMenu = $(containerId);
    if (!domMenu) return;
    const domCounts = new Map();
    for (const item of itemsList) {
      const d = (getDomainFn(item) || '').replace(/^www\./i, '').toLowerCase();
      if (!d) continue;
      domCounts.set(d, (domCounts.get(d) || 0) + 1);
    }
    const sortedDomains = [...domCounts.entries()].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]));
    domMenu.innerHTML = '<div class="hist-domain-head">🌐 Filter Domain</div>';
    const mkDomBtn = (domKey, label, count) => {
      const btn = document.createElement('button');
      btn.className = 'settings-nav-btn' + (currentDomain === domKey ? ' active' : '');
      btn.title = label;
      btn.innerHTML = `<span style="overflow:hidden;text-overflow:ellipsis;white-space:nowrap;">${escapeHtml(label)}</span><span class="prof-menu-count">${count}</span>`;
      btn.onclick = () => onSelect((domKey !== 'all' && currentDomain === domKey) ? 'all' : domKey);
      domMenu.appendChild(btn);
    };
    mkDomBtn('all', 'Semua Domain', itemsList.length);
    for (const [dom, cnt] of sortedDomains) {
      mkDomBtn(dom, dom, cnt);
    }
  }

  function renderVault() {
    const q = ($('vault-search').value || '').toLowerCase();
    const currentFilter = state.vaultFilter || 'all';
    const currentDomain = state.vaultDomainFilter || 'all';
    renderProfileFilterMenu('vault-profile-menu', state.passwords, currentFilter, (id) => {
      state.vaultFilter = id;
      state.vaultDomainFilter = 'all';
      state.vaultPage = 1;
      renderVault();
    });

    const profileScoped = state.passwords.filter((p) => currentFilter === 'all' || p.profile_id === currentFilter);
    renderDomainFilterMenu('vault-domain-menu', profileScoped, (p) => p.domain || extractDomain(p.url), currentDomain, (dom) => {
      state.vaultDomainFilter = dom;
      state.vaultPage = 1;
      renderVault();
    });

    // Also populate add-password profile dropdown
    const formProf = $('pw-form-profile');
    formProf.innerHTML = state.profiles.filter((p) => !p.is_ephemeral)
      .map((p) => `<option value="${escapeHtml(p.id)}" ${p.id === state.active_profile_id ? 'selected' : ''}>${escapeHtml(getProfileDisplayIcon(p))} ${escapeHtml(p.name)}</option>`)
      .join('');

    const list = $('vault-list');
    const pager = $('vault-pagination');
    const filtered = profileScoped.filter((p) => {
      const dom = (p.domain || extractDomain(p.url) || '').replace(/^www\./i, '').toLowerCase();
      if (currentDomain !== 'all' && dom !== currentDomain) return false;
      if (!q) return true;
      return (p.domain || '').toLowerCase().includes(q) || (p.username || '').toLowerCase().includes(q);
    });

    if (!filtered.length) {
      list.innerHTML = `<div class="empty-state">Belum ada password tersimpan.<br/>Login di situs mana pun untuk munculkan prompt simpan otomatis, atau klik "+ Tambah Password".</div>`;
      if (pager) pager.classList.add('hidden');
      return;
    }

    const perPage = 25;
    const totalPages = Math.max(1, Math.ceil(filtered.length / perPage));
    state.vaultPage = Math.max(1, Math.min(state.vaultPage || 1, totalPages));
    const start = (state.vaultPage - 1) * perPage;
    const items = filtered.slice(start, start + perPage);

    if (pager) {
      pager.classList.remove('hidden');
      $('vault-page-info').textContent = `Halaman ${state.vaultPage} / ${totalPages} • ${filtered.length} akun`;
      $('vault-prev').disabled = state.vaultPage <= 1;
      $('vault-next').disabled = state.vaultPage >= totalPages;
    }

    list.innerHTML = '';
    for (const pw of items) {
      const prof = state.profiles.find((pr) => pr.id === pw.profile_id);
      const dom = (pw.domain || extractDomain(pw.url) || '').replace(/^www\./i, '').toLowerCase();
      const revealed = state.revealedPwIds.has(pw.id);
      const card = document.createElement('div');
      card.className = 'item-card';
      card.innerHTML = `
        <div class="item-main">
          <div class="item-title">
            <span>🔐 ${escapeHtml(pw.domain)}</span>
            ${prof ? `<span class="item-tag">${getProfileIconHtml(prof)} ${escapeHtml(prof.name)}</span>` : ''}
            ${dom ? `<span class="item-tag hist-dom-badge${currentDomain === dom ? ' active' : ''}" title="Filter domain ${escapeHtml(dom)}">${escapeHtml(dom)}</span>` : ''}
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
      const domBadge = card.querySelector('.hist-dom-badge');
      if (domBadge) {
        domBadge.onclick = () => {
          state.vaultDomainFilter = state.vaultDomainFilter === dom ? 'all' : dom;
          state.vaultPage = 1;
          renderVault();
        };
      }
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

  // Tab Blocker drawer is rendered inside Floating Owned WebView (src/ui/floating_panel.html)

  function renderExtensionsPanel() {
    const list = $('ext-list');
    const items = state.extensions || [];
    if (!items.length) {
      list.innerHTML = '<div class="qm-card"><div class="qm-desc" style="text-align:center;padding:8px 4px;">Belum ada extension terpasang.<br/>Klik <strong>"📂 Load Unpacked"</strong> (folder <code>manifest.json</code>) atau <strong>"+ Userscript"</strong>.</div></div>';
      return;
    }
    list.innerHTML = '';
    for (const ext of items) {
      const card = document.createElement('div');
      card.className = 'qm-card';
      card.innerHTML = `
        <div class="qm-row" style="align-items:flex-start;">
          <div class="qm-label-wrap" style="min-width:0;flex:1;">
            <span class="qm-icon-badge">${ext.kind === 'unpacked' ? '🧩' : '📜'}</span>
            <div style="min-width:0;">
              <div class="qm-label" style="display:flex;align-items:center;gap:6px;flex-wrap:wrap;">
                <span>${escapeHtml(ext.name)}</span>
                <span class="item-tag">v${escapeHtml(ext.version || '1.0')}</span>
                <span class="lan-dir-badge ${ext.enabled ? 'in' : 'out'}">${ext.enabled ? 'Aktif' : 'Nonaktif'}</span>
              </div>
              <div class="qm-desc" style="word-break:break-word;">${escapeHtml(ext.description || (ext.folder_path || ext.matches || '*://*/*'))}</div>
            </div>
          </div>
        </div>
        <div class="qm-actions-row" style="justify-content:flex-end;gap:6px;flex-wrap:wrap;">
          ${ext.popup_path ? '<button class="btn-ghost-sm act-popup">🪟 Popup</button>' : ''}
          ${ext.kind === 'unpacked' ? '<button class="btn-ghost-sm act-reload" title="Muat ulang manifest & script dari folder">🔄 Reload</button>' : ''}
          <button class="btn-ghost-sm act-toggle">${ext.enabled ? 'Nonaktifkan' : 'Aktifkan'}</button>
          <button class="btn-danger-sm act-del">Hapus</button>
        </div>
      `;
      const popBtn = card.querySelector('.act-popup');
      if (popBtn) popBtn.onclick = () => { closeExtMenu(); send({ cmd: 'ext_open_popup', ext_id: ext.id }); };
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