use super::*;
use serde_json::{Value, json};

const AUTHORITY: &str = "mobile.fixture.ts.net:10443";
const ORIGIN: &str = "https://mobile.fixture.ts.net:10443";
const TARGET: u16 = 53123;

fn status() -> Value {
    json!({
        "BackendState": "Running", "MagicDNSSuffix": "fixture.ts.net",
        "CertDomains": ["mobile.fixture.ts.net"],
        "Self": {"ID":"pc","DNSName":"mobile.fixture.ts.net.","UserID":42,
            "TailscaleIPs":["100.80.1.1","fd7a:115c:a1e0::1"]},
        "Peer": {
            "a":{"ID":"phone","OS":"iOS","UserID":42,"TailscaleIPs":["100.80.1.2"]},
            "b":{"ID":"other","OS":"iOS","UserID":81,"TailscaleIPs":["100.80.1.3"]}
        }
    })
}

#[test]
fn requires_distinct_untagged_phones_and_our_own_https_name() {
    let s = status();
    let owner = identity(&s).unwrap();
    assert_eq!(owner.origin, ORIGIN);
    for (key, value) in [
        ("/BackendState", json!("Stopped")),
        ("/MagicDNSSuffix", json!("other.ts.net")),
        ("/Self/DNSName", json!("mobile.fixture.ts.net:10443")),
        ("/CertDomains", json!([])),
        ("/Self/UserID", json!(0)),
        ("/Peer/a/OS", json!("Windows")),
        ("/Peer/a/TailscaleIPs", json!(["100.80.1.1"])),
        ("/Peer/a/TailscaleIPs", json!(["100.80.1.2", "100.80.1.4"])),
    ] {
        let mut bad = s.clone();
        *bad.pointer_mut(key).unwrap() = value;
        assert!(identity(&bad).is_err(), "{key}");
    }
    let mut changed = s.clone();
    changed["Peer"]["a"]["ID"] = json!("replacement");
    assert!(identity(&changed).unwrap() != owner);
    changed["Peer"]["a"]["Tags"] = json!(["tag:shared"]);
    assert!(identity(&changed).is_err());
    // Un iPad du même propriétaire s’ajoute. Un doublon ou un cinquième appareil est refusé.
    let mut two = s.clone();
    two["Peer"]["b"]["UserID"] = json!(42);
    assert_eq!(identity(&two).unwrap().phones.len(), 2);
    for (field, value) in [
        ("ID", json!("phone")),
        ("TailscaleIPs", json!(["100.80.1.2"])),
    ] {
        let mut bad = two.clone();
        bad["Peer"]["b"][field] = value;
        assert!(identity(&bad).is_err(), "{field}");
    }
    for i in 3..=5 {
        two["Peer"][format!("p{i}")] = json!({"ID":format!("p{i}"),"OS":"iOS","UserID":42,
            "TailscaleIPs":[format!("100.80.1.{}", i + 1)]});
        assert_eq!(identity(&two).is_ok(), i < 5);
    }
}

#[test]
fn compiled_filter_needs_one_exact_device_only_match() {
    let owner = identity(&status()).unwrap();
    let rules = json!([
        {"Dsts":null,"Caps":[{}]},
        {"IPProto":[6],"SrcCaps":null,"Srcs":["100.80.1.2/32"],
         "Dsts":[{"Net":"100.80.1.1","Ports":{"First":10443,"Last":10443}}]}
    ]);
    assert!(device_only(&rules, &owner));
    for (key, value) in [
        ("/1/IPProto", json!([6, 17])),
        ("/1/SrcCaps", json!(["cap"])),
        ("/1/Srcs", json!(["100.80.1.2/31"])),
        ("/1/Srcs", json!(["100.80.1.2", "100.80.1.3"])),
        ("/1/Dsts/0/Net", json!("100.80.1.0/24")),
        ("/1/Dsts/0/Ports/First", json!(0)),
        ("/1/Dsts/0/Ports/Last", json!(65535)),
        ("/1/Dsts/0/Ports/Last", json!("10443")),
        ("/0", json!({})),
        ("/0", rules[1].clone()),
        (
            "/0",
            json!({"Dsts":[{"Net":"::/0","Ports":{"First":0,"Last":65535}}]}),
        ),
    ] {
        let mut bad = rules.clone();
        *bad.pointer_mut(key).unwrap() = value;
        assert!(!device_only(&bad, &owner), "{key}");
    }
    assert!(!device_only(&json!([]), &owner));
    // Deux appareils : chaque source autorisée doit être l’un des deux, à l’adresse exacte.
    let mut two = status();
    two["Peer"]["b"]["UserID"] = json!(42);
    let owner = identity(&two).unwrap();
    assert!(device_only(&rules, &owner));
    for (sources, ok) in [
        (json!(["100.80.1.2", "100.80.1.3/32"]), true),
        (json!(["100.80.1.3"]), true),
        (json!(["100.80.1.2", "100.80.1.4"]), false),
        (json!(["100.80.1.2", "*"]), false),
        (json!([]), false),
    ] {
        let mut changed = rules.clone();
        changed[1]["Srcs"] = sources;
        assert_eq!(device_only(&changed, &owner), ok, "{}", changed[1]["Srcs"]);
    }
}

