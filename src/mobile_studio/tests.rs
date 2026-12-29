//! Tests du pilote Studio : adresses, refus, catalogue et fermeture.
use super::*;
use std::{
    io::{Read, Write},
    pin::pin,
    task::{Context, Poll, Waker},
};
const HOST: &str = "mobile.fixture.ts.net:10443";
const ORIGIN: &str = "https://mobile.fixture.ts.net:10443";
fn fixture() -> State {
    State {
        origin: ORIGIN.into(),
        html: Bytes::new(),
        until: Instant::now() + WINDOW,
        desktop: Arc::new(desktop::MobileAccess::simulated(0)),
        owner: Mutex::new(Owner {
            pairing: Pairing::enable_token(ORIGIN, &[]).unwrap(),
            issued: false,
            read_by: None,
            #[cfg(feature = "mobile-studio-remote")]
            scope: remote::Scope::Read,
            #[cfg(feature = "mobile-studio-remote")]
            phone_disconnected: false,
        }),
        view: Arc::default(),
        #[cfg(feature = "mobile-studio-remote")]
        remote: None,
    }
}
fn late_post(state: State, head: &str) -> String {
    let (runtime, bound, port) = bind().unwrap();
    let (stop, closing) = watch::channel(Some(state.until));
    let state = Arc::new(state);
    let server = thread::spawn(move || runtime.block_on(serve(bound, state, closing)));
    let addr = (Ipv4Addr::LOCALHOST, port).into();
    let reply = (|| -> io::Result<String> {
        let mut client = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(1))?;
        client.set_read_timeout(Some(Duration::from_secs(3)))?;
        client.write_all(head.as_bytes())?;
        thread::sleep(Duration::from_millis(200));
        client.write_all(b"{}")?;
        let mut reply = String::new();
        client.read_to_string(&mut reply)?;
        Ok(reply)
    })();
    drop(stop);
    server.join().unwrap();
    assert_eq!(
        std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(3))
            .unwrap_err()
            .kind(),
        io::ErrorKind::ConnectionRefused
    );
    reply.unwrap()
}
#[test]
fn early_refusal_reaches_a_client_that_sends_its_body_late() {
    // En-tête puis corps, en deux envois comme http.client. Sans lecture préalable du corps,
    // le refus (Host étranger) fermait le socket, Windows répondait au corps par un RST et
    // le client perdait la réponse 403 qu’il n’avait pas encore lue.
    let reply = late_post(
        fixture(),
        &format!("POST {PREFIX}status HTTP/1.1\r\nHost: evil.example\r\nContent-Length: 2\r\n\r\n"),
    );
    assert!(reply.starts_with("HTTP/1.1 403 "), "{reply}");
}
#[test]
fn unavailable_desktop_never_opens_and_lost_access_cannot_resume() {
    let mut opened = 0;
    let mut begin = || {
        opened += 1;
        Ok(())
    };
    assert_eq!(
        admit(None, &mut begin).err().unwrap().kind(),
        io::ErrorKind::PermissionDenied
    );
    let (awake, ()) = admit(Some(desktop::MobileAccess::simulated(7)), begin).unwrap();
    assert_eq!(
        opened, 1,
        "only the admitted desktop may reach the opening callback"
    );
    assert!(awake.check(Some(7)));
    assert!(!awake.check(None));
    assert!(!awake.check(Some(7))); // An observed lock/unknown state is terminal even at the same epoch.
    let new = desktop::MobileAccess::simulated(8);
    assert!(new.check(Some(8)));
    assert!(!new.check(Some(9)));
    assert!(!new.check(Some(8)));
    let stopped = desktop::MobileAccess::simulated(9);
    stopped.close();
    assert!(!stopped.check(Some(9)));
}

#[test]
fn expired_pilot_closes_the_owner_view_with_or_without_remote_mode() {
    let mut state = fixture();
    state.until = Instant::now();
    let pilot = Pilot {
        state: Arc::new(state),
        port: 0,
        deadline: None,
        thread: None,
    };
    assert!(pilot.owner_should_close(false));
    assert!(pilot.owner_should_close(true));
}

