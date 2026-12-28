use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, ToSocketAddrs};
use std::os::windows::io::FromRawSocket;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GetIpForwardTable, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
    GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH, MIB_IPFORWARDTABLE,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinHttp::{
    WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest, WinHttpQueryDataAvailable,
    WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest, WINHTTP_ACCESS_TYPE_NO_PROXY,
    WINHTTP_FLAG_SECURE,
};
use windows::Win32::Networking::WinSock::{
    bind, closesocket, connect, setsockopt, socket, WSAStartup, AF_INET, INVALID_SOCKET,
    IPPROTO_IP, IPPROTO_TCP, IP_UNICAST_IF, SOCKADDR, SOCKADDR_IN, SOCKET, SOCKET_ERROR,
    SOCK_STREAM, WSADATA,
};

#[derive(Debug, Clone, Serialize)]
pub struct AdapterInfo {
    pub name: String,
    pub description: String,
    pub index: u32,
    pub ipv4: Option<String>,
    pub is_up: bool,
    pub metric: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct SplitTunnelStatus {
    pub configured: bool,
    pub vpn_up: bool,
    pub vpn_name: String,
    pub vpn_ip: String,
    pub vpn_metric: u32,
    pub normal_name: String,
    pub normal_metric: u32,
    pub metric_500_active: bool,
    pub has_slash1_routes: bool,
    pub outside_normal: bool,
}

#[derive(Debug, Clone)]
struct CachedAdapter {
    fetched_at: Instant,
    query: String,
    index: u32,
    ipv4: Ipv4Addr,
}

type DohCacheMap = HashMap<(String, String), (Instant, Vec<Ipv4Addr>)>;
static ADAPTER_CACHE: Mutex<Option<CachedAdapter>> = Mutex::new(None);
static AUTO_METRIC_ENABLED: AtomicBool = AtomicBool::new(true);
static DOH_CACHE: OnceLock<Mutex<DohCacheMap>> = OnceLock::new();

pub fn set_auto_metric_enabled(enabled: bool) {
    AUTO_METRIC_ENABLED.store(enabled, Ordering::Relaxed);
}

fn doh_server_ip(provider: &str) -> Option<&'static str> {
    match provider.trim() {
        "cloudflare" => Some("1.1.1.1"),
        "google" => Some("8.8.8.8"),
        "quad9" => Some("9.9.9.9"),
        "adguard" => Some("94.140.14.14"),
        "opendns" => Some("208.67.222.222"),
        _ => None,
    }
}

fn build_dns_query(host: &str) -> Vec<u8> {
    let mut pkt = Vec::with_capacity(64);
    pkt.extend_from_slice(&[0x12, 0x34]); // ID
    pkt.extend_from_slice(&[0x01, 0x00]); // Standard query, RD=1
    pkt.extend_from_slice(&[0x00, 0x01]); // QDCOUNT = 1
    pkt.extend_from_slice(&[0x00, 0x00, 0x00, 0x00, 0x00, 0x00]); // AN/NS/AR = 0
    for label in host.split('.') {
        let bytes = label.as_bytes();
        if bytes.is_empty() || bytes.len() > 63 {
            continue;
        }
        pkt.push(bytes.len() as u8);
        pkt.extend_from_slice(bytes);
    }
    pkt.push(0); // Root label
    pkt.extend_from_slice(&[0x00, 0x01]); // QTYPE = A
    pkt.extend_from_slice(&[0x00, 0x01]); // QCLASS = IN
    pkt
}

fn skip_dns_name(pkt: &[u8], mut pos: usize) -> Option<usize> {
    while pos < pkt.len() {
        let len = pkt[pos];
        if len == 0 {
            return Some(pos + 1);
        }
        if (len & 0xC0) == 0xC0 {
            return Some(pos + 2);
        }
        pos += 1 + (len as usize);
    }
    None
}

