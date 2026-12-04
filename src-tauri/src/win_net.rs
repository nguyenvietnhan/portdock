use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, FALSE, NO_ERROR};
use windows_sys::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCP6TABLE_OWNER_PID, MIB_TCPROW_OWNER_PID,
    MIB_TCPTABLE_OWNER_PID, TCP_TABLE_OWNER_PID_LISTENER,
};
use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};

#[derive(Debug, Clone)]
pub struct RawListeningPort {
    pub pid: u32,
    pub port: u16,
    pub local_addr: String,
    pub protocol: String,
    pub bind_addrs: Vec<String>,
    pub is_lan_exposed: bool,
}

pub fn is_lan_addr(addr: &str) -> bool {
    if let Ok(ip) = addr.parse::<IpAddr>() {
        return match ip {
            IpAddr::V4(v4) => !v4.is_loopback(),
            IpAddr::V6(v6) => {
                if v6.is_loopback() {
                    return false;
                }
                let segs = v6.segments();
                if segs[..6] == [0, 0, 0, 0, 0, 0xffff] {
                    let mapped = Ipv4Addr::new(
                        (segs[6] >> 8) as u8,
                        segs[6] as u8,
                        (segs[7] >> 8) as u8,
                        segs[7] as u8,
                    );
                    !mapped.is_loopback()
                } else {
                    true
                }
            }
        };
    }
    !matches!(addr, "127.0.0.1" | "::1" | "::ffff:127.0.0.1")
}

pub fn preferred_url(port: u16, local_addr: &str) -> String {
    if matches!(
        local_addr,
        "127.0.0.1" | "::1" | "0.0.0.0" | "::" | "::ffff:127.0.0.1" | ""
    ) {
        format!("http://localhost:{}", port)
    } else if local_addr.contains(':') {
        format!("http://[{}]:{}", local_addr, port)
    } else {
        format!("http://{}:{}", local_addr, port)
    }
}

fn query_tcp_table_v4() -> Vec<RawListeningPort> {
    let mut result = Vec::new();
    let mut size: u32 = 0;

    unsafe {
        let rc = GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            FALSE,
            AF_INET as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
        if rc != ERROR_INSUFFICIENT_BUFFER && rc != NO_ERROR {
            return result;
        }
        if size < std::mem::size_of::<u32>() as u32 {
            return result;
        }

        // Allocate u32 words so MIB_TCPTABLE_OWNER_PID alignment (>= 4 bytes) is always sound
        let mut buf: Vec<u32> = Vec::new();
        let mut ok = false;
        for _ in 0..8 {
            let words = (size as usize).div_ceil(std::mem::size_of::<u32>());
            buf.resize(words, 0);
            let rc = GetExtendedTcpTable(
                buf.as_mut_ptr() as *mut c_void,
                &mut size,
                FALSE,
                AF_INET as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            );
            if rc == NO_ERROR {
                ok = true;
                break;
            }
            if rc != ERROR_INSUFFICIENT_BUFFER {
                return result;
            }
        }
        if !ok {
            return result;
        }

        let byte_len = buf.len() * std::mem::size_of::<u32>();
        if byte_len < std::mem::size_of::<MIB_TCPTABLE_OWNER_PID>() {
            return result;
        }

        let table_ptr = buf.as_ptr() as *const MIB_TCPTABLE_OWNER_PID;
        let count = (*table_ptr).dwNumEntries as usize;
        let rows_ptr = std::ptr::addr_of!((*table_ptr).table) as *const MIB_TCPROW_OWNER_PID;
        let header_offset = (rows_ptr as usize).saturating_sub(buf.as_ptr() as usize);
        let max_rows = byte_len
            .saturating_sub(header_offset)
            / std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
        let safe_count = count.min(max_rows);
        let rows = std::slice::from_raw_parts(rows_ptr, safe_count);

        for row in rows {
            let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
            if port == 0 {
                continue;
            }
            let addr = Ipv4Addr::from(row.dwLocalAddr.to_ne_bytes()).to_string();
            let lan = is_lan_addr(&addr);
            result.push(RawListeningPort {
                pid: row.dwOwningPid,
                port,
                bind_addrs: vec![addr.clone()],
                local_addr: addr,
                protocol: "IPv4".to_string(),
                is_lan_exposed: lan,
            });
        }
    }

    result
}

