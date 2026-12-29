//! Opt-in, foreground-only Tailscale Serve for the owner's Studio generation.
//! No ACL edits, persistent routes, reset, global stop or CLI output in diagnostics.
use super::vault::retried;
use serde_json::{Value, json};
use std::{
    fs::{File, OpenOptions},
    io::{Read, pipe},
    net::{IpAddr, Ipv4Addr},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows::Win32::NetworkManagement::IpHelper::{
    GetExtendedTcpTable, MIB_TCP_STATE_LISTEN, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
    TCP_TABLE_OWNER_PID_ALL,
};
use windows_sys::Win32::{
    Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT},
    Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ,
    },
    System::{JobObjects::*, Pipes::PeekNamedPipe, Threading::*},
};

const PORT: u16 = 10443;
const INSTALL: &str = r"C:\Program Files\Tailscale";
const CLI: &str = r"C:\Program Files\Tailscale\tailscale.exe";
const HASH: &str = "2d123260f8bcdcdb8bf25b0275abbcf3a65e1622b99a74db8d2be1e8b195c935";
const VERSION: &str = "L’accès mobile demande Tailscale 1.106.4 installé sur ce PC.";
const RECEIPT: &str = "Tailscale n’a pas donné son état à temps.";
const OWNER: &str = "Vérifie Tailscale, son HTTPS et ton iPhone ou iPad, sans étiquette Tailscale.";
const SCOPE: &str = "Seul ton iPhone ou iPad doit atteindre ce PC sur le port TCP 10443. Vérifie les règles de Tailscale.";
const BUSY: &str = "Une autre liaison tient encore l’adresse de l’iPhone. L’accès reste fermé.";
const STOPPED: &str = "Le partage temporaire de Tailscale s’est arrêté.";
const MAPPING: &str = "La route HTTPS privée n’a pas pu être vérifiée (Serve).";
pub(super) const CLEANUP: &str =
    "Fermeture non confirmée. Vérifie Tailscale Serve avant de relancer.";
const WAIT: Duration = Duration::from_secs(4);
const PHONES: usize = 4;
type Check<T> = Result<T, &'static str>;

#[derive(PartialEq)]
struct Identity {
    origin: String,
    owner: u64,
    node: String,
    // Téléphones et tablettes du propriétaire, triés pour comparer deux lectures.
    phones: Vec<(String, Ipv4Addr)>,
    pc_ip: Ipv4Addr,
    local: Vec<IpAddr>,
}

fn empty(value: &Value) -> bool {
    value.is_null() || value.as_array().is_some_and(Vec::is_empty)
}

fn addresses(node: &Value) -> Check<(Ipv4Addr, Vec<IpAddr>)> {
    let ips: Vec<IpAddr> =
        serde_json::from_value(node["TailscaleIPs"].clone()).map_err(|_| OWNER)?;
    let mut v4 = ips.iter().filter_map(|ip| match ip {
        IpAddr::V4(ip) => Some(*ip),
        _ => None,
    });
    let ip = v4.next().filter(|_| v4.next().is_none()).ok_or(OWNER)?;
    Ok((ip, ips))
}