fn parse_dns_a_records(pkt: &[u8]) -> Vec<Ipv4Addr> {
    let mut ips = Vec::new();
    if pkt.len() < 12 {
        return ips;
    }
    let qdcount = u16::from_be_bytes([pkt[4], pkt[5]]) as usize;
    let ancount = u16::from_be_bytes([pkt[6], pkt[7]]) as usize;
    let mut pos = 12usize;
    for _ in 0..qdcount {
        let Some(next) = skip_dns_name(pkt, pos) else {
            return ips;
        };
        pos = next + 4; // QTYPE + QCLASS
        if pos > pkt.len() {
            return ips;
        }
    }
    for _ in 0..ancount {
        let Some(next) = skip_dns_name(pkt, pos) else {
            break;
        };
        pos = next;
        if pos + 10 > pkt.len() {
            break;
        }
        let rtype = u16::from_be_bytes([pkt[pos], pkt[pos + 1]]);
        let rdlength = u16::from_be_bytes([pkt[pos + 8], pkt[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlength > pkt.len() {
            break;
        }
        if rtype == 1 && rdlength == 4 {
            ips.push(Ipv4Addr::new(
                pkt[pos],
                pkt[pos + 1],
                pkt[pos + 2],
                pkt[pos + 3],
            ));
        }
        pos += rdlength;
    }
    ips
}

fn doh_resolve_ipv4(host: &str, provider: &str) -> Vec<Ipv4Addr> {
    let Some(server_ip) = doh_server_ip(provider) else {
        return Vec::new();
    };
    let cache = DOH_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let key = (provider.to_string(), host.to_lowercase());
    if let Ok(guard) = cache.lock() {
        if let Some((ts, ips)) = guard.get(&key) {
            if ts.elapsed() < Duration::from_secs(120) && !ips.is_empty() {
                return ips.clone();
            }
        }
    }

    let query = build_dns_query(host);
    let mut resp_bytes = Vec::new();
    unsafe {
        let agent: Vec<u16> = "PhyBrowser\0".encode_utf16().collect();
        let h_session = WinHttpOpen(
            windows::core::PCWSTR(agent.as_ptr()),
            WINHTTP_ACCESS_TYPE_NO_PROXY,
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            0,
        );
        if !h_session.is_null() {
            let srv_w: Vec<u16> = format!("{server_ip}\0").encode_utf16().collect();
            let h_conn = WinHttpConnect(h_session, windows::core::PCWSTR(srv_w.as_ptr()), 443, 0);
            if !h_conn.is_null() {
                let verb_w: Vec<u16> = "POST\0".encode_utf16().collect();
                let path_w: Vec<u16> = "/dns-query\0".encode_utf16().collect();
                let h_req = WinHttpOpenRequest(
                    h_conn,
                    windows::core::PCWSTR(verb_w.as_ptr()),
                    windows::core::PCWSTR(path_w.as_ptr()),
                    windows::core::PCWSTR::null(),
                    windows::core::PCWSTR::null(),
                    std::ptr::null(),
                    WINHTTP_FLAG_SECURE,
                );
                if !h_req.is_null() {
                    let hdr_w: Vec<u16> =
                        "Content-Type: application/dns-message\r\nAccept: application/dns-message\r\n\0"
                            .encode_utf16()
                            .collect();
                    let sent = WinHttpSendRequest(
                        h_req,
                        Some(&hdr_w[..hdr_w.len() - 1]),
                        Some(query.as_ptr() as *const core::ffi::c_void),
                        query.len() as u32,
                        query.len() as u32,
                        0,
                    );
                    if sent.is_ok() && WinHttpReceiveResponse(h_req, std::ptr::null_mut()).is_ok() {
                        loop {
                            let mut avail: u32 = 0;
                            if WinHttpQueryDataAvailable(h_req, &mut avail).is_err() || avail == 0 {
                                break;
                            }
                            let mut chunk = vec![0u8; avail as usize];
                            let mut read: u32 = 0;
                            if WinHttpReadData(
                                h_req,
                                chunk.as_mut_ptr() as *mut core::ffi::c_void,
                                avail,
                                &mut read,
                            )
                            .is_ok()
                                && read > 0
                            {
                                resp_bytes.extend_from_slice(&chunk[..read as usize]);
                            } else {
                                break;
                            }
                        }
                    }
                    let _ = WinHttpCloseHandle(h_req);
                }
                let _ = WinHttpCloseHandle(h_conn);
            }
            let _ = WinHttpCloseHandle(h_session);
        }
    }

    let ips = parse_dns_a_records(&resp_bytes);
    if !ips.is_empty() {
        if let Ok(mut guard) = cache.lock() {
            guard.insert(key, (Instant::now(), ips.clone()));
        }
    }
    ips
}

fn init_winsock() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let mut wsa: WSADATA = std::mem::zeroed();
        let _ = WSAStartup(0x0202, &mut wsa);
    });
}

