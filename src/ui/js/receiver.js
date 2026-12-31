
  // ---- Rust -> Shell Event Receiver ----
  window.__PHY_RECEIVE__ = function (event) {
    if (!event) return;
    if (event.type === 'state_sync') {
      if (event.profiles !== undefined) state.profiles = event.profiles || [];
      if (event.tabs !== undefined) state.tabs = event.tabs || [];
      if (event.active_profile_id !== undefined) state.active_profile_id = event.active_profile_id || '';
      if (event.active_tab_id !== undefined) state.active_tab_id = event.active_tab_id || null;
      if (event.bookmarks !== undefined) state.bookmarks = event.bookmarks || [];
      if (event.history !== undefined) state.history = event.history || [];
      if (event.notes !== undefined) state.notes = event.notes || [];
      if (event.favorite_books !== undefined) state.favorite_books = event.favorite_books || [];
      if (event.web_panels !== undefined) state.web_panels = event.web_panels || [];
      if (event.active_web_panel_id !== undefined) state.active_web_panel_id = event.active_web_panel_id || null;
      if (event.passwords !== undefined) state.passwords = event.passwords || [];
      if (event.extensions !== undefined) state.extensions = event.extensions || [];
      if (event.blocker !== undefined) state.blocker = event.blocker || state.blocker;
      if (event.settings !== undefined) state.settings = event.settings || state.settings;
      if (event.adblock_blocked !== undefined) state.adblock_blocked = event.adblock_blocked || 0;
      if (event.vpn_split_status !== undefined) state.vpn_split_status = event.vpn_split_status || null;
      if (event.pending_password !== undefined) state.pending_password = event.pending_password || null;
      if (event.tabs_only) renderTabsOnly();
      else renderAll();
    } else if (event.type === 'history_sync') {
      state.history = event.history || [];
      if (state.overlay === 'history') renderHistory();
      if (window.__PHY_RENDER_OMNIBOX__) window.__PHY_RENDER_OMNIBOX__();
    } else if (event.type === 'favbooks_sync') {
      state.favorite_books = event.favorite_books || [];
      if (state.overlay === 'favbooks') renderFavoriteBooks();
      if (state.overlay === 'cmd-palette') renderCmdPalette();
    } else if (event.type === 'bookmarks_sync') {
      state.bookmarks = event.bookmarks || [];
      if (state.overlay === 'bookmarks') renderBookmarks();
      if (state.overlay === 'cmd-palette') renderCmdPalette();
      if (window.__PHY_RENDER_OMNIBOX__) window.__PHY_RENDER_OMNIBOX__();
    } else if (event.type === 'tab_audio_update') {
      const t = (state.tabs || []).find((x) => x.id === event.tab_id);
      if (t) {
        t.is_playing_audio = !!event.is_playing_audio;
        t.is_muted = !!event.is_muted;
        document.querySelectorAll(`[data-tab-id="${CSS.escape(t.id)}"]`).forEach((el) => {
          const badges = el.querySelector('.tab-badges');
          if (!badges) return;
          let audioBtn = badges.querySelector('.tab-audio-btn');
          if (t.is_playing_audio || t.is_muted) {
            if (!audioBtn) {
              audioBtn = document.createElement('button');
              audioBtn.className = 'tab-act-btn tab-audio-btn';
              audioBtn.onclick = (e) => {
                e.stopPropagation();
                send({ cmd: 'toggle_mute_tab', tab_id: t.id });
              };
              badges.prepend(audioBtn);
            }
            audioBtn.textContent = t.is_muted ? '🔇' : '🔊';
            audioBtn.title = t.is_muted ? 'Unmute Tab' : 'Mute Tab';
          } else if (audioBtn) {
            audioBtn.remove();
          }
        });
      }
    } else if (event.type === 'tab_title_update' || event.type === 'tab_meta_update') {
      const t = (state.tabs || []).find((x) => x.id === event.tab_id);
      if (t) {
        if (event.title) t.title = event.title;
        if (event.favicon) t.favicon = event.favicon;
        document.querySelectorAll(`[data-tab-id="${CSS.escape(t.id)}"]`).forEach((el) => {
          if (event.title) {
            const ttl = el.querySelector('.tab-title');
            if (ttl) ttl.textContent = t.title || 'New Tab';
            if (el.classList.contains('pinned-tab-chip')) {
              el.title = `${t.title || 'Pinned Tab'}${t.is_isolated ? ' (Terisolasi)' : ''}\nKlik kanan untuk Unpin / Tutup • Seret untuk geser`;
            } else {
              el.title = `${t.title || 'New Tab'} — Seret untuk geser • Klik kanan untuk Pin/Tutup`;
            }
          }
          if (event.favicon) {
            const img = el.querySelector('.tab-favicon img');
            if (img && img.getAttribute('data-fav-src') !== event.favicon) {
              img.setAttribute('data-fav-src', event.favicon);
              img.src = event.favicon;
            }
          }
        });
      }
    } else if (event.type === 'generated_password') {
      $('gen-pw-output').textContent = event.password;
      $('gen-banner').classList.remove('hidden');
      if (!$('add-pw-form').classList.contains('hidden')) {
        $('pw-form-password').value = event.password;
      }
    } else if (event.type === 'shortcut') {
      if (event.action === 'focus_url') { $('url-input').focus(); $('url-input').select(); }
      else if (event.action === 'command_palette') { openOverlay('cmd-palette'); }
      else if (event.action === 'toggle_sidebar') { $('btn-toggle-sidebar').click(); }
      else if (event.action === 'toggle_bmbar') { toggleBookmarksBar(); }
      else if (event.action === 'find_in_page') { if (typeof openFindBar === 'function') openFindBar(); }
    } else if (event.type === 'find_result') {
      if ($('find-count')) $('find-count').textContent = `${event.total || 0} hasil`;
    } else if (event.type === 'open_tab_group_modal') {
      state.editingTabGroupId = event.tab_id;
      state.selectedTabGroupColor = event.group_color || '#6366f1';
      if ($('tgm-name')) $('tgm-name').value = event.group_name || '';
      if ($('tgm-clear')) $('tgm-clear').classList.toggle('hidden', !event.group_name);
      if (typeof renderTabGroupColors === 'function') renderTabGroupColors();
      openOverlay('tab-group-modal');
      setTimeout(() => $('tgm-name') && $('tgm-name').focus(), 20);
    } else if (event.type === 'ram_stats') {
      if (event.active_downloads !== undefined && $('dl-active-badge')) {
        const cnt = Number(event.active_downloads || 0);
        if (cnt > 0) {
          $('dl-active-badge').textContent = String(cnt);
          $('dl-active-badge').classList.remove('hidden');
        } else {
          $('dl-active-badge').classList.add('hidden');
        }
      }
      if (event.adblock_blocked !== undefined) {
        state.adblock_blocked = event.adblock_blocked || 0;
        renderQuickMenu();
      }
      if (event.vpn_split_status !== undefined) {
        state.vpn_split_status = event.vpn_split_status || null;
        renderIpPill();
      }
      const mb = event.total_mb || 0;
      const pill = $('btn-ram-monitor');
      const val = $('ram-value');
      if (pill && val) {
        val.textContent = mb >= 1024 ? `${(mb / 1024).toFixed(2)} GB` : `${mb} MB`;
        pill.classList.remove('warn', 'high');
        if (mb >= 1200) pill.classList.add('high');
        else if (mb >= 500) pill.classList.add('warn');
        pill.title = `Total RAM: ${mb} MB (Shell: ${event.shell_mb || 0} MB • WebView2: ${event.webview_mb || 0} MB • ${event.process_count || 1} proses)\nKlik untuk tidurkan tab latar belakang`;
      }
    } else if (event.type === 'edit_bookmark') {
      openEditBookmarkModal(event.bookmark);
    } else if (event.type === 'rename_tab') {
      openRenameTabModal(event.tab_id, event.title);
    } else if (event.type === 'network_adapters') {
      activeAdapters = event.adapters || [];
      renderIpPill();
      const list = event.adapters || [];
      ['set-vpn-adapter', 'nm-vpn-adapter'].forEach((selId) => {
        const sel = $(selId);
        if (!sel) return;
        const current = state.settings.vpn_adapter || '';
        sel.innerHTML = '<option value="">Nonaktif (Koneksi Normal)</option>';
        let foundCurrent = !current;
        for (const a of list) {
          const opt = document.createElement('option');
          opt.value = a.name;
          const statusTxt = a.is_up ? `Up${a.ipv4 ? ' - ' + a.ipv4 : ''}` : 'Disconnected';
          opt.textContent = `${a.name} (${statusTxt})`;
          if (a.name === current) foundCurrent = true;
          sel.appendChild(opt);
        }
        if (current && !foundCurrent) {
          const opt = document.createElement('option');
          opt.value = current;
          opt.textContent = `${current} (Tersimpan)`;
          sel.appendChild(opt);
        }
        sel.value = current;
      });
    } else if (event.type === 'vault_unlocked') {
      state.vaultUnlocked = true;
      if ($('vum-pass-input')) $('vum-pass-input').value = '';
      openOverlay('vault');
    } else if (event.type === 'vault_passcode_error') {
      const errEl = $('vum-pass-error');
      const inpEl = $('vum-pass-input');
      if (errEl) {
        errEl.textContent = event.message || 'Passcode salah!';
        errEl.classList.remove('hidden');
      }
      if (inpEl) {
        inpEl.value = '';
        inpEl.focus();
      }
    } else if (event.type === 'vault_passcode_updated') {
      if ($('set-vault-cur-pass')) $('set-vault-cur-pass').value = '';
      if ($('set-vault-new-pass')) $('set-vault-new-pass').value = '';
      showToast(event.cleared ? 'Passcode Vault dihapus' : 'Passcode Vault disimpan');
    } else if (event.type === 'profile_unlocked') {
      state.switchingProfileId = null;
      if ($('spm-pin-input')) $('spm-pin-input').value = '';
      if (state.overlay === 'switch-profile-modal') closeOverlay();
    } else if (event.type === 'profile_pin_error') {
      const errEl = $('spm-pin-error');
      const inpEl = $('spm-pin-input');
      if (errEl) {
        errEl.textContent = event.message || 'PIN salah!';
        errEl.classList.remove('hidden');
      }
      if (inpEl) {
        inpEl.value = '';
        inpEl.focus();
      }
    } else if (event.type === 'edit_profile') {
      const prof = event.profile;
      if (prof) {
        state.editingProfileId = prof.id;
        state.clearingProfilePin = false;
        state.selectedEmoji = prof.icon ?? '';
        state.selectedColor = prof.color;
        $('pm-name').value = prof.name;
        $('pm-emails').value = (prof.emails || []).join('\n');
        $('pm-pin').value = '';
        $('pm-dns').value = prof.dns_provider || '';
        openOverlay('profile-modal');
      }
    } else if (event.type === 'confirm_delete_profile') {
      openDeleteProfileModal(event.profile);
    } else if (event.type === 'lan_sync') {
      state.lan.device_name = event.device_name || '';
      state.lan.tcp_port = event.tcp_port || 45889;
      state.lan.has_pin = !!event.has_pin;
      state.lan.peers = event.peers || [];
      state.lan.items = event.items || [];
      if (event.unread && state.overlay !== 'lan') {
        state.lan.unread = true;
        $('lan-unread-dot').classList.remove('hidden');
      }
      if (state.overlay === 'lan') renderLanPanel();
    } else if (event.type === 'floating_panel_closed') {
      if (event.kind === 'quick_menu') {
        state.quickMenuOpen = false;
        if ($('btn-quick-menu')) $('btn-quick-menu').classList.remove('active');
      } else if (event.kind === 'blocker') {
        state.blockerOpen = false;
        if ($('btn-open-blocker')) $('btn-open-blocker').classList.remove('active');
      }
    } else if (event.type === 'open_save_fav_book') {
      openOverlay('favbooks');
      openFavoriteBookModal(null, {
        title: event.title || '',
        url: event.url || '',
        favicon: event.favicon || '',
        profile_id: event.profile_id || state.active_profile_id || '',
      });
    } else if (event.type === 'favbook_thumb_captured') {
      if (event.data_url && typeof downscaleDataUrl === 'function' && typeof setFavBookModalThumb === 'function') {
        downscaleDataUrl(event.data_url, 480, 300, (smallUrl) => {
          setFavBookModalThumb(smallUrl);
        });
      }
    } else if (event.type === 'downloads_list') {
      state.downloads = event.items || [];
      renderDownloads();
    } else if (event.type === 'browser_profiles_scanned') {
      const sel = $('imp-browser-profile');
      if (sel) {
        const items = event.items || [];
        sel.innerHTML = '';
        if (!items.length) {
          const opt = document.createElement('option');
          opt.value = '';
          opt.textContent = 'Tidak ada browser lain terdeteksi';
          sel.appendChild(opt);
        } else {
          for (const it of items) {
            const opt = document.createElement('option');
            opt.value = it.path;
            const tags = [it.has_bookmarks ? 'BM' : '', it.has_history ? 'Hist' : ''].filter(Boolean).join('+');
            opt.textContent = `${it.browser} — ${it.profile_name} (${tags})`;
            sel.appendChild(opt);
          }
        }
      }
    } else if (event.type === 'recheck_ip') {
      if (typeof checkPublicIp === 'function') checkPublicIp(true);
    } else if (event.type === 'toast') {
      showToast(event.message || '');
    }
  };

  send({ cmd: 'init' });