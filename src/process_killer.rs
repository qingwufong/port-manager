use tracing::info;
use windows::Win32::Foundation::{CloseHandle, FALSE};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, TCP_TABLE_OWNER_PID_ALL, MIB_TCPROW_OWNER_PID,
};
use windows::Win32::Networking::WinSock::{AF_INET, AF_INET6};
use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};
use windows::Win32::NetworkManagement::IpHelper::MIB_TCP6ROW_OWNER_PID;

#[repr(C)]
struct MibTcpTableOwnerPid {
    num_entries: u32,
    table: [MIB_TCPROW_OWNER_PID; 0],
}

#[repr(C)]
struct MibTcp6TableOwnerPid {
    num_entries: u32,
    table: [MIB_TCP6ROW_OWNER_PID; 0],
}

/// 查找占用指定端口的进程 PID
/// 返回 Option<u32>，None 表示端口未被占用
pub fn find_pid_on_port(port: u16) -> Option<u32> {
    get_pid_by_port_v4(port).ok().or_else(|| get_pid_by_port_v6(port).ok())
}

/// 终止占用指定端口的进程
pub fn kill_process_on_port(port: u16) -> Result<u32, String> {
    info!("检查端口 {} 占用情况...", port);

    // 先尝试 IPv4
    if let Ok(pid) = get_pid_by_port_v4(port) {
        info!("端口 {} 被 PID {} 占用 (IPv4)", port, pid);
        kill_process(pid)?;
        info!("已终止进程 PID: {}", pid);
        return Ok(pid);
    }

    // 再尝试 IPv6
    if let Ok(pid) = get_pid_by_port_v6(port) {
        info!("端口 {} 被 PID {} 占用 (IPv6)", port, pid);
        kill_process(pid)?;
        info!("已终止进程 PID: {}", pid);
        return Ok(pid);
    }

    Err(format!("端口 {} 未被占用", port))
}

fn get_pid_by_port_v4(port: u16) -> Result<u32, String> {
    let mut size = 0;

    unsafe {
        // 第一次调用获取所需缓冲区大小
        let result = GetExtendedTcpTable(
            None,
            &mut size,
            FALSE,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );

        if result != 0 && result != 122 {
            return Err(format!("GetExtendedTcpTable (IPv4) 失败: {}", result));
        }

        let mut buffer = vec![0u8; size as usize];

        // 第二次调用获取实际数据
        let result = GetExtendedTcpTable(
            Some(buffer.as_mut_ptr() as *mut _),
            &mut size,
            FALSE,
            AF_INET.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );

        if result != 0 {
            return Err(format!("GetExtendedTcpTable (IPv4) 失败: {}", result));
        }

        // 安全地解析 TCP 表
        let table_ptr = buffer.as_ptr() as *const MibTcpTableOwnerPid;
        let num_entries = (*table_ptr).num_entries as usize;

        let entries = std::slice::from_raw_parts(
            &(*table_ptr).table as *const MIB_TCPROW_OWNER_PID,
            num_entries,
        );

        for row in entries {
            // 只查找监听状态 (MIB_TCP_STATE_LISTEN = 2)
            if row.dwState != 2 {
                continue;
            }

            // Windows 中端口是以网络字节序存储的，需要转换为主机字节序
            let local_port = u16::from_be(row.dwLocalPort as u16);

            if local_port == port {
                return Ok(row.dwOwningPid);
            }
        }
    }

    Err("IPv4 未找到".to_string())
}

fn get_pid_by_port_v6(port: u16) -> Result<u32, String> {
    let mut size = 0;

    unsafe {
        // 第一次调用获取所需缓冲区大小
        let result = GetExtendedTcpTable(
            None,
            &mut size,
            FALSE,
            AF_INET6.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );

        if result != 0 && result != 122 {
            return Err(format!("GetExtendedTcpTable (IPv6) 失败: {}", result));
        }

        let mut buffer = vec![0u8; size as usize];

        // 第二次调用获取实际数据
        let result = GetExtendedTcpTable(
            Some(buffer.as_mut_ptr() as *mut _),
            &mut size,
            FALSE,
            AF_INET6.0 as u32,
            TCP_TABLE_OWNER_PID_ALL,
            0,
        );

        if result != 0 {
            return Err(format!("GetExtendedTcpTable (IPv6) 失败: {}", result));
        }

        // 安全地解析 TCP6 表
        let table_ptr = buffer.as_ptr() as *const MibTcp6TableOwnerPid;
        let num_entries = (*table_ptr).num_entries as usize;

        let entries = std::slice::from_raw_parts(
            &(*table_ptr).table as *const MIB_TCP6ROW_OWNER_PID,
            num_entries,
        );

        for row in entries {
            // 只查找监听状态 (MIB_TCP_STATE_LISTEN = 2)
            if row.dwState != 2 {
                continue;
            }

            // Windows 中端口是以网络字节序存储的，需要转换为主机字节序
            let local_port = u16::from_be(row.dwLocalPort as u16);

            if local_port == port {
                return Ok(row.dwOwningPid);
            }
        }
    }

    Err("IPv6 未找到".to_string())
}

fn kill_process(pid: u32) -> Result<(), String> {
    unsafe {
        let handle = OpenProcess(PROCESS_TERMINATE, false, pid)
            .map_err(|e| format!("无法打开进程 PID {}: {}", pid, e))?;

        if handle.is_invalid() {
            return Err(format!("无法打开进程 PID {}", pid));
        }

        TerminateProcess(handle, 1).map_err(|e| format!("终止进程失败 PID {}: {}", pid, e))?;
        let _ = CloseHandle(handle);
    }

    Ok(())
}
