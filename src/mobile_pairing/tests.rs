use super::*;

const HOST: &str = "prisme.private-test.ts.net";
const ORIGIN: &str = "https://prisme.private-test.ts.net";

fn json_headers<'a>(host: &'a str, origin: &'a str) -> [(&'a str, &'a str); 3] {
    [
        ("Host", host),
        ("Origin", origin),
        ("Content-Type", "application/json"),
    ]
}

fn loopback<'a>(
    method: &'a str,
    path: &'a str,
    headers: &'a [(&'a str, &'a str)],
    body: &'a [u8],
) -> Request<'a> {
    Request {
        peer: Ipv4Addr::LOCALHOST.into(),
        method,
        path,
        headers,
        body,
    }
}

fn call(server: &mut Pairing, now: Instant, op: &str, body: &[u8], cookie: Option<&str>) -> Reply {
    let mut headers = json_headers(HOST, ORIGIN).to_vec();
    if let Some(cookie) = cookie {
        headers.push(("Cookie", cookie));
    }
    let path = format!("/api/mobile/v1/{op}");
    server.handle(now, loopback("POST", &path, &headers, body))
}
// Code HTTP d’un appel au corps `{}` qui présente ce cookie.
fn code(server: &mut Pairing, now: Instant, op: &str, cookie: &str) -> u16 {
    call(server, now, op, b"{}", Some(cookie)).status
}
fn claim(server: &mut Pairing, now: Instant, invite: &str) -> Reply {
    call(
        server,
        now,
        "claim",
        &serde_json::to_vec(&json!({"invite": invite})).unwrap(),
        None,
    )
}
fn cookie(reply: &Reply) -> &str {
    let header = reply
        .headers()
        .find(|(name, _)| *name == "Set-Cookie")
        .expect("Set-Cookie")
        .1;
    assert!(header.contains("; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age="));
    assert!(!header.contains("Domain="));
    header.split_once(';').unwrap().0
}

#[test]
fn private_pairing_needs_local_approval_rotates_and_revokes() {
    let now = Instant::now();
    let mut server = Pairing::enable(HOST).unwrap();
    let invite = server.issue(now).expect("PC can issue an invitation");
    let reply = claim(&mut server, now, &invite);
    assert_eq!(reply.status, 202);
    assert_eq!(reply.body["version"], 1);
    assert!(!reply.body.to_string().contains(&invite));
    let pending = cookie(&reply);
    assert_eq!(code(&mut server, now, "status", pending), 401);
    assert_eq!(code(&mut server, now, "confirm", pending), 202);
    assert_eq!(code(&mut server, now, "approve", pending), 404);
    assert_eq!(claim(&mut server, now, &invite).status, 401);

    let phone_code = reply.body["code"].as_str().unwrap();
    assert!(server.approve(now, phone_code));
    let session = call(&mut server, now, "confirm", b"{}", Some(pending));
    assert_eq!(session.status, 200);
    assert_eq!(session.body["source"], "mock");
    assert_eq!(session.body["status"]["brightness"], 65);
    let live = cookie(&session);
    assert!(live != pending);
    assert_eq!(code(&mut server, now, "confirm", pending), 401);
    let status = call(&mut server, now, "status", b"{}", Some(live));
    assert_eq!(status.body, session.body);
    assert!(status.credential.is_none());
    let duplicates = format!("{live}; {live}");
    assert_eq!(code(&mut server, now, "status", &duplicates), 401);
    let write = br#"{"value":100}"#;
    assert_eq!(
        call(&mut server, now, "brightness", write, Some(live)).status,
        404
    );
    server.revoke();
    assert_eq!(code(&mut server, now, "status", live), 401);
}

#[test]
fn expiry_failure_budget_and_default_off() {
    let now = Instant::now();
    let mut off = Pairing::default();
    assert!(off.issue(now).is_none());
    assert_eq!(call(&mut off, now, "status", b"{}", None).status, 404);
    let mut server = Pairing::enable(HOST).unwrap();
    let invite = server.issue(now).unwrap();
    assert_eq!(claim(&mut server, now + PAIR_TTL, &invite).status, 401);
    let invite = server.issue(now).unwrap();
    let pending = claim(&mut server, now, &invite);
    let ended = now + PAIR_TTL;
    assert!(!server.approve(ended, pending.body["code"].as_str().unwrap()));
    assert_eq!(code(&mut server, ended, "confirm", cookie(&pending)), 401);
    let invite = server.issue(now).unwrap();
    let pending = claim(&mut server, now, &invite);
    assert!(!server.approve(now, "wrong"));
    assert!(!server.approve(now, "wrong"));
    assert!(!server.approve(now, "wrong"));
    assert!(!server.approve(now, pending.body["code"].as_str().unwrap()));
    let invite = server.issue(now).unwrap();
    let pending = claim(&mut server, now, &invite);
    assert!(server.approve(now, pending.body["code"].as_str().unwrap()));
    let active = call(&mut server, now, "confirm", b"{}", Some(cookie(&pending)));
    let expired = now + SESSION_TTL;
    assert_eq!(code(&mut server, expired, "status", cookie(&active)), 401);
}

