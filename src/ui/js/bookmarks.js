
  function normalizeBmFolderPath(raw) {
    const parts = String(raw || '')
      .split(/[\\/]/)
      .map((s) => s.trim())
      .filter(Boolean);
    if (!parts.length) return '';
    if (parts.length === 1 && parts[0].toLowerCase() === 'general') return '';
    return parts.join('/');
  }
  window.__PHY_NORM_BM_FOLDER__ = normalizeBmFolderPath;

  function buildBmFolderTree(bms) {
    const root = { name: '', path: '', children: new Map(), bookmarks: [], totalCount: 0 };
    for (const bm of bms) {
      const fpath = normalizeBmFolderPath(bm.folder);
      if (!fpath) {
        root.bookmarks.push(bm);
        root.totalCount++;
        continue;
      }
      const segs = fpath.split('/');
      let cur = root;
      cur.totalCount++;
      let acc = '';
      for (const seg of segs) {
        acc = acc ? `${acc}/${seg}` : seg;
        if (!cur.children.has(seg)) {
          cur.children.set(seg, { name: seg, path: acc, children: new Map(), bookmarks: [], totalCount: 0 });
        }
        cur = cur.children.get(seg);
        cur.totalCount++;
      }
      cur.bookmarks.push(bm);
    }
    return root;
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

    const tree = buildBmFolderTree(bms);
    const rootBookmarks = tree.bookmarks;

    for (const [fname, node] of tree.children.entries()) {
      const fBtn = document.createElement('button');
      fBtn.className = 'bm-chip bm-folder-chip';
      fBtn.title = `Folder "${fname}" (${node.totalCount} bookmark)`;
      fBtn.innerHTML = `<span>📁</span><span class="bm-chip-title">${escapeHtml(fname)}</span><span style="opacity:.65;font-size:10px;">▾</span>`;
      fBtn.onclick = (e) => {
        e.stopPropagation();
        openBmFolderPopover(fBtn, node.path, node, tree);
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

  function findBmTreeNode(rootTree, folderPath) {
    if (!folderPath) return rootTree;
    let cur = rootTree;
    for (const seg of folderPath.split('/')) {
      cur = cur && cur.children ? cur.children.get(seg) : null;
      if (!cur) return null;
    }
    return cur;
  }

  function renderBmFolderPopoverContent(pop, anchorBtn, folderPath, rootTree) {
    const node = findBmTreeNode(rootTree, folderPath);
    if (!node) {
      closeBmFolderPopover();
      return;
    }
    pop.dataset.folder = folderPath;
    pop.innerHTML = '';

    const head = document.createElement('div');
    head.className = 'bm-folder-popover-head';
    const segs = folderPath.split('/').filter(Boolean);
    if (segs.length > 1) {
      const backBtn = document.createElement('button');
      backBtn.className = 'bm-folder-back';
      backBtn.textContent = '‹';
      backBtn.title = 'Kembali ke folder induk';
      backBtn.onclick = (e) => {
        e.stopPropagation();
        const parentPath = segs.slice(0, -1).join('/');
        renderBmFolderPopoverContent(pop, anchorBtn, parentPath, rootTree);
      };
      head.appendChild(backBtn);
    }
    const titleSpan = document.createElement('span');
    titleSpan.style.cssText = 'flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;';
    titleSpan.textContent = `📁 ${segs.join(' / ')}`;
    const countSpan = document.createElement('span');
    countSpan.textContent = String(node.totalCount);
    head.appendChild(titleSpan);
    head.appendChild(countSpan);
    pop.appendChild(head);

    for (const [subName, subNode] of node.children.entries()) {
      const subRow = document.createElement('button');
      subRow.className = 'ctx-item';
      subRow.innerHTML = `<span>📁</span><span class="bm-chip-title" style="flex:1">${escapeHtml(subName)}</span><span class="bm-sub-count">${subNode.totalCount} ›</span>`;
      subRow.onclick = (e) => {
        e.stopPropagation();
        renderBmFolderPopoverContent(pop, anchorBtn, subNode.path, rootTree);
      };
      pop.appendChild(subRow);
    }

    for (const bm of node.bookmarks) {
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
    scheduleViewportLayoutSync();
  }

  function openBmFolderPopover(anchorBtn, folderPath, _node, rootTree) {
    const pop = $('bm-folder-popover');
    if (!pop) return;
    const isSame = !pop.classList.contains('hidden') && pop.dataset.rootFolder === folderPath;
    closeBmFolderPopover();
    if (isSame) return;

    pop.dataset.rootFolder = folderPath;
    anchorBtn.classList.add('active');
    const r = anchorBtn.getBoundingClientRect();
    pop.classList.remove('hidden');
    pop.style.left = Math.max(8, Math.min(Math.round(r.left), window.innerWidth - 250)) + 'px';
    pop.style.top = Math.round(r.bottom + 4) + 'px';
    renderBmFolderPopoverContent(pop, anchorBtn, folderPath, rootTree);
  }

  function populateBookmarkFolderDatalist() {
    const dl = $('bm-folder-suggestions');
    if (!dl) return;
    const folders = new Set(['General']);
    for (const b of state.bookmarks) {
      const f = normalizeBmFolderPath(b.folder);
      if (f) {
        const segs = f.split('/');
        let acc = '';
        for (const s of segs) {
          acc = acc ? `${acc}/${s}` : s;
          folders.add(acc);
        }
      }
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
    const activeProfId = state.active_profile_id || '';
    const currentDomain = state.bmDomainFilter || 'all';
    const currentFolder = state.bmFolderFilter || 'all';
    const visibleProfiles = state.profiles.filter((p) => !p.is_ephemeral);
    populateBookmarkFolderDatalist();

    const formProf = $('bm-form-profile');
    formProf.innerHTML = visibleProfiles
      .map((p) => `<option value="${escapeHtml(p.id)}" ${p.id === state.active_profile_id ? 'selected' : ''}>${escapeHtml(getProfileDisplayIcon(p))} ${escapeHtml(p.name)}</option>`)
      .join('');

    const profileScoped = state.bookmarks.filter((b) => !activeProfId || !b.profile_id || b.profile_id === activeProfId);

    // Render folder filter chips (including nested parent paths)
    const folderBar = $('bm-folder-bar');
    if (folderBar) {
      const folderCounts = new Map();
      for (const b of profileScoped) {
        const f = normalizeBmFolderPath(b.folder) || 'General';
        if (f === 'General') {
          folderCounts.set('General', (folderCounts.get('General') || 0) + 1);
        } else {
          const segs = f.split('/');
          let acc = '';
          for (const s of segs) {
            acc = acc ? `${acc}/${s}` : s;
            folderCounts.set(acc, (folderCounts.get(acc) || 0) + 1);
          }
        }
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
        mkChip(`📁 ${fname.replace(/\//g, ' / ')}`, fname, cnt);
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
      const bFolder = normalizeBmFolderPath(b.folder) || 'General';
      if (
        currentFolder !== 'all'
        && bFolder !== currentFolder
        && !bFolder.startsWith(currentFolder + '/')
      ) {
        return false;
      }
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
      const bmFolder = normalizeBmFolderPath(bm.folder) || 'General';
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

