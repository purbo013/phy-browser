use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream, ToSocketAddrs};
use std::os::windows::io::FromRawSocket;
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::Win32::NetworkManagement::IpHelper::{
    GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
    IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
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
}

#[derive(Debug, Clone)]
struct CachedAdapter {
    fetched_at: Instant,
    query: String,
    index: u32,
    ipv4: Ipv4Addr,
}

static ADAPTER_CACHE: Mutex<Option<CachedAdapter>> = Mutex::new(None);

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

pub fn clear_adapter_cache() {
    if let Ok(mut guard) = ADAPTER_CACHE.lock() {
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

fn connect_target(host_port: &str, adapter_name: &Arc<RwLock<String>>) -> std::io::Result<TcpStream> {
    let addrs: Vec<SocketAddrV4> = host_port
        .to_socket_addrs()?
        .filter_map(|a| match a {
            SocketAddr::V4(v4) => Some(v4),
            SocketAddr::V6(_) => None,
        })
        .collect();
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

fn handle_client(mut stream: TcpStream, adapter_name: Arc<RwLock<String>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
    let Ok(cloned) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(cloned);

    let mut request_line = String::new();
    if reader.read_line(&mut request_line).unwrap_or(0) == 0 {
        return;
    }
    let parts: Vec<&str> = request_line.trim_end().split_whitespace().collect();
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
        match connect_target(&host_port, &adapter_name) {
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
                    let lower = h.to_lowercase();
                    lower.strip_prefix("host:").map(|_| h[5..].trim().to_string())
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

        match connect_target(&host_port, &adapter_name) {
            Ok(mut remote) => {
                let mut req_buf = format!("{method} {path} {version}\r\n");
                for h in &headers {
                    if !h.to_lowercase().starts_with("proxy-connection:") {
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
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    thread::spawn(move || {
        for conn in listener.incoming() {
            if let Ok(stream) = conn {
                let adapter_ref = Arc::clone(&adapter_name);
                thread::spawn(move || handle_client(stream, adapter_ref));
            }
        }
    });
    Ok(port)
}

pub fn set_adapter_metric_high(adapter_name: &str) -> Result<(), String> {
    let safe_name = adapter_name.replace('\'', "''");
    let ps_cmd = format!(
        "Start-Process netsh -ArgumentList 'interface','ipv4','set','interface','\"{safe_name}\"','metric=500' -Verb RunAs -Wait"
    );
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-Command", &ps_cmd])
        .status()
        .map_err(|e| e.to_string())?;
    if status.success() {
        Ok(())
    } else {
        Err("Gagal mengubah metric adapter (UAC dibatalkan atau gagal)".to_string())
    }
}