fn foreground() -> Value {
    json!({"TCP":{"10443":{"HTTPS":true}},
        "Web":{(AUTHORITY):{"Handlers":{"/":{"Proxy":"http://127.0.0.1:53123"}}}}})
}

#[test]
fn foreground_mapping_is_unique_and_cannot_hide_funnel_or_collisions() {
    let mut cfg = json!({"TCP":{"8443":{"HTTPS":true}},
        "AllowFunnel":{"mobile.fixture.ts.net:8443":true},
        "Web":{"mobile.fixture.ts.net:8443":{"Handlers":{"/":{"Text":"unrelated"}}}}});
    let read = |c: &Value| mapping(c, AUTHORITY, TARGET);
    assert_eq!(read(&cfg).unwrap(), None);
    cfg["Foreground"] = json!({"ours":foreground()});
    assert_eq!(read(&cfg).unwrap().as_deref(), Some("ours"));
    for other in [
        json!({"TCP":{"10443":{"HTTPS":true}}}),
        json!({"Web":{"other.fixture.ts.net:10443":{}}}),
        json!({"TCP":{"010443":{}}}),
        json!({"AllowFunnel":{(AUTHORITY):true}}),
        json!({"AllowFunnel":{(AUTHORITY):"false"}}),
        json!({"Services":{"svc:other":foreground()}}),
        json!({"Foreground":{"nested":foreground()}}),
        json!({"Web":{"other.fixture.ts.net:443":{"Handlers":{"/":{"Proxy":"http://localhost:53123/"}}}}}),
        json!({"TCP":{"8080":{"TCPForward":"127.0.0.1:53123"}}}),
        foreground(),
    ] {
        let mut bad = cfg.clone();
        bad["Foreground"]["other"] = other;
        assert!(read(&bad).is_err());
    }
    assert!(read(&foreground()).is_err());
    for proxy in [
        "http://localhost:53123",
        "http://127.0.0.1:53124",
        "http://127.0.0.1:53123/other",
    ] {
        let mut bad = cfg.clone();
        bad["Foreground"]["ours"]["Web"][AUTHORITY]["Handlers"]["/"]["Proxy"] = json!(proxy);
        assert!(read(&bad).is_err());
    }
    let mut bad = cfg.clone();
    bad["Foreground"]["ours"]["Web"][AUTHORITY]["Handlers"]["/other"] = json!({"Text":"no"});
    assert!(read(&bad).is_err());
    cfg["Foreground"]["ours"]["TCP"]["10443"]["HTTP"] = json!(true);
    assert!(read(&cfg).is_err());
}

#[test]
fn only_the_expected_session_and_the_single_private_mapping_can_survive() {
    let mut cfg = json!({"Foreground":{"ours":foreground()}});
    let read = |c: &Value| mapping(c, AUTHORITY, TARGET);
    assert_eq!(read(&cfg).unwrap().as_deref(), Some("ours"));
    cfg["Foreground"]["ours"]["Web"][AUTHORITY]["Handlers"]["/"]["Proxy"] =
        json!("http://127.0.0.1:53123/");
    assert_eq!(read(&cfg).unwrap().as_deref(), Some("ours"));
    cfg["Foreground"]["ours"]["TCP"]["9090"] = json!({"HTTPS":true});
    assert!(read(&cfg).is_err());
    assert!(read(&json!({"Unknown":{}})).is_err());
    assert!(read(&json!({"Services":{"svc:other":foreground()}})).is_err());
    assert!(read(&json!({"TCP":false})).is_err());
    assert!(read(&json!({"Foreground":{"ours":null}})).is_err());
}

