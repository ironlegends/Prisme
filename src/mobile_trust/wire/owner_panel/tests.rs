use super::*;
use crate::mobile_trust::owner_panel::OwnerPanel;
use crate::mobile_trust::preview::PreviewChange;
use crate::mobile_trust::tests::FixtureDir;
use crate::runtime::mobile::{Control, preview_lab::Engine};
use crate::ui::owner_power;
use std::{
    io::Write,
    net::{SocketAddr, TcpStream},
    sync::mpsc,
    thread::JoinHandle,
};
use webauthn_authenticator_rs::{WebauthnAuthenticator, softpasskey::SoftPasskey};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PreviewInput {
    id: Uuid,
    action: PreviewChange,
}

pub(in crate::mobile_trust::wire) struct PanelWire {
    owner: Arc<Mutex<OwnerPanel>>,
    control: Control,
    engine: mpsc::Sender<()>,
    published: Arc<Mutex<crate::runtime::View>>,
}

impl PanelWire {
    pub(in crate::mobile_trust::wire) async fn reply(&self, call: Call<'_>) -> Outcome<Wire> {
        let pending = {
            let mut owner = self.owner.lock().map_err(|_| Denied::Storage)?;
            let lab = owner.lab.as_mut().ok_or(Denied::Inactive)?;
            if call.op != "light" {
                let reading = call.op == "read";
                let result = lab.route(call);
                if lab.trust.storage_fault || matches!(&result, Err(Denied::Storage)) {
                    owner.storage_blocked();
                }
                let mut reply = result?;
                if reading {
                    reply.1 = Engine::readback(&self.published).ok_or(Denied::Inactive)?;
                }
                return Ok(reply);
            }
            let input: PreviewInput = decode(call.body)?;
            let proof = call.bearer.ok_or(Denied::Unauthorized)?;
            lab.trust
                .preview_change(host(), input.id, proof, input.action, &self.control)?
        };
        self.engine.send(()).map_err(|_| Denied::Inactive)?;
        let complete = timeout(Duration::from_secs(2), pending.wait_wire())
            .await
            .map_err(|_| Denied::Inactive)??;
        let mut owner = self.owner.lock().map_err(|_| Denied::Storage)?;
        let lab = owner.lab.as_mut().ok_or(Denied::Inactive)?;
        let actual = lab.trust.preview_receipt(host, complete)?;
        Ok(Wire::ok(actual.public_preview()))
    }
}

struct Loopback {
    owner: Arc<Mutex<OwnerPanel>>,
    addr: SocketAddr,
    generation: Uuid,
    threads: Option<(WireStop, JoinHandle<()>, JoinHandle<()>)>,
}

impl Loopback {
    fn open(dir: &Path) -> Outcome<Self> {
        let mut panel = OwnerPanel::open(dir);
        let lab = panel.lab.as_mut().ok_or(Denied::Storage)?;
        let (bound, generation) = bind_wire(&mut lab.trust)?;
        let owner = Arc::new(Mutex::new(panel));
        let addr = bound.local_addr().unwrap();
        assert_ne!(addr.port(), 10443);
        let (engine, rx) = mpsc::channel();
        let (ready, ctrl) = mpsc::sync_channel(1);
        let renderer = std::thread::spawn(move || {
            let mut inert = Engine::new(); // Construct the !Send runtime on its own thread.
            if ready
                .send((inert.control.clone(), inert.published.clone()))
                .is_err()
            {
                return;
            }
            while rx.recv().is_ok() {
                inert.apply(host().desktop.unwrap_or_default());
            }
        });
        let (control, published) = ctrl.recv_timeout(Duration::from_secs(2)).unwrap();
        let realm = PanelWire {
            owner: owner.clone(),
            control,
            engine,
            published,
        };
        let (stop, server) = start_wire(bound, Arc::new(realm));
        Ok(Self {
            owner,
            addr,
            generation,
            threads: Some((stop, server, renderer)),
        })
    }

