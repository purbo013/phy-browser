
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

  function getEmptyBmFoldersKey(profileId) {
    return `phy_empty_bm_folders_${profileId || state.active_profile_id || 'default'}`;
  }
  function loadEmptyBmFolders(profileId) {
    try {
      const raw = localStorage.getItem(getEmptyBmFoldersKey(profileId));
      const arr = raw ? JSON.parse(raw) : [];
      return Array.isArray(arr) ? arr.map(normalizeBmFolderPath).filter(Boolean) : [];
    } catch (_) {
      return [];
    }
  }
  function saveEmptyBmFolders(folders, profileId) {
    try {
      const clean = [...new Set((folders || []).map(normalizeBmFolderPath).filter(Boolean))];
      localStorage.setItem(getEmptyBmFoldersKey(profileId), JSON.stringify(clean));
    } catch (_) {}
  }
  window.__PHY_ADD_EMPTY_BM_FOLDER__ = (folderPath, profileId) => {
    const norm = normalizeBmFolderPath(folderPath);
    if (!norm) return;
    const list = loadEmptyBmFolders(profileId);
    if (!list.includes(norm)) {
      list.push(norm);
      saveEmptyBmFolders(list, profileId);
    }
  };
  window.__PHY_RENAME_EMPTY_BM_FOLDER__ = (oldPath, newPath, profileId) => {
    const oldN = normalizeBmFolderPath(oldPath);
    const newN = normalizeBmFolderPath(newPath);
    if (!oldN) return;
    const list = loadEmptyBmFolders(profileId)
      .map((f) => {
        if (f === oldN) return newN;
        if (f.startsWith(oldN + '/')) return newN ? `${newN}/${f.slice(oldN.length + 1)}` : f.slice(oldN.length + 1);
        return f;
      })
      .filter(Boolean);
    saveEmptyBmFolders(list, profileId);
  };
  window.__PHY_REMOVE_EMPTY_BM_FOLDER__ = (folderPath, profileId) => {
    const norm = normalizeBmFolderPath(folderPath);
    if (!norm) return;
    const list = loadEmptyBmFolders(profileId).filter((f) => f !== norm && !f.startsWith(norm + '/'));
    saveEmptyBmFolders(list, profileId);
  };

  function buildBmFolderTree(bms, profileId) {
    const root = { name: '', path: '', children: new Map(), bookmarks: [], totalCount: 0 };
    const ensurePath = (fpath, incCount) => {
      const segs = fpath.split('/');
      let cur = root;
      if (incCount) cur.totalCount++;
      let acc = '';
      for (const seg of segs) {
        acc = acc ? `${acc}/${seg}` : seg;
        if (!cur.children.has(seg)) {
          cur.children.set(seg, { name: seg, path: acc, children: new Map(), bookmarks: [], totalCount: 0 });
        }
        cur = cur.children.get(seg);
        if (incCount) cur.totalCount++;
      }
      return cur;
    };
    for (const emptyPath of loadEmptyBmFolders(profileId)) {
      ensurePath(emptyPath, false);
    }
    for (const bm of bms) {
      const fpath = normalizeBmFolderPath(bm.folder);
      if (!fpath) {
        root.bookmarks.push(bm);
        root.totalCount++;
        continue;
      }
      const cur = ensurePath(fpath, true);
      cur.bookmarks.push(bm);
    }
    return root;
  }

  function renderBookmarksBar(prof) {
    const list = $('bm-bar-list');
    list.innerHTML = '';
    const profileId = prof ? prof.id : state.active_profile_id;
    const bms = state.bookmarks.filter((b) => b.profile_id === profileId);

    const barEl = $('bookmarks-bar');
    if (barEl) {
      barEl.oncontextmenu = (e) => {
        if (e.target.closest('.bm-chip')) return;
        e.preventDefault();
        e.stopPropagation();
        openBmBarContextMenu(e.clientX, e.clientY, { type: 'bar', profileId });
      };
    }

    const tree = buildBmFolderTree(bms, profileId);
    const rootBookmarks = tree.bookmarks;

    if (!bms.length && !tree.children.size) {
      const empty = document.createElement('span');
      empty.className = 'bm-bar-empty';
      empty.textContent = 'Klik ☆ atau seret 🔒 dari address bar ke sini untuk tambah bookmark';
      list.appendChild(empty);
      return;
    }

    for (const [fname, node] of tree.children.entries()) {
      const fBtn = document.createElement('button');
      fBtn.className = 'bm-chip bm-folder-chip';
      fBtn.title = `Folder "${fname}" (${node.totalCount} bookmark) • Klik kanan untuk opsi folder`;
      fBtn.innerHTML = `<span>📁</span><span class="bm-chip-title">${escapeHtml(fname)}</span><span style="opacity:.65;font-size:10px;">▾</span>`;
      fBtn.onclick = (e) => {
        e.stopPropagation();
        openBmFolderPopover(fBtn, node.path, node, tree);
      };
      fBtn.oncontextmenu = (e) => {
        e.preventDefault();
        e.stopPropagation();
        openBmBarContextMenu(e.clientX, e.clientY, { type: 'folder', folderPath: node.path, node, profileId });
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
        openBmBarContextMenu(e.clientX, e.clientY, { type: 'bookmark', bm, profileId });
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

  function collectNodeBookmarks(node) {
    if (!node) return [];
    let out = [...(node.bookmarks || [])];
    if (node.children) {
      for (const child of node.children.values()) {
        out = out.concat(collectNodeBookmarks(child));
      }
    }
    return out;
  }

  function openBmFolderModal(mode, initialPath, profileId) {
    state.bmFolderModal = { mode, oldPath: initialPath || '', profileId: profileId || state.active_profile_id };
    const titleEl = $('bmf-modal-title');
    const labelEl = $('bmf-label');
    const inp = $('bmf-name-input');
    if (mode === 'rename') {
      titleEl.textContent = '✏️ Ubah Nama / Jalur Folder';
      labelEl.textContent = 'Nama / Jalur Folder Baru (gunakan / untuk bertingkat)';
      inp.value = initialPath || '';
    } else if (mode === 'subfolder') {
      titleEl.textContent = '📁+ Buat Subfolder Baru';
      labelEl.textContent = `Subfolder di dalam "${initialPath}"`;
      inp.value = initialPath ? `${initialPath}/` : '';
    } else {
      titleEl.textContent = '📁+ Folder Bookmark Baru';
      labelEl.textContent = 'Nama / Jalur Folder (gunakan / untuk bertingkat)';
      inp.value = '';
    }
    openOverlay('bm-folder-modal');
    setTimeout(() => {
      inp.focus();
      if (mode === 'subfolder') inp.setSelectionRange(inp.value.length, inp.value.length);
      else inp.select();
    }, 25);
  }
  window.__PHY_OPEN_BM_FOLDER_MODAL__ = openBmFolderModal;

  function openBmBarContextMenu(x, y, ctx) {
    const menu = $('bm-ctx-menu');
    if (!menu) return;
    closeBmFolderPopover();
    menu.innerHTML = '';

    const addBtn = (label, onClick, danger) => {
      const b = document.createElement('button');
      b.className = 'ctx-item' + (danger ? ' danger' : '');
      b.textContent = label;
      b.onclick = (e) => {
        e.stopPropagation();
        hideBmContextMenu();
        onClick();
      };
      menu.appendChild(b);
    };
    const addSep = () => {
      const s = document.createElement('div');
      s.className = 'ctx-sep';
      menu.appendChild(s);
    };

    const addCurrentPageTo = (folderPath) => {
      const tab = getActiveTab();
      if (!tab || !tab.url || tab.url.startsWith('phy://')) {
        showToast('Buka halaman web terlebih dahulu untuk di-bookmark');
        return;
      }
      send({
        cmd: 'toggle_bookmark',
        title: tab.title || tab.url,
        url: tab.url,
        profile_id: ctx.profileId || tab.profile_id || state.active_profile_id,
        folder: folderPath || 'General',
        favicon: tab.favicon || '',
      });
      showToast(folderPath ? `Disimpan ke folder "${folderPath}"` : 'Bookmark disimpan');
    };

    if (ctx.type === 'bookmark' && ctx.bm) {
      const bm = ctx.bm;
      state.ctxBookmark = bm;
      addBtn('↗️ Buka di Tab Baru', () => {
        closeOverlay();
        send({ cmd: 'new_tab', profile_id: bm.profile_id, url: bm.url, isolated: false });
      });
      addBtn('🔗 Salin URL', () => {
        if (navigator.clipboard) navigator.clipboard.writeText(bm.url).catch(() => {});
        showToast('URL disalin');
      });
      addBtn('✏️ Edit Bookmark', () => openEditBookmarkModal(bm));
      addBtn('📁 Pindah ke Folder...', () => {
        openEditBookmarkModal(bm);
        setTimeout(() => { if ($('bmm-folder')) { $('bmm-folder').focus(); $('bmm-folder').select(); } }, 40);
      });
      addSep();
      addBtn('⭐ Tambah Halaman Ini', () => addCurrentPageTo(normalizeBmFolderPath(bm.folder) || 'General'));
      addBtn('📁+ Folder Baru...', () => openBmFolderModal('new', '', ctx.profileId));
      addBtn('📑 Kelola Semua Bookmark', () => openOverlay('bookmarks'));
      addSep();
      addBtn('🗑️ Hapus Bookmark', () => {
        send({ cmd: 'delete_bookmark', bookmark_id: bm.id });
        showToast('Bookmark dihapus');
      }, true);
    } else if (ctx.type === 'folder') {
      const fpath = ctx.folderPath;
      const allBms = collectNodeBookmarks(ctx.node);
      addBtn(`📂 Buka Semua di Tab Baru (${allBms.length})`, () => {
        if (!allBms.length) { showToast('Folder ini masih kosong'); return; }
        closeOverlay();
        allBms.forEach((b) => send({ cmd: 'new_tab', profile_id: b.profile_id, url: b.url, isolated: false }));
      });
      addBtn('⭐ Tambah Halaman Ini ke Folder', () => addCurrentPageTo(fpath));
      addBtn('📁+ Subfolder Baru...', () => openBmFolderModal('subfolder', fpath, ctx.profileId));
      addBtn('✏️ Ubah Nama / Jalur Folder...', () => openBmFolderModal('rename', fpath, ctx.profileId));
      addSep();
      addBtn('📑 Kelola Semua Bookmark', () => {
        state.bmFolderFilter = fpath;
        openOverlay('bookmarks');
      });
      addBtn('📤 Keluarkan Isi ke Root', () => {
        allBms.forEach((b) => send({ cmd: 'update_bookmark', bookmark_id: b.id, title: b.title, url: b.url, folder: 'General' }));
        window.__PHY_REMOVE_EMPTY_BM_FOLDER__(fpath, ctx.profileId);
        renderBookmarksBar(getActiveProfile());
        showToast(`Isi folder "${fpath}" dipindahkan ke root`);
      });
      addBtn('🗑️ Hapus Folder & Isinya', () => {
        allBms.forEach((b) => send({ cmd: 'delete_bookmark', bookmark_id: b.id }));
        window.__PHY_REMOVE_EMPTY_BM_FOLDER__(fpath, ctx.profileId);
        renderBookmarksBar(getActiveProfile());
        showToast(`Folder "${fpath}" dihapus`);
      }, true);
    } else {
      addBtn('⭐ Tambah Halaman Ini ke Bookmark', () => addCurrentPageTo('General'));
      addBtn('➕ Tambah Bookmark Baru...', () => {
        openOverlay('bookmarks');
        if ($('add-bm-form')) $('add-bm-form').classList.remove('hidden');
        setTimeout(() => { if ($('bm-form-title')) $('bm-form-title').focus(); }, 40);
      });
      addBtn('📁+ Folder Baru...', () => openBmFolderModal('new', '', ctx.profileId));
      addSep();
      addBtn('📑 Kelola Semua Bookmark', () => openOverlay('bookmarks'));
      addBtn('👁️ Sembunyikan Bookmark Bar', () => toggleBookmarksBar());
    }

    menu.classList.remove('hidden');
    const mw = 230;
    const mh = Math.min(340, menu.scrollHeight || 220);
    menu.style.left = Math.max(8, Math.min(x, window.innerWidth - mw - 8)) + 'px';
    menu.style.top = Math.max(8, Math.min(y, window.innerHeight - mh - 8)) + 'px';
    scheduleViewportLayoutSync();
  }

  function showBmContextMenu(x, y, bm) {
    openBmBarContextMenu(x, y, { type: 'bookmark', bm, profileId: bm && bm.profile_id });
  }

  function hideBmContextMenu() {
    const menu = $('bm-ctx-menu');
    if (menu && !menu.classList.contains('hidden')) {
      menu.classList.add('hidden');
      scheduleViewportLayoutSync();
    }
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
      subRow.oncontextmenu = (e) => {
        e.preventDefault();
        e.stopPropagation();
        closeBmFolderPopover();
        openBmBarContextMenu(e.clientX, e.clientY, { type: 'folder', folderPath: subNode.path, node: subNode, profileId: state.active_profile_id });
      };
      pop.appendChild(subRow);
    }

    if (!node.children.size && !node.bookmarks.length) {
      const emptyRow = document.createElement('div');
      emptyRow.style.cssText = 'padding:8px 10px;font-size:11.5px;color:var(--text-muted);text-align:center;';
      emptyRow.textContent = 'Folder kosong — klik kanan chip folder untuk tambah halaman/subfolder';
      pop.appendChild(emptyRow);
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
        openBmBarContextMenu(e.clientX, e.clientY, { type: 'bookmark', bm, profileId: bm.profile_id });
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
    for (const f of loadEmptyBmFolders(state.active_profile_id)) {
      const segs = f.split('/');
      let acc = '';
      for (const s of segs) {
        acc = acc ? `${acc}/${s}` : s;
        folders.add(acc);
      }
    }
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

