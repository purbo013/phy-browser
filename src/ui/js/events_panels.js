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
      profile_id: ($('favbook-form-profile') && $('favbook-form-profile').value) || state.active_profile_id || '',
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
      const targetProf = state.active_profile_id || '';
      send({ cmd: 'import_bookmarks_html', profile_id: targetProf });
    };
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
    const rawFolder = ($('bm-form-folder') ? $('bm-form-folder').value : '').trim();
    const folder = (window.__PHY_NORM_BM_FOLDER__ ? window.__PHY_NORM_BM_FOLDER__(rawFolder) : rawFolder) || 'General';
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
  if ($('btn-rescan-browsers')) {
    $('btn-rescan-browsers').onclick = () => send({ cmd: 'scan_browser_profiles' });
  }
  if ($('btn-import-browser')) {
    $('btn-import-browser').onclick = () => {
      const sel = $('imp-browser-profile');
      const source_path = sel ? sel.value : '';
      if (!source_path) {
        showToast('Pilih profil browser sumber terlebih dahulu');
        return;
      }
      const import_bookmarks = !!($('imp-chk-bm') && $('imp-chk-bm').checked);
      const import_history = !!($('imp-chk-hist') && $('imp-chk-hist').checked);
      if (!import_bookmarks && !import_history) {
        showToast('Centang minimal Bookmarks atau History');
        return;
      }
      send({ cmd: 'import_from_browser', source_path, import_bookmarks, import_history });
    };
  }
  if ($('btn-import-pw-csv')) {
    $('btn-import-pw-csv').onclick = () => send({ cmd: 'import_passwords_csv' });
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