    fn use_owner<T>(&self, act: impl FnOnce(&mut OwnerPanel) -> T) -> T {
        act(&mut self.owner.lock().unwrap())
    }

    fn dispatch(&self, action: OwnerAction) -> Result<(), &'static str> {
        self.use_owner(|p| p.dispatch(action))
    }

    fn snapshot(&self) -> OwnerView {
        self.use_owner(|p| p.snapshot())
    }

    fn close(&mut self) -> bool {
        let Some((stop, wire, engine)) = self.threads.take() else {
            return true;
        };
        {
            let mut panel = self.owner.lock().unwrap_or_else(|error| error.into_inner());
            panel.simulate_stop_outcome(false);
            let _ = panel.dispatch(OwnerAction::Stop);
        }
        drop(stop);
        let wire = wire.join().is_ok();
        let engine = engine.join().is_ok();
        wire && engine
            && self
                .owner
                .lock()
                .is_ok_and(|mut panel| panel.wire_closed(self.generation).is_ok())
    }
}

impl Drop for Loopback {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(feature = "mobile-trust-router")]
pub(in crate::mobile_trust::wire) fn browser_fixture() {
    if std::env::var("PRISME_TRUST_WIRE_FIXTURE").as_deref() != Ok("1") {
        return;
    }
    let profile = PathBuf::from(std::env::var_os("LOCALAPPDATA").expect("disposable profile"));
    let dir = PathBuf::from(std::env::var_os("PRISME_TRUST_LAB_DIR").expect("disposable vault"));
    assert!(dir.is_absolute() && dir == profile.join(VAULT_DIR) && dir.is_dir());
    let scratch = std::env::current_dir().expect("disposable working directory");
    assert!(
        profile == scratch.join("local")
            && std::env::temp_dir() == scratch
            && scratch
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("PrismeTrustWire-"))
    );
    product_commands(&dir);
}

#[cfg(feature = "mobile-trust-router")]
fn commands(mut local: impl FnMut(Local) -> Outcome<Value>) {
    use std::io::BufRead;
    const LIMIT: usize = 16 * 1024;
    let mut input = io::stdin().lock();
    let mut line = String::new();
    loop {
        line.clear();
        if !input
            .by_ref()
            .take((LIMIT + 1) as u64)
            .read_line(&mut line)
            .is_ok_and(|n| (1..=LIMIT).contains(&n))
        {
            break;
        }
        let command = decode::<Local>(line.as_bytes());
        let stop = matches!(command, Ok(Local::Stop));
        let (code, mut body) = match command.and_then(&mut local) {
            Ok(value) => (200, value),
            Err(err) => (status(err), json!({})),
        };
        body["status"] = json!(code);
        println!("PRISME_TRUST_LOCAL {body}");
        if let Some(port) = body.get("port") {
            println!("PRISME_TRUST_READY {}", json!({"port":port}));
        }
        if stop {
            assert_eq!(code, 200, "could not confirm fixture Stop");
            break;
        }
    }
}

#[cfg(feature = "mobile-trust-router")]
fn product_commands(dir: &Path) {
    let native = std::env::var("PRISME_TRUST_NATIVE_ARM").as_deref() == Ok("1");
    let studio = std::env::var("PRISME_TRUST_STUDIO_FIXTURE").as_deref() == Ok("1");
    #[cfg(feature = "mobile-trust-rgb-owner")]
    if std::env::var("PRISME_TRUST_RGB_FIXTURE").as_deref() == Ok("1") {
        assert!(
            !native && !studio,
            "RGB browser fixture is strictly synthetic"
        );
        let (target, worker, proof) = crate::runtime::mobile::targeted_rgb::tests::browser_rgb(1);
        product_session(
            owner::OwnerStore::open_rgb(dir, ORIGIN, target.view, target.control),
            false,
            Some(&proof),
        );
        worker.join().expect("isolated RGB renderer stopped");
        return;
    }
    if studio {
        assert!(
            !native,
            "the Studio fixture uses only its synthetic display"
        );
        let studio_dir = FixtureDir(dir.join(STUDIO_VAULT_DIR));
        std::fs::create_dir(&studio_dir.0).expect("new test-owned Studio vault");
        let (studio, worker) = Engine::browser_studio(host().desktop.unwrap());
        product_session(
            owner::OwnerStore::open_target(&studio_dir.0, ORIGIN, Some(studio)),
            false,
            #[cfg(feature = "mobile-trust-rgb-owner")]
            None,
        );
        worker.join().expect("isolated Studio renderer stopped");
    } else {
        product_session(
            owner::OwnerStore::open(dir, ORIGIN),
            native,
            #[cfg(feature = "mobile-trust-rgb-owner")]
            None,
        );
    }
}

