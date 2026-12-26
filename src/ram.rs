use std::collections::{HashSet, VecDeque};
use std::mem::size_of;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};

#[derive(Debug, Clone, Copy)]
pub struct RamStats {
    pub total_mb: u64,
    pub shell_mb: u64,
    pub webview_mb: u64,
    pub process_count: u32,
}

/// Reads the process's PrivateUsage (Private Bytes, excluding shared DLLs like msedge.dll
/// so multi-process WebView2 memory is not double-counted).
fn process_private_bytes(pid: u32) -> u64 {
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid)
        else {
            return 0;
        };
        let mut pmc_ex = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        let ok = GetProcessMemoryInfo(
            handle,
            (&mut pmc_ex as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            pmc_ex.cb,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if ok {
            pmc_ex.PrivateUsage as u64
        } else {
            0
        }
    }
}

/// Measures the private RAM of the PhyBrowser main process plus all
/// descendant child processes (WebView2 renderer, GPU, network, etc.).
pub fn measure_browser_ram() -> RamStats {
    let root_pid = std::process::id();
    let mut edges: Vec<(u32, u32)> = Vec::with_capacity(256);

    unsafe {
        if let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            if Process32FirstW(snap, &mut entry).is_ok() {
                loop {
                    edges.push((entry.th32ParentProcessID, entry.th32ProcessID));
                    if Process32NextW(snap, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snap);
        }
    }

    edges.sort_unstable_by_key(|&(ppid, _)| ppid);

    let mut visited = HashSet::with_capacity(32);
    let mut queue = VecDeque::with_capacity(32);
    visited.insert(root_pid);
    queue.push_back(root_pid);

    while let Some(pid) = queue.pop_front() {
        let start = edges.partition_point(|&(ppid, _)| ppid < pid);
        for &(ppid, kid) in &edges[start..] {
            if ppid != pid {
                break;
            }
            if visited.insert(kid) {
                queue.push_back(kid);
            }
        }
    }

    let shell_bytes = process_private_bytes(root_pid);
    let mut webview_bytes: u64 = 0;
    let mut count: u32 = 1;

    for &pid in &visited {
        if pid != root_pid {
            let b = process_private_bytes(pid);
            if b > 0 {
                webview_bytes += b;
                count += 1;
            }
        }
    }

    let total_bytes = shell_bytes + webview_bytes;
    const MB: u64 = 1024 * 1024;
    RamStats {
        total_mb: (total_bytes + MB / 2) / MB,
        shell_mb: (shell_bytes + MB / 2) / MB,
        webview_mb: (webview_bytes + MB / 2) / MB,
        process_count: count,
    }
}