unsafe fn pwstr_to_string(ptr: windows::core::PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while *ptr.0.add(len) != 0 {
        len += 1;
    }
    let slice = std::slice::from_raw_parts(ptr.0, len);
    String::from_utf16_lossy(slice)
}

pub fn list_adapters() -> Vec<AdapterInfo> {
    init_winsock();
    let mut result = Vec::new();
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut buf_len: u32 = 32 * 1024;
    let mut buf: Vec<u8> = vec![0; buf_len as usize];

    unsafe {
        let ret = GetAdaptersAddresses(
            AF_INET.0 as u32,
            flags,
            None,
            Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
            &mut buf_len,
        );
        if ret == 111 {
            buf.resize(buf_len as usize, 0);
            let ret2 = GetAdaptersAddresses(
                AF_INET.0 as u32,
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut buf_len,
            );
            if ret2 != 0 {
                return result;
            }
        } else if ret != 0 {
            return result;
        }

        let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !cur.is_null() {
            let item = &*cur;
            let name = pwstr_to_string(item.FriendlyName);
            let description = pwstr_to_string(item.Description);
            let index = item.Anonymous1.Anonymous.IfIndex;
            let is_up = item.OperStatus == IfOperStatusUp;
            let metric = item.Ipv4Metric;

            let mut ipv4 = None;
            let mut ua = item.FirstUnicastAddress;
            while !ua.is_null() {
                let addr_ref = &*ua;
                if !addr_ref.Address.lpSockaddr.is_null() {
                    let sa = &*addr_ref.Address.lpSockaddr;
                    if sa.sa_family == AF_INET {
                        let sin = &*(addr_ref.Address.lpSockaddr as *const SOCKADDR_IN);
                        let bytes = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                        let ip = Ipv4Addr::new(bytes[0], bytes[1], bytes[2], bytes[3]);
                        if !ip.is_loopback() && !ip.is_link_local() {
                            ipv4 = Some(ip.to_string());
                            break;
                        }
                    }
                }
                ua = addr_ref.Next;
            }

            if !name.is_empty() && !name.to_lowercase().contains("loopback") {
                result.push(AdapterInfo {
                    name,
                    description,
                    index,
                    ipv4,
                    is_up,
                    metric,
                });
            }
            cur = item.Next;
        }
    }

    result.sort_by(|a, b| b.is_up.cmp(&a.is_up).then_with(|| a.name.cmp(&b.name)));
    result
}

fn resolve_active_adapter(query: &str) -> Option<(u32, Ipv4Addr)> {
    if query.trim().is_empty() {
        return None;
    }
    if let Ok(guard) = ADAPTER_CACHE.lock() {
        if let Some(c) = guard.as_ref() {
            if c.query == query && c.fetched_at.elapsed() < Duration::from_secs(2) {
                return Some((c.index, c.ipv4));
            }
        }
    }
    let adapters = list_adapters();
    let q_lower = query.to_lowercase();
    let found = adapters.into_iter().find(|a| {
        a.is_up
            && a.ipv4.is_some()
            && (a.name.eq_ignore_ascii_case(query)
                || a.description.eq_ignore_ascii_case(query)
                || a.name.to_lowercase().contains(&q_lower)
                || a.description.to_lowercase().contains(&q_lower))
    })?;
    let ip: Ipv4Addr = found.ipv4?.parse().ok()?;
    if let Ok(mut guard) = ADAPTER_CACHE.lock() {
        *guard = Some(CachedAdapter {
            fetched_at: Instant::now(),
            query: query.to_string(),
            index: found.index,
            ipv4: ip,
        });
    }
    Some((found.index, ip))
}

static SPLIT_STATUS_CACHE: Mutex<Option<(String, Instant, SplitTunnelStatus)>> = Mutex::new(None);

pub fn clear_adapter_cache() {
    if let Ok(mut guard) = ADAPTER_CACHE.lock() {
        *guard = None;
    }
    if let Ok(mut guard) = SPLIT_STATUS_CACHE.lock() {
        *guard = None;
    }
}

