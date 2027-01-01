/*
 * Copyright (c) 2026-2027 iCerya
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *     http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */
use crate::{OrionError, Result};
use std::process::{Command, Output};

#[derive(Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PortEntry {
    pub port: u16,
    pub protocol: String,
    pub pid: u32,
    pub process_name: String,
    pub local_addr: String,
    pub state: String,
}

fn entry(protocol: &str, endpoint: &str, pid: u32, name: &str) -> Option<PortEntry> {
    let (addr, port) = endpoint.rsplit_once(':')?;
    Some(PortEntry {
        port: port.parse().ok()?,
        protocol: protocol.into(),
        pid,
        process_name: name.into(),
        local_addr: addr.trim_matches(['[', ']']).into(),
        state: if protocol == "TCP" {
            "LISTEN"
        } else {
            "UNCONN"
        }
        .into(),
    })
}

#[cfg(any(test, unix))]
fn parse_lsof(data: &str) -> Vec<PortEntry> {
    data.lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            let i = fields.iter().rposition(|s| matches!(*s, "TCP" | "UDP"))?;
            let addr = *fields.get(i + 1)?;
            if addr.contains("->") || (fields[i] == "TCP" && fields.last() != Some(&"(LISTEN)")) {
                return None;
            }
            entry(
                fields[i],
                addr,
                fields.get(1)?.parse().ok()?,
                &fields[0].replace("\\x20", " "),
            )
        })
        .collect()
}

#[cfg(any(test, target_os = "linux"))]
fn parse_ss(data: &str) -> Vec<PortEntry> {
    let mut rows = Vec::new();
    for line in data.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        let (protocol, addr) = match fields.as_slice() {
            ["tcp" | "tcp6", "LISTEN", _, _, addr, ..] => ("TCP", *addr),
            ["udp" | "udp6", "UNCONN", _, _, addr, ..] => ("UDP", *addr),
            _ => continue,
        };
        let before = rows.len();
        for owner in line.split("(\"").skip(1) {
            if let Some((name, rest)) = owner.split_once("\",pid=")
                && let Ok(pid) = rest.split(',').next().unwrap_or_default().parse()
            {
                rows.extend(entry(protocol, addr, pid, name));
            }
        }
        // Unprivileged ss can hide owners. PID zero is never actionable.
        if rows.len() == before {
            rows.extend(entry(protocol, addr, 0, ""));
        }
    }
    rows
}

#[cfg(any(test, windows))]
fn parse_netstat(data: &str, tasks: &str) -> Vec<PortEntry> {
    let names: std::collections::HashMap<u32, _> = tasks
        .lines()
        .filter_map(|line| {
            let mut fields = line.trim().trim_matches('"').split("\",\"");
            let name = fields.next()?;
            Some((fields.next()?.parse().ok()?, name))
        })
        .collect();
    data.lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split_whitespace().collect();
            let (protocol, addr, pid) = match fields.as_slice() {
                ["TCP", addr, _, "LISTENING", pid] => ("TCP", *addr, *pid),
                ["UDP", addr, _, pid] => ("UDP", *addr, *pid),
                _ => return None,
            };
            let pid = pid.parse().ok()?;
            entry(
                protocol,
                addr,
                pid,
                names.get(&pid).copied().unwrap_or_default(),
            )
        })
        .collect()
}