#[cfg(feature = "mobile-trust-router")]
fn product_session(
    mut store: owner::OwnerStore,
    native: bool,
    #[cfg(feature = "mobile-trust-rgb-owner")] rgb_proof: Option<
        &dyn Fn() -> (usize, usize, Option<u8>),
    >,
) {
    use std::sync::atomic::{AtomicBool, Ordering};
    if store.snapshot().phase != OwnerPhase::Off {
        println!("PRISME_TRUST_BLOCKED");
        return;
    }
    let _display = if native {
        use crate::desktop;
        let Some(display) = desktop::DisplaySession::new() else {
            println!("PRISME_TRUST_BLOCKED");
            return;
        };
        let until = Instant::now() + Duration::from_millis(1500);
        while desktop::mobile_epoch().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(50));
        }
        if desktop::mobile_epoch().is_none() {
            println!(
                "PRISME_TRUST_BLOCKED {}",
                json!({"desktop":"inactive","display":desktop::powered(),"unlocked":desktop::unlocked()})
            );
            return;
        }
        Some(display)
    } else {
        None
    };
    // Test-owned authenticators for browser engines without a virtual WebAuthn device.
    let mut phones = [SoftPasskey::new(true), SoftPasskey::new(true)];
    let expired = Arc::new(AtomicBool::new(false));
    #[cfg(feature = "mobile-trust-thermal-owner")]
    let thermal_stale = Arc::new(AtomicBool::new(false));
    commands(|command| {
        store.poll();
        let action = match command {
            Local::Arm => {
                if native {
                    store
                        .dispatch(OwnerAction::Arm)
                        .map_err(|_| Denied::Inactive)?;
                    return Ok(
                        json!({"port":store.port().ok_or(Denied::Inactive)?,"desktop":"native"}),
                    );
                }
                let elapsed = expired.clone();
                store.fixture_arm(Arc::new(MobileAccess::loopback_fixture(1)), move || {
                    let mut state = host();
                    if elapsed.load(Ordering::Acquire) {
                        state.now += Duration::from_secs(91);
                    }
                    state
                })?;
                return Ok(json!({"port":store.port().ok_or(Denied::Inactive)?}));
            }
            Local::Stop => OwnerAction::Stop,
            Local::Invite { scope } => OwnerAction::Invite {
                lighting: matches!(scope, LocalScope::Lighting),
            },
            Local::Compare { code } => OwnerAction::Compare { code },
            Local::Approve { id } => OwnerAction::Approve(id),
            #[cfg(feature = "mobile-trust-rgb-owner")]
            Local::ApproveRgb { id } => {
                if rgb_proof.is_none() || native {
                    return Err(Denied::Invalid);
                }
                store
                    .dispatch(OwnerAction::ApproveRgb {
                        phone: id,
                        zone: "base",
                    })
                    .map_err(|_| Denied::Unauthorized)?;
                let until = Instant::now() + Duration::from_secs(1);
                while !store.poll() && Instant::now() < until {
                    std::thread::sleep(Duration::from_millis(2));
                }
                if store.snapshot().notice != Some("Zone RGB autorisée pour ce téléphone.") {
                    return Err(Denied::Unauthorized);
                }
                return Ok(json!({}));
            }
            #[cfg(feature = "mobile-trust-rgb-owner")]
            Local::RgbProof => {
                let (writes, other, pixel) = rgb_proof.ok_or(Denied::Invalid)?();
                return Ok(json!({"writes":writes,"otherWrites":other,"pixel":pixel}));
            }
            #[cfg(feature = "mobile-trust-thermal-owner")]
            Local::Thermals { id } if !native && store.studio() => {
                if let Some(id) = id {
                    let stale = thermal_stale.clone();
                    store.approve_thermals(id, Arc::new(move || {
                        if stale.load(Ordering::Acquire) { return None; }
                        let time = host().unix;
                        let board = crate::cooling::readings::decode(format!(
                            r#"{{"unix_s":{time},"fans":[{{"id":"fixture","role":"cpu","rpm":0}}]}}"#
                        ).as_bytes(), time);
                        Some(crate::monitor::Metrics { board, cpu_pct: Some(25), ..Default::default() })
                    })).map_err(|_| Denied::Unauthorized)?;
                } else {
                    thermal_stale.store(true, Ordering::Release);
                }
                return Ok(json!({}));
            }
            #[cfg(feature = "mobile-trust-thermal-owner")]
            Local::Thermals { .. } => return Err(Denied::Invalid),
            Local::Revoke { id } => OwnerAction::Revoke(id),
            Local::HoldVault => return Err(Denied::Invalid),
            Local::Expire if native => return Err(Denied::Invalid),
            Local::Expire => {
                expired.store(true, Ordering::Release);
                return Ok(json!({}));
            }
            Local::Credential {
                kind,
                slot,
                options,
            } => {
                let phone = phones.get_mut(slot).ok_or(Denied::Invalid)?;
                let origin = ORIGIN.parse().map_err(|_| Denied::Invalid)?;
                let credential = match kind {
                    FixtureOperation::Create => {
                        let options =
                            serde_json::from_value(options).map_err(|_| Denied::Invalid)?;
                        let result = phone
                            .do_registration(origin, options)
                            .map_err(|_| Denied::Unauthorized)?;
                        json!(result)
                    }
                    FixtureOperation::Get => {
                        let options =
                            serde_json::from_value(options).map_err(|_| Denied::Invalid)?;
                        let result = phone
                            .do_authentication(origin, options)
                            .map_err(|_| Denied::Unauthorized)?;
                        json!(result)
                    }
                };
                return Ok(json!({"credential":credential}));
            }
        };
        store.dispatch(action).map_err(|_| Denied::Unauthorized)?;
        Ok(store
            .invitation()
            .map_or_else(|| json!({}), |invite| json!({"invite":invite})))
    });
    drop(store);
    println!("PRISME_TRUST_STOPPED");
}