fn connect_via_adapter(remote: SocketAddrV4, if_index: u32, local_ip: Ipv4Addr) -> std::io::Result<TcpStream> {
    init_winsock();
    unsafe {
        let sock: SOCKET = socket(AF_INET.0 as i32, SOCK_STREAM, IPPROTO_TCP.0)
            .map_err(std::io::Error::other)?;
        if sock == INVALID_SOCKET {
            return Err(std::io::Error::last_os_error());
        }

        let if_be = if_index.to_be();
        let opt_ret = setsockopt(
            sock,
            IPPROTO_IP.0,
            IP_UNICAST_IF,
            Some(&if_be.to_ne_bytes()),
        );
        if opt_ret == SOCKET_ERROR {
            let err = std::io::Error::last_os_error();
            let _ = closesocket(sock);
            return Err(err);
        }

        let mut local_addr: SOCKADDR_IN = std::mem::zeroed();
        local_addr.sin_family = AF_INET;
        local_addr.sin_port = 0;
        local_addr.sin_addr.S_un.S_addr = u32::from_ne_bytes(local_ip.octets());

        if bind(
            sock,
            &local_addr as *const SOCKADDR_IN as *const SOCKADDR,
            std::mem::size_of::<SOCKADDR_IN>() as i32,
        ) == SOCKET_ERROR
        {
            let err = std::io::Error::last_os_error();
            let _ = closesocket(sock);
            return Err(err);
        }

        let mut remote_addr: SOCKADDR_IN = std::mem::zeroed();
        remote_addr.sin_family = AF_INET;
        remote_addr.sin_port = remote.port().to_be();
        remote_addr.sin_addr.S_un.S_addr = u32::from_ne_bytes(remote.ip().octets());

        if connect(
            sock,
            &remote_addr as *const SOCKADDR_IN as *const SOCKADDR,
            std::mem::size_of::<SOCKADDR_IN>() as i32,
        ) == SOCKET_ERROR
        {
            let err = std::io::Error::last_os_error();
            let _ = closesocket(sock);
            return Err(err);
        }

        Ok(TcpStream::from_raw_socket(sock.0 as _))
    }
}

fn connect_target(
    host_port: &str,
    adapter_name: &Arc<RwLock<String>>,
    dns_provider: &str,
) -> std::io::Result<TcpStream> {
    let mut addrs: Vec<SocketAddrV4> = Vec::new();
    if let Some((host, port_str)) = host_port.rsplit_once(':') {
        if let Ok(port) = port_str.parse::<u16>() {
            let clean_host = host.trim_matches(|c| c == '[' || c == ']');
            if let Ok(ip) = clean_host.parse::<Ipv4Addr>() {
                addrs.push(SocketAddrV4::new(ip, port));
            } else if !dns_provider.is_empty()
                && !clean_host.eq_ignore_ascii_case("localhost")
                && !clean_host.ends_with(".local")
            {
                for ip in doh_resolve_ipv4(clean_host, dns_provider) {
                    addrs.push(SocketAddrV4::new(ip, port));
                }
            }
        }
    }
    if addrs.is_empty() {
        addrs = host_port
            .to_socket_addrs()?
            .filter_map(|a| match a {
                SocketAddr::V4(v4) => Some(v4),
                SocketAddr::V6(_) => None,
            })
            .collect();
    }
    if addrs.is_empty() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            "No IPv4 address resolved",
        ));
    }

    let query = adapter_name
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();

    if query.trim().is_empty() {
        return TcpStream::connect(addrs[0]);
    }

    let (if_index, local_ip) = resolve_active_adapter(&query).ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::NotConnected,
            format!("VPN adapter '{query}' is disconnected or has no IPv4"),
        )
    })?;

    let mut last_err = None;
    for addr in addrs {
        match connect_via_adapter(addr, if_index, local_ip) {
            Ok(stream) => return Ok(stream),
            Err(e) => last_err = Some(e),
        }
    }
    Err(last_err.unwrap_or_else(|| std::io::Error::other("Connection failed")))
}

fn relay_bidirectional(mut client: TcpStream, mut remote: TcpStream) {
    let Ok(mut client_r) = client.try_clone() else {
        return;
    };
    let Ok(mut remote_w) = remote.try_clone() else {
        return;
    };
    let t1 = thread::spawn(move || {
        let _ = std::io::copy(&mut client_r, &mut remote_w);
        let _ = remote_w.shutdown(std::net::Shutdown::Write);
    });
    let _ = std::io::copy(&mut remote, &mut client);
    let _ = client.shutdown(std::net::Shutdown::Write);
    let _ = t1.join();
}