fn identity(status: &Value) -> Check<Identity> {
    let pc = &status["Self"];
    let owner = pc["UserID"].as_u64().filter(|id| *id != 0).ok_or(OWNER)?;
    let dns = pc["DNSName"].as_str().ok_or(OWNER)?.trim_end_matches('.');
    let origin = format!("https://{dns}:{PORT}");
    if status["BackendState"] != "Running"
        || !crate::mobile_origin::studio(&origin)
        || dns.split_once('.').map(|(_, suffix)| suffix) != status["MagicDNSSuffix"].as_str()
        || !status["CertDomains"]
            .as_array()
            .is_some_and(|names| names.iter().any(|name| name == dns))
    {
        return Err(OWNER);
    }
    let id = |v: &Value| {
        v["ID"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or(OWNER)
    };
    let node = id(pc)?;
    let (pc_ip, local) = addresses(pc)?;
    let mut phones = status["Peer"]
        .as_object()
        .ok_or(OWNER)?
        .values()
        .filter(|p| p["OS"] == "iOS" && p["UserID"] == owner && empty(&p["Tags"]))
        .map(|p| Ok((id(p)?, addresses(p)?.0)))
        .collect::<Check<Vec<_>>>()?;
    phones.sort();
    let twice = phones.iter().enumerate().any(|(i, (name, ip))| {
        *name == node || *ip == pc_ip || phones[..i].iter().any(|p| p.0 == *name || p.1 == *ip)
    });
    if phones.is_empty() || phones.len() > PHONES || twice {
        return Err(OWNER);
    }
    Ok(Identity {
        origin,
        owner,
        node,
        phones,
        pc_ip,
        local,
    })
}

fn exact_ip(value: &Value, ip: Ipv4Addr) -> bool {
    value
        .as_str()
        .is_some_and(|s| s.strip_suffix("/32").unwrap_or(s) == ip.to_string())
}

// Mirror tools/mobile-studio-preflight.ps1. Count ALL matching destinations,
// even those in another address family or in a different protocol rule.
fn device_only(rules: &Value, owner: &Identity) -> bool {
    let Some(rules) = rules.as_array() else {
        return false;
    };
    let mut found = false;
    for rule in rules {
        // filtertype.Match.Dsts is a nullable slice for capability grants.
        let dests = match rule.get("Dsts") {
            Some(Value::Array(dests)) => dests,
            Some(Value::Null) => continue,
            _ => return false,
        };
        for dest in dests {
            let number = |name: &str| u16::try_from(dest["Ports"][name].as_u64()?).ok();
            let (Some(first), Some(last)) = (number("First"), number("Last")) else {
                return false;
            };
            if first > last || dest["Net"].as_str().is_none_or(str::is_empty) {
                return false;
            }
            if (first..=last).contains(&PORT) {
                if found
                    || first != PORT
                    || last != PORT
                    || rule["IPProto"] != json!([6])
                    || !empty(&rule["SrcCaps"])
                    || !rule["Srcs"].as_array().is_some_and(|list| {
                        !list.is_empty()
                            && list
                                .iter()
                                .all(|ip| owner.phones.iter().any(|p| exact_ip(ip, p.1)))
                    })
                    || !exact_ip(&dest["Net"], owner.pc_ip)
                {
                    return false;
                }
                found = true;
            }
        }
    }
    found
}

fn entries<'a>(
    part: &'a Value,
    field: &str,
) -> Check<impl Iterator<Item = (&'a String, &'a Value)>> {
    let map = part.as_object().ok_or(MAPPING)?;
    Ok(map
        .get(field)
        .map(|v| v.as_object().ok_or(MAPPING))
        .transpose()?
        .into_iter()
        .flatten())
}

fn port_of(value: &str) -> Check<u16> {
    let port = value.parse::<u16>().map_err(|_| MAPPING)?;
    if port == 0 || value != port.to_string() {
        return Err(MAPPING);
    }
    Ok(port)
}

fn host_port(value: &str) -> Check<u16> {
    let (host, port) = value.rsplit_once(':').ok_or(MAPPING)?;
    if host.is_empty() {
        return Err(MAPPING);
    }
    port_of(port)
}

// Another Serve/Funnel port must not already forward to our freshly bound listener.
fn forwards_to(value: &Value, port: u16) -> bool {
    let Some(url) = value.as_str() else {
        return false;
    };
    let authority = url
        .split_once("://")
        .map_or(url, |(_, target)| target)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    authority
        .rsplit(':')
        .next()
        .and_then(|s| s.parse::<u16>().ok())
        == Some(port)
}

