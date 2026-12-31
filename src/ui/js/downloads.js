  // ---- Standalone Downloads Manager Panel ----
  state.downloads = state.downloads || [];
  state.dlFilter = state.dlFilter || 'all';
  let dlPollTimer = 0;

  function formatDlBytes(bytes) {
    const b = Number(bytes || 0);
    if (!b || b <= 0) return '';
    const units = ['B', 'KB', 'MB', 'GB'];
    let v = b;
    let i = 0;
    while (v >= 1024 && i < units.length - 1) {
      v /= 1024;
      i++;
    }
    return v.toFixed(1) + ' ' + units[i];
  }

  function startDownloadsPolling() {
    send({ cmd: 'list_downloads' });
    if (dlPollTimer) return;
    dlPollTimer = setInterval(() => {
      if (state.overlay === 'downloads') {
        send({ cmd: 'list_downloads' });
      } else {
        stopDownloadsPolling();
      }
    }, 1000);
  }

  function stopDownloadsPolling() {
    if (dlPollTimer) {
      clearInterval(dlPollTimer);
      dlPollTimer = 0;
    }
  }

  function updateDownloadsBadge() {
    const badge = $('dl-active-badge');
    if (!badge) return;
    const activeCount = (state.downloads || []).filter(
      (d) => d.status === 'downloading' || d.status === 'merging'
    ).length;
    if (activeCount > 0) {
      badge.textContent = String(activeCount);
      badge.classList.remove('hidden');
    } else {
      badge.classList.add('hidden');
    }
  }

  function renderDownloads() {
    const listEl = $('downloads-list');
    if (!listEl) return;
    updateDownloadsBadge();

    const q = ($('dl-search') ? $('dl-search').value : '').trim().toLowerCase();
    const items = (state.downloads || []).filter((d) => {
      if (state.dlFilter === 'active' && d.status !== 'downloading' && d.status !== 'merging') return false;
      if (state.dlFilter === 'paused' && d.status !== 'paused') return false;
      if (state.dlFilter === 'completed' && d.status !== 'completed') return false;
      if (q) {
        const hay = `${d.title || ''} ${d.filename || ''} ${d.url || ''}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });

    const statsEl = $('dl-stats-badge');
    if (statsEl) {
      statsEl.textContent = `${(state.downloads || []).length} item`;
    }

    document.querySelectorAll('.dl-filter-btn').forEach((btn) => {
      btn.classList.toggle('active', btn.dataset.dlFilter === state.dlFilter);
    });

    if (!items.length) {
      listEl.innerHTML = `<div class="empty-state">
        <div style="font-size:28px;margin-bottom:8px;">⬇</div>
        <div style="font-weight:600;margin-bottom:4px;">Belum ada unduhan</div>
        <div style="font-size:12px;opacity:.7;">Klik tombol <b>Download</b> melayang pada video di halaman web untuk mengunduh langsung ke <code>Downloads\\PhyBrowser</code>.</div>
      </div>`;
      return;
    }

    listEl.innerHTML = '';
    for (const d of items) {
      const pct = Math.max(0, Math.min(100, Number(d.progress || 0)));
      const card = document.createElement('div');
      card.className = 'dl-card';

      const statusMap = {
        downloading: ['Mengunduh', 'dl-st-active'],
        merging: ['Menggabungkan', 'dl-st-active'],
        paused: ['Dijeda', 'dl-st-paused'],
        completed: ['Selesai', 'dl-st-done'],
        error: ['Gagal', 'dl-st-error'],
        cancelled: ['Dihentikan', 'dl-st-muted'],
      };
      const [stText, stCls] = statusMap[d.status] || [d.status || 'Info', 'dl-st-muted'];

      const metaParts = [];
      if (d.total_bytes > 0) {
        const dlStr = formatDlBytes(d.downloaded_bytes);
        const totStr = formatDlBytes(d.total_bytes);
        metaParts.push(d.status === 'completed' ? totStr : `${dlStr} / ${totStr}`);
      }
      if (d.speed && d.status === 'downloading') metaParts.push(d.speed);
      if (d.eta && d.status === 'downloading') metaParts.push(`ETA ${d.eta}`);
      if (d.error_message && d.status === 'error') metaParts.push(d.error_message);

      card.innerHTML = `
        <div class="dl-card-top">
          <div class="dl-card-info">
            <div class="dl-card-title" title="${escapeHtml(d.filename || d.title)}">${escapeHtml(d.title || d.filename || 'Video')}</div>
            <div class="dl-card-sub">${escapeHtml(d.filename || '')}</div>
          </div>
          <span class="dl-status-badge ${stCls}">${escapeHtml(stText)}</span>
        </div>
        <div class="dl-progress-wrap">
          <div class="dl-progress-track">
            <div class="dl-progress-fill ${stCls}" style="width:${pct.toFixed(1)}%"></div>
          </div>
          <span class="dl-progress-pct">${Math.round(pct)}%</span>
        </div>
        <div class="dl-card-bottom">
          <div class="dl-card-meta">${escapeHtml(metaParts.join(' • ') || (d.status === 'completed' ? 'Tersimpan di Downloads\\PhyBrowser' : 'Menunggu...'))}</div>
          <div class="dl-card-actions"></div>
        </div>
      `;

      const actEl = card.querySelector('.dl-card-actions');
      const addBtn = (label, cls, onClick) => {
        const b = document.createElement('button');
        b.type = 'button';
        b.className = cls;
        b.textContent = label;
        b.onclick = (e) => {
          e.stopPropagation();
          onClick();
        };
        actEl.appendChild(b);
      };

      if (d.status === 'downloading' || d.status === 'merging') {
        addBtn('⏸ Jeda', 'btn-ghost-sm', () => send({ cmd: 'pause_download', download_id: d.id }));
        addBtn('⏹ Stop', 'btn-danger-sm', () => send({ cmd: 'stop_download', download_id: d.id }));
      } else if (d.status === 'paused' || d.status === 'error' || d.status === 'cancelled') {
        addBtn('▶ Lanjut', 'btn-primary-sm', () => send({ cmd: 'resume_download', download_id: d.id }));
        addBtn('🗑 Hapus', 'btn-ghost-sm', () => send({ cmd: 'delete_download', download_id: d.id }));
      } else if (d.status === 'completed') {
        addBtn('▶ Buka', 'btn-primary-sm', () => send({ cmd: 'open_download_file', download_id: d.id }));
        addBtn('📂 Folder', 'btn-ghost-sm', () => send({ cmd: 'open_download_folder', download_id: d.id }));
        addBtn('🗑 Hapus', 'btn-ghost-sm', () => send({ cmd: 'delete_download', download_id: d.id }));
      }

      listEl.appendChild(card);
    }
  }

  function wireDownloadsEvents() {
    if ($('btn-dl-open-folder')) {
      $('btn-dl-open-folder').onclick = () => send({ cmd: 'open_download_folder', download_id: '' });
    }
    if ($('btn-dl-clear-done')) {
      $('btn-dl-clear-done').onclick = () => send({ cmd: 'clear_finished_downloads' });
    }
    if ($('dl-search')) {
      $('dl-search').oninput = () => renderDownloads();
    }
    document.querySelectorAll('.dl-filter-btn').forEach((btn) => {
      btn.onclick = () => {
        state.dlFilter = btn.dataset.dlFilter || 'all';
        renderDownloads();
      };
    });
  }
  wireDownloadsEvents();