fn handle_client(mut stream: TcpStream, adapter_name: Arc<RwLock<String>>, dns_provider: String) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 3 {
        return;
    }
    let method = parts[0];
    let target = parts[1];
    let version = parts[2];

    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        if reader.read_line(&mut line).unwrap_or(0) == 0 {
            break;
        }
        if line == "\r\n" || line == "\n" {
            break;
        }
        headers.push(line);
    }
    let _ = stream.set_read_timeout(None);

    if method.eq_ignore_ascii_case("CONNECT") {
        let host_port = if target.contains(':') {
            target.to_string()
        } else {
            format!("{target}:443")
        };
        match connect_target(&host_port, &adapter_name, &dns_provider) {
            Ok(remote) => {
                if stream
                    .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                    .is_ok()
                {
                    let _ = stream.flush();
                    relay_bidirectional(stream, remote);
                }
            }
            Err(e) => {
                let msg = format!("HTTP/1.1 502 Bad Gateway\r\nContent-Length: {}\r\n\r\n{}", e.to_string().len(), e);
                let _ = stream.write_all(msg.as_bytes());
            }
        }
    } else {
        let (host_port, path) = if let Some(rest) = target.strip_prefix("http://") {
            let (hp, p) = match rest.find('/') {
                Some(idx) => (&rest[..idx], &rest[idx..]),
                None => (rest, "/"),
            };
            let hp_full = if hp.contains(':') {
                hp.to_string()
            } else {
                format!("{hp}:80")
            };
            (hp_full, p.to_string())
        } else {
            let host_hdr = headers
                .iter()
                .find_map(|h| {
                    h.get(..5)
                        .is_some_and(|p| p.eq_ignore_ascii_case("host:"))
                        .then(|| h[5..].trim().to_string())
                })
                .unwrap_or_default();
            if host_hdr.is_empty() {
                return;
            }
            let hp_full = if host_hdr.contains(':') {
                host_hdr
            } else {
                format!("{host_hdr}:80")
            };
            (hp_full, target.to_string())
        };

        match connect_target(&host_port, &adapter_name, &dns_provider) {
            Ok(mut remote) => {
                let mut req_buf = format!("{method} {path} {version}\r\n");
                for h in &headers {
                    if !h.get(..17).is_some_and(|p| p.eq_ignore_ascii_case("proxy-connection:")) {
                        req_buf.push_str(h);
                    }
                }
                req_buf.push_str("\r\n");
                if remote.write_all(req_buf.as_bytes()).is_err() {
                    return;
                }
                let buffered = reader.buffer().to_vec();
                if !buffered.is_empty() && remote.write_all(&buffered).is_err() {
                    return;
                }
                // Copy remaining body if any
                let _ = remote.flush();
                let mut stream_clone = match stream.try_clone() {
                    Ok(s) => s,
                    Err(_) => return,
                };
                let mut remote_clone = match remote.try_clone() {
                    Ok(r) => r,
                    Err(_) => return,
                };
                let t1 = thread::spawn(move || {
                    let mut buf = [0u8; 8192];
                    while let Ok(n) = reader.read(&mut buf) {
                        if n == 0 {
                            break;
                        }
                        if remote_clone.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                    let _ = remote_clone.shutdown(std::net::Shutdown::Write);
                });
                let _ = std::io::copy(&mut remote, &mut stream_clone);
                let _ = stream_clone.shutdown(std::net::Shutdown::Write);
                let _ = t1.join();
            }
            Err(e) => {
                let msg = format!("HTTP/1.1 502 Bad Gateway\r\nContent-Length: {}\r\n\r\n{}", e.to_string().len(), e);
                let _ = stream.write_all(msg.as_bytes());
            }
        }
    }
}

pub fn start_local_proxy(adapter_name: Arc<RwLock<String>>) -> std::io::Result<u16> {
    start_proxy_with_dns(adapter_name, String::new())
}

pub fn start_dns_proxy(dns_provider: String) -> std::io::Result<u16> {
    let empty_adapter = Arc::new(RwLock::new(String::new()));
    start_proxy_with_dns(empty_adapter, dns_provider)
}

