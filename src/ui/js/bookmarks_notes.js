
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

    const folderGroups = new Map();
    const rootBookmarks = [];
    for (const bm of bms) {
      const fname = (bm.folder || '').trim();
      if (!fname || fname.toLowerCase() === 'general') {
        rootBookmarks.push(bm);
      } else {
        if (!folderGroups.has(fname)) folderGroups.set(fname, []);
        folderGroups.get(fname).push(bm);
      }
    }

    for (const [fname, folderBms] of folderGroups.entries()) {
      const fBtn = document.createElement('button');
      fBtn.className = 'bm-chip bm-folder-chip';
      fBtn.title = `Folder "${fname}" (${folderBms.length} bookmark)`;
      fBtn.innerHTML = `<span>📁</span><span class="bm-chip-title">${escapeHtml(fname)}</span><span style="opacity:.65;font-size:10px;">▾</span>`;
      fBtn.onclick = (e) => {
        e.stopPropagation();
        openBmFolderPopover(fBtn, fname, folderBms);
      };
      list.appendChild(fBtn);
    }

    for (const bm of rootBookmarks) {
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

  function closeBmFolderPopover() {
    const pop = $('bm-folder-popover');
    if (pop && !pop.classList.contains('hidden')) {
      pop.classList.add('hidden');
      document.querySelectorAll('.bm-folder-chip.active').forEach((el) => el.classList.remove('active'));
      scheduleViewportLayoutSync();
    }
  }

  function openBmFolderPopover(anchorBtn, folderName, folderBms) {
    const pop = $('bm-folder-popover');
    if (!pop) return;
    const isSame = !pop.classList.contains('hidden') && pop.dataset.folder === folderName;
    closeBmFolderPopover();
    if (isSame) return;

    pop.dataset.folder = folderName;
    pop.innerHTML = `<div class="bm-folder-popover-head"><span>📁 ${escapeHtml(folderName)}</span><span>${folderBms.length}</span></div>`;
    for (const bm of folderBms) {
      const row = document.createElement('button');
      row.className = 'ctx-item';
      const favSrc = getBookmarkFavicon(bm);
      row.innerHTML = `<img class="bm-favicon" src="${escapeHtml(favSrc)}" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" /><span class="bm-chip-title" style="flex:1">${escapeHtml(bm.title)}</span>`;
      row.title = bm.url;
      row.onclick = () => {
        closeBmFolderPopover();
        closeOverlay();
        send({ cmd: 'new_tab', profile_id: bm.profile_id, url: bm.url, isolated: false });
      };
      row.oncontextmenu = (e) => {
        e.preventDefault();
        e.stopPropagation();
        closeBmFolderPopover();
        send({ cmd: 'show_bookmark_menu', bookmark_id: bm.id });
      };
      pop.appendChild(row);
    }

    anchorBtn.classList.add('active');
    const r = anchorBtn.getBoundingClientRect();
    pop.classList.remove('hidden');
    pop.style.left = Math.max(8, Math.min(Math.round(r.left), window.innerWidth - 250)) + 'px';
    pop.style.top = Math.round(r.bottom + 4) + 'px';
    scheduleViewportLayoutSync();
  }

  function populateBookmarkFolderDatalist() {
    const dl = $('bm-folder-suggestions');
    if (!dl) return;
    const folders = new Set(['General']);
    for (const b of state.bookmarks) {
      const f = (b.folder || '').trim();
      if (f) folders.add(f);
    }
    dl.innerHTML = [...folders].sort().map((f) => `<option value="${escapeHtml(f)}"></option>`).join('');
  }

  function openEditBookmarkModal(bm) {
    if (!bm) return;
    state.editingBookmarkId = bm.id;
    populateBookmarkFolderDatalist();
    $('bmm-title').value = bm.title || '';
    $('bmm-url').value = bm.url || '';
    if ($('bmm-folder')) $('bmm-folder').value = (bm.folder || '').trim() || 'General';
    openOverlay('bookmark-modal');
  }

  state.bmView = 'grid';
  state.bmSort = 'order';
  state.bmDomainFilter = 'all';
  state.bmFolderFilter = 'all';
  state.bmPage = 1;

  function renderBookmarks() {
    const q = ($('bm-search').value || '').toLowerCase();
    const currentFilter = state.bmFilter || 'all';
    const currentDomain = state.bmDomainFilter || 'all';
    const currentFolder = state.bmFolderFilter || 'all';
    const visibleProfiles = state.profiles.filter((p) => !p.is_ephemeral);
    populateBookmarkFolderDatalist();
    renderProfileFilterMenu('bm-profile-menu', state.bookmarks, currentFilter, (id) => {
      state.bmFilter = id;
      state.bmDomainFilter = 'all';
      state.bmFolderFilter = 'all';
      state.bmPage = 1;
      renderBookmarks();
    });

    const formProf = $('bm-form-profile');
    formProf.innerHTML = visibleProfiles
      .map((p) => `<option value="${escapeHtml(p.id)}" ${p.id === state.active_profile_id ? 'selected' : ''}>${escapeHtml(getProfileDisplayIcon(p))} ${escapeHtml(p.name)}</option>`)
      .join('');

    const profileScoped = state.bookmarks.filter((b) => currentFilter === 'all' || b.profile_id === currentFilter);

    // Render folder filter chips
    const folderBar = $('bm-folder-bar');
    if (folderBar) {
      const folderCounts = new Map();
      for (const b of profileScoped) {
        const f = (b.folder || '').trim() || 'General';
        folderCounts.set(f, (folderCounts.get(f) || 0) + 1);
      }
      const sortedFolders = [...folderCounts.entries()].sort((a, b) => {
        if (a[0] === 'General') return -1;
        if (b[0] === 'General') return 1;
        return a[0].localeCompare(b[0]);
      });
      folderBar.innerHTML = '';
      const mkChip = (label, val, count) => {
        const chip = document.createElement('button');
        chip.className = 'notes-tag-chip' + (currentFolder === val ? ' active' : '');
        chip.textContent = `${label} (${count})`;
        chip.onclick = () => {
          state.bmFolderFilter = val;
          state.bmPage = 1;
          renderBookmarks();
        };
        folderBar.appendChild(chip);
      };
      mkChip('📁 Semua Folder', 'all', profileScoped.length);
      for (const [fname, cnt] of sortedFolders) {
        mkChip(`📁 ${fname}`, fname, cnt);
      }
    }

    if (typeof renderDomainFilterMenu === 'function') {
      renderDomainFilterMenu('bm-domain-menu', profileScoped, (b) => extractDomain(b.url), currentDomain, (dom) => {
        state.bmDomainFilter = dom;
        state.bmPage = 1;
        renderBookmarks();
      });
    }

    if ($('btn-bm-view-grid')) $('btn-bm-view-grid').classList.toggle('active', state.bmView === 'grid');
    if ($('btn-bm-view-list')) $('btn-bm-view-list').classList.toggle('active', state.bmView === 'list');

    let items = profileScoped.filter((b) => {
      const bFolder = (b.folder || '').trim() || 'General';
      if (currentFolder !== 'all' && bFolder !== currentFolder) return false;
      if (currentDomain !== 'all') {
        const d = (extractDomain(b.url) || '').replace(/^www\./i, '').toLowerCase();
        if (d !== currentDomain) return false;
      }
      if (!q) return true;
      return b.title.toLowerCase().includes(q) || b.url.toLowerCase().includes(q) || bFolder.toLowerCase().includes(q);
    });

    if (state.bmSort === 'title') {
      items = [...items].sort((a, b) => (a.title || '').localeCompare(b.title || ''));
    }

    const list = $('bookmarks-list');
    const pager = $('bm-pagination');
    list.className = 'notes-container ' + (state.bmView === 'list' ? 'notes-list' : 'notes-grid');
    if (!items.length) {
      list.innerHTML = '<div class="empty-state">Belum ada bookmark. Klik ikon ☆ di address bar atau klik "+ Tambah Bookmark".</div>';
      if (pager) pager.classList.add('hidden');
      return;
    }

    const perPage = 24;
    const totalPages = Math.max(1, Math.ceil(items.length / perPage));
    state.bmPage = Math.max(1, Math.min(state.bmPage || 1, totalPages));
    const start = (state.bmPage - 1) * perPage;
    const pageItems = items.slice(start, start + perPage);

    if (pager) {
      pager.classList.remove('hidden');
      $('bm-page-info').textContent = `Halaman ${state.bmPage} / ${totalPages} • ${items.length} bookmark`;
      $('bm-prev').disabled = state.bmPage <= 1;
      $('bm-next').disabled = state.bmPage >= totalPages;
    }

    list.innerHTML = '';
    for (const bm of pageItems) {
      const prof = state.profiles.find((p) => p.id === bm.profile_id);
      const favSrc = getBookmarkFavicon(bm);
      const dom = (extractDomain(bm.url) || '').replace(/^www\./i, '').toLowerCase();
      const card = document.createElement('div');
      card.className = 'note-card favbook-card';
      card.draggable = true;
      card.dataset.bmId = bm.id;
      const bmFolder = (bm.folder || '').trim() || 'General';
      const profHtml = prof
        ? `<span class="hist-prof-badge" data-bm-prof="${escapeHtml(prof.id)}" title="Filter profil ${escapeHtml(prof.name)}">${getProfileIconHtml(prof)} ${escapeHtml(prof.name)}</span>`
        : '';
      const folderHtml = `<span class="item-tag hist-dom-badge${currentFolder === bmFolder ? ' active' : ''}" data-bm-folder="${escapeHtml(bmFolder)}" title="Filter folder ${escapeHtml(bmFolder)}">📁 ${escapeHtml(bmFolder)}</span>`;
      const thumbHtml = bm.thumbnail
        ? `<img class="favbook-thumb-img" src="${escapeHtml(bm.thumbnail)}" draggable="false" loading="lazy" />`
        : `<div class="favbook-thumb-placeholder">
            <img src="${escapeHtml(favSrc)}" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />
            <span>${escapeHtml(dom || 'Bookmark')}</span>
          </div>`;
      card.innerHTML = `
        <div class="favbook-thumb-box" title="Klik untuk buka bookmark • Seret untuk urutkan">
          ${thumbHtml}
          <div class="favbook-thumb-overlay">
            <button class="btn-ghost-sm act-edit" title="Edit">✏️</button>
            <button class="btn-danger-sm act-del" title="Hapus">✕</button>
          </div>
        </div>
        <div class="favbook-card-body">
          <div class="favbook-top">
            <div class="favbook-top-left">
              <img class="bm-favicon" src="${escapeHtml(favSrc)}" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />
              ${dom ? `<span class="item-tag hist-dom-badge${currentDomain === dom ? ' active' : ''}" data-bm-dom="${escapeHtml(dom)}" title="Filter domain ${escapeHtml(dom)}">${escapeHtml(dom)}</span>` : ''}
              ${folderHtml}
              ${profHtml}
            </div>
          </div>
          <div class="favbook-title" title="${escapeHtml(bm.title)}">${escapeHtml(bm.title)}</div>
          <div class="favbook-url" title="${escapeHtml(bm.url)}">${escapeHtml(bm.url)}</div>
          <div class="note-card-foot">
            <span class="note-card-meta">${escapeHtml(dom || 'link')}</span>
            <div class="note-card-actions">
              <button class="btn-ghost-sm act-copy-url" style="padding:3px 8px;font-size:11px;">📋 Salin</button>
              <button class="btn-primary-sm act-open" style="padding:3px 10px;font-size:11px;">↗️ Buka</button>
            </div>
          </div>
        </div>
      `;
      card.querySelector('.favbook-thumb-box').onclick = (e) => {
        if (e.target.closest('.favbook-thumb-overlay')) return;
        card.querySelector('.act-open').click();
      };
      card.querySelector('.favbook-title').onclick = () => card.querySelector('.act-open').click();
      card.querySelectorAll('[data-bm-prof]').forEach((el) => {
        el.onclick = () => {
          const pid = el.getAttribute('data-bm-prof');
          state.bmFilter = state.bmFilter === pid ? 'all' : pid;
          state.bmDomainFilter = 'all';
          state.bmPage = 1;
          renderBookmarks();
        };
      });
      card.querySelectorAll('[data-bm-dom]').forEach((el) => {
        el.onclick = () => {
          const d = el.getAttribute('data-bm-dom');
          state.bmDomainFilter = state.bmDomainFilter === d ? 'all' : d;
          state.bmPage = 1;
          renderBookmarks();
        };
      });
      card.querySelectorAll('[data-bm-folder]').forEach((el) => {
        el.onclick = () => {
          const f = el.getAttribute('data-bm-folder');
          state.bmFolderFilter = state.bmFolderFilter === f ? 'all' : f;
          state.bmPage = 1;
          renderBookmarks();
        };
      });
      card.querySelector('.act-copy-url').onclick = () => {
        copyText(bm.url);
        showToast('URL disalin!');
      };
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
        list.querySelectorAll('.favbook-card').forEach((el) => el.classList.remove('drag-before', 'drag-after'));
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

  const NOTE_COLORS = [
    { id: '', label: 'Default', hex: '#475569' },
    { id: '#6366f1', label: 'Indigo', hex: '#6366f1' },
    { id: '#10b981', label: 'Emerald', hex: '#10b981' },
    { id: '#f59e0b', label: 'Amber', hex: '#f59e0b' },
    { id: '#ec4899', label: 'Rose', hex: '#ec4899' },
    { id: '#06b6d4', label: 'Cyan', hex: '#06b6d4' },
    { id: '#8b5cf6', label: 'Violet', hex: '#8b5cf6' },
  ];
  state.noteView = (() => {
    try { return localStorage.getItem('phy_notes_view') || 'grid'; } catch (_) { return 'grid'; }
  })();
  state.noteTagFilter = 'all';
  state.notePinnedOnly = false;
  state.noteSort = 'newest';
  state.selectedNoteColor = '';

  function renderNoteColorPicker() {
    const wrap = $('note-color-picker');
    if (!wrap) return;
    wrap.innerHTML = '';
    for (const c of NOTE_COLORS) {
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.className = 'note-swatch' + (state.selectedNoteColor === c.id ? ' selected' : '');
      btn.style.background = c.hex;
      btn.title = c.label;
      btn.onclick = () => {
        state.selectedNoteColor = c.id;
        renderNoteColorPicker();
      };
      wrap.appendChild(btn);
    }
  }

  function updateNoteFormMeta() {
    const meta = $('note-form-meta');
    if (!meta) return;
    const text = ($('note-form-content').value || '');
    const chars = text.length;
    const words = text.trim() ? text.trim().split(/\s+/).length : 0;
    meta.textContent = `${words} kata • ${chars} karakter`;
  }

  function populateNoteProfileSelect(selectedProfileId) {
    const sel = $('note-form-profile');
    if (!sel) return;
    sel.innerHTML = '';
    const optNone = document.createElement('option');
    optNone.value = '';
    optNone.textContent = '🌐 Semua / Tanpa Profil';
    sel.appendChild(optNone);
    for (const p of (state.profiles || [])) {
      const opt = document.createElement('option');
      opt.value = p.id;
      opt.textContent = `${p.icon || '👤'} ${p.name}`;
      sel.appendChild(opt);
    }
    sel.value = selectedProfileId || '';
  }

  function renderNotes() {
    const allNotes = state.notes || [];
    const currentProfile = state.noteProfileFilter || 'all';
    const pinnedCount = allNotes.filter((n) => n.pinned).length;
    const statsEl = $('notes-stats');
    if (statsEl) {
      statsEl.textContent = `${allNotes.length} catatan${pinnedCount ? ` • ${pinnedCount} pin` : ''}`;
    }

    if (typeof renderProfileFilterMenu === 'function') {
      renderProfileFilterMenu('notes-profile-menu', allNotes, currentProfile, (id) => {
        state.noteProfileFilter = id;
        renderNotes();
      });
    }

    const profileScoped = allNotes.filter((n) => currentProfile === 'all' || n.profile_id === currentProfile);

    // View mode buttons
    const list = $('notes-list');
    list.className = `notes-container notes-${state.noteView || 'grid'}`;
    ['grid', 'list', 'compact'].forEach((v) => {
      const b = $(`btn-notes-view-${v}`);
      if (b) b.classList.toggle('active', state.noteView === v);
    });
    const pinBtn = $('btn-notes-pinned-only');
    if (pinBtn) pinBtn.classList.toggle('active', !!state.notePinnedOnly);

    // Collect tags with counts
    const tagCounts = new Map();
    for (const n of profileScoped) {
      for (const t of (n.tags || [])) {
        const key = t.toLowerCase();
        if (!tagCounts.has(key)) tagCounts.set(key, { label: t, count: 0 });
        tagCounts.get(key).count += 1;
      }
    }
    const tagBar = $('notes-tag-bar');
    if (tagBar) {
      if (tagCounts.size > 0) {
        tagBar.innerHTML = '';
        const allChip = document.createElement('button');
        allChip.className = 'note-filter-chip' + (state.noteTagFilter === 'all' ? ' active' : '');
        allChip.textContent = `Semua (${profileScoped.length})`;
        allChip.onclick = () => { state.noteTagFilter = 'all'; renderNotes(); };
        tagBar.appendChild(allChip);
        for (const [key, info] of tagCounts.entries()) {
          const chip = document.createElement('button');
          chip.className = 'note-filter-chip' + (state.noteTagFilter === key ? ' active' : '');
          chip.textContent = `#${info.label} (${info.count})`;
          chip.onclick = () => {
            state.noteTagFilter = state.noteTagFilter === key ? 'all' : key;
            renderNotes();
          };
          tagBar.appendChild(chip);
        }
      } else {
        tagBar.innerHTML = '';
      }
    }

    const q = ($('notes-search').value || '').toLowerCase().trim();
    let items = profileScoped.filter((n) => {
      if (state.notePinnedOnly && !n.pinned) return false;
      if (state.noteTagFilter !== 'all') {
        const hasTag = (n.tags || []).some((t) => t.toLowerCase() === state.noteTagFilter);
        if (!hasTag) return false;
      }
      if (!q) return true;
      const inTitle = (n.title || '').toLowerCase().includes(q);
      const inBody = (n.content || '').toLowerCase().includes(q);
      const inTags = (n.tags || []).some((t) => ('#' + t.toLowerCase()).includes(q));
      return inTitle || inBody || inTags;
    });

    const sortMode = ($('notes-sort') && $('notes-sort').value) || state.noteSort || 'newest';
    items = [...items].sort((a, b) => {
      if (!!b.pinned !== !!a.pinned) return b.pinned ? 1 : -1;
      if (sortMode === 'oldest') return (a.updated_at || '').localeCompare(b.updated_at || '');
      if (sortMode === 'title') return (a.title || '').localeCompare(b.title || '', 'id', { sensitivity: 'base' });
      return (b.updated_at || '').localeCompare(a.updated_at || '');
    });

    if (!items.length) {
      list.innerHTML = `<div class="empty-state" style="grid-column:1/-1">${
        allNotes.length
          ? 'Tidak ada catatan yang cocok dengan filter / pencarian.'
          : 'Belum ada catatan global. Klik "+ Tambah Catatan" untuk membuat catatan yang terhubung ke semua profil.'
      }</div>`;
      return;
    }

    list.innerHTML = '';
    for (const n of items) {
      const card = document.createElement('div');
      card.className = 'note-card';
      if (n.color) card.style.setProperty('--note-accent', n.color);

      let dateStr = '';
      try {
        dateStr = new Date(n.updated_at).toLocaleString('id-ID', { day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' });
      } catch (_) {}
      const content = n.content || '';
      const words = content.trim() ? content.trim().split(/\s+/).length : 0;
      const prof = (state.profiles || []).find((p) => p.id === n.profile_id);
      const profHtml = prof
        ? `<span class="hist-prof-badge" data-note-prof="${escapeHtml(prof.id)}" title="Filter profil ${escapeHtml(prof.name)}">${getProfileIconHtml(prof)} ${escapeHtml(prof.name)}</span>`
        : '';
      const tagsHtml = (n.tags || [])
        .map((t) => `<span class="note-tag-pill" data-tag="${escapeHtml(t.toLowerCase())}">#${escapeHtml(t)}</span>`)
        .join('');

      card.innerHTML = `
        <div class="note-card-head">
          <div class="note-card-title">
            ${n.pinned ? '<span title="Disematkan">📌</span>' : ''}
            <span>${escapeHtml(n.title || 'Catatan Tanpa Judul')}</span>
          </div>
          <div class="note-card-actions">
            <button class="btn-ghost-sm act-copy" title="Salin Isi Catatan">📋</button>
            <button class="btn-ghost-sm act-pin" title="${n.pinned ? 'Lepas Pin' : 'Pin di Atas'}">${n.pinned ? '📌' : '📍'}</button>
            <button class="btn-ghost-sm act-edit" title="Edit Catatan">✏️</button>
            <button class="btn-danger-sm act-del" title="Hapus Catatan">✕</button>
          </div>
        </div>
        ${(profHtml || tagsHtml) ? `<div class="note-card-tags">${profHtml}${tagsHtml}</div>` : ''}
        <div class="note-card-body clamped" title="Klik untuk perluas / ringkas">${escapeHtml(content)}</div>
        <div class="note-card-foot">
          <span class="note-card-meta">${escapeHtml(dateStr)}${words ? ` • ${words} kata` : ''}</span>
          <span class="note-card-meta">${content.length} kar</span>
        </div>
      `;

      const bodyEl = card.querySelector('.note-card-body');
      bodyEl.onclick = () => bodyEl.classList.toggle('clamped');
      card.querySelectorAll('[data-note-prof]').forEach((el) => {
        el.onclick = (e) => {
          e.stopPropagation();
          const pid = el.getAttribute('data-note-prof');
          state.noteProfileFilter = state.noteProfileFilter === pid ? 'all' : pid;
          renderNotes();
        };
      });
      card.querySelectorAll('.note-tag-pill').forEach((el) => {
        el.onclick = (e) => {
          e.stopPropagation();
          const t = el.dataset.tag;
          state.noteTagFilter = state.noteTagFilter === t ? 'all' : t;
          renderNotes();
        };
      });
      card.querySelector('.act-copy').onclick = () => {
        copyText(content);
        showToast('Catatan disalin ke clipboard');
      };
      card.querySelector('.act-pin').onclick = () => {
        send({ cmd: 'toggle_pin_note', note_id: n.id });
      };
      card.querySelector('.act-edit').onclick = () => {
        state.editingNoteId = n.id;
        state.selectedNoteColor = n.color || '';
        $('note-modal-title').textContent = '✏️ Edit Catatan';
        $('note-form-title').value = n.title || '';
        $('note-form-tags').value = (n.tags || []).join(', ');
        $('note-form-content').value = content;
        populateNoteProfileSelect(n.profile_id || '');
        renderNoteColorPicker();
        updateNoteFormMeta();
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

  state.favBookView = 'grid';
  state.favBookProfileFilter = 'all';
  state.favBookTagFilter = 'all';
  state.favBookArtistFilter = 'all';
  state.favBookDomainFilter = 'all';
  state.favBookPinnedOnly = false;
  state.favBookSort = 'newest';
  state.favBookPage = 1;
  state.favBookPendingFavicon = '';
  state.favBookPendingThumb = '';

  function setFavBookModalThumb(dataUrl) {
    state.favBookPendingThumb = dataUrl || '';
    const img = $('favbook-form-thumb-img');
    const empty = $('favbook-form-thumb-empty');
    if (!img || !empty) return;
    if (state.favBookPendingThumb) {
      img.src = state.favBookPendingThumb;
      img.classList.remove('hidden');
      empty.classList.add('hidden');
    } else {
      img.src = '';
      img.classList.add('hidden');
      empty.classList.remove('hidden');
    }
  }

  function downscaleDataUrl(dataUrl, maxW, maxH, cb) {
    const img = new Image();
    img.onload = () => {
      const ratio = Math.min(maxW / img.width, maxH / img.height, 1);
      const w = Math.max(1, Math.round(img.width * ratio));
      const h = Math.max(1, Math.round(img.height * ratio));
      const canvas = document.createElement('canvas');
      canvas.width = w;
      canvas.height = h;
      const ctx = canvas.getContext('2d');
      ctx.drawImage(img, 0, 0, w, h);
      try {
        cb(canvas.toDataURL('image/jpeg', 0.78));
      } catch (_) {
        cb(dataUrl);
      }
    };
    img.onerror = () => cb(dataUrl);
    img.src = dataUrl;
  }

  function populateFavBookProfileSelect(selectedProfileId) {
    const sel = $('favbook-form-profile');
    if (!sel) return;
    sel.innerHTML = '';
    const optNone = document.createElement('option');
    optNone.value = '';
    optNone.textContent = '🌐 Tanpa Profil';
    sel.appendChild(optNone);
    for (const p of (state.profiles || [])) {
      const opt = document.createElement('option');
      opt.value = p.id;
      opt.textContent = `${p.icon || '👤'} ${p.name}`;
      sel.appendChild(opt);
    }
    sel.value = selectedProfileId || '';
  }

  function openFavoriteBookModal(item, prefill) {
    state.editingFavBookId = item ? item.id : null;
    state.favBookPendingFavicon = item ? (item.favicon || '') : ((prefill && prefill.favicon) || '');
    setFavBookModalThumb(item ? (item.thumbnail || '') : ((prefill && prefill.thumbnail) || ''));
    const targetProfileId = item
      ? (item.profile_id || '')
      : ((prefill && prefill.profile_id) || state.active_profile_id || '');
    populateFavBookProfileSelect(targetProfileId);
    $('favbook-modal-title').textContent = item ? '✏️ Edit Favorite Book' : '📚 Simpan ke Favorite Book';
    $('favbook-form-title').value = item ? (item.title || '') : ((prefill && prefill.title) || '');
    $('favbook-form-url').value = item ? (item.url || '') : ((prefill && prefill.url) || '');
    $('favbook-form-artist').value = item ? (item.artist || '') : '';
    $('favbook-form-tags').value = item ? (item.tags || []).join(', ') : '';
    $('favbook-form-notes').value = item ? (item.notes || '') : '';
    $('favbook-form').classList.remove('hidden');
    if (item || (prefill && prefill.url)) {
      $('favbook-form-artist').focus();
    } else {
      $('favbook-form-title').focus();
    }
  }

  function renderFavoriteBooks() {
    const all = state.favorite_books || [];
    const currentProfile = state.favBookProfileFilter || 'all';
    const currentDomain = state.favBookDomainFilter || 'all';
    const pinnedCount = all.filter((f) => f.pinned).length;
    if ($('favbooks-stats')) {
      $('favbooks-stats').textContent = `${all.length} item${pinnedCount ? ` • ${pinnedCount} pin` : ''}`;
    }

    if (typeof renderProfileFilterMenu === 'function') {
      renderProfileFilterMenu('favbooks-profile-menu', all, currentProfile, (id) => {
        state.favBookProfileFilter = id;
        state.favBookDomainFilter = 'all';
        state.favBookPage = 1;
        renderFavoriteBooks();
      });
    }

    const profileScoped = all.filter((f) => currentProfile === 'all' || f.profile_id === currentProfile);

    if (typeof renderDomainFilterMenu === 'function') {
      renderDomainFilterMenu('favbooks-domain-menu', profileScoped, (f) => extractDomain(f.url), currentDomain, (dom) => {
        state.favBookDomainFilter = dom;
        state.favBookPage = 1;
        renderFavoriteBooks();
      });
    }

    const filterBar = $('favbooks-filter-bar');
    if (filterBar) {
      const tagCounts = new Map();
      const artistCounts = new Map();
      for (const f of profileScoped) {
        for (const t of (f.tags || [])) {
          tagCounts.set(t, (tagCounts.get(t) || 0) + 1);
        }
        if (f.artist && f.artist.trim()) {
          const a = f.artist.trim();
          artistCounts.set(a, (artistCounts.get(a) || 0) + 1);
        }
      }
      filterBar.innerHTML = '';
      if (tagCounts.size > 0 || artistCounts.size > 0) {
        const mkChip = (label, active, onClick) => {
          const chip = document.createElement('button');
          chip.className = 'notes-tag-chip' + (active ? ' active' : '');
          chip.textContent = label;
          chip.onclick = onClick;
          filterBar.appendChild(chip);
        };
        mkChip(`Semua (${profileScoped.length})`, state.favBookTagFilter === 'all' && state.favBookArtistFilter === 'all' && currentDomain === 'all', () => {
          state.favBookTagFilter = 'all';
          state.favBookArtistFilter = 'all';
          state.favBookDomainFilter = 'all';
          state.favBookPage = 1;
          renderFavoriteBooks();
        });
        for (const [artist, cnt] of artistCounts.entries()) {
          mkChip(`🎨 ${artist} (${cnt})`, state.favBookArtistFilter === artist, () => {
            state.favBookArtistFilter = state.favBookArtistFilter === artist ? 'all' : artist;
            state.favBookPage = 1;
            renderFavoriteBooks();
          });
        }
        for (const [tag, cnt] of tagCounts.entries()) {
          mkChip(`#${tag} (${cnt})`, state.favBookTagFilter === tag, () => {
            state.favBookTagFilter = state.favBookTagFilter === tag ? 'all' : tag;
            state.favBookPage = 1;
            renderFavoriteBooks();
          });
        }
      }
    }

    if ($('btn-favbooks-pinned-only')) $('btn-favbooks-pinned-only').classList.toggle('active', !!state.favBookPinnedOnly);
    if ($('btn-favbooks-view-grid')) $('btn-favbooks-view-grid').classList.toggle('active', state.favBookView === 'grid');
    if ($('btn-favbooks-view-list')) $('btn-favbooks-view-list').classList.toggle('active', state.favBookView === 'list');

    const q = (($('favbooks-search') && $('favbooks-search').value) || '').trim().toLowerCase();
    const list = $('favbooks-list');
    const pager = $('favbooks-pagination');
    if (!list) return;
    list.className = 'notes-container ' + (state.favBookView === 'list' ? 'notes-list' : 'notes-grid');

    let filtered = profileScoped.filter((f) => {
      if (state.favBookPinnedOnly && !f.pinned) return false;
      if (state.favBookArtistFilter !== 'all' && (f.artist || '').trim() !== state.favBookArtistFilter) return false;
      if (state.favBookTagFilter !== 'all' && !(f.tags || []).includes(state.favBookTagFilter)) return false;
      if (currentDomain !== 'all') {
        const d = (extractDomain(f.url) || '').replace(/^www\./i, '').toLowerCase();
        if (d !== currentDomain) return false;
      }
      if (!q) return true;
      return (f.title || '').toLowerCase().includes(q)
        || (f.url || '').toLowerCase().includes(q)
        || (f.artist || '').toLowerCase().includes(q)
        || (f.notes || '').toLowerCase().includes(q)
        || (f.tags || []).some((t) => t.toLowerCase().includes(q));
    });

    filtered.sort((a, b) => {
      if (a.pinned !== b.pinned) return a.pinned ? -1 : 1;
      if (state.favBookSort === 'oldest') return (a.updated_at || '').localeCompare(b.updated_at || '');
      if (state.favBookSort === 'title') return (a.title || '').localeCompare(b.title || '');
      if (state.favBookSort === 'artist') return (a.artist || '').localeCompare(b.artist || '');
      return (b.updated_at || '').localeCompare(a.updated_at || '');
    });

    if (!filtered.length) {
      list.innerHTML = `<div class="empty-state">${all.length ? 'Tidak ada item Favorite Book yang cocok dengan filter/pencarian.' : 'Belum ada konten di Favorite Book.<br/>Klik <strong>"+ Simpan Konten"</strong> atau klik kanan di halaman web lalu pilih <strong>"Simpan ke Favorite Book"</strong>.'}</div>`;
      if (pager) pager.classList.add('hidden');
      return;
    }

    const perPage = 24;
    const totalPages = Math.max(1, Math.ceil(filtered.length / perPage));
    state.favBookPage = Math.max(1, Math.min(state.favBookPage || 1, totalPages));
    const start = (state.favBookPage - 1) * perPage;
    const items = filtered.slice(start, start + perPage);

    if (pager) {
      pager.classList.remove('hidden');
      $('favbooks-page-info').textContent = `Halaman ${state.favBookPage} / ${totalPages} • ${filtered.length} item`;
      $('favbooks-prev').disabled = state.favBookPage <= 1;
      $('favbooks-next').disabled = state.favBookPage >= totalPages;
    }

    list.innerHTML = '';
    for (const f of items) {
      const card = document.createElement('div');
      card.className = 'note-card favbook-card' + (f.pinned ? ' pinned' : '');
      const favSrc = f.favicon || getBookmarkFavicon({ url: f.url });
      const dom = (extractDomain(f.url) || '').replace(/^www\./i, '').toLowerCase();
      const domHtml = dom ? `<span class="item-tag hist-dom-badge${currentDomain === dom ? ' active' : ''}" data-fb-dom="${escapeHtml(dom)}" title="Filter domain ${escapeHtml(dom)}">🌐 ${escapeHtml(dom)}</span>` : '';
      const tagsHtml = (f.tags || []).map((t) => `<span class="note-tag-pill" data-fb-tag="${escapeHtml(t)}">#${escapeHtml(t)}</span>`).join('');
      const artistHtml = f.artist ? `<span class="favbook-artist-pill" data-fb-artist="${escapeHtml(f.artist)}">🎨 ${escapeHtml(f.artist)}</span>` : '';
      let timeStr = '';
      try {
        timeStr = new Date(f.updated_at).toLocaleString('id-ID', { day: '2-digit', month: 'short', hour: '2-digit', minute: '2-digit' });
      } catch (_) {}

      const prof = (state.profiles || []).find((p) => p.id === f.profile_id);
      const profHtml = prof
        ? `<span class="hist-prof-badge" data-fb-prof="${escapeHtml(prof.id)}" title="Filter profil ${escapeHtml(prof.name)}">${getProfileIconHtml(prof)} ${escapeHtml(prof.name)}</span>`
        : '';

      const thumbHtml = f.thumbnail
        ? `<img class="favbook-thumb-img" src="${escapeHtml(f.thumbnail)}" draggable="false" loading="lazy" />`
        : `<div class="favbook-thumb-placeholder"><img src="${escapeHtml(favSrc)}" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" /><span>${escapeHtml(dom || 'Website')}</span></div>`;

      card.innerHTML = `
        <div class="favbook-thumb-box" title="Klik untuk buka konten">
          ${thumbHtml}
          <div class="favbook-thumb-overlay">
            <button class="btn-ghost-sm act-pin" title="${f.pinned ? 'Lepas Pin' : 'Sematkan'}">${f.pinned ? '📌' : '📍'}</button>
            <button class="btn-ghost-sm act-edit" title="Edit">✏️</button>
            <button class="btn-danger-sm act-del" title="Hapus">✕</button>
          </div>
        </div>
        <div class="favbook-card-body">
          <div class="favbook-top">
            <div class="favbook-top-left">
              <img class="bm-favicon" src="${escapeHtml(favSrc)}" draggable="false" onerror="this.onerror=null;this.src='${APP_ICON_URI}'" />
              ${dom ? `<span class="item-tag hist-dom-badge${currentDomain === dom ? ' active' : ''}" data-fb-dom="${escapeHtml(dom)}" title="Filter domain ${escapeHtml(dom)}">${escapeHtml(dom)}</span>` : ''}
              ${profHtml}
            </div>
          </div>
          <div class="favbook-title" title="${escapeHtml(f.title || f.url)}">${escapeHtml(f.title || f.url)}</div>
          ${(artistHtml || tagsHtml) ? `<div class="note-card-tags">${artistHtml}${tagsHtml}</div>` : ''}
          ${f.notes ? `<div class="favbook-notes">${escapeHtml(f.notes)}</div>` : ''}
          <div class="favbook-url" title="${escapeHtml(f.url)}">${escapeHtml(f.url)}</div>
          <div class="note-card-foot">
            <span class="note-card-meta">${timeStr || escapeHtml(dom || 'link')}</span>
            <div class="note-card-actions">
              <button class="btn-ghost-sm act-copy-url" style="padding:3px 8px;font-size:11px;">📋 Salin</button>
              <button class="btn-primary-sm act-open" style="padding:3px 10px;font-size:11px;" title="Buka di Tab Baru">↗️ Buka</button>
            </div>
          </div>
        </div>
      `;
      card.querySelector('.favbook-thumb-box').onclick = (e) => {
        if (e.target.closest('.favbook-thumb-overlay')) return;
        card.querySelector('.act-open').click();
      };
      card.querySelector('.favbook-title').onclick = () => card.querySelector('.act-open').click();

      card.querySelectorAll('[data-fb-prof]').forEach((el) => {
        el.onclick = () => {
          const pid = el.getAttribute('data-fb-prof');
          state.favBookProfileFilter = state.favBookProfileFilter === pid ? 'all' : pid;
          state.favBookDomainFilter = 'all';
          state.favBookPage = 1;
          renderFavoriteBooks();
        };
      });
      card.querySelectorAll('[data-fb-dom]').forEach((el) => {
        el.onclick = () => {
          const d = el.getAttribute('data-fb-dom');
          state.favBookDomainFilter = state.favBookDomainFilter === d ? 'all' : d;
          state.favBookPage = 1;
          renderFavoriteBooks();
        };
      });
      card.querySelectorAll('[data-fb-tag]').forEach((el) => {
        el.onclick = () => {
          const t = el.getAttribute('data-fb-tag');
          state.favBookTagFilter = state.favBookTagFilter === t ? 'all' : t;
          state.favBookPage = 1;
          renderFavoriteBooks();
        };
      });
      card.querySelectorAll('[data-fb-artist]').forEach((el) => {
        el.onclick = () => {
          const a = el.getAttribute('data-fb-artist');
          state.favBookArtistFilter = state.favBookArtistFilter === a ? 'all' : a;
          state.favBookPage = 1;
          renderFavoriteBooks();
        };
      });
      card.querySelector('.act-open').onclick = () => {
        closeOverlay();
        send({ cmd: 'new_tab', url: f.url, profile_id: f.profile_id || undefined, isolated: false });
      };
      card.querySelector('.act-copy-url').onclick = () => {
        copyText(f.url);
        showToast('URL disalin!');
      };
      card.querySelector('.act-pin').onclick = () => {
        send({ cmd: 'toggle_pin_favorite_book', fav_id: f.id });
      };
      card.querySelector('.act-edit').onclick = () => openFavoriteBookModal(f);
      card.querySelector('.act-del').onclick = () => {
        send({ cmd: 'delete_favorite_book', fav_id: f.id });
        showToast('Dihapus dari Favorite Book');
      };
      list.appendChild(card);
    }
  }

  function renderHistory() {
    const q = ($('hist-search').value || '').toLowerCase();
    const currentFilter = state.histFilter || 'all';
    const currentDomain = state.histDomainFilter || 'all';
    renderProfileFilterMenu('hist-profile-menu', state.history, currentFilter, (id) => {
      state.histFilter = id;
      state.histDomainFilter = 'all';
      state.histPage = 1;
      renderHistory();
    });

    const profileScoped = state.history.filter((h) => currentFilter === 'all' || h.profile_id === currentFilter);

    // Build right-side clickable domain filter badges
    const domMenu = $('hist-domain-menu');
    if (domMenu) {
      const domCounts = new Map();
      for (const h of profileScoped) {
        const d = (extractDomain(h.url) || '').replace(/^www\./i, '').toLowerCase();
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
        btn.onclick = () => {
          state.histDomainFilter = (domKey !== 'all' && state.histDomainFilter === domKey) ? 'all' : domKey;
          state.histPage = 1;
          renderHistory();
        };
        domMenu.appendChild(btn);
      };
      mkDomBtn('all', 'Semua Domain', profileScoped.length);
      for (const [dom, cnt] of sortedDomains) {
        mkDomBtn(dom, dom, cnt);
      }
    }

    const filtered = profileScoped.filter((h) => {
      if (currentDomain !== 'all') {
        const d = (extractDomain(h.url) || '').replace(/^www\./i, '').toLowerCase();
        if (d !== currentDomain) return false;
      }
      if (!q) return true;
      return h.title.toLowerCase().includes(q) || h.url.toLowerCase().includes(q);
    });
    const list = $('history-list');
    const pager = $('hist-pagination');
    if (!filtered.length) {
      list.innerHTML = '<div class="empty-state">Riwayat browsing masih kosong.</div>';
      if (pager) pager.classList.add('hidden');
      return;
    }

    const perPage = 25;
    const totalPages = Math.max(1, Math.ceil(filtered.length / perPage));
    state.histPage = Math.max(1, Math.min(state.histPage || 1, totalPages));
    const start = (state.histPage - 1) * perPage;
    const items = filtered.slice(start, start + perPage);

    if (pager) {
      pager.classList.remove('hidden');
      $('hist-page-info').textContent = `Halaman ${state.histPage} / ${totalPages} • ${filtered.length} riwayat`;
      $('hist-prev').disabled = state.histPage <= 1;
      $('hist-next').disabled = state.histPage >= totalPages;
    }

    list.innerHTML = '';
    for (const h of items) {
      const prof = state.profiles.find((p) => p.id === h.profile_id);
      const dom = (extractDomain(h.url) || '').replace(/^www\./i, '').toLowerCase();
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
            ${prof ? `<span class="item-tag">${getProfileIconHtml(prof)} ${escapeHtml(prof.name)}</span>` : ''}
            ${dom ? `<span class="item-tag hist-dom-badge${currentDomain === dom ? ' active' : ''}" title="Filter domain ${escapeHtml(dom)}">${escapeHtml(dom)}</span>` : ''}
          </div>
          <div class="item-sub">${escapeHtml(h.url)}${timeStr ? ` • ${timeStr}` : ''}${h.visit_count > 1 ? ` (${h.visit_count}x)` : ''}</div>
        </div>
        <div class="item-actions">
          <button class="btn-ghost-sm act-open">Buka</button>
          <button class="btn-danger-sm act-del">✕</button>
        </div>
      `;
      const domBadge = card.querySelector('.hist-dom-badge');
      if (domBadge) {
        domBadge.onclick = () => {
          state.histDomainFilter = state.histDomainFilter === dom ? 'all' : dom;
          state.histPage = 1;
          renderHistory();
        };
      }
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
    const floatOp = Math.max(40, Math.min(100, Number(state.settings.floating_opacity ?? 92)));
    if ($('set-floating-opacity')) $('set-floating-opacity').value = String(floatOp);
    if ($('set-floating-opacity-val')) $('set-floating-opacity-val').textContent = `${floatOp}%`;
    $('set-bookmarks-bar').checked = state.settings.show_bookmarks_bar !== false;
    if ($('set-floating-video-grab')) $('set-floating-video-grab').checked = state.settings.floating_video_grab !== false;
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
      floating_opacity: Math.max(40, Math.min(100, parseInt(($('set-floating-opacity') && $('set-floating-opacity').value) || '92', 10))),
      show_bookmarks_bar: $('set-bookmarks-bar').checked,
      floating_video_grab: $('set-floating-video-grab') ? $('set-floating-video-grab').checked : true,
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

    for (const wp of (state.web_panels || [])) {
      actions.push({
        icon: '🧩',
        title: `Web Panel: ${wp.title || wp.url}`,
        sub: extractDomain(wp.url) || 'Global Panel',
        searchExtra: wp.url || '',
        run: () => { closeOverlay(); send({ cmd: 'open_web_panel', panel_id: wp.id }); },
      });
    }
    for (const bm of (state.bookmarks || [])) {
      actions.push({
        icon: '⭐',
        title: bm.title || bm.url,
        sub: `Bookmark • ${extractDomain(bm.url) || ''}`,
        searchExtra: bm.url || '',
        run: () => { closeOverlay(); send({ cmd: 'new_tab', profile_id: bm.profile_id, url: bm.url, isolated: false }); },
      });
    }
    for (const fb of (state.favorite_books || [])) {
      const tagsTxt = (fb.tags || []).map((t) => '#' + t).join(' ');
      actions.push({
        icon: '📚',
        title: fb.title || fb.url,
        sub: `Favorite${fb.artist ? ` • ${fb.artist}` : ''} • ${extractDomain(fb.url) || ''}`,
        searchExtra: `${fb.url || ''} ${fb.artist || ''} ${tagsTxt}`,
        run: () => { closeOverlay(); send({ cmd: 'new_tab', profile_id: fb.profile_id || undefined, url: fb.url, isolated: false }); },
      });
    }

    const filtered = actions.filter((a) => !q || a.title.toLowerCase().includes(q) || a.sub.toLowerCase().includes(q) || (a.searchExtra || '').toLowerCase().includes(q)).slice(0, 16);
    res.innerHTML = '';
    for (const item of filtered) {
      const div = document.createElement('div');
      div.className = 'cmd-item';
      div.innerHTML = `<span>${item.icon}</span><span>${escapeHtml(item.title)}</span><span class="cmd-item-sub">${escapeHtml(item.sub)}</span>`;
      div.onclick = item.run;
      res.appendChild(div);
    }
  }