#[test]
fn effect_pages_hold_at_most_forty() {
    let page = |total, index| paged(0..total, index).map(|(rows, next)| (rows.len(), next));
    assert_eq!(page(0, 0), Some((0, None)));
    assert_eq!(page(0, 1), None);
    assert_eq!(page(40, 0), Some((40, None)));
    assert_eq!(page(40, 1), None);
    assert_eq!(page(41, 0), Some((40, Some(1))));
    assert_eq!(page(41, 1), Some((1, None)));
    assert_eq!(page(41, 2), None);
    assert_eq!(page(81, 2), Some((1, None)));
    assert_eq!(page(81, u8::MAX), None);
}
#[test]
fn effect_catalogue_is_read_like_status() {
    const PAGE0: &str = r#"{"page":0}"#;
    let state = fixture();
    // Même entrée que `handle` après ses filtres HTTP, liste blanche des routes comprise ;
    // un jeton vide omet Authorization.
    let post = |now: Instant, op: &str, body: &str, token: &str| {
        let bearer = format!("Bearer {token}");
        let headers = [
            ("host", HOST),
            ("origin", ORIGIN),
            ("content-type", "application/json"),
            ("authorization", bearer.as_str()),
        ];
        let len = if token.is_empty() { 3 } else { 4 };
        let path = format!("{PREFIX}{op}");
        assert!(allowed(&path), "{op}");
        let reply = answer(
            &state,
            &mut state.owner.lock().unwrap(),
            now,
            &path,
            &headers[..len],
            body.as_bytes(),
        );
        let token = reply
            .headers()
            .get("Prisme-Token")
            .map(|v| v.to_str().unwrap().to_owned());
        let code = reply.status().as_u16();
        let Poll::Ready(Ok(read)) =
            pin!(reply.into_body().collect()).poll(&mut Context::from_waker(Waker::noop()))
        else {
            panic!("expected immediate body");
        };
        let read: Value = serde_json::from_slice(&read.to_bytes()).unwrap();
        (code, read, token)
    };
    assert!(!allowed(&format!("{PREFIX}preview")), "no write route");
    let now = Instant::now();
    // Corps invalide : 400 avant toute autorisation, quels que soient le jeton et la fenêtre.
    let malformed = |token: &str| {
        for (op, body) in [
            ("effects", "[0]"),
            ("status", "[]"),
            ("status", r#"{"x":0}"#),
        ] {
            assert_eq!(post(now, op, body, token).0, 400, "{op} {body}");
        }
    };
    malformed("");
    let invite = state.owner.lock().unwrap().pairing.issue(now).unwrap();
    let claim = format!(r#"{{"invite":"{invite}"}}"#);
    let (202, pending, Some(waiting)) = post(now, "claim", &claim, "") else {
        panic!("expected pending request");
    };
    malformed(&waiting);
    assert_eq!(post(now, "effects", PAGE0, &waiting).0, 401);
    let code = pending["code"].as_str().unwrap();
    assert!(state.owner.lock().unwrap().pairing.approve(now, code));
    let (200, _, Some(active)) = post(now, "confirm", "{}", &waiting) else {
        panic!("expected approved read");
    };
    assert_eq!(post(now, "status", "[]", "").0, 400);
    // Pages successives : tranche bornée du catalogue public, sans aperçu ni jeton.
    let (mut listed, mut index) = (Vec::new(), 0u8);
    loop {
        let (code, page, token) = post(now, "effects", &format!(r#"{{"page":{index}}}"#), &active);
        assert_eq!((code, token), (200, None));
        let effects = page["effects"].as_array().unwrap();
        assert!((1..=40).contains(&effects.len()));
        assert!(page["readForMs"].as_u64().is_some_and(|ms| ms > 0));
        let envelope = json!({"version":1,"state":"paired","source":"studio",
            "readForMs":page["readForMs"],"effects":effects,"next":page["next"]});
        assert_eq!(page, envelope);
        listed.extend_from_slice(effects);
        if page["next"].is_null() {
            break;
        }
        index += 1;
        assert_eq!(page["next"], index);
    }
    assert!(index > 0, "plusieurs pages");
    assert_eq!(listed[0], json!({"index":1,"name":"Northern lights"}));
    assert_eq!(Value::from(listed), local_api::catalogue()["effects"]);
    for query in ["tIdE", "marée"] {
        let request = json!({"page":0,"query":query}).to_string();
        let (code, page, _) = post(now, "effects", &request, &active);
        assert_eq!(code, 200);
        assert!(
            page["effects"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["index"] == 9)
        );
    }
    let (code, empty, _) = post(
        now,
        "effects",
        r#"{"page":0,"query":"no-local-scene-123"}"#,
        &active,
    );
    assert_eq!(code, 200);
    assert_eq!(empty["effects"], json!([]));
    assert_eq!(empty["next"], Value::Null);
    let after = format!(r#"{{"page":{}}}"#, index + 1);
    assert_eq!(post(now, "effects", &after, &active).0, 404);
    for bad in [
        "",
        "{}",
        "[0]",
        r#"{"page":-1}"#,
        r#"{"page":1.5}"#,
        r#"{"page":256}"#,
        r#"{"page":0,"page":0}"#,
        r#"{"page":0,"scene":1}"#,
        r#"{"page":0,"query":false}"#,
        r#"{"page":0,"query":"0123456789012345678901234567890123456789012345678901234567890123456"}"#,
        r#"{"page":0}{}"#,
    ] {
        assert_eq!(post(now, "effects", bad, &active).0, 400, "{bad}");
    }
    let forged = "0".repeat(64);
    for token in ["", waiting.as_str(), forged.as_str()] {
        assert_eq!(post(now, "effects", PAGE0, token).0, 401);
    }
    // Fenêtre de lecture écoulée, puis révocation : le catalogue est refusé comme l’état.
    let reads = [("effects", PAGE0), ("status", "{}")];
    for (op, body) in reads {
        assert_eq!(post(now + SAMPLE, op, body, &active).0, 401);
    }
    // Échéance franchie après le contrôle du cœur : 401 avant la pagination, jamais 404.
    let open = state.owner.lock().unwrap().read_by.replace(Instant::now());
    assert_eq!(post(now, "effects", &after, &active).0, 401);
    // Fenêtre rouverte : seule la révocation explique les refus qui suivent.
    state.owner.lock().unwrap().read_by = open;
    assert_eq!(post(now, "status", "{}", &active).0, 200);
    state.owner.lock().unwrap().pairing.revoke();
    for (op, body) in reads {
        assert_eq!(post(now, op, body, &active).0, 401);
    }
}
#[cfg(all(feature = "mobile-studio-pilot", feature = "mobile-studio-remote"))]
#[test]
#[ignore = "offline native acceptance with inert output, requires the unlocked Windows desktop"]
fn remote_studio_loopback_receipt() {
    let wait_for = |delay, ready: &dyn Fn() -> bool| {
        for _ in 0..30 {
            if ready() {
                break;
            }
            thread::sleep(Duration::from_millis(delay));
        }
    };
    let _display = desktop::DisplaySession::new().expect("display subscription");
    wait_for(50, &|| desktop::powered() == Some(true));
    assert!(
        desktop::unlocked() && desktop::powered() == Some(true),
        "offline QA requires unlocked awake desktop"
    );
    let mut ui = crate::runtime::UiControl::new();
    wait_for(20, &|| ui.snapshot().scene == crate::studio::Scene::Aurora);
    let fixture = std::env::var("PRISME_MOBILE_BROWSER_FIXTURE").unwrap_or_default();
    if std::env::var("PRISME_MOBILE_BENCH").is_ok_and(|v| v == "1") {
        ui.visible(false, false, false);
    }
    let pilot = if fixture == "baseline" {
        Pilot::start(ORIGIN, ui.mobile_view())
    } else {
        Pilot::start_remote(ORIGIN, ui.mobile_view(), ui.mobile_lighting(), || None)
    }
    .expect("isolated Studio");
    let stop = |pilot: Pilot, ui: &mut crate::runtime::UiControl| {
        let port = pilot.port();
        drop(pilot);
        ui.finish().expect("isolated runtime stopped");
        std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).is_err()
    };
    if matches!(fixture.as_str(), "1" | "baseline") {
        use std::io::BufRead;
        // Synthetic QA only. Pipe these two local values to the test controller, never a log.
        println!(
            "PRISME_BROWSER_FIXTURE {}",
            json!({
                "origin":ORIGIN,"port":pilot.port(),"invite":pilot.issue().expect("test invitation")
            })
        );
        let mut lines = std::io::stdin().lock().lines();
        let approval = lines.next().and_then(Result::ok).expect("test controller");
        let (scope, code) = approval.split_once(' ').expect("test approval");
        assert!(
            matches!(scope, "approve" | "approve-read")
                && code.len() == 6
                && code.bytes().all(|b| b.is_ascii_digit())
                && pilot.approve(code, scope == "approve"),
            "synthetic comparison refused"
        );
        println!("PRISME_BROWSER_APPROVED");
        assert!(
            lines
                .next()
                .and_then(Result::ok)
                .is_some_and(|line| line == "quit"),
            "test teardown command"
        );
        assert!(stop(pilot, &mut ui));
        println!("PRISME_BROWSER_CLOSED");
        return;
    }
    let port = pilot.port();
    let request = |method: &str, path: &str, body: &str, proof: Option<&str>| {
        let mut client = std::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let auth = proof.map_or_else(String::new, |t| format!("Authorization: Bearer {t}\r\n"));
        write!(client, "{method} {path} HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n{auth}\r\n{body}", body.len()).unwrap();
        let mut result = String::new();
        client
            .read_to_string(&mut result)
            .expect("complete local response");
        let (head, body) = result.split_once("\r\n\r\n").expect("HTTP framing");
        let code: u16 = head
            .split(' ')
            .nth(1)
            .and_then(|x| x.parse().ok())
            .expect("HTTP status");
        (code, head.to_owned(), body.to_owned())
    };
    let (200, _, html) = request("GET", "/", "", None) else {
        panic!("HTML refused")
    };
    assert!(
        html.contains("data-studio-remote") && html.contains("id=\"studio-remote\""),
        "native server serves the remote interface"
    );
    let (200, _, module) = request("GET", "/studio-remote.mjs", "", None) else {
        panic!("module refused")
    };
    assert_eq!(
        module.as_bytes(),
        include_bytes!("../../mobile/studio-remote.mjs")
    );
    let post = |op: &str, body: Value, proof: Option<&str>| {
        let (code, head, response) =
            request("POST", &format!("{PREFIX}{op}"), &body.to_string(), proof);
        (
            code,
            head,
            serde_json::from_str::<Value>(&response).expect("JSON reply"),
        )
    };
    let get_token = |response: &str, expected: &str| -> String {
        response
            .lines()
            .filter_map(|r| r.split_once(": "))
            .find(|(name, _)| name.eq_ignore_ascii_case(expected))
            .map(|(_, proof)| proof.to_owned())
            .expect("ephemeral proof")
    };
    let (claim, headers, pending) = post(
        "claim",
        json!({"invite":pilot.issue().expect("fixture invite")}),
        None,
    );
    assert_eq!(claim, 202);
    let pending_token = get_token(&headers, "Prisme-Token");
    assert!(pilot.approve(pending["code"].as_str().expect("comparison"), true));
    let (confirm, headers, paired) = post("confirm", json!({}), Some(&pending_token));
    assert_eq!(confirm, 200);
    assert_eq!(paired["access"], "lighting");
    let read = get_token(&headers, "Prisme-Token");
    let light = get_token(&headers, remote::PROOF_HEADER);
    let scope_separated = read != light;
    let brightness = json!({"kind":"brightness","value":42});
    let read_refused = post("lighting", brightness.clone(), Some(&read)).0;
    let (200, _, effects) = post("effects", json!({"page":0,"query":"tide"}), Some(&read)) else {
        panic!("catalogue refused")
    };
    let tide = effects["effects"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["index"] == 9);
    let search = tide.is_some();
    use base64::{Engine, engine::general_purpose::STANDARD};
    let thumbnail_ok = |row: &Value| {
        row["thumbnail"]
            .as_str()
            .and_then(|b| STANDARD.decode(b).ok())
            .is_some_and(|rgb| rgb.len() == 12 * 6 * 3)
    };
    assert!(tide.is_some_and(thumbnail_ok), "native catalogue thumbnail");
    let change = |action: Value| {
        let (code, _, now) = post("lighting", action, Some(&light));
        assert_eq!(code, 200, "native action refused");
        assert!(
            now["readForMs"]
                .as_u64()
                .is_some_and(|ms| (1..=90000).contains(&ms))
        );
        now["status"].clone()
    };
    let scene = change(json!({"kind":"effect","index":9}));
    assert!(thumbnail_ok(&scene), "confirmed effect preview");
    let brightness = change(brightness);
    let speed = change(json!({"kind":"speed","scene":9,"value":63}));
    let vertical = change(json!({"kind":"orientation","scene":9,"vertical":true}));
    let palette = change(json!({"kind":"palette","scene":9,"index":1}));
    assert_eq!(palette["palette"], 1);
    assert_eq!(
        palette["parameters"]["palettes"].as_array().unwrap().len(),
        7
    );
    let color = change(json!({"kind":"color","scene":9,"rgb":[7,31,89],"slot":1}));
    let paused = change(json!({"kind":"pause","paused":true}));
    let resumed = change(json!({"kind":"pause","paused":false}));
    let off = change(json!({"kind":"power","on":false}));
    let on = change(json!({"kind":"power","on":true}));
    for refused in [
        json!({"kind":"device-brightness","id":"unmapped","value":63}),
        json!({"kind":"speed","scene":1,"value":50}),
    ] {
        assert_eq!(post("lighting", refused, Some(&light)).0, 409);
    }
    let (200, _, local) = post("status", json!({}), Some(&read)) else {
        panic!("native readback")
    };
    assert_eq!(local["status"]["devices"], json!([]));
    assert_eq!(local["status"]["brightness"], 42);
    assert_eq!(local["status"]["speed"], 63);
    assert_eq!(local["canSelect"], true);
    let previous = change(json!({"kind":"navigate","direction":"previous"}));
    let next = change(json!({"kind":"navigate","direction":"next"}));
    assert_eq!(previous["scene"], 1);
    assert_eq!(next["scene"], 9);
    assert_eq!(next["canNext"], false);
    let (200, _, monitored) = post("monitor", json!({}), Some(&read)) else {
        panic!("one-shot monitoring unavailable")
    };
    assert!(
        monitored["readForMs"]
            .as_u64()
            .is_some_and(|ms| (1..=90000).contains(&ms))
    );
    let metrics = monitored["metrics"].as_object().expect("numeric metrics");
    let names = [
        "cpuPct",
        "ramPct",
        "gpuPct",
        "gpuTempC",
        "cpuTempC",
        "networkRxBps",
        "networkTxBps",
        "diskReadBps",
        "diskWriteBps",
    ];
    assert_eq!(metrics.len(), names.len());
    assert!(names.into_iter().all(|key| {
        metrics
            .get(key)
            .is_some_and(|v| v.is_null() || v.is_number())
    }));
    if std::env::var("PRISME_MOBILE_MONITOR_RECEIPT").is_ok_and(|v| v == "1") {
        let available = metrics
            .iter()
            .map(|(key, value)| (key.clone(), json!(value.is_number())))
            .collect();
        println!("PRISME_MONITOR_AVAILABLE {}", Value::Object(available));
    }
    let forget = post("forget", json!({}), Some(&read)).0;
    let revoked = post(
        "lighting",
        json!({"kind":"speed","scene":9,"value":40}),
        Some(&light),
    )
    .0;
    assert_eq!(post("monitor", json!({}), Some(&read)).0, 401);
    let stopped = stop(pilot, &mut ui);
    let receipt = json!({
        "version":1,"claim":claim,"confirm":confirm,"scopeSeparated":scope_separated,
        "readTokenWrite":read_refused,"searchIncludesTide":search,"scene":scene["scene"],
        "brightness":brightness["brightness"],"speed":speed["speed"],"vertical":vertical["vertical"],
        "second":color["colors"][1],"paused":paused["paused"],"resumed":resumed["paused"] == false,
        "powerOff":off["brightness"],"powerOn":on["brightness"],"forget":forget,"revoked":revoked,
        "stopped":stopped
    });
    assert_eq!(
        receipt,
        json!({"version":1,"claim":202,"confirm":200,"scopeSeparated":true,
        "readTokenWrite":401,"searchIncludesTide":true,"scene":9,"brightness":42,"speed":63,
        "vertical":true,"second":[7,31,89],"paused":true,"resumed":true,"powerOff":0,"powerOn":42,
        "forget":200,"revoked":401,"stopped":true})
    );
    println!("PRISME_CONTROL_RECEIPT {receipt}");
}
#[test]
fn preview_does_not_expose_private_source_or_unavailable_state() {
    let mut view = View::default();
    assert_eq!(selection(&view), None);
    view.scene = crate::studio::Scene::Aurora;
    view.brightness = 35;
    assert_eq!(
        selection(&view),
        Some(json!({"scene":1,"brightness":35,"paused":false}))
    );
    view.pending = true;
    assert_eq!(selection(&view), None);
    view.pending = false;
    view.scene = crate::studio::Scene::Screen;
    assert_eq!(selection(&view), None);
    view.scene = crate::studio::Scene::Camera;
    assert_eq!(selection(&view), None);
    assert!(private_origin(ORIGIN));
    for invalid in [
        "http://mobile.fixture.ts.net:10443",
        "https://mobile.fixture.ts.net:10000",
        "https://mobile.fixture.ts.net:10443/x",
        "https://mobile.fixture.ts.net#any:10443",
    ] {
        assert!(!private_origin(invalid));
    }
}