fn start_proxy_with_dns(
    adapter_name: Arc<RwLock<String>>,
    dns_provider: String,
) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let adapter_ref = Arc::clone(&adapter_name);
            let dns_ref = dns_provider.clone();
            thread::spawn(move || handle_client(stream, adapter_ref, dns_ref));
        }
    });
    Ok(port)
}

pub fn has_split_prefix_routes(if_index: u32) -> bool {
    if if_index == 0 {
        return false;
    }
    unsafe {
        let mut size: u32 = 0;
        let _ = GetIpForwardTable(None, &mut size, false);
        if size == 0 {
            return false;
        }
        let mut buf: Vec<u8> = vec![0; size as usize];
        let table = buf.as_mut_ptr() as *mut MIB_IPFORWARDTABLE;
        if GetIpForwardTable(Some(table), &mut size, false) != 0 {
            return false;
        }
        let count = (*table).dwNumEntries as usize;
        let rows = std::slice::from_raw_parts((*table).table.as_ptr(), count);
        for row in rows {
            if row.dwForwardIfIndex != if_index {
                continue;
            }
            let dest = Ipv4Addr::from(row.dwForwardDest.to_ne_bytes());
            let mask = Ipv4Addr::from(row.dwForwardMask.to_ne_bytes());
            if mask == Ipv4Addr::new(128, 0, 0, 0)
                && (dest == Ipv4Addr::new(0, 0, 0, 0) || dest == Ipv4Addr::new(128, 0, 0, 0))
            {
                return true;
            }
        }
    }
    false
}

pub fn set_adapter_metric_high(adapter_name: &str) -> Result<(), String> {
    run_netsh_metric(adapter_name, "500", true)
}

pub fn reset_adapter_metric_auto(adapter_name: &str) -> Result<(), String> {
    run_netsh_metric(adapter_name, "automatic", false)
}

fn run_netsh_metric(
    adapter_name: &str,
    metric_val: &str,
    delete_slash1: bool,
) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x08000000;

    let if_index = if delete_slash1 {
        list_adapters()
            .into_iter()
            .find(|a| a.name.eq_ignore_ascii_case(adapter_name))
            .map(|a| a.index)
            .unwrap_or(0)
    } else {
        0
    };

    // 1. Try directly without UAC (succeeds silently if elevated / permitted)
    let iface_arg = format!("interface=\"{}\"", adapter_name.replace('"', ""));
    let metric_arg = format!("metric={metric_val}");
    if let Ok(out) = std::process::Command::new("netsh")
        .args(["interface", "ipv4", "set", "interface", &iface_arg, &metric_arg])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
    {
        if out.status.success() {
            if delete_slash1 && if_index > 0 {
                let idx_s = if_index.to_string();
                let _ = std::process::Command::new("route")
                    .args(["delete", "0.0.0.0", "mask", "128.0.0.0", "if", &idx_s])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output();
                let _ = std::process::Command::new("route")
                    .args(["delete", "128.0.0.0", "mask", "128.0.0.0", "if", &idx_s])
                    .creation_flags(CREATE_NO_WINDOW)
                    .output();
            }
            return Ok(());
        }
    }

    // 2. Fallback: elevate via single UAC prompt
    let safe_name = adapter_name.replace('\'', "''").replace('"', "");
    let route_cleanup = if delete_slash1 && if_index > 0 {
        format!(
            "; route delete 0.0.0.0 mask 128.0.0.0 if {if_index} 2>$null; route delete 128.0.0.0 mask 128.0.0.0 if {if_index} 2>$null"
        )
    } else {
        String::new()
    };
    let inner_ps = format!(
        "netsh interface ipv4 set interface '\"{safe_name}\"' metric={metric_val}{route_cleanup}"
    );
    let ps_cmd = format!(
        "Start-Process powershell -ArgumentList '-NoProfile','-WindowStyle','Hidden','-Command','{}' -Verb RunAs -Wait",
        inner_ps.replace('\'', "''")
    );
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_cmd])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Gagal mengubah metric adapter (UAC dibatalkan atau gagal)".to_string())
    }
}