#[test]
fn invalid_origin_host_headers_or_body_cannot_consume_invitation() {
    for host in [
        "localhost",
        "https://prisme.private-test.ts.net",
        "a.b.ts.net:443",
        "a.b.ts.net.evil.invalid",
        "a.b.ts.net/",
        "-a.b.ts.net",
        "a.ts.net",
        "A.b.ts.net",
    ] {
        assert!(Pairing::enable(host).is_none());
    }
    let now = Instant::now();
    let mut server = Pairing::enable(HOST).unwrap();
    let invite = server.issue(now).unwrap();
    let body = serde_json::to_vec(&json!({"invite": invite})).unwrap();
    let headers = json_headers(HOST, ORIGIN);
    let non_loopback = Request {
        peer: Ipv4Addr::new(192, 0, 2, 1).into(),
        method: "POST",
        path: "/api/mobile/v1/claim",
        headers: &headers,
        body: &body,
    };
    assert_eq!(server.handle(now, non_loopback).status, 403);
    let mut handle = |method: &str, path: &str, headers: &[(&str, &str)], body: &[u8]| {
        server.handle(now, loopback(method, path, headers, body))
    };
    const PATH: &str = "/api/mobile/v1/claim";
    for origin in [
        "http://prisme.private-test.ts.net",
        "null",
        "https://evil.invalid",
        "https://prisme.private-test.ts.net.evil.invalid",
        "https://prisme.private-test.ts.net:10000",
        "https://prisme.private-test.ts.net/",
    ] {
        let mut foreign = headers;
        foreign[1].1 = origin;
        assert_eq!(handle("POST", PATH, &foreign, &body).status, 403);
    }
    let proxy = [
        ("Host", "127.0.0.1"),
        ("Origin", ORIGIN),
        ("Content-Type", "application/json"),
        ("X-Forwarded-Host", HOST),
        ("X-Forwarded-Proto", "https"),
    ];
    assert_eq!(handle("POST", PATH, &proxy, &body).status, 403);
    let no_origin = [headers[0], headers[2]];
    assert_eq!(handle("POST", PATH, &no_origin, &body).status, 403);
    let two_origins = [headers[0], headers[1], ("origin", ORIGIN), headers[2]];
    assert_eq!(handle("POST", PATH, &two_origins, &body).status, 403);
    assert_eq!(handle("OPTIONS", PATH, &headers, &body).status, 405);
    let query = "/api/mobile/v1/claim?invite=placeholder";
    assert_eq!(handle("POST", query, &headers, &body).status, 404);
    for invalid in [
        b"[]".as_slice(),
        b"{}",
        br#"{"invite":"xyz","invite":"xyz"}"#,
        &[b' '; 100],
    ] {
        assert_eq!(handle("POST", PATH, &headers, invalid).status, 400);
    }
    let reply = handle("POST", PATH, &headers, &body);
    assert_eq!(reply.status, 202);
    assert!(
        reply
            .headers()
            .any(|(name, value)| name == "Cache-Control" && value == "no-store")
    );
    assert!(
        !reply
            .headers()
            .any(|(name, _)| name.starts_with("Access-Control-"))
    );
}

