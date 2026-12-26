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
    pillEl.title =
      `IP Publik: ${ip}\n` +
      `Lokasi: ${loc || cc || 'Unknown'}\n` +
      `ISP/Org: ${net}\n` +
      `Status: ${isVpn ? 'VPN Terdeteksi (' + reasons.join(', ') + ')' : 'Koneksi Langsung (Non-VPN)'}\n` +
      `Klik untuk buka Pengaturan Jaringan & VPN • Klik kanan untuk salin IP`;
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
  $('btn-ip-check').onclick = () => {
    const netTab = document.querySelector('[data-set-tab="network"]');
    const isNetOpen = state.overlay === 'settings' && netTab && netTab.classList.contains('active');
    if (isNetOpen) {
      closeOverlay();
      return;
    }
    openOverlay('settings');
    if (netTab) netTab.click();
    checkPublicIp(false);
  };
  $('btn-ip-check').oncontextmenu = (e) => {
    e.preventDefault();
    if (lastIpInfo.ip) {
      copyText(lastIpInfo.ip);
      showToast(`IP disalin: ${lastIpInfo.ip}`);
    } else {
      checkPublicIp(true);
    }
  };
  setTimeout(() => checkPublicIp(false), 700);
  setInterval(() => checkPublicIp(false), 30000);