fn mapping(config: &Value, authority: &str, port: u16) -> Check<Option<String>> {
    let mut session = None;
    let target = format!("http://127.0.0.1:{port}");
    let foreground = entries(config, "Foreground")?.map(|(id, v)| (Some(id), v));
    let services = entries(config, "Services")?.map(|(_, v)| (None, v));
    for (index, (key, part)) in std::iter::once((None, config))
        .chain(foreground)
        .chain(services)
        .enumerate()
    {
        // ipn.ServeConfig v1.106.4 has only these maps. Services may
        // additionally specify Tun. No recursive foreground sessions.
        if !part
            .as_object()
            .ok_or(MAPPING)?
            .keys()
            .all(|k| match k.as_str() {
                "TCP" | "Web" | "AllowFunnel" => true,
                "Foreground" | "Services" => index == 0,
                "Tun" => index > 0 && key.is_none() && part["Tun"].is_boolean(),
                _ => false,
            })
        {
            return Err(MAPPING);
        }
        for (name, allowed) in entries(part, "AllowFunnel")? {
            if allowed.as_bool().ok_or(MAPPING)? && host_port(name)? == PORT {
                return Err(BUSY);
            }
        }
        for (number, tcp) in entries(part, "TCP")? {
            if port_of(number)? == PORT {
                let id = key.filter(|id| !id.is_empty()).ok_or(BUSY)?;
                if session.replace(id.clone()).is_some() {
                    return Err(BUSY);
                }
                let proxy = &part["Web"][authority]["Handlers"]["/"]["Proxy"];
                if proxy != &target && proxy != &format!("{target}/") {
                    return Err("La route HTTPS privée n’a pas pu être vérifiée (loopback port).");
                }
                if part
                    != &json!({
                        "TCP":{(number):{"HTTPS":true}},
                        "Web":{(authority):{"Handlers":{"/":{"Proxy":proxy}}}}
                    })
                {
                    return Err("La route HTTPS privée n’a pas pu être vérifiée (root handler).");
                }
            } else if !tcp.is_object() || forwards_to(&tcp["TCPForward"], port) {
                return Err(BUSY);
            }
        }
        for (name, web) in entries(part, "Web")? {
            if host_port(name)? == PORT {
                if name != authority || key.is_none() || key != session.as_ref() {
                    return Err(BUSY);
                }
            } else if entries(web, "Handlers")?
                .any(|(_, handler)| forwards_to(&handler["Proxy"], port))
            {
                return Err(BUSY);
            }
        }
    }
    Ok(session)
}

// The shell, PATH, user startup files and inherited TS_* overrides are never used.
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct Child {
    job: OwnedHandle,
    process: OwnedHandle,
}

impl Child {
    fn wait(&self, millis: u32) -> u32 {
        // SAFETY: the handle is held for the full wait.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), millis) }
    }

    fn stop(self) -> Check<()> {
        // Only our private job owns this process. Closing its last handle kills
        // the foreground watcher even when Prisme itself exits unexpectedly.
        drop(self.job);
        // Un PC très chargé tarde à retirer un processus. L’attente finit dès qu’il est parti.
        // SAFETY: the process handle stays open until the bounded wait returns.
        if unsafe { WaitForSingleObject(self.process.as_raw_handle(), WAIT.as_millis() as u32) }
            != WAIT_OBJECT_0
        {
            return Err(CLEANUP);
        }
        Ok(())
    }
}

struct Cli {
    _verified: File,
}