#[cfg(feature = "mobile-token-lab")]
#[test]
fn bearer_lab_uses_exact_origin_without_ambient_credentials() {
    const AUTHORITY: &str = "prisme.token-test.ts.net:8443";
    const PRIVATE: &str = "https://prisme.token-test.ts.net:8443";
    const PUBLIC: &str = "https://prisme.token-test.ts.net:10000";
    fn send(
        server: &mut Pairing<true>,
        now: Instant,
        op: &str,
        origin: &str,
        body: &[u8],
        extra: Option<(&str, &str)>,
    ) -> Reply {
        let mut headers = json_headers(AUTHORITY, origin).to_vec();
        headers.extend(extra);
        let path = format!("/api/mobile/token-lab/v1/{op}");
        server.handle(now, loopback("POST", &path, &headers, body))
    }
    // Code HTTP d’un appel au corps `{}` depuis l’origine privée.
    fn check(s: &mut Pairing<true>, now: Instant, op: &str, auth: Option<(&str, &str)>) -> u16 {
        send(s, now, op, PRIVATE, b"{}", auth).status
    }
    fn token(reply: &Reply) -> &str {
        assert!(
            reply
                .headers()
                .all(|(name, _)| name != "Set-Cookie" && !name.starts_with("Access-Control-"))
        );
        reply
            .headers()
            .find(|(name, _)| *name == "Prisme-Token")
            .expect("explicit proof")
            .1
    }
    fn vectors() -> Value {
        serde_json::from_str(include_str!(
            "../../tools/tests/mobile/mobile-token-json-fixture.json"
        ))
        .unwrap()
    }
    fn enroll(server: &mut Pairing<true>, now: Instant) -> String {
        let invite = server.issue(now).unwrap();
        let fixture = vectors();
        for bad in fixture["badClaim"].as_array().unwrap() {
            let invalid = bad.as_str().unwrap().replace("@TOKEN@", &invite);
            let reply = send(server, now, "claim", PRIVATE, invalid.as_bytes(), None);
            assert_eq!(reply.status, 400);
        }
        let bad_proof = fixture["badProof"].as_str().unwrap().as_bytes();
        let reply = send(server, now, "claim", PRIVATE, bad_proof, None);
        assert_eq!(reply.status, 401);
        let body = fixture["claim"]
            .as_str()
            .unwrap()
            .replace("@NIBBLE@", &format!("{:02x}", invite.as_bytes()[0]))
            .replace("@TAIL@", &invite[1..])
            .into_bytes();
        for bad in ["null", PUBLIC, "https://prisme.token-test.ts.net"] {
            assert_eq!(send(server, now, "claim", bad, &body, None).status, 403);
        }
        let jar = Some(("Cookie", "other=test"));
        let reply = send(server, now, "claim", PRIVATE, &body, jar);
        assert_eq!(reply.status, 403);
        let pending = send(server, now, "claim", PRIVATE, &body, None);
        assert_eq!(pending.status, 202);
        let pending_auth = format!("Bearer {}", token(&pending));
        let proof = Some(("Authorization", pending_auth.as_str()));
        assert_eq!(check(server, now, "status", proof), 401);
        assert_eq!(check(server, now, "confirm", proof), 202);
        assert!(server.approve(now, pending.body["code"].as_str().unwrap()));
        let active = send(server, now, "confirm", PRIVATE, b"{}", proof);
        assert_eq!(active.status, 200);
        assert!(token(&active) != token(&pending));
        assert_eq!(check(server, now, "confirm", proof), 401);
        format!("Bearer {}", token(&active))
    }
    assert!(Pairing::<true>::enable_token(PUBLIC, &[PUBLIC]).is_none());
    assert!(
        Pairing::<true>::enable_token("https://prisme.token-test.ts.net:08443", &[PUBLIC])
            .is_none()
    );
    let now = Instant::now();
    assert!(Pairing::<true>::default().issue(now).is_none());
    let mut server = Pairing::<true>::enable_token(PRIVATE, &[PUBLIC]).unwrap();
    let auth = enroll(&mut server, now);
    let proof = Some(("Authorization", auth.as_str()));
    let fixture = vectors();
    for invalid in fixture["badEmpty"].as_array().unwrap() {
        let invalid = invalid.as_str().unwrap().as_bytes();
        let reply = send(&mut server, now, "status", PRIVATE, invalid, proof);
        assert_eq!(reply.status, 400);
    }
    let empty = fixture["empty"].as_str().unwrap().as_bytes();
    let read = send(&mut server, now, "status", PRIVATE, empty, proof);
    assert_eq!(read.status, 200);
    assert_eq!(read.body["source"], "mock");
    assert!(
        read.headers()
            .any(|(name, value)| name == "Content-Security-Policy"
                && value.contains("frame-ancestors 'none'"))
    );
    let expires = now + Duration::from_secs(600);
    assert_eq!(check(&mut server, expires, "status", proof), 401);
    let new_auth = enroll(&mut server, expires);
    server.revoke();
    let stale = Some(("Authorization", new_auth.as_str()));
    assert_eq!(check(&mut server, expires, "status", stale), 401);
}
