//! Synthetic Windows wire fixture, never linked into an application binary.
use super::protocol::{Wire, decode, status};
use super::*;
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Method, Request, Response,
    body::{Bytes, Incoming},
};
use owner_panel::tests::PanelWire;
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    net::{Ipv4Addr, TcpListener},
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};
use tokio::{sync::watch, time::timeout};

const ORIGIN: &str = "https://mobile.fixture.ts.net:10443";
const HOST: &str = "mobile.fixture.ts.net:10443";
const PREFIX: &str = "/api/trust/v1/";
#[cfg(feature = "mobile-trust-router")]
const VAULT_DIR: &str = "prisme-trust-wire-vault";
struct Lab {
    trust: Trust,
    invites: invites::Invites,
    held_vault: Option<File>,
}
fn host() -> Host {
    Host {
        desktop: Some(1), // Deliberately synthetic: no calls to the actual Windows desktop.
        now: Instant::now(),
        unix: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |t| t.as_secs()),
    }
}
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "kebab-case", deny_unknown_fields)]
enum Local {
    Arm,
    Invite {
        scope: LocalScope,
    },
    Compare {
        code: String,
    },
    Approve {
        id: Uuid,
    },
    Revoke {
        id: Uuid,
    },
    HoldVault,
    Stop,
    #[cfg(feature = "mobile-trust-router")]
    Credential {
        kind: FixtureOperation,
        slot: usize,
        options: Value,
    },
    #[cfg(feature = "mobile-trust-router")]
    Expire,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    ApproveRgb {
        id: Uuid,
    },
    #[cfg(feature = "mobile-trust-rgb-owner")]
    RgbProof,
    #[cfg(feature = "mobile-trust-thermal-owner")]
    Thermals {
        id: Option<Uuid>,
    },
}
#[cfg(feature = "mobile-trust-router")]
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum FixtureOperation {
    Create,
    Get,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum LocalScope {
    Read,
    Lighting,
}

impl Lab {
    fn open(dir: &Path) -> Outcome<Self> {
        Ok(Self {
            trust: Trust::open(dir, ORIGIN)?,
            invites: invites::Invites::new(ORIGIN)?,
            held_vault: None,
        })
    }
    fn clear_pair(&mut self) {
        self.invites.clear(&mut self.trust);
    }
    fn local(&mut self, command: Local) -> Outcome<Value> {
        let h = host();
        match command {
            Local::Arm => {
                self.trust.arm_local(h)?;
                self.clear_pair();
            }
            Local::Invite { scope } => {
                let invite = self.invites.invite(
                    &mut self.trust,
                    h,
                    matches!(scope, LocalScope::Lighting),
                )?;
                return Ok(json!({"invite":invite}));
            }
            Local::Compare { code } => self.invites.compare(&mut self.trust, h, &code)?,
            Local::Approve { id } => self.invites.approve(&mut self.trust, h, id)?,
            Local::Revoke { id } => self.trust.revoke_local(id)?,
            Local::HoldVault => {
                let path = self.trust.vault.dir.join(VAULT);
                self.held_vault = Some(
                    OpenOptions::new()
                        .read(true)
                        .share_mode(0)
                        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
                        .open(path)
                        .map_err(|_| Denied::Storage)?,
                );
            }
            Local::Stop => {
                self.trust.stop_local();
                self.clear_pair();
            }
            #[cfg(feature = "mobile-trust-router")]
            Local::Credential { .. } | Local::Expire => return Err(Denied::Invalid),
            #[cfg(feature = "mobile-trust-rgb-owner")]
            Local::ApproveRgb { .. } | Local::RgbProof => return Err(Denied::Invalid),
            #[cfg(feature = "mobile-trust-thermal-owner")]
            Local::Thermals { .. } => return Err(Denied::Invalid),
        }
        Ok(json!({}))
    }

    fn route(
        &mut self,
        Call {
            op,
            headers,
            bearer,
            body,
        }: Call<'_>,
    ) -> Outcome<Wire> {
        match op {
            "claim" | "confirm" | "enroll" | "register" => {
                self.invites
                    .exchange(&mut self.trust, op, headers, bearer, body, host)
            }
            _ => self.trust.exchange(op, bearer, body, host),
        }
    }
}

impl Wire {
    fn response(self) -> Response<Full<Bytes>> {
        response(self.0, "application/json", self.1.to_string(), self.2)
    }
}
fn response(code: u16, kind: &str, body: String, token: Option<String>) -> Response<Full<Bytes>> {
    let mut res = Response::builder()
        .status(code)
        .header("Content-Type", kind)
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", "default-src 'none'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'")
        .header("Referrer-Policy", "no-referrer")
        .header("Cross-Origin-Resource-Policy", "same-origin")
        .header("X-Content-Type-Options", "nosniff");
    if let Some(proof) = token {
        res = res.header("Prisme-Token", proof);
    }
    res.body(Full::new(Bytes::from(body)))
        .expect("fixed synthetic response")
}

struct Call<'a> {
    op: &'a str,
    headers: &'a [(&'a str, &'a str)],
    bearer: Option<&'a str>,
    body: &'a [u8],
}