impl Cli {
    fn open(deadline: Instant) -> Check<Self> {
        let mut file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(CLI)
            .map_err(|_| VERSION)?;
        let meta = file.metadata().map_err(|_| VERSION)?;
        if !meta.is_file()
            || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || meta.len() != 17_952_760
        {
            return Err(VERSION);
        }
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).map_err(|_| VERSION)?;
        crate::openrgb_portable::verify(&bytes, HASH).map_err(|_| VERSION)?;
        let cli = Self { _verified: file };
        let output = cli.output("version", deadline)?;
        if std::str::from_utf8(&output)
            .ok()
            .and_then(|v| v.lines().next())
            != Some("1.106.4")
        {
            return Err(VERSION);
        }
        Ok(cli)
    }

    // Only fixed strings and a decimal u16 reach this direct CreateProcess call.
    fn launch(&self, args: &str, writer: Option<&std::io::PipeWriter>) -> Check<Child> {
        let nul = OpenOptions::new()
            .read(true)
            .write(true)
            .open("NUL")
            .map_err(|_| RECEIPT)?;
        let sink = nul.as_raw_handle();
        let output = writer.map_or(sink, AsRawHandle::as_raw_handle);
        let handles = [sink, output];
        let inherit = &handles[..if writer.is_some() { 2 } else { 1 }];
        let cli = wide(CLI);
        let cwd = wide(INSTALL);
        let mut command = wide(&format!("\"{CLI}\" {args}"));
        let env = wide("ProgramData=C:\\ProgramData\0SystemRoot=C:\\Windows\0WINDIR=C:\\Windows\0");
        // SAFETY: all handles, attribute values, aligned storage, command and
        // environment buffers live until CreateProcessW returns. Only the listed
        // stdio handles are inherited. Windows attaches the job atomically.
        unsafe {
            let raw = CreateJobObjectW(null(), null());
            if raw.is_null() {
                return Err(RECEIPT);
            }
            let job = OwnedHandle::from_raw_handle(raw);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags =
                JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE | JOB_OBJECT_LIMIT_ACTIVE_PROCESS;
            limits.BasicLimitInformation.ActiveProcessLimit = 1;
            if SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                (&raw const limits).cast(),
                size_of_val(&limits) as u32,
            ) == 0
                || inherit.iter().any(|&h| {
                    SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT) == 0
                })
            {
                return Err(RECEIPT);
            }
            let mut size = 0;
            InitializeProcThreadAttributeList(null_mut(), 2, 0, &mut size);
            let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
            let list = storage.as_mut_ptr().cast();
            if size == 0 || InitializeProcThreadAttributeList(list, 2, 0, &mut size) == 0 {
                return Err(RECEIPT);
            }
            let info = STARTUPINFOEXW {
                StartupInfo: STARTUPINFOW {
                    cb: size_of::<STARTUPINFOEXW>() as u32,
                    dwFlags: STARTF_USESTDHANDLES,
                    hStdInput: sink,
                    hStdOutput: output,
                    hStdError: sink,
                    ..Default::default()
                },
                lpAttributeList: list,
            };
            let mut process = PROCESS_INFORMATION::default();
            let ok = UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_JOB_LIST as usize,
                (&raw const raw).cast(),
                size_of_val(&raw),
                null_mut(),
                null(),
            ) != 0
                && UpdateProcThreadAttribute(
                    list,
                    0,
                    PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                    inherit.as_ptr().cast(),
                    size_of_val(inherit),
                    null_mut(),
                    null(),
                ) != 0
                && CreateProcessW(
                    cli.as_ptr(),
                    command.as_mut_ptr(),
                    null(),
                    null(),
                    1,
                    CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                    env.as_ptr().cast(),
                    cwd.as_ptr(),
                    &info.StartupInfo,
                    &mut process,
                ) != 0;
            DeleteProcThreadAttributeList(list);
            if !ok {
                return Err(RECEIPT);
            }
            drop(OwnedHandle::from_raw_handle(process.hThread));
            Ok(Child {
                job,
                process: OwnedHandle::from_raw_handle(process.hProcess),
            })
        }
    }

    fn output(&self, args: &str, deadline: Instant) -> Check<Vec<u8>> {
        if Instant::now() >= deadline {
            return Err(RECEIPT);
        }
        let (mut reader, writer) = pipe().map_err(|_| RECEIPT)?;
        let child = self.launch(args, Some(&writer))?;
        let mut data = Vec::new();
        let mut done = false;
        // Retain the parent's writer to distinguish an empty pipe from a failed
        // peek. Drain only bytes already available, including after process exit.
        while Instant::now() < deadline {
            let mut count = 0;
            // SAFETY: single reader and a valid out-parameter for the byte count.
            if unsafe {
                PeekNamedPipe(
                    reader.as_raw_handle(),
                    null_mut(),
                    0,
                    null_mut(),
                    &mut count,
                    null_mut(),
                )
            } == 0
                || data.len() + count as usize > 4 * 1024 * 1024
            {
                break;
            }
            if count > 0 {
                let start = data.len();
                data.resize(start + count as usize, 0);
                reader.read_exact(&mut data[start..]).map_err(|_| RECEIPT)?;
            } else if done {
                let mut code = 1;
                // SAFETY: wait reported process exit, handle remains owned.
                if unsafe { GetExitCodeProcess(child.process.as_raw_handle(), &mut code) } != 0
                    && code == 0
                {
                    return Ok(data);
                }
                break;
            } else {
                match child.wait(5) {
                    WAIT_OBJECT_0 => done = true,
                    WAIT_TIMEOUT => (),
                    _ => break,
                }
            }
        }
        child.stop()?;
        Err(RECEIPT)
    }

    fn json(&self, args: &str, deadline: Instant) -> Check<Value> {
        serde_json::from_slice(&self.output(args, deadline)?).map_err(|_| RECEIPT)
    }

    fn owner(&self, deadline: Instant) -> Check<Identity> {
        let status = self.json("status --json", deadline)?;
        if !status["Version"]
            .as_str()
            .is_some_and(|v| v.split('-').next() == Some("1.106.4"))
        {
            return Err(VERSION);
        }
        identity(&status)
    }

    fn checked_owner(&self, deadline: Instant) -> Check<Identity> {
        let owner = self.owner(deadline)?;
        let rules = self.json(
            "debug localapi GET /localapi/v0/debug-packet-filter-matches",
            deadline,
        )?;
        device_only(&rules, &owner).then_some(owner).ok_or(SCOPE)
    }

    fn session(&self, deadline: Instant, authority: &str, port: u16) -> Check<Option<String>> {
        let serve = self.json("serve status --json", deadline)?;
        let id = mapping(&serve, authority, port)?;
        if self.json("funnel status --json", deadline)? != serve {
            return Err("La route HTTPS privée n’a pas pu être vérifiée (Funnel).");
        }
        Ok(id)
    }
}