#[track_caller]
fn refused(trial: &Loopback, action: OwnerAction) {
    assert!(trial.dispatch(action).is_err());
}

fn post(trial: &Loopback, op: &str, bearer: Option<&str>, body: Value) -> Wire {
    let wait = Duration::from_secs(3);
    let mut sock = TcpStream::connect_timeout(&trial.addr, wait).unwrap();
    sock.set_read_timeout(Some(wait)).unwrap();
    sock.set_write_timeout(Some(wait)).unwrap();
    let input = body.to_string();
    let auth = bearer.map_or_else(String::new, |p| format!("Authorization: Bearer {p}\r\n"));
    write!(sock, "POST {PREFIX}{op} HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\nContent-Type: application/json\r\nConnection: close\r\nContent-Length: {}\r\n{auth}\r\n{input}", input.len()).unwrap();
    let mut result = String::new();
    sock.take(32_768).read_to_string(&mut result).unwrap();
    let (head, body) = result.split_once("\r\n\r\n").unwrap();
    let status = head
        .split_ascii_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    let reply = head
        .lines()
        .filter_map(|line| line.split_once(':'))
        .find_map(|(key, value)| {
            key.eq_ignore_ascii_case("Prisme-Token")
                .then(|| value.trim().to_owned())
        });
    Wire(status, serde_json::from_str(body).unwrap(), reply)
}

