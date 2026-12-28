  function countryCodeToFlag(cc) {
    if (!cc || cc.length !== 2) return '🌐';
    const code = cc.toUpperCase();
    return String.fromCodePoint(127397 + code.charCodeAt(0), 127397 + code.charCodeAt(1));
  }

  let checkingIp = false;
  let lastIpInfo = { ip: '', cc: '', country: '', city: '', isp: '', org: '', tz: '' };
  let activeAdapters = [];

  function detectVpnStatus(info) {
    const reasons = [];
    // 1. Check active OS VPN/tunnel adapters
    const vpnAdapterRe = /(vpn|wireguard|wintun|tap|tun\b|warp|proton|nord|mullvad|tailscale|zerotier|openvpn|softether|surfshark|expressvpn|windscribe|psiphon|tor\b|ppp|l2tp|sstp|ikev2)/i;
    const upVpnAdapter = activeAdapters.find((a) => a.is_up && (vpnAdapterRe.test(a.name || '') || vpnAdapterRe.test(a.description || '')));
    if (upVpnAdapter) reasons.push(`Adapter ${upVpnAdapter.name}`);
    if (state.settings.vpn_adapter) {
      const sel = activeAdapters.find((a) => a.name === state.settings.vpn_adapter && a.is_up);
      if (sel && !reasons.length) reasons.push(`Adapter ${sel.name}`);
    }
    // 2. Check ISP/Org datacenter/VPN keywords
    const netText = `${info.isp || ''} ${info.org || ''}`;
    const dcRe = /(vpn|proton|mullvad|nord|surfshark|expressvpn|cloudflare|warp|digitalocean|linode|akamai|vultr|hetzner|ovh|amazon|aws|google cloud|oracle|datacenter|hosting|proxy|m247|leaseweb|choopa|zenlayer|packethub|datacamp|cdn77|tzulo)/i;
    if (netText.trim() && dcRe.test(netText)) reasons.push(`ISP/ASN (${(info.org || info.isp).slice(0, 28)})`);
    // 3. Check country outside ID when not using local ISP
    if (info.cc && info.cc.toUpperCase() !== 'ID' && !reasons.length) {
      reasons.push(`Lokasi luar (${info.cc})`);
    }
    return { isVpn: reasons.length > 0, reasons };
  }

  function renderIpPill() {
    const valEl = $('ip-value');
    const flagEl = $('ip-flag');
    const pillEl = $('btn-ip-check');
    const vpnTag = $('ip-vpn-tag');
    const splitTag = $('ip-split-tag');
    const sp = state.vpn_split_status || null;
    if (splitTag) {
      if (sp && sp.configured && sp.vpn_up) {
        splitTag.classList.remove('hidden', 'ok', 'warn');
        if (sp.outside_normal) {
          splitTag.classList.add('ok');
          splitTag.textContent = 'M500 ✓';
        } else if (sp.metric_500_active) {
          splitTag.classList.add('ok');
          splitTag.textContent = 'M500';
        } else {
          splitTag.classList.add('warn');
          splitTag.textContent = 'ALL APP';
        }
      } else {
        splitTag.classList.add('hidden');
      }
    }
    renderVpnSplitBanner();
    if (!lastIpInfo.ip) return;

    const { ip, cc, country, city, isp, org } = lastIpInfo;
    const { isVpn, reasons } = detectVpnStatus(lastIpInfo);

    const ICON_NET_SVG = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12.55a11 11 0 0 1 14.08 0"/><path d="M1.42 9a16 16 0 0 1 21.16 0"/><path d="M8.53 16.11a6 6 0 0 1 6.95 0"/><line x1="12" y1="20" x2="12.01" y2="20"/></svg>';
    const ICON_VPN_SVG = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><rect x="3" y="11" width="18" height="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/></svg>';
    flagEl.innerHTML = isVpn ? ICON_VPN_SVG : ICON_NET_SVG;
    valEl.textContent = cc ? cc.toUpperCase() : 'IP';

    vpnTag.classList.toggle('hidden', !isVpn);
    pillEl.classList.toggle('vpn-on', isVpn);

    const loc = [city, country].filter(Boolean).join(', ');
    const net = org || isp || '-';
    let splitLine = '';
    if (sp && sp.configured && sp.vpn_up) {
      if (sp.outside_normal) {
        splitLine = `\n🟢 Metric 500 AKTIF: Hanya PhyBrowser lewat ${sp.vpn_name} (metric ${sp.vpn_metric})\n🌐 Luar PhyBrowser: NORMAL via ${sp.normal_name} (metric ${sp.normal_metric})`;
      } else if (sp.has_slash1_routes) {
        splitLine = `\n🟡 Route /1 WireGuard terdeteksi pada ${sp.vpn_name} — aplikasi luar masih ikut VPN (klik Pisahkan Routing atau pakai OpenVPN)`;
      } else if (sp.metric_500_active) {
        splitLine = `\n🟢 Metric ${sp.vpn_metric} aktif pada ${sp.vpn_name}`;
      } else {
        splitLine = `\n🟡 Metric masih ${sp.vpn_metric} (< 500) — semua aplikasi Windows ikut lewat VPN`;
      }
    }
    pillEl.title =
      `IP Publik: ${ip}\n` +
      `Lokasi: ${loc || cc || 'Unknown'}\n` +
      `ISP/Org: ${net}\n` +
      `Status: ${isVpn ? 'VPN Terdeteksi (' + reasons.join(', ') + ')' : 'Koneksi Langsung (Non-VPN)'}` +
      splitLine;
  }

  function renderVpnSplitBanner() {
    const el = $('vpn-split-banner');
    if (!el) return;
    const sp = state.vpn_split_status || null;
    if (!sp || !sp.configured) {
      el.classList.add('hidden');
    } else {
      el.classList.remove('hidden', 'ok', 'warn', 'idle');
      if (!sp.vpn_up) {
        el.classList.add('idle');
        el.textContent = `⚪ Adapter "${sp.vpn_name}" sedang tidak aktif / belum terkoneksi.`;
      } else if (sp.outside_normal) {
        el.classList.add('ok');
        el.textContent = `🟢 Metric ${sp.vpn_metric} AKTIF (${sp.vpn_name} • ${sp.vpn_ip}) — Jaringan di luar PhyBrowser NORMAL via "${sp.normal_name}" (metric ${sp.normal_metric}).`;
      } else if (sp.has_slash1_routes) {
        el.classList.add('warn');
        el.textContent = `🟡 "${sp.vpn_name}" memakai route /1 WireGuard — aplikasi di luar PhyBrowser masih ikut VPN. Klik "Pisahkan Routing (Metric 500)" untuk bersihkan route /1 atau pakai OpenVPN.`;
      } else if (sp.metric_500_active) {
        el.classList.add('ok');
        el.textContent = `🟢 Metric ${sp.vpn_metric} aktif pada "${sp.vpn_name}" (${sp.vpn_ip}).`;
      } else {
        el.classList.add('warn');
        el.textContent = `🟡 Adapter "${sp.vpn_name}" aktif tapi metric masih ${sp.vpn_metric} (< 500) — koneksi di luar PhyBrowser masih ikut VPN.`;
      }
    }

    const nmIp = $('nm-ip-display');
    const nmMeta = $('nm-ip-meta');
    if (nmIp && nmMeta) {
      if (lastIpInfo.ip) {
        const loc = [lastIpInfo.city, lastIpInfo.country || lastIpInfo.cc].filter(Boolean).join(', ');
        nmIp.textContent = `${lastIpInfo.ip}${lastIpInfo.cc ? ' (' + lastIpInfo.cc.toUpperCase() + ')' : ''}`;
        nmMeta.textContent = `${loc || 'Lokasi tidak diketahui'} • ${lastIpInfo.org || lastIpInfo.isp || '-'}`;
      } else {
        nmIp.textContent = 'Offline / Memeriksa IP...';
        nmMeta.textContent = 'Klik 🔄 untuk cek ulang IP publik';
      }
    }
    const nmBanner = $('nm-split-banner');
    if (nmBanner && el) {
      nmBanner.className = el.className;
      nmBanner.textContent = el.textContent;
    }
  }

  async function checkPublicIp(notify = false) {
    if (checkingIp) return;
    checkingIp = true;
    const valEl = $('ip-value');
    const flagEl = $('ip-flag');
    const pillEl = $('btn-ip-check');
    const vpnTag = $('ip-vpn-tag');
    if (notify && !lastIpInfo.ip) valEl.textContent = '...';
    try {
      let ip = '';
      let cc = '';
      let country = '';
      let city = '';
      let isp = '';
      let org = '';
      let tz = '';
      try {
        const res = await fetch('https://ipwho.is/', { cache: 'no-store' });
        const d = await res.json();
        if (d && d.ip) {
          ip = d.ip;
          cc = d.country_code || '';
          country = d.country || cc;
          city = d.city || '';
          isp = (d.connection && d.connection.isp) || '';
          org = (d.connection && d.connection.org) || '';
          tz = (d.timezone && d.timezone.id) || '';
        }
      } catch (_) {}
      if (!ip) {
        try {
          const res2 = await fetch('https://ipapi.co/json/', { cache: 'no-store' });
          const d2 = await res2.json();
          if (d2 && d2.ip) {
            ip = d2.ip;
            cc = d2.country_code || '';
            country = d2.country_name || cc;
            city = d2.city || '';
            isp = d2.org || '';
            org = d2.org || '';
            tz = d2.timezone || '';
          }
        } catch (_) {}
      }
      if (ip) {
        lastIpInfo = { ip, cc, country, city, isp, org, tz };
        renderIpPill();
        if (notify) showToast(`IP: ${ip} (${cc || '?'})`);
      } else {
        lastIpInfo = { ip: '', cc: '', country: '', city: '', isp: '', org: '', tz: '' };
        flagEl.innerHTML = '<svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round"><line x1="1" y1="1" x2="23" y2="23"/><path d="M16.72 11.06A10.94 10.94 0 0 1 19 12.55"/><path d="M5 12.55a10.94 10.94 0 0 1 5.17-2.39"/><path d="M10.71 5.05A16 16 0 0 1 22.58 9"/><path d="M1.42 9a15.91 15.91 0 0 1 4.7-2.88"/><path d="M8.53 16.11a6 6 0 0 1 6.95 0"/><line x1="12" y1="20" x2="12.01" y2="20"/></svg>';
        valEl.textContent = 'Offline';
        vpnTag.classList.add('hidden');
        pillEl.classList.remove('vpn-on');
      }
    } finally {
      checkingIp = false;
    }
  }
  $('btn-ip-check').onclick = (e) => {
    e.stopPropagation();
    closeQuickMenu();
    closeBlockerPanel();
    closeExtMenu();
    const nm = $('network-menu-popover');
    if (!nm) return;
    const willOpen = nm.classList.contains('hidden');
    if (willOpen) {
      const r = $('btn-ip-check').getBoundingClientRect();
      const topPx = Math.round(r.bottom + 6);
      const rightPx = Math.max(12, Math.round(window.innerWidth - r.right));
      const maxH = Math.max(240, window.innerHeight - topPx - 16);
      nm.style.top = `${topPx}px`;
      nm.style.right = `${rightPx}px`;
      nm.style.maxHeight = `${maxH}px`;
      const body = nm.querySelector('.qm-body');
      if (body) body.style.maxHeight = `${Math.max(170, maxH - 64)}px`;
    }
    nm.classList.toggle('hidden', !willOpen);
    $('btn-ip-check').classList.toggle('active', willOpen);
    if (willOpen) {
      renderNetworkMenu();
      renderIpPill();
      send({ cmd: 'list_network_adapters' });
      checkPublicIp(false);
    }
    scheduleViewportLayoutSync();
  };
  setTimeout(() => checkPublicIp(false), 700);
  setInterval(() => checkPublicIp(false), 30000);