#[derive(Clone, Copy)]
struct Socket {
    ip: IpAddr,
    port: u16,
    pid: u32,
    listening: bool,
}

fn sockets() -> Check<Vec<Socket>> {
    let mut rows = Vec::new();
    for family in [2, 23] {
        let mut words = vec![0u32; 4096];
        for attempt in 0..3 {
            let mut size = (words.len() * 4) as u32;
            // SAFETY: aligned writable buffer, length in bytes. Both OWNER_PID
            // tables begin with one DWORD followed by DWORD-aligned rows.
            let rc = unsafe {
                GetExtendedTcpTable(
                    Some(words.as_mut_ptr().cast()),
                    &mut size,
                    false,
                    family,
                    TCP_TABLE_OWNER_PID_ALL,
                    0,
                )
            };
            if rc == 0 {
                break;
            }
            if rc != 122 || size > 4 * 1024 * 1024 || attempt == 2 {
                return Err(BUSY);
            }
            words.resize(size.div_ceil(4) as usize, 0);
        }
        let count = words[0] as usize;
        let add = |ip, port, pid, state| Socket {
            ip,
            port: u16::from_be(port as u16),
            pid,
            listening: state == MIB_TCP_STATE_LISTEN.0 as u32,
        };
        let data = &words[1..];
        // SAFETY: these C structs contain only integers and byte arrays. We
        // check the alignment and number of complete records before use.
        if family == 2 {
            let (head, table, _) = unsafe { data.align_to::<MIB_TCPROW_OWNER_PID>() };
            if !head.is_empty() {
                return Err(BUSY);
            }
            rows.extend(table.get(..count).ok_or(BUSY)?.iter().map(|r| {
                add(
                    r.dwLocalAddr.to_ne_bytes().into(),
                    r.dwLocalPort,
                    r.dwOwningPid,
                    r.dwState,
                )
            }));
        } else {
            let (head, table, _) = unsafe { data.align_to::<MIB_TCP6ROW_OWNER_PID>() };
            if !head.is_empty() {
                return Err(BUSY);
            }
            rows.extend(table.get(..count).ok_or(BUSY)?.iter().map(|r| {
                add(
                    r.ucLocalAddr.into(),
                    r.dwLocalPort,
                    r.dwOwningPid,
                    r.dwState,
                )
            }));
        }
    }
    Ok(rows)
}