fn begin(trial: &Loopback, lighting: bool) -> (Uuid, CreationChallengeResponse, String) {
    trial.dispatch(OwnerAction::Invite { lighting }).unwrap();
    assert_eq!(trial.snapshot().phase, OwnerPhase::Compare);
    refused(trial, OwnerAction::Approve(Uuid::new_v4()));
    let invite = trial.use_owner(|p| p.invitation.take().unwrap());
    let Wire(status, claim, pending) = post(trial, "claim", None, json!({"invite":invite}));
    assert_eq!(status, 202);
    refused(
        trial,
        OwnerAction::Compare {
            code: "invalid".into(),
        },
    );
    trial
        .dispatch(OwnerAction::Compare {
            code: claim["code"].as_str().unwrap().into(),
        })
        .unwrap();
    assert_eq!(trial.snapshot().phase, OwnerPhase::AwaitCandidate);
    let Wire(status, _, enrollment) = post(trial, "confirm", pending.as_deref(), json!({}));
    assert_eq!(status, 200);
    let Wire(status, body, _) = post(trial, "enroll", enrollment.as_deref(), json!({}));
    assert_eq!(status, 200);
    (
        serde_json::from_value(body["id"].clone()).unwrap(),
        serde_json::from_value(body["options"].clone()).unwrap(),
        enrollment.unwrap(),
    )
}

fn enroll(trial: &Loopback, lighting: bool) -> (Uuid, SoftPasskey) {
    let (id, options, enrollment) = begin(trial, lighting);
    let mut phone = SoftPasskey::new(true);
    let credential = phone
        .do_registration(ORIGIN.parse().unwrap(), options)
        .unwrap();
    refused(trial, OwnerAction::Approve(id));
    let req = json!({"id":id,"credential":credential});
    assert_eq!(post(trial, "register", Some(&enrollment), req).0, 202);
    assert_eq!(trial.snapshot().phase, OwnerPhase::Approve { id, lighting });
    refused(trial, OwnerAction::Approve(Uuid::new_v4()));
    trial.dispatch(OwnerAction::Approve(id)).unwrap();
    assert_eq!(trial.snapshot().phase, OwnerPhase::Ready);
    assert!(
        trial
            .snapshot()
            .devices
            .iter()
            .any(|row| row.id == id && row.name == invites::PHONE_NAME && row.lighting == lighting)
    );
    (id, phone)
}

fn sign_in_request(trial: &Loopback, id: Uuid, phone: &mut SoftPasskey) -> Value {
    let Wire(status, data, _) = post(trial, "begin", None, json!({"id":id}));
    assert_eq!(status, 200);
    let options = serde_json::from_value(data["options"].clone()).unwrap();
    let credential = phone
        .do_authentication(ORIGIN.parse().unwrap(), options)
        .unwrap();
    json!({"id":id,"ceremony":data["ceremony"],"credential":credential})
}

fn sign_in(trial: &Loopback, id: Uuid, phone: &mut SoftPasskey) -> String {
    let Wire(status, _, proof) = post(trial, "finish", None, sign_in_request(trial, id, phone));
    assert_eq!(status, 200);
    proof.unwrap()
}