async fn handle(lab: Arc<PanelWire>, req: Request<Incoming>) -> Response<Full<Bytes>> {
    let (p, body) = req.into_parts();
    let head = |n: &str| {
        let mut it = p.headers.get_all(n).iter();
        let first = it.next()?.to_str().ok()?;
        it.next().is_none().then_some(first)
    };
    let reject = |status| Wire::refusal(status).response();
    if head("host") != Some(HOST) || p.headers.contains_key("cookie") || p.uri.query().is_some() {
        return reject(403);
    }
    if p.method == Method::GET && p.uri.path() == "/" {
        return response(
            200,
            "text/html; charset=utf-8",
            "<!doctype html><title>Offline Prisme Trust Fixture</title>".into(),
            None,
        );
    }
    if head("origin") != Some(ORIGIN) || p.method != Method::POST {
        return reject(403);
    }
    let Some(op) = p.uri.path().strip_prefix(PREFIX) else {
        return reject(404);
    };
    if !matches!(
        op,
        "claim"
            | "confirm"
            | "enroll"
            | "register"
            | "begin"
            | "finish"
            | "read"
            | "light"
            | "leave"
    ) {
        return reject(404);
    }
    if head("content-type") != Some("application/json") {
        return reject(400);
    }
    let bearer = head("authorization").and_then(|value| value.strip_prefix("Bearer "));
    if p.headers.contains_key("authorization") && bearer.is_none() {
        return reject(401);
    }
    let headers = p
        .headers
        .iter()
        .map(|(k, v)| Some((k.as_str(), v.to_str().ok()?)))
        .collect::<Option<Vec<_>>>();
    let Some(headers) = headers else {
        return reject(400);
    };
    let max_body = if matches!(op, "register" | "finish") {
        16 * 1024
    } else {
        128
    };
    let Ok(Ok(bytes)) = timeout(
        Duration::from_secs(3),
        Limited::new(body, max_body).collect(),
    )
    .await
    else {
        return reject(413);
    };
    lab.reply(Call {
        op,
        headers: &headers,
        bearer,
        body: &bytes.to_bytes(),
    })
    .await
    .unwrap_or_else(|error| Wire::refusal(status(error)))
    .response()
}

fn bind_wire(trust: &mut Trust) -> Outcome<(TcpListener, Uuid)> {
    let generation = trust.before_bind()?;
    let socket = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).map_err(|_| Denied::Inactive)?;
    Ok((socket, generation))
}

type WireStop = watch::Sender<Option<Instant>>;

fn start_wire(
    socket: TcpListener,
    realm: Arc<PanelWire>,
) -> (WireStop, std::thread::JoinHandle<()>) {
    socket.set_nonblocking(true).unwrap();
    let (stop, close) = watch::channel(Some(Instant::now() + Duration::from_secs(240)));
    let task = std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap()
            .block_on(async {
                crate::mobile_studio::serve_loopback(
                    &tokio::net::TcpListener::from_std(socket).unwrap(),
                    close,
                    None,
                    move |req| handle(realm.clone(), req),
                )
                .await;
            });
    });
    (stop, task)
}

#[cfg(feature = "mobile-trust-router")]
#[test]
#[ignore = "requires a disposable browser fixture; never invoked by ordinary tests"]
fn trusted_wire_browser_fixture() {
    owner_panel::tests::browser_fixture();
}

#[test]
fn first_marker_failure_refuses_the_real_bind_entry() {
    let dir = super::tests::FixtureDir::new();
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    let blocked = dir.0.join(RUN_HOLD);
    std::fs::create_dir(&blocked).unwrap();
    let result = bind_wire(&mut trust);
    std::fs::remove_dir(blocked).unwrap();
    assert!(matches!(result, Err(Denied::Storage)));
    assert!(trust.listener.is_none() && trust.arm.is_none());
}

pub(crate) mod owner_panel;
