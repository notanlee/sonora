use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemorySnapshot {
    pub main_working_set_bytes: u64,
    pub main_private_bytes: u64,
    pub webview_process_count: usize,
    pub webview_total_working_set_bytes: u64,
    pub webview_total_private_bytes: u64,
}

#[cfg(target_os = "windows")]
pub fn sample_memory_snapshot() -> MemorySnapshot {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_VM_READ,
    };

    unsafe fn query_process_memory(handle: HANDLE) -> Option<(u64, u64)> {
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX::default();
        let cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        pmc.cb = cb;
        let ok = K32GetProcessMemoryInfo(
            handle,
            (&mut pmc as *mut PROCESS_MEMORY_COUNTERS_EX).cast::<PROCESS_MEMORY_COUNTERS>(),
            cb,
        );
        if ok.as_bool() {
            Some((pmc.WorkingSetSize as u64, pmc.PrivateUsage as u64))
        } else {
            None
        }
    }

    let (main_working_set_bytes, main_private_bytes) = unsafe {
        let current = GetCurrentProcess();
        query_process_memory(current).unwrap_or((0, 0))
    };

    let current_pid = unsafe { GetCurrentProcessId() };

    // Build parent -> children adjacency list and PID -> exe name map from ToolHelp32.
    let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut exe_by_pid: HashMap<u32, String> = HashMap::new();

    unsafe {
        if let Ok(snapshot) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut entry = PROCESSENTRY32W {
                dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };

            if Process32FirstW(snapshot, &mut entry).is_ok() {
                loop {
                    let pid = entry.th32ProcessID;
                    let parent_pid = entry.th32ParentProcessID;
                    let end = entry
                        .szExeFile
                        .iter()
                        .position(|&c| c == 0)
                        .unwrap_or(entry.szExeFile.len());
                    let exe_name = String::from_utf16_lossy(&entry.szExeFile[..end]);
                    exe_by_pid.insert(pid, exe_name);
                    if pid != parent_pid {
                        children_by_parent.entry(parent_pid).or_default().push(pid);
                    }

                    if Process32NextW(snapshot, &mut entry).is_err() {
                        break;
                    }
                }
            }
            let _ = CloseHandle(snapshot);
        }
    }

    let mut webview_pids: Vec<u32> = Vec::new();
    let mut visited: HashSet<u32> = HashSet::new();
    let mut queue: VecDeque<u32> = VecDeque::new();
    visited.insert(current_pid);
    queue.push_back(current_pid);

    while let Some(pid) = queue.pop_front() {
        if let Some(children) = children_by_parent.get(&pid) {
            for &child_pid in children {
                if visited.insert(child_pid) {
                    if let Some(name) = exe_by_pid.get(&child_pid) {
                        if name.eq_ignore_ascii_case("msedgewebview2.exe") {
                            webview_pids.push(child_pid);
                        }
                    }
                    queue.push_back(child_pid);
                }
            }
        }
    }

    let mut webview_process_count = 0usize;
    let mut webview_total_working_set_bytes = 0u64;
    let mut webview_total_private_bytes = 0u64;

    for pid in webview_pids {
        unsafe {
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ, false, pid)
                .or_else(|_| OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid));
            if let Ok(h) = handle {
                if let Some((ws, priv_bytes)) = query_process_memory(h) {
                    webview_process_count += 1;
                    webview_total_working_set_bytes =
                        webview_total_working_set_bytes.saturating_add(ws);
                    webview_total_private_bytes =
                        webview_total_private_bytes.saturating_add(priv_bytes);
                }
                let _ = CloseHandle(h);
            }
        }
    }

    MemorySnapshot {
        main_working_set_bytes,
        main_private_bytes,
        webview_process_count,
        webview_total_working_set_bytes,
        webview_total_private_bytes,
    }
}

#[cfg(not(target_os = "windows"))]
pub fn sample_memory_snapshot() -> MemorySnapshot {
    MemorySnapshot::default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_memory_snapshot_reports_nonzero_main_process_memory() {
        let snap = sample_memory_snapshot();
        assert!(
            snap.main_working_set_bytes > 0,
            "main_working_set_bytes must be > 0, got {}",
            snap.main_working_set_bytes
        );
        assert!(
            snap.main_private_bytes > 0,
            "main_private_bytes must be > 0, got {}",
            snap.main_private_bytes
        );
    }
}