#[test]
fn a_missed_status_read_does_not_decide_that_the_route_stayed_open() {
    let brief = Duration::from_millis(60);
    let close = |wait, reads: &[Check<bool>]| {
        let mut reads = reads.iter().copied();
        retried(wait, || reads.next() == Some(Ok(true)))
    };
    assert!(close(WAIT, &[Err(RECEIPT), Err(MAPPING), Ok(true)]));
    assert!(close(WAIT, &[Ok(false), Ok(true)]));
    assert!(!close(brief, &[Err(RECEIPT); 9]));
    assert!(!close(brief, &[Ok(false); 9]));
}

#[test]
fn check_both_families_and_exact_backend_process() {
    let local = Socket {
        ip: Ipv4Addr::LOCALHOST.into(),
        port: TARGET,
        pid: std::process::id(),
        listening: true,
    };
    let owner = identity(&status()).unwrap();
    let external = Socket {
        ip: owner.local[1],
        port: PORT,
        pid: 19,
        listening: true,
    };
    let check = |rows: &[Socket], live| {
        check_sockets(rows.iter().copied(), Some(TARGET), live, |pid| pid == 19)
    };
    assert!(check(&[local], None));
    assert!(!check(&[], None));
    assert!(!check(&[local, local], None));
    assert!(!check(&[Socket { pid: 17, ..local }], None));
    assert!(!check(
        &[Socket {
            ip: Ipv4Addr::UNSPECIFIED.into(),
            ..local
        }],
        None
    ));
    assert!(!check(&[local, external], None));
    assert!(!check(
        &[
            local,
            Socket {
                listening: false,
                ..external
            }
        ],
        None
    ));
    assert!(check(&[local, external], Some(&owner)));
    assert!(!check(
        &[
            local,
            Socket {
                pid: 17,
                ..external
            }
        ],
        Some(&owner)
    ));
    assert!(!check(
        &[
            local,
            Socket {
                ip: Ipv4Addr::UNSPECIFIED.into(),
                ..external
            }
        ],
        Some(&owner)
    ));
}

#[test]
#[ignore = "Manual owner opt-in on the owner's PC. Temporary private HTTPS to an empty loopback socket."]
fn owner_can_open_verify_and_release_only_the_reserved_port() {
    use crate::desktop::{DisplaySession, MobileAccess};
    assert!(std::env::var("PRISME_PRIVATE_TEST").as_deref() == Ok("empty-loopback"));
    let _monitor = DisplaySession::new().expect("display notifications");
    let address = origin().expect("private origin");
    let desktop = MobileAccess::capture().expect("unlocked desktop");
    let listener = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    // No requests are served. Keep the socket reserved through the teardown.
    let mut route = Route::open(&address, port, || desktop.confirmed())
        .expect("private scope and HTTPS mapping");
    assert!(route.is_alive() && desktop.confirmed());
    let result = route.verify();
    desktop.close();
    route.close().expect("foreground mapping released");
    result.expect("same private mapping on second read");
    assert!(!desktop.confirmed());
    drop(listener);
}

#[test]
fn only_the_running_system_service_or_its_daemon_child_can_own_a_listener() {
    let daemon = |pid, parent, name, session| owns_socket(50, pid, parent, name, session);
    assert!(daemon(50, 10, "tailscaled.exe", Some(0)));
    assert!(daemon(53, 50, "Tailscaled.EXE", Some(0)));
    assert!(!daemon(53, 52, "tailscaled.exe", Some(0)));
    assert!(!daemon(53, 50, "tailscale.exe", Some(0)));
    assert!(!daemon(53, 50, "tailscaled.exe", Some(1)));
    assert!(!daemon(53, 50, "tailscaled.exe", None));
}