pub fn start_auto_metric_watcher<F>(adapter_name: Arc<RwLock<String>>, on_toast: F)
where
    F: Fn(String) + Send + 'static,
{
    thread::spawn(move || {
        let mut last_handled: Option<(String, String)> = None;
        loop {
            thread::sleep(Duration::from_secs(3));
            if !AUTO_METRIC_ENABLED.load(Ordering::Relaxed) {
                continue;
            }
            let target = adapter_name
                .read()
                .map(|g| g.trim().to_string())
                .unwrap_or_default();
            if target.is_empty() {
                last_handled = None;
                continue;
            }
            let target_lower = target.to_ascii_lowercase();
            let adapters = list_adapters();
            let matched = adapters.into_iter().find(|a| {
                a.name.eq_ignore_ascii_case(&target)
                    || a.name.to_ascii_lowercase().contains(&target_lower)
                    || a.description.to_ascii_lowercase().contains(&target_lower)
            });
            match matched {
                Some(a) if a.is_up && a.ipv4.is_some() => {
                    let ip = a.ipv4.unwrap_or_default();
                    let slash1 = has_split_prefix_routes(a.index);
                    if a.metric >= 500 && !slash1 {
                        last_handled = Some((a.name, ip));
                        continue;
                    }
                    let key = (a.name.clone(), ip);
                    if last_handled.as_ref() != Some(&key) {
                        last_handled = Some(key);
                        if set_adapter_metric_high(&a.name).is_ok() {
                            clear_adapter_cache();
                            on_toast(format!(
                                "🛡️ Adapter '{}' otomatis diatur ke Metric 500 (khusus PhyBrowser)",
                                a.name
                            ));
                        }
                    }
                }
                _ => {
                    last_handled = None;
                }
            }
        }
    });
}

pub fn get_split_tunnel_status(selected_adapter: &str) -> SplitTunnelStatus {
    let target = selected_adapter.trim();
    if target.is_empty() {
        return SplitTunnelStatus {
            configured: false,
            vpn_up: false,
            vpn_name: String::new(),
            vpn_ip: String::new(),
            vpn_metric: 0,
            normal_name: String::new(),
            normal_metric: 0,
            metric_500_active: false,
            has_slash1_routes: false,
            outside_normal: false,
        };
    }
    let target_lower = target.to_ascii_lowercase();
    if let Ok(guard) = SPLIT_STATUS_CACHE.lock() {
        if let Some((cached_target, ts, status)) = guard.as_ref() {
            if cached_target == &target_lower && ts.elapsed() < Duration::from_secs(10) {
                return status.clone();
            }
        }
    }
    let adapters = list_adapters();
    let vpn = adapters.iter().find(|a| {
        a.name.eq_ignore_ascii_case(target)
            || a.name.to_ascii_lowercase().contains(&target_lower)
            || a.description.to_ascii_lowercase().contains(&target_lower)
    });
    let vpn_name_matched = vpn.map(|a| a.name.clone()).unwrap_or_else(|| target.to_string());
    let vpn_if_index = vpn.map(|a| a.index).unwrap_or(0);
    let vpn_up = vpn.is_some_and(|a| a.is_up && a.ipv4.is_some());
    let vpn_ip = vpn.and_then(|a| a.ipv4.clone()).unwrap_or_default();
    let vpn_metric = vpn.map(|a| a.metric).unwrap_or(0);
    let has_slash1_routes = vpn_up && has_split_prefix_routes(vpn_if_index);

    // Best non-VPN active adapter (lowest metric among other UP adapters with IPv4)
    let normal = adapters
        .iter()
        .filter(|a| a.is_up && a.ipv4.is_some() && a.name != vpn_name_matched)
        .min_by_key(|a| a.metric);
    let normal_name = normal.map(|a| a.name.clone()).unwrap_or_default();
    let normal_metric = normal.map(|a| a.metric).unwrap_or(0);

    let metric_500_active = vpn_up && vpn_metric >= 500;
    let outside_normal =
        metric_500_active && !has_slash1_routes && !normal_name.is_empty() && normal_metric < vpn_metric;

    let status = SplitTunnelStatus {
        configured: true,
        vpn_up,
        vpn_name: vpn_name_matched,
        vpn_ip,
        vpn_metric,
        normal_name,
        normal_metric,
        metric_500_active,
        has_slash1_routes,
        outside_normal,
    };
    if let Ok(mut guard) = SPLIT_STATUS_CACHE.lock() {
        *guard = Some((target_lower, Instant::now(), status.clone()));
    }
    status
}