fn service_pid() -> Option<u32> {
    use windows_sys::Win32::System::Services::*;
    use winreg::{RegKey, enums::HKEY_LOCAL_MACHINE};
    let config = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey(r"SYSTEM\CurrentControlSet\Services\Tailscale")
        .ok()?;
    let path: String = config.get_value("ImagePath").ok()?;
    if !path.eq_ignore_ascii_case(r#""C:\Program Files\Tailscale\tailscaled.exe""#) {
        return None;
    }
    // SAFETY: read-only handles, non-null status buffer, no control operations.
    unsafe {
        let manager = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return None;
        }
        let service = OpenServiceW(manager, windows_sys::w!("Tailscale"), SERVICE_QUERY_STATUS);
        CloseServiceHandle(manager);
        if service.is_null() {
            return None;
        }
        let mut status = SERVICE_STATUS_PROCESS::default();
        let mut bytes = 0;
        let ok = QueryServiceStatusEx(
            service,
            SC_STATUS_PROCESS_INFO,
            (&raw mut status).cast(),
            size_of_val(&status) as u32,
            &mut bytes,
        );
        CloseServiceHandle(service);
        (ok != 0 && status.dwCurrentState == SERVICE_RUNNING && status.dwProcessId != 0)
            .then_some(status.dwProcessId)
    }
}

// ProcessIdToSessionId requires PROCESS_QUERY_INFORMATION, which desktop
// accounts do not normally have for the daemon. Ask WTS for its session only.
fn process_session(pid: u32) -> Option<u32> {
    use windows_sys::Win32::System::RemoteDesktop::*;
    let mut rows = null_mut();
    let mut count = 0;
    // SAFETY: WTS owns the returned array until WTSFreeMemory. Copy only
    // the numerical session ID. No user information or pointers escape.
    unsafe {
        if WTSEnumerateProcessesW(WTS_CURRENT_SERVER_HANDLE, 0, 1, &mut rows, &mut count) == 0
            || rows.is_null()
        {
            return None;
        }
        let id = std::slice::from_raw_parts(rows, count as usize)
            .iter()
            .find(|r| r.ProcessId == pid)
            .map(|r| r.SessionId);
        WTSFreeMemory(rows.cast());
        id
    }
}

fn owns_socket(root: u32, pid: u32, parent: u32, name: &str, session: Option<u32>) -> bool {
    session == Some(0)
        && (pid == root || parent == root)
        && name.eq_ignore_ascii_case("tailscaled.exe")
}

fn daemon(pid: u32) -> bool {
    // SAFETY: query only. Never stop or change the system service.
    // The service runs a child in session zero. An ordinary desktop user
    // cannot necessarily query the image of either SYSTEM process.
    let Some(root) = service_pid() else {
        return false;
    };
    let mut matched = false;
    let snapshot = crate::processes::visit(|entry| {
        if entry.th32ProcessID == pid {
            let end = entry.szExeFile.iter().position(|&ch| ch == 0)?;
            let image = String::from_utf16(&entry.szExeFile[..end]).ok()?;
            matched = owns_socket(
                root,
                pid,
                entry.th32ParentProcessID,
                &image,
                process_session(pid),
            );
        }
        Some(())
    });
    snapshot.is_ok() && matched && service_pid() == Some(root)
}

fn check_sockets(
    rows: impl IntoIterator<Item = Socket>,
    backend: Option<u16>,
    serving: Option<&Identity>,
    trusted: impl Fn(u32) -> bool,
) -> bool {
    let mut bound = false;
    for row in rows {
        if row.listening && Some(row.port) == backend {
            if bound || row.ip != Ipv4Addr::LOCALHOST || row.pid != std::process::id() {
                return false;
            }
            bound = true;
        }
        // Before opening, refuse even existing connections on 10443. While
        // serving, netstack can intercept without a local kernel listener.
        if row.port == PORT
            && (row.listening || (backend.is_some() && serving.is_none()))
            && !serving.is_some_and(|owner| owner.local.contains(&row.ip) && trusted(row.pid))
        {
            return false;
        }
    }
    bound == backend.is_some()
}

pub(crate) fn origin() -> Check<String> {
    let deadline = Instant::now() + WAIT;
    Ok(Cli::open(deadline)?.owner(deadline)?.origin)
}