#[test]
#[ignore = "explicit ephemeral loopback and inert render fixture"]
fn owner_loopback_reaches_inert_studio_and_denies_after_failed_stop_or_save() {
    use OwnerAction::*;
    use OwnerPhase as Phase;
    let dir = FixtureDir::new();
    let mut trial = Loopback::open(&dir.0).unwrap();
    assert!(dir.0.join(RUN_HOLD).is_file() && trial.snapshot().phase == Phase::Off);
    refused(&trial, Invite { lighting: true });
    trial
        .dispatch(owner_power(&trial.snapshot(), Arm).unwrap())
        .unwrap();
    let (a, mut reader) = enroll(&trial, false);
    let (b, mut editor) = enroll(&trial, true);
    let ra = sign_in(&trial, a, &mut reader);
    let rb = sign_in(&trial, b, &mut editor);
    let read_b =
        |trial: &Loopback, token: &str| post(trial, "read", Some(token), json!({"id":b})).0;
    let read = || post(&trial, "read", Some(&rb), json!({"id":b}));
    let edit = |action| post(&trial, "light", Some(&rb), json!({"id":b,"action":action}));
    let Wire(status, start, _) = read();
    assert_eq!(status, 200);
    assert_eq!(start["brightness"], 100);
    assert_eq!(
        post(
            &trial,
            "light",
            Some(&ra),
            json!({"id":a,"action":{"kind":"pause","paused":true}})
        )
        .0,
        401
    );
    let actions = [
        (
            json!({"kind":"brightness","value":42}),
            "brightness",
            json!(42),
        ),
        (json!({"kind":"pause","paused":true}), "paused", json!(true)),
        (
            json!({"kind":"pause","paused":false}),
            "paused",
            json!(false),
        ),
        (json!({"kind":"effect","index":9}), "scene", json!(9)),
        (
            json!({"kind":"speed","scene":9,"value":63}),
            "speed",
            json!(63),
        ),
        (
            json!({"kind":"orientation","scene":9,"vertical":true}),
            "vertical",
            json!(true),
        ),
        (
            json!({"kind":"color","scene":9,"slot":0,"rgb":[27,92,180]}),
            "color0",
            json!([27, 92, 180]),
        ),
        (
            json!({"kind":"palette","scene":9,"index":2}),
            "palette",
            json!(2),
        ),
        (
            json!({"kind":"navigate","direction":"previous"}),
            "scene",
            start["scene"].clone(),
        ),
        (
            json!({"kind":"navigate","direction":"next"}),
            "scene",
            json!(9),
        ),
    ];
    let mut last = start;
    for (action, field, expected) in actions {
        let Wire(code, receipt, _) = edit(action);
        assert_eq!(code, 200, "{field}");
        let actual = if field == "color0" {
            assert_eq!(receipt["colors"][1], last["colors"][1]);
            &receipt["colors"][0]
        } else {
            &receipt[field]
        };
        assert_eq!(actual, &expected, "{field}");
        assert_eq!(receipt["output"], "preview");
        let Wire(code, actual, _) = read();
        assert_eq!((code, &actual), (200, &receipt));
        last = receipt;
    }
    let unchanged = read().1;
    assert_eq!(edit(json!({"kind":"speed","scene":5,"value":20})).0, 409);
    assert_eq!(edit(json!({"kind":"speed","scene":9,"value":101})).0, 400);
    assert_eq!(
        edit(json!({"kind":"device-brightness","id":"keyboard","value":5})).0,
        400
    );
    assert_eq!(read().1, unchanged);
    let Wire(code, random, _) = edit(json!({"kind":"navigate","direction":"random"}));
    assert_eq!(code, 200);
    assert_ne!(random["scene"], unchanged["scene"]);
    assert!(crate::local_api::scenes().any(|(id, _)| random["scene"].as_u64() == Some(id as u64)));
    assert_eq!(read().1, random);
    let Wire(code, solid, _) = edit(json!({"kind":"effect","index":4}));
    assert_eq!(code, 200);
    assert_eq!(
        solid["parameters"],
        json!({"speed":false,"colorCount":1,"orientation":false,"palettes":[]})
    );

    begin(&trial, false);
    trial.use_owner(|p| {
        p.lab
            .as_mut()
            .unwrap()
            .trust
            .enrollment
            .as_mut()
            .unwrap()
            .until = host().now
    });
    assert_eq!(trial.snapshot().phase, Phase::InviteExpired);
    trial.dispatch(CancelInvite).unwrap();
    assert_eq!(trial.snapshot().phase, Phase::Ready);
    assert_eq!(read_b(&trial, &rb), 200);

    // A simulated positive acknowledgement cannot retire the marker while still bound.
    trial.use_owner(|p| p.simulate_stop_outcome(true));
    refused(&trial, owner_power(&trial.snapshot(), Stop).unwrap());
    assert_eq!(
        trial.use_owner(|p| p.wire_closed(Uuid::new_v4())),
        Err(Denied::Invalid)
    );
    assert_eq!(trial.snapshot().phase, Phase::StopUnknown);
    refused(&trial, Arm);
    assert_eq!(read_b(&trial, &rb), 401);
    assert!(dir.0.join(RUN_HOLD).is_file());
    assert!(trial.close());
    let closed = TcpStream::connect_timeout(&trial.addr, Duration::from_secs(3));
    assert_eq!(closed.unwrap_err().kind(), io::ErrorKind::ConnectionRefused);
    trial.use_owner(|p| p.simulate_stop_outcome(true));
    trial
        .dispatch(owner_power(&trial.snapshot(), Stop).unwrap())
        .unwrap();
    assert_eq!(trial.snapshot().phase, Phase::Off);
    assert!(!dir.0.join(RUN_HOLD).exists());
    drop(trial);

    let mut trial = Loopback::open(&dir.0).unwrap();
    assert_eq!(post(&trial, "begin", None, json!({"id":b})).0, 401);
    trial
        .dispatch(owner_power(&trial.snapshot(), Arm).unwrap())
        .unwrap();
    let rb = sign_in(&trial, b, &mut editor);
    refused(&trial, ResetAll);
    refused(&trial, Revoke(Uuid::new_v4()));
    trial
        .use_owner(|p| p.lab.as_mut().unwrap().local(Local::HoldVault))
        .unwrap();
    refused(&trial, Revoke(a));
    assert_eq!(trial.snapshot().phase, Phase::StopUnknown);
    assert_eq!(read_b(&trial, &rb), 401);
    refused(&trial, Arm);
    refused(&trial, Recover(a));
    assert_eq!(
        recovery::recover(&dir.0, ORIGIN, recovery::Decision::FinishPending(a)),
        Err(Denied::Storage)
    );

    assert!(trial.close());
    assert_eq!(
        trial.snapshot().phase,
        Phase::Recovery {
            pending: Some(a),
            reset: true
        }
    );
    assert!(dir.0.join(RUN_HOLD).is_file() && dir.0.join(REVOKE_HOLD).is_file());
    refused(&trial, Recover(b));
    trial.dispatch(Recover(a)).unwrap();
    let recovered = trial.snapshot();
    assert_eq!(recovered.phase, Phase::Off);
    assert_eq!(recovered.devices.len(), 1);
    assert_eq!(recovered.devices[0].id, b);
    drop(trial);

    let reopened = OwnerPanel::open(&dir.0);
    assert_eq!(reopened.snapshot().phase, Phase::Off);
    assert_eq!(reopened.snapshot().devices[0].id, b);
    assert!(!dir.0.join(RUN_HOLD).exists() && !dir.0.join(REVOKE_HOLD).exists());
    drop(reopened);

    let mut trial = Loopback::open(&dir.0).unwrap();
    trial
        .dispatch(owner_power(&trial.snapshot(), Arm).unwrap())
        .unwrap();
    let answer = sign_in_request(&trial, b, &mut editor);
    trial
        .use_owner(|p| p.lab.as_mut().unwrap().local(Local::HoldVault))
        .unwrap();
    assert_eq!(post(&trial, "finish", None, answer).0, 503);
    let view = trial.snapshot();
    assert_eq!(view.phase, Phase::StopUnknown);
    assert_eq!(view.notice, Some(SAVE_FAILED));
    refused(&trial, Arm);
    assert!(trial.close());
    assert!(matches!(
        trial.snapshot().phase,
        Phase::Recovery {
            pending: None,
            reset: true
        }
    ));
}