fn query_tcp_table_v6() -> Vec<RawListeningPort> {
    let mut result = Vec::new();
    let mut size: u32 = 0;

    unsafe {
        let rc = GetExtendedTcpTable(
            std::ptr::null_mut(),
            &mut size,
            FALSE,
            AF_INET6 as u32,
            TCP_TABLE_OWNER_PID_LISTENER,
            0,
        );
        if rc != ERROR_INSUFFICIENT_BUFFER && rc != NO_ERROR {
            return result;
        }
        if size < std::mem::size_of::<u32>() as u32 {
            return result;
        }

        let mut buf: Vec<u32> = Vec::new();
        let mut ok = false;
        for _ in 0..8 {
            let words = (size as usize).div_ceil(std::mem::size_of::<u32>());
            buf.resize(words, 0);
            let rc = GetExtendedTcpTable(
                buf.as_mut_ptr() as *mut c_void,
                &mut size,
                FALSE,
                AF_INET6 as u32,
                TCP_TABLE_OWNER_PID_LISTENER,
                0,
            );
            if rc == NO_ERROR {
                ok = true;
                break;
            }
            if rc != ERROR_INSUFFICIENT_BUFFER {
                return result;
            }
        }
        if !ok {
            return result;
        }

        let byte_len = buf.len() * std::mem::size_of::<u32>();
        if byte_len < std::mem::size_of::<MIB_TCP6TABLE_OWNER_PID>() {
            return result;
        }

        let table_ptr = buf.as_ptr() as *const MIB_TCP6TABLE_OWNER_PID;
        let count = (*table_ptr).dwNumEntries as usize;
        let rows_ptr = std::ptr::addr_of!((*table_ptr).table) as *const MIB_TCP6ROW_OWNER_PID;
        let header_offset = (rows_ptr as usize).saturating_sub(buf.as_ptr() as usize);
        let max_rows = byte_len
            .saturating_sub(header_offset)
            / std::mem::size_of::<MIB_TCP6ROW_OWNER_PID>();
        let safe_count = count.min(max_rows);
        let rows = std::slice::from_raw_parts(rows_ptr, safe_count);

        for row in rows {
            let port = u16::from_be((row.dwLocalPort & 0xFFFF) as u16);
            if port == 0 {
                continue;
            }
            let addr = Ipv6Addr::from(row.ucLocalAddr).to_string();
            let lan = is_lan_addr(&addr);
            result.push(RawListeningPort {
                pid: row.dwOwningPid,
                port,
                bind_addrs: vec![addr.clone()],
                local_addr: addr,
                protocol: "IPv6".to_string(),
                is_lan_exposed: lan,
            });
        }
    }

    result
}

pub fn list_listening_tcp_ports() -> Vec<RawListeningPort> {
    let mut merged: HashMap<(u32, u16), RawListeningPort> = HashMap::new();

    for entry in query_tcp_table_v4().into_iter().chain(query_tcp_table_v6()) {
        merged
            .entry((entry.pid, entry.port))
            .and_modify(|existing| {
                if !existing.protocol.contains(&entry.protocol) {
                    existing.protocol = "IPv4/IPv6".to_string();
                }
                existing.is_lan_exposed = existing.is_lan_exposed || entry.is_lan_exposed;
                for addr in &entry.bind_addrs {
                    if !existing.bind_addrs.contains(addr) {
                        existing.bind_addrs.push(addr.clone());
                    }
                }
                // Prefer readable IPv4 address over IPv6 "::" or "::1"
                let existing_is_v6 = existing.local_addr.contains(':');
                let new_is_v4 = !entry.local_addr.contains(':');
                if existing_is_v6 && new_is_v4 {
                    existing.local_addr = entry.local_addr.clone();
                }
            })
            .or_insert(entry);
    }

    let mut list: Vec<RawListeningPort> = merged.into_values().collect();
    list.sort_by(|a, b| a.port.cmp(&b.port).then_with(|| a.pid.cmp(&b.pid)));
    list
}

pub fn find_ports_for_pids(pids: &HashSet<u32>) -> Vec<RawListeningPort> {
    list_listening_tcp_ports()
        .into_iter()
        .filter(|p| pids.contains(&p.pid))
        .collect()
}

pub fn is_port_listening(port: u16) -> bool {
    query_tcp_table_v4().iter().any(|p| p.port == port)
        || query_tcp_table_v6().iter().any(|p| p.port == port)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn test_detects_ipv4_and_ipv6_listeners() {
        let v4 = TcpListener::bind("127.0.0.1:0").expect("bind ipv4 loopback");
        let v4_port = v4.local_addr().unwrap().port();

        let v6_opt = TcpListener::bind("[::1]:0").ok();
        let v6_port = v6_opt.as_ref().map(|l| l.local_addr().unwrap().port());

        let pid = std::process::id();
        let ports = list_listening_tcp_ports();

        assert!(
            ports.iter().any(|p| p.pid == pid && p.port == v4_port),
            "Expected IPv4 port {} owned by pid {}",
            v4_port,
            pid
        );
        assert!(is_port_listening(v4_port));

        let own_set = HashSet::from([pid]);
        let own_ports = find_ports_for_pids(&own_set);
        assert!(own_ports.iter().any(|p| p.port == v4_port));

        if let Some(p6) = v6_port {
            assert!(
                ports.iter().any(|p| p.pid == pid && p.port == p6),
                "Expected IPv6 port {} owned by pid {}",
                p6,
                pid
            );
            assert!(is_port_listening(p6));
        }
    }

    #[test]
    fn test_preferred_url_and_lan_detection() {
        assert!(!is_lan_addr("127.0.0.1"));
        assert!(!is_lan_addr("127.0.0.2"));
        assert!(!is_lan_addr("::1"));
        assert!(!is_lan_addr("::ffff:127.0.0.1"));
        assert!(is_lan_addr("0.0.0.0"));
        assert!(is_lan_addr("::"));
        assert!(is_lan_addr("192.168.1.42"));

        assert_eq!(preferred_url(5173, "127.0.0.1"), "http://localhost:5173");
        assert_eq!(preferred_url(5173, "0.0.0.0"), "http://localhost:5173");
        assert_eq!(preferred_url(5173, "::1"), "http://localhost:5173");
        assert_eq!(preferred_url(8080, "192.168.1.42"), "http://192.168.1.42:8080");
        assert_eq!(preferred_url(8080, "fe80::1"), "http://[fe80::1]:8080");
    }
}