pub(super) struct Route {
    cli: Cli,
    child: Option<Child>,
    owner: Identity,
    port: u16,
    session: String,
}

impl Route {
    pub(super) fn open(origin: &str, port: u16, active: impl FnOnce() -> bool) -> Check<Self> {
        if !crate::mobile_origin::studio(origin) || port <= 1024 || port == PORT {
            return Err(MAPPING);
        }
        let deadline = Instant::now() + WAIT;
        let cli = Cli::open(deadline)?;
        let owner = cli.checked_owner(deadline)?;
        if owner.origin != origin {
            return Err(OWNER);
        }
        let authority = crate::mobile_origin::authority(origin).ok_or(MAPPING)?;
        // Toute trace d’une autre liaison, même d’avant une coupure, garde l’accès fermé.
        match cli.session(deadline, authority, port) {
            Ok(None) if check_sockets(sockets()?, Some(port), None, daemon) => (),
            Err(reason @ (RECEIPT | CLEANUP)) => return Err(reason),
            _ => return Err(BUSY),
        }
        if !active() {
            return Err(STOPPED);
        }
        let child = cli.launch(
            &format!("serve --https={PORT} http://127.0.0.1:{port}"),
            None,
        )?;
        let mut route = Self {
            cli,
            child: Some(child),
            owner,
            port,
            session: String::new(),
        };
        if let Err(error) = route.confirm() {
            route.close()?;
            return Err(error);
        }
        Ok(route)
    }

    pub(crate) fn is_alive(&mut self) -> bool {
        self.child
            .as_ref()
            .is_some_and(|child| child.wait(0) == WAIT_TIMEOUT)
    }

    fn confirm(&mut self) -> Check<()> {
        let deadline = Instant::now() + WAIT;
        let authority = crate::mobile_origin::authority(&self.owner.origin).ok_or(MAPPING)?;
        // The foreground watcher publishes asynchronously. Only absence can
        // be retried at startup. Loss or replacement later revokes the route.
        while self.session.is_empty() {
            if self
                .child
                .as_ref()
                .is_none_or(|child| child.wait(0) != WAIT_TIMEOUT)
            {
                return Err(STOPPED);
            }
            let serve = self.cli.json("serve status --json", deadline)?;
            if let Some(id) = mapping(&serve, authority, self.port)? {
                self.session = id;
            } else {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        if self.cli.checked_owner(deadline)? != self.owner {
            return Err(OWNER);
        }
        let id = self
            .cli
            .session(deadline, authority, self.port)?
            .ok_or(MAPPING)?;
        if id != self.session || !self.is_alive() {
            return Err("La route HTTPS privée n’a pas pu être vérifiée (session).");
        }
        if !check_sockets(sockets()?, Some(self.port), Some(&self.owner), daemon) {
            return Err("La route HTTPS privée n’a pas pu être vérifiée (sockets).");
        }
        Ok(())
    }

    pub(crate) fn verify(&mut self) -> Check<()> {
        let result = self.confirm();
        if result.is_err()
            && let Some(child) = self.child.take()
        {
            child.stop()?;
        }
        result
    }

    pub(crate) fn close(mut self) -> Check<()> {
        if let Some(child) = self.child.take() {
            child.stop()?;
        }
        let deadline = Instant::now() + WAIT;
        let authority = crate::mobile_origin::authority(&self.owner.origin).ok_or(CLEANUP)?;
        retried(WAIT, || self.released(authority, deadline) == Ok(true))
            .then_some(())
            .ok_or(CLEANUP)
    }

    fn released(&self, authority: &str, deadline: Instant) -> Check<bool> {
        let serve = self.cli.json("serve status --json", deadline)?;
        Ok(serve["Foreground"].get(&self.session).is_none()
            && mapping(&serve, authority, self.port)?.is_none()
            && check_sockets(sockets()?, None, None, daemon)
            && self.cli.json("funnel status --json", deadline)? == serve)
    }
}

impl Drop for Route {
    fn drop(&mut self) {
        if let Some(child) = self.child.take() {
            let _ = child.stop();
        }
    }
}

#[cfg(test)]
#[path = "private_route/tests.rs"]
mod tests;
