use super::*;
use crate::{
    mobile_trust::tests::{FixtureDir, ORIGIN, enroll},
    studio::{SCENES, Scene},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde_json::Value;
use std::time::{SystemTime, UNIX_EPOCH};
use webauthn_authenticator_rs::{WebauthnAuthenticator, softpasskey::SoftPasskey};

struct Probe {
    router: Arc<Router>,
    generation: Option<Uuid>,
}
fn clock() -> Host {
    Host {
        desktop: Some(1),
        now: Instant::now(),
        unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs(),
    }
}
fn request(path: &str, origin: &str, size: usize) -> hyper::http::request::Builder {
    Request::post(format!("{PREFIX}{path}"))
        .header("host", ORIGIN.strip_prefix("https://").unwrap())
        .header("origin", origin)
        .header("content-type", "application/json")
        .header("content-length", size)
}
impl Probe {
    fn new(owner: &owner::OwnerStore, generation: Option<Uuid>) -> Self {
        Self {
            router: owner.fixture_router(),
            generation,
        }
    }
    fn arm(&self) {
        self.router
            .lock()
            .unwrap()
            .trust
            .arm_local(clock())
            .unwrap();
    }
    async fn post(&self, path: &str, body: Value, proof: Option<&str>) -> Reply {
        let body = body.to_string();
        let mut request = request(path, ORIGIN, body.len());
        if let Some(proof) = proof {
            request = request.header("authorization", format!("Bearer {proof}"));
        }
        self.router
            .request_inner(
                request.body(Full::new(Bytes::from(body))).unwrap(),
                clock,
                self.generation,
            )
            .await
    }
    async fn expect(&self, status: u16, path: &str, data: Value, proof: Option<&str>) -> Reply {
        let reply = self.post(path, data, proof).await;
        assert_eq!(reply.status(), status, "{path}");
        reply
    }
    async fn session(&self, status: u16, path: &str, id: Uuid, proof: &str) -> Reply {
        self.expect(status, path, json!({"id":id}), Some(proof))
            .await
    }
    async fn light(&self, status: u16, id: Uuid, action: &Value, proof: &str) -> Reply {
        self.expect(
            status,
            "light",
            json!({"id":id,"action":action}),
            Some(proof),
        )
        .await
    }
    #[cfg(feature = "mobile-trust-panel-lab")]
    async fn read(&self, id: Uuid, proof: &str) -> Value {
        body(self.session(200, "read", id, proof).await).await
    }
    async fn sign_in(&self, id: Uuid, phone: &mut SoftPasskey) -> String {
        let begin = self.expect(200, "begin", json!({"id":id}), None).await;
        let begin = body(begin).await;
        let credential = phone
            .do_authentication(
                ORIGIN.parse().unwrap(),
                serde_json::from_value(begin["options"].clone()).unwrap(),
            )
            .unwrap();
        let reply = self
            .expect(
                200,
                "finish",
                json!({"id":id,"ceremony":begin["ceremony"],"credential":credential}),
                None,
            )
            .await;
        header(reply.headers(), "Prisme-Token").unwrap().into()
    }
}
async fn body(reply: Reply) -> Value {
    decode(&reply.into_body().collect().await.unwrap().to_bytes()).unwrap()
}

fn enroll_editor(trust: &mut Trust) -> (Uuid, SoftPasskey) {
    enroll(
        trust,
        clock(),
        "Editor",
        Scope {
            lighting: true,
            ..Scope::default()
        },
    )
}

#[cfg(feature = "mobile-trust-rgb-owner")]
#[tokio::test]
async fn invitation_and_lighting_sign_in_observe_the_desktop_at_their_own_commit() {
    use crate::mobile_trust::tests::{auth_answer, sign_in};
    let dir = FixtureDir::new();
    let mut router = Router::open(&dir.0, ORIGIN, None).unwrap();
    router.lights = Some(Default::default());
    let now = clock();
    let generation = router
        .reserve(Arc::new(MobileAccess::lighting()), || now)
        .unwrap();
    let Mutable { trust, invites } = &mut *router.state.get_mut().unwrap();
    let (reader, mut phone) = enroll(trust, now, "Lecture", Scope::default());
    let _ = sign_in(trust, now, reader, &mut phone);
    let token = invites.invite(trust, now, false).unwrap();
    let claim = || {
        let data = json!({"invite":token}).to_string();
        request("claim", ORIGIN, data.len())
            .body(Full::new(Bytes::from(data)))
            .unwrap()
    };
    let seen = std::cell::Cell::new(false);
    let locked = || Host {
        desktop: (!seen.replace(true)).then_some(1),
        ..now
    };
    let reply = router
        .request_inner(claim(), locked, Some(generation))
        .await;
    assert_eq!(reply.status(), 403);
    let later = || Host {
        now: now.now + Duration::from_secs(37),
        ..now
    };
    let reply = router.request_inner(claim(), later, Some(generation)).await;
    assert_eq!(reply.status(), 202);
    assert_eq!(body(reply).await["expiresInMs"], 83_000);
    assert!(!router.lock().unwrap().trust.sessions.contains_key(&reader));

    // Une nouvelle lecture reste courte ; un autre téléphone peut mémoriser ses lumières.
    let trust = &mut router.state.get_mut().unwrap().trust;
    let _ = sign_in(trust, later(), reader, &mut phone);
    let (lamp, mut remote) = enroll(
        trust,
        later(),
        "Lampe",
        Scope {
            devices: true,
            ..Scope::default()
        },
    );
    let (ceremony, credential) = auth_answer(trust, later(), lamp, &mut remote);
    let input = json!({"id":lamp,"ceremony":ceremony,"credential":credential}).to_string();
    let after_auth = || Host {
        desktop: (!router
            .phones_changed
            .load(std::sync::atomic::Ordering::Acquire))
        .then_some(1),
        ..later()
    };
    let reply = router.sign_in_lights(input.as_bytes(), after_auth).unwrap();
    assert!(reply.headers().contains_key("set-cookie"));
    let trust = &mut router.lock().unwrap().trust;
    let hash = trust.registry.grants[&lamp].lighting_sessions[0];
    assert!(trust.permitted(after_auth(), lamp, &hash, Right::Devices));
    assert!(!trust.sessions.contains_key(&reader));
}

#[tokio::test]
async fn established_rights_route_through_the_same_owner_and_inert_renderer() {
    let dir = FixtureDir::new();
    let (a, mut reader, b, mut editor) = {
        let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
        trust.arm_local(clock()).unwrap();
        let (a, reader) = enroll(&mut trust, clock(), "Reader", Scope::default());
        let (b, editor) = enroll_editor(&mut trust);
        trust.clean_stop().unwrap();
        (a, reader, b, editor)
    };
    let mut owner = owner::OwnerStore::open(&dir.0, ORIGIN);
    assert!(
        owner.snapshot().phase == owner::OwnerPhase::Off && owner.snapshot().devices.len() == 2,
        "the real Settings view offers an explicit Arm, with no listener yet"
    );
    let probe = Probe::new(&owner, None);
    for (origin, size, status) in [
        (ORIGIN, 129, 413),
        ("https://other.fixture.ts.net:10443", 2, 403),
    ] {
        let request = request("begin", origin, size)
            .body(Full::new(Bytes::from_static(b"{}")))
            .unwrap();
        let reply = probe.router.request(request, clock).await;
        assert_eq!(reply.status(), status);
    }
    probe.expect(401, "begin", json!({"id":a}), None).await;
    probe.expect(401, "enroll", json!({}), None).await;
    probe.arm(); // Test-only authority, no bind.
    let reader = probe.sign_in(a, &mut reader).await;
    let editor = probe.sign_in(b, &mut editor).await;
    let edit = json!({"kind":"brightness","value":42});
    for id in [a, b] {
        probe.light(401, id, &edit, &reader).await;
    }
    let index = |scene| {
        SCENES
            .iter()
            .position(|&candidate| candidate == scene)
            .unwrap()
    };
    let solid = index(Scene::Solid);
    for action in [
        json!({"kind":"effect","index":solid}),
        json!({"kind":"color","scene":solid,"rgb":[100,50,10]}),
    ] {
        probe.light(200, b, &action, &editor).await;
    }
    let changed = body(probe.light(200, b, &edit, &editor).await).await;
    assert_eq!(changed["brightness"], 42);
    assert_eq!(changed["output"], "preview");
    assert!(changed.get("devices").is_none());
    let pixels = STANDARD
        .decode(changed["thumbnail"].as_str().unwrap())
        .unwrap();
    assert!(
        pixels.len() == 12 * 6 * 3 && pixels.as_chunks::<3>().0.iter().all(|&c| c == [42, 21, 4])
    );
    let action = json!({"kind":"effect","index":index(Scene::Screen)});
    probe.light(400, b, &action, &editor).await;
    let read = probe.session(200, "read", a, &reader).await;
    assert_eq!(body(read).await["status"], changed);
    let page = probe
        .expect(200, "effects", json!({"id":a,"page":0}), Some(&reader))
        .await;
    assert!(body(page).await["effects"].as_array().unwrap().len() <= 40);
    probe.session(200, "leave", a, &reader).await;
    probe.session(401, "read", a, &reader).await;
    owner.dispatch(owner::OwnerAction::Revoke(b)).unwrap();
    probe.session(401, "read", b, &editor).await;
    drop(owner);
    probe.expect(401, "begin", json!({"id":a}), None).await;
    assert_eq!(
        probe.router.preview.lock().unwrap().snapshot(),
        PublicPreview::new().snapshot()
    );
}

#[test]
fn local_settings_owns_the_real_loopback_enrollment_and_sticky_stop() {
    use owner::{OwnerAction as Act, OwnerPhase};
    use std::{
        io::{ErrorKind, Read, Write},
        net::{Ipv4Addr, TcpStream},
        sync::atomic::{AtomicBool, Ordering},
        thread::sleep,
    };

    let dir = FixtureDir::new();
    let mut owner = owner::OwnerStore::open(&dir.0, ORIGIN);
    let unlocked = Arc::new(AtomicBool::new(true));
    let arm = |owner: &mut owner::OwnerStore| {
        let unlocked = unlocked.clone();
        owner.fixture_arm(Arc::new(MobileAccess::loopback_fixture(1)), move || Host {
            desktop: unlocked.load(Ordering::Acquire).then_some(1),
            ..clock()
        })
    };
    assert!(owner.port().is_none() && owner.snapshot().phase == OwnerPhase::Off);
    assert!(owner.dispatch(Act::Invite { lighting: true }).is_err());
    arm(&mut owner).unwrap();
    assert!(arm(&mut owner).is_err());
    let addr = (Ipv4Addr::LOCALHOST, owner.port().unwrap()).into();
    let host = ORIGIN.strip_prefix("https://").unwrap();
    let call = |path: &str, post: Option<Value>, proof: Option<&str>, late: bool| {
        let mut connection = TcpStream::connect_timeout(&addr, Duration::from_secs(3)).unwrap();
        connection
            .set_read_timeout(Some(Duration::from_secs(3)))
            .unwrap();
        let method = if post.is_some() { "POST" } else { "GET" };
        let data = post.map(|value| value.to_string()).unwrap_or_default();
        write!(connection, "{method} {path} HTTP/1.1\r\nHost: {host}\r\nOrigin: {ORIGIN}\r\nContent-Type: application/json\r\nContent-Length: {}\r\n", data.len()).unwrap();
        if let Some(proof) = proof {
            write!(connection, "Authorization: Bearer {proof}\r\n").unwrap();
        }
        connection
            .write_all(b"Tailscale-User-Login: fixture\r\nConnection: close\r\n\r\n")
            .unwrap();
        if late {
            sleep(Duration::from_millis(200));
        }
        connection.write_all(data.as_bytes()).unwrap();
        let mut text = String::new();
        connection.read_to_string(&mut text).unwrap();
        let (head, body) = text.split_once("\r\n\r\n").unwrap();
        let status = head
            .split_whitespace()
            .nth(1)
            .unwrap()
            .parse::<u16>()
            .unwrap();
        let proof = head
            .lines()
            .filter_map(|line| line.split_once(": "))
            .find_map(|(name, value)| {
                name.eq_ignore_ascii_case("prisme-token")
                    .then(|| value.to_owned())
            });
        (status, body.to_owned(), proof)
    };
    let post = |op: &str, data: Value, proof: Option<&str>, expected: u16| {
        let (status, data, proof) = call(&format!("{PREFIX}{op}"), Some(data), proof, false);
        assert_eq!(status, expected, "{op}");
        (serde_json::from_str::<Value>(&data).unwrap(), proof)
    };
    let (status, html, _) = call("/", None, None, false);
    assert_eq!(status, 200);
    assert!(html.contains("/trust-client.mjs") && !html.contains("/lab-client.mjs"));

    owner.dispatch(Act::Invite { lighting: true }).unwrap();
    let (claim, temporary) = post(
        "claim",
        json!({"invite":owner.invitation().unwrap()}),
        None,
        202,
    );
    let temporary = temporary.as_deref();
    assert!(post("confirm", json!({}), temporary, 202).1.is_none());
    owner
        .dispatch(Act::Compare {
            code: claim["code"].as_str().unwrap().into(),
        })
        .unwrap();
    assert!(owner.invitation().is_none());
    let (confirmed, pairing) = post("confirm", json!({}), temporary, 200);
    assert!(confirmed.get("status").is_none());
    let pairing = pairing.as_deref();
    post("enroll", json!({}), temporary, 401);
    let (setup, _) = post("enroll", json!({}), pairing, 200);
    let id: Uuid = serde_json::from_value(setup["id"].clone()).unwrap();
    let mut phone = SoftPasskey::new(true);
    let credential = phone
        .do_registration(
            ORIGIN.parse().unwrap(),
            serde_json::from_value(setup["options"].clone()).unwrap(),
        )
        .unwrap();
    post(
        "register",
        json!({"id":Uuid::new_v4(),"credential":credential}),
        pairing,
        401,
    );
    let registration = json!({"id":id,"credential":credential});
    post("register", registration.clone(), pairing, 202);
    post("register", registration, pairing, 401);
    post("begin", json!({"id":id}), None, 401);
    assert!(owner.poll());
    assert!(owner.dispatch(Act::Approve(Uuid::new_v4())).is_err());
    owner.dispatch(Act::Approve(id)).unwrap();
    let (options, _) = post("begin", json!({"id":id}), None, 200);
    let answer = phone
        .do_authentication(
            ORIGIN.parse().unwrap(),
            serde_json::from_value(options["options"].clone()).unwrap(),
        )
        .unwrap();
    let (receipt, token) = post(
        "finish",
        json!({"id":id,"ceremony":options["ceremony"],"credential":answer}),
        None,
        200,
    );
    assert_eq!(receipt["access"], "lighting");
    let proof = token.as_deref();
    let (changed, _) = post(
        "light",
        json!({"id":id,"action":{"kind":"brightness","value":63}}),
        proof,
        200,
    );
    assert_eq!(changed["output"], "preview");
    assert_eq!(changed["brightness"], 63);
    assert_eq!(
        post("read", json!({"id":id}), proof, 200).0["status"],
        changed
    );
    assert_eq!(post("read", json!({"id":id}), None, 401).0["status"], 401);

    unlocked.store(false, Ordering::Release);
    assert_eq!(
        call(
            &format!("{PREFIX}read"),
            Some(json!({"id":id})),
            proof,
            true
        )
        .0,
        401
    );
    unlocked.store(true, Ordering::Release);
    post("read", json!({"id":id}), proof, 401);
    assert!(owner.poll() && owner.port().is_none());
    assert_eq!(
        TcpStream::connect_timeout(&addr, Duration::from_secs(3))
            .unwrap_err()
            .kind(),
        ErrorKind::ConnectionRefused
    );
    arm(&mut owner).unwrap();
    owner.request_stop().unwrap();
    {
        let route = owner.fixture_router();
        let state = route.state.lock().unwrap();
        assert!(state.trust.arm.is_none() && state.trust.listener.is_some());
    }
    assert!(owner.port().is_none() && owner.snapshot().phase == OwnerPhase::Stopping);
    assert!(owner.dispatch(Act::Arm).is_err());
    let until = Instant::now() + Duration::from_secs(3);
    while !owner.poll() && Instant::now() < until {
        sleep(Duration::from_millis(2));
    }
    assert_eq!(owner.snapshot().phase, OwnerPhase::Off);
    arm(&mut owner).unwrap();
    owner.dispatch(Act::Stop).unwrap();
    drop(owner);
    let mut owner = owner::OwnerStore::open(&dir.0, ORIGIN);
    assert!(owner.port().is_none() && owner.snapshot().devices.len() == 1);
    arm(&mut owner).unwrap();
    let saving = OpenOptions::new()
        .read(true)
        .share_mode(0)
        .open(dir.0.join(VAULT))
        .unwrap();
    assert!(owner.dispatch(Act::Revoke(id)).is_err());
    assert!(owner.port().is_none());
    drop(saving);
    drop(owner);
    let mut owner = owner::OwnerStore::open(&dir.0, ORIGIN);
    assert!(
        matches!(owner.snapshot().phase, OwnerPhase::Recovery { pending: Some(actual), .. } if actual == id)
    );
    owner.dispatch(Act::Recover(id)).unwrap();
    assert_eq!(owner.snapshot().phase, OwnerPhase::Off);
    assert!(owner.snapshot().devices.is_empty() && owner.port().is_none());
}

#[tokio::test]
async fn trusted_studio_publishes_the_actual_renderer_state() {
    use crate::runtime::mobile::preview_lab::Engine;
    use std::{future::poll_fn, task::Poll};
    let dir = FixtureDir::new();
    let studio_dir = FixtureDir(dir.0.join(STUDIO_VAULT_DIR));
    std::fs::create_dir(&studio_dir.0).unwrap();
    let register_editor = |dir: &Path| {
        let mut trust = Trust::open(dir, ORIGIN).unwrap();
        trust.arm_local(clock()).unwrap();
        let editor = enroll_editor(&mut trust);
        trust.clean_stop().unwrap();
        editor
    };
    let (old, _) = register_editor(&dir.0);
    let copied = studio_dir.0.join(VAULT);
    std::fs::copy(dir.0.join(VAULT), &copied).unwrap();
    assert!(matches!(
        Trust::open(&studio_dir.0, ORIGIN),
        Err(Denied::Storage)
    ));
    std::fs::remove_file(copied).unwrap();
    let (id, mut phone) = register_editor(&studio_dir.0);
    let mut engine = Engine::new();
    let mut owner = owner::OwnerStore::open_target(
        &studio_dir.0,
        ORIGIN,
        Some(TrustedStudio {
            view: engine.published.clone(),
            control: engine.control.clone(),
        }),
    );
    let probe = Probe::new(&owner, None);
    assert!(probe.router.studio() && owner.port().is_none());
    probe.arm();
    probe.expect(401, "begin", json!({"id":old}), None).await;
    let proof = probe.sign_in(id, &mut phone).await;
    let read = || probe.session(200, "read", id, &proof);
    assert_eq!(engine.brightness(), 100);
    probe
        .light(400, id, &json!({"kind":"power","on":true}), &proof)
        .await;
    for (status, value) in [(200, 37), (401, 69)] {
        let mut request = std::pin::pin!(probe.expect(
            status,
            "light",
            json!({"id":id,"action":{"kind":"brightness","value":value}}),
            Some(&proof),
        ));
        let queued = poll_fn(|cx| Poll::Ready(request.as_mut().poll(cx).is_pending())).await;
        assert!(
            queued,
            "HTTP must wait for the attached Studio, not a second preview"
        );
        if status == 401 {
            owner.dispatch(owner::OwnerAction::Revoke(id)).unwrap();
        }
        engine.apply(1);
        let result = body(request.await).await;
        assert_eq!(
            engine.brightness(),
            37,
            "the Studio publishes only the authorized edit"
        );
        if status == 200 {
            assert_eq!(result["target"], "studio");
            assert_eq!(result["output"], "preview");
            assert!(result.get("devices").is_none());
            assert_eq!(body(read().await).await["status"], result);
        }
    }
    probe.session(401, "read", id, &proof).await;
}

#[cfg(feature = "mobile-trust-panel-lab")]
pub(crate) enum RgbStep {
    Work,
    SceneChanged,
    Idle,
}

#[cfg(feature = "mobile-trust-panel-lab")]
pub(crate) async fn targeted_rgb_roundtrip(
    control: crate::runtime::mobile::Control,
    view: Arc<Mutex<crate::runtime::View>>,
    replace: bool,
    mut drive: impl FnMut(RgbStep),
) {
    let dir = FixtureDir::new();
    let desktop = Arc::new(MobileAccess::loopback_fixture(1));
    #[cfg(feature = "mobile-trust-rgb-owner")]
    if !replace {
        let recovered = FixtureDir::new();
        {
            let mut trust = Trust::open(&recovered.0, ORIGIN).unwrap();
            trust.arm_local(clock()).unwrap();
            let _ = enroll(&mut trust, clock(), "Former paired phone", Scope::default());
            trust.vault.vouch(false).unwrap();
        } // Durable marker after a failed save, no running service and no live lease.
        let mut owner =
            owner::OwnerStore::open_rgb(&recovered.0, ORIGIN, view.clone(), control.clone());
        assert!(matches!(
            owner.snapshot().phase,
            OwnerPhase::Recovery { .. }
        ));
        owner.dispatch(OwnerAction::ResetAll).unwrap();
        assert!(owner.snapshot().phase == OwnerPhase::Off && owner.port().is_none());
        assert!(owner.snapshot().devices.is_empty());
        assert!(
            owner
                .fixture_router()
                .rgb
                .as_ref()
                .is_some_and(|rgb| rgb.native),
            "RGB recovery must not become Preview"
        );
    }
    let mut owner = owner::OwnerStore::open(&dir.0, ORIGIN);
    let (a, mut selected, b, mut other) = {
        let router = owner.fixture_router();
        let mut state = router.lock().unwrap();
        state.trust.arm_local(clock()).unwrap();
        let (a, selected) = enroll(
            &mut state.trust,
            clock(),
            "Selected phone",
            Scope::default(),
        );
        let (b, other) = enroll(&mut state.trust, clock(), "Other phone", Scope::default());
        state.trust.clean_stop().unwrap();
        (a, selected, b, other)
    };
    let message = json!({"id":a,"value":50});
    let input = message.to_string();
    let post = request("rgb-brightness", ORIGIN, input.len())
        .body(Full::new(Bytes::from(input)))
        .unwrap();
    assert_eq!(
        owner.fixture_router().request(post, clock).await.status(),
        404,
        "absent in ordinary Trust"
    );
    let generation = owner
        .fixture_rgb(
            rgb::TargetedRgb {
                control,
                view,
                native: cfg!(feature = "mobile-trust-rgb-owner"),
            },
            desktop,
            clock,
        )
        .unwrap();
    assert_eq!(owner.rgb_choices(), ["base"]);
    let probe = Probe::new(&owner, Some(generation));
    let rgb = async |status, data, proof: &str| {
        probe
            .expect(status, "rgb-brightness", data, Some(proof))
            .await
    };
    let initial_token = probe.sign_in(a, &mut selected).await;
    let other_token = probe.sign_in(b, &mut other).await;
    assert!(
        probe
            .read(a, &initial_token)
            .await
            .get("targetedRgb")
            .is_none()
    );
    rgb(401, message.clone(), &initial_token).await;
    let click = |owner: &owner::OwnerStore, zone| {
        let view = owner.snapshot();
        crate::ui::owner_rgb_click(
            view,
            view.devices.iter().position(|d| d.id == a).unwrap(),
            owner.rgb_choices(),
            zone,
        )
    };
    assert!(click(&owner, "pad").is_none());
    assert!(
        owner
            .dispatch(OwnerAction::ApproveRgb {
                phone: a,
                zone: "pad"
            })
            .is_err()
    );
    owner.dispatch(click(&owner, "base").unwrap()).unwrap();
    assert!(!owner.poll());
    drive(RgbStep::Work);
    let token = probe.sign_in(a, &mut selected).await;
    assert!(owner.poll());
    assert_eq!(owner.snapshot().notice, Some("Autorisation RGB refusée."));
    assert_eq!(owner.rgb_choices(), ["base", "pad"]);
    owner.dispatch(click(&owner, "base").unwrap()).unwrap();
    assert!(!owner.poll());
    drive(RgbStep::Work);
    drive(RgbStep::SceneChanged);
    assert!(owner.poll());
    assert_eq!(owner.snapshot().notice, Some("Autorisation RGB refusée."));
    rgb(401, message.clone(), &token).await;
    #[cfg(feature = "mobile-trust-rgb-owner")]
    {
        owner = crate::ui::owner_rgb_panel_click(owner, a, "base");
    }
    #[cfg(not(feature = "mobile-trust-rgb-owner"))]
    owner.dispatch(click(&owner, "base").unwrap()).unwrap();
    drive(RgbStep::Work);
    assert!(owner.poll());
    let notice = if cfg!(feature = "mobile-trust-rgb-owner") {
        "Zone RGB autorisée pour ce téléphone."
    } else {
        "Zone RGB autorisée."
    };
    assert_eq!(owner.snapshot().notice, Some(notice));
    assert_eq!(
        probe.read(a, &token).await["targetedRgb"],
        json!({"authorized":true})
    );
    assert!(
        probe
            .read(b, &other_token)
            .await
            .get("targetedRgb")
            .is_none()
    );
    let bound = {
        let mut state = probe.router.lock().unwrap();
        let bound = state.trust.sessions[&a]
            .targeted_rgb
            .as_ref()
            .unwrap()
            .clone();
        assert!(
            state
                .trust
                .approve_selected_rgb(clock(), a, bound.clone())
                .is_err()
        );
        assert!(
            state
                .trust
                .approve_selected_rgb(clock(), b, bound.clone())
                .is_err()
        );
        bound
    };
    rgb(401, json!({"id":b,"value":50}), &other_token).await;
    rgb(401, message.clone(), &initial_token).await;
    rgb(400, json!({"id":a,"value":50,"zone":"pad"}), &token).await;
    rgb(400, json!({"id":a,"value":101}), &token).await;
    probe
        .light(401, a, &json!({"kind":"brightness","value":37}), &token)
        .await;
    use std::{future::poll_fn, task::Poll};
    let mut posted =
        std::pin::pin!(probe.expect(200, "rgb-brightness", message.clone(), Some(&token)));
    assert!(poll_fn(|cx| Poll::Ready(posted.as_mut().poll(cx).is_pending())).await);
    drive(RgbStep::Work);
    assert_eq!(
        body(posted.await).await,
        json!({"staged":true,"output":"targeted-rgb"})
    );
    let current = if replace {
        let current = probe.sign_in(a, &mut selected).await;
        assert!(probe.read(a, &current).await.get("targetedRgb").is_none());
        current
    } else {
        probe.session(200, "leave", a, &token).await;
        token.clone()
    };
    {
        let mut state = probe.router.lock().unwrap();
        for phone in [a, b] {
            assert!(
                state
                    .trust
                    .approve_selected_rgb(clock(), phone, bound.clone())
                    .is_err()
            );
        }
        assert!(
            probe
                .router
                .rgb
                .as_ref()
                .unwrap()
                .control
                .stage_bound_rgb(bound, 22)
                .is_err()
        );
    }
    rgb(401, message.clone(), &current).await;
    drive(RgbStep::Idle);
    owner.dispatch(OwnerAction::Stop).unwrap();
    assert!(owner.rgb_choices().is_empty() && owner.port().is_none());
    #[cfg(not(feature = "mobile-trust-rgb-owner"))]
    assert!(
        owner.dispatch(OwnerAction::Arm).is_err(),
        "fixture cannot fall through to another listener"
    );
    rgb(401, message, &token).await;
}