fn checked(output: Output) -> Result<String> {
    if !output.status.success() {
        return Err(OrionError::Other(format!(
            "{}: {}",
            output.status,
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(unix)]
fn listeners() -> Result<Vec<PortEntry>> {
    #[cfg(target_os = "linux")]
    match Command::new("ss").arg("-tulnp").output() {
        Ok(out) => return Ok(parse_ss(&checked(out)?)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        Err(e) => return Err(e.into()),
    }
    let mut rows = Vec::new();
    for args in [&["-nP", "-iTCP", "-sTCP:LISTEN"][..], &["-nP", "-iUDP"]] {
        let out = Command::new("lsof").args(args).output()?;
        if out.status.code() == Some(1) && out.stderr.is_empty() && out.stdout.is_empty() {
            continue;
        }
        rows.extend(parse_lsof(&checked(out)?));
    }
    Ok(rows)
}

#[cfg(windows)]
fn listeners() -> Result<Vec<PortEntry>> {
    let sockets = checked(Command::new("netstat").arg("-ano").output()?)?;
    let tasks = checked(
        Command::new("tasklist")
            .args(["/FO", "CSV", "/NH"])
            .output()?,
    )?;
    Ok(parse_netstat(&sockets, &tasks))
}

pub fn list_listening_ports() -> Result<Vec<PortEntry>> {
    let mut rows = listeners()?;
    rows.sort_by(|a, b| (a.port, &a.protocol, a.pid).cmp(&(b.port, &b.protocol, b.pid)));
    rows.dedup_by(|a, b| a.port == b.port && a.protocol == b.protocol && a.pid == b.pid);
    Ok(rows)
}

pub fn kill_process(pid: u32) -> Result<()> {
    // A signed PID overflow can turn a Unix signal into a process group signal.
    if pid <= 1 || pid == std::process::id() || (cfg!(unix) && pid > i32::MAX as u32) {
        return Err(OrionError::InvalidInput(format!(
            "protected or invalid PID {pid}"
        )));
    }
    #[cfg(unix)]
    let out = Command::new("/bin/kill")
        .args(["-TERM", &pid.to_string()])
        .output()?;
    #[cfg(windows)]
    let out = Command::new("taskkill")
        .args(["/PID", &pid.to_string(), "/F"])
        .output()?;
    checked(out).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn lsof_rows() {
        let rows = parse_lsof(
            "COMMAND PID USER FD TYPE DEVICE SIZE/OFF NODE NAME\napp 42 me 5u IPv6 0x0 0t0 TCP [::1]:9000 (LISTEN)\ndns 43 me 6u IPv4 0x0 0t0 UDP *:53\nclient 44 me 7u IPv4 0x0 0t0 UDP *:123->host:53",
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (&*rows[0].local_addr, rows[0].port, rows[0].pid),
            ("::1", 9000, 42)
        );
        assert_eq!(rows[1].protocol, "UDP");
    }
    #[test]
    fn ss_rows() {
        let rows = parse_ss(
            r#"tcp LISTEN 0 128 0.0.0.0:80 0.0.0.0:* users:(("web server",pid=12,fd=5),("web",pid=13,fd=5))
udp UNCONN 0 0 [::]:53 [::]:*"#,
        );
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].process_name, "web server");
        assert_eq!(rows[1].pid, 13);
        assert_eq!(rows[2].pid, 0);
    }
    #[test]
    fn netstat_rows() {
        let rows = parse_netstat(
            "TCP [::]:80 [::]:0 LISTENING 42\nTCP a:1 b:2 ESTABLISHED 43\nUDP 0.0.0.0:53 *:* 42",
            r#""My App.exe","42","Console","1","12,000 K""#,
        );
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].process_name, "My App.exe");
        assert_eq!(rows[1].port, 53);
    }
    #[cfg(target_os = "macos")]
    #[test]
    fn finds_loopback_listener() {
        let socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = socket.local_addr().unwrap().port();
        let rows = list_listening_ports().unwrap();
        assert!(rows.windows(2).all(|pair| pair[0].port <= pair[1].port));
        assert_eq!(
            rows.iter()
                .filter(|r| r.port == port && r.protocol == "TCP" && r.pid == std::process::id())
                .count(),
            1
        );
    }

    #[test]
    fn protected_pids() {
        for pid in [0, 1, std::process::id()] {
            assert!(matches!(
                kill_process(pid),
                Err(OrionError::InvalidInput(_))
            ));
        }
    }
}
