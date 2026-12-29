//! Explicitly armed Studio access. HTTP stays on IPv4 loopback.
#[cfg(feature = "mobile-studio-remote")]
mod remote;
use crate::{
    desktop, local_api,
    mobile_pairing::{Pairing, Reply, Request as Proof},
    runtime::{Mode, View},
};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Method, Request, Response,
    body::{Bytes, Incoming},
    header::HeaderMap,
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    convert::Infallible,
    io,
    net::{Ipv4Addr, TcpListener},
    sync::{Arc, Mutex},
    thread,
    time::{Duration, Instant},
};
use tokio::{sync::watch, task::JoinSet, time};

const PREFIX: &str = "/api/mobile/token-lab/v1/";

const SAMPLE: Duration = Duration::from_secs(90);

const WINDOW: Duration = Duration::from_secs(240);

// Plafond d’une page du catalogue, fixé par le contrat mobile.
const PAGE: usize = 40;

const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self'; img-src 'self'; manifest-src 'self'; connect-src 'self'; base-uri 'none'; frame-ancestors 'none'; form-action 'none'";

struct Owner {
    pairing: Pairing<true>,
    issued: bool,
    read_by: Option<Instant>,
    #[cfg(feature = "mobile-studio-remote")]
    scope: remote::Scope,
    #[cfg(feature = "mobile-studio-remote")]
    phone_disconnected: bool,
}

impl Owner {
    fn remaining(&self, now: Instant) -> u128 {
        self.read_by
            .filter(|until| now < *until)
            .map_or(0, |until| {
                until
                    .saturating_duration_since(now.max(Instant::now()))
                    .as_millis()
            })
    }
    fn revoke(&mut self) {
        self.pairing.revoke();
        self.read_by = None;
        #[cfg(feature = "mobile-studio-remote")]
        self.scope.revoke();
    }
}

struct State {
    origin: String,
    html: Bytes,
    until: Instant,
    desktop: Arc<desktop::MobileAccess>,
    owner: Mutex<Owner>,
    view: Arc<Mutex<View>>,
    #[cfg(feature = "mobile-studio-remote")]
    remote: Option<remote::Remote>,
}

pub struct Pilot {
    state: Arc<State>,
    port: u16,
    deadline: Option<watch::Sender<Option<Instant>>>,
    thread: Option<thread::JoinHandle<()>>,
}

pub fn private_origin(origin: &str) -> bool {
    crate::mobile_origin::studio(origin)
}

impl State {
    fn remote_enabled(&self) -> bool {
        #[cfg(feature = "mobile-studio-remote")]
        {
            self.remote.is_some()
        }
        #[cfg(not(feature = "mobile-studio-remote"))]
        false
    }

    fn live(&self) -> bool {
        Instant::now() < self.until && self.desktop.fast()
    }
    fn interactive(&self) -> bool {
        self.live() && self.desktop.confirmed()
    }
}

fn admit<T>(
    desktop: Option<desktop::MobileAccess>,
    begin: impl FnOnce() -> io::Result<T>,
) -> io::Result<(desktop::MobileAccess, T)> {
    let desktop = desktop.ok_or(io::ErrorKind::PermissionDenied)?;
    Ok((desktop, begin()?))
}

// Port éphémère sur 127.0.0.1, servi par un runtime mono-thread qui lui est propre.
pub(crate) fn bind() -> io::Result<(tokio::runtime::Runtime, tokio::net::TcpListener, u16)> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let port = listener.local_addr()?.port();
    listener.set_nonblocking(true)?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let bound = {
        let _runtime = runtime.enter();
        tokio::net::TcpListener::from_std(listener)?
    };
    Ok((runtime, bound, port))
}

impl Pilot {
    pub fn start(origin: &str, view: Arc<Mutex<View>>) -> io::Result<Self> {
        Self::open(
            origin,
            view,
            #[cfg(feature = "mobile-studio-remote")]
            None,
        )
    }
    #[cfg(feature = "mobile-studio-remote")]
    pub fn start_remote(
        origin: &str,
        view: Arc<Mutex<View>>,
        control: crate::runtime::mobile::Control,
        metrics: impl Fn() -> Option<crate::monitor::Metrics> + Send + Sync + 'static,
    ) -> io::Result<Self> {
        Self::open(origin, view, Some(remote::Remote::new(control, metrics)))
    }
    fn open(
        origin: &str,
        view: Arc<Mutex<View>>,
        #[cfg(feature = "mobile-studio-remote")] remote: Option<remote::Remote>,
    ) -> io::Result<Self> {
        let pairing = Pairing::enable_token(origin, &[])
            .filter(|_| private_origin(origin))
            .ok_or(io::ErrorKind::InvalidInput)?;
        let (desktop, (runtime, bound, port)) = admit(desktop::MobileAccess::capture(), bind)?;
        if port == 10443 {
            return Err(io::ErrorKind::AddrInUse.into());
        }
        let html = mobile_shell("Studio preview</title>", "src=\"/lab-client.mjs\"").replace(
            "<body>",
            "<body data-loopback-lab data-readonly-lab data-studio-pilot>",
        );
        #[cfg(feature = "mobile-studio-remote")]
        let html = if remote.is_some() {
            html.replace(
                "data-studio-pilot>",
                "data-studio-pilot data-studio-remote>",
            )
        } else {
            html
        };
        let state = Arc::new(State {
            origin: origin.into(),
            html: Bytes::from(html),
            until: Instant::now() + WINDOW,
            desktop: Arc::new(desktop),
            owner: Mutex::new(Owner {
                pairing,
                issued: false,
                read_by: None,
                #[cfg(feature = "mobile-studio-remote")]
                scope: remote::Scope::Read,
                #[cfg(feature = "mobile-studio-remote")]
                phone_disconnected: false,
            }),
            view,
            #[cfg(feature = "mobile-studio-remote")]
            remote,
        });
        if !state.interactive() {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let (deadline, closing) = watch::channel(Some(state.until));
        let run = state.clone();
        let thread = thread::Builder::new()
            .name("prisme-mobile".into())
            .spawn(move || runtime.block_on(serve(bound, run, closing)))?;
        Ok(Self {
            state,
            port,
            deadline: Some(deadline),
            thread: Some(thread),
        })
    }
    fn live(&self) -> bool {
        self.state.live() && self.thread.as_ref().is_some_and(|t| !t.is_finished())
    }
    pub fn port(&self) -> u16 {
        self.port
    }
    pub fn issue(&self) -> Option<String> {
        let mut owner = self.state.owner.lock().ok()?;
        if owner.issued || !self.live() || !self.state.interactive() {
            return None;
        }
        let token = owner.pairing.issue(Instant::now())?;
        owner.issued = true;
        Some(token)
    }
    pub fn approve(&self, code: &str, lighting: bool) -> bool {
        self.state.owner.lock().is_ok_and(|mut owner| {
            let approved = self.live()
                && self.state.interactive()
                && (!lighting || self.state.remote_enabled())
                && owner.pairing.approve(Instant::now(), code);
            #[cfg(feature = "mobile-studio-remote")]
            if approved && lighting {
                owner.scope = remote::Scope::Approved;
            }
            approved
        })
    }
    pub(crate) fn owner_should_close(&self, _remote: bool) -> bool {
        if !self.live() {
            return true;
        }
        #[cfg(feature = "mobile-studio-remote")]
        if _remote {
            return self
                .state
                .owner
                .lock()
                .is_ok_and(|owner| owner.phone_disconnected);
        }
        false
    }
    pub fn sessions(&self) -> u8 {
        let until = || self.state.owner.lock().ok()?.read_by;
        u8::from(self.live() && until().is_some_and(|t| Instant::now() < t))
    }
    pub fn revoke(&self) {
        if let Ok(mut owner) = self.state.owner.lock() {
            owner.revoke();
        }
        if let Some(deadline) = &self.deadline {
            let until = Instant::now() + Duration::from_secs(20);
            // L’échéance ne fait qu’avancer : une révocation ne prolonge jamais la fenêtre.
            deadline.send_if_modified(|old| {
                if old.is_some_and(|deadline| until < deadline) {
                    *old = Some(until);
                    true
                } else {
                    false
                }
            });
        }
    }
}

impl Drop for Pilot {
    fn drop(&mut self) {
        self.state.desktop.close();
        self.revoke();
        self.deadline.take(); // Last sender drops; close instead of keeping the witness open.
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(crate) fn mobile_shell(title: &str, script: &str) -> String {
    include_str!("../mobile/index.html")
        .replace("connect-src 'none'", "connect-src 'self'")
        .replace("Local preview</title>", title)
        .replace("<link rel=\"manifest\" href=\"manifest.webmanifest\">", "")
        .replace("src=\"preview.mjs\"", script)
}

pub(crate) const JS: &str = "text/javascript; charset=utf-8";

pub(crate) fn shared_asset(path: &str) -> Option<(&'static str, Bytes)> {
    let (kind, bytes): (_, &'static [u8]) = match path {
        "/scan-invitation.mjs" => (JS, include_bytes!("../mobile/scan-invitation.mjs")),
        "/vendor/qr-decoder.mjs" => (JS, include_bytes!("../mobile/vendor/qr-decoder.mjs")),
        "/preview.css" => (
            "text/css; charset=utf-8",
            include_bytes!("../mobile/preview.css"),
        ),
        "/prisme.svg" => ("image/svg+xml", include_bytes!("../mobile/prisme.svg")),
        _ => return None,
    };
    Some((kind, Bytes::from_static(bytes)))
}

fn asset(state: &State, path: &str) -> Option<(&'static str, Bytes)> {
    let (kind, bytes): (_, &'static [u8]) = match path {
        "/" => return Some(("text/html; charset=utf-8", state.html.clone())),
        "/lab-client.mjs" => (JS, include_bytes!("../tools/mobile-ui-client.mjs")),
        "/preview.mjs" => (JS, include_bytes!("../mobile/preview.mjs")),
        "/contract/index.mjs" => (JS, include_bytes!("../mobile/contract/index.mjs")),
        "/light.mjs" => (JS, include_bytes!("../mobile/light.mjs")),
        #[cfg(feature = "mobile-studio-remote")]
        "/studio-remote.mjs" if state.remote_enabled() => {
            (JS, include_bytes!("../mobile/studio-remote.mjs"))
        }
        _ => return shared_asset(path),
    };
    Some((kind, Bytes::from_static(bytes)))
}

pub(crate) fn header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = headers.get_all(name).iter();
    let value = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(value)
}

pub(crate) fn respond(
    code: u16,
    kind: &str,
    body: Bytes,
    token: Option<&str>,
) -> Response<Full<Bytes>> {
    let mut response = Response::builder()
        .status(code)
        .header("Content-Type", kind)
        .header("Cache-Control", "no-store")
        .header("Content-Security-Policy", CSP)
        .header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "no-referrer")
        .header("Cross-Origin-Resource-Policy", "same-origin");
    if let Some(token) = token {
        response = response.header("Prisme-Token", token);
    }
    response
        .body(Full::new(body))
        .expect("fixed headers and bounded credential")
}

fn json(reply: &Reply) -> Response<Full<Bytes>> {
    let token = reply.headers().find(|(name, _)| *name == "Prisme-Token");
    let body = Bytes::from(reply.body.to_string());
    respond(reply.status, "application/json", body, token.map(|t| t.1))
}

#[cfg(feature = "mobile-studio-remote")]
fn json_body(code: u16, body: Value) -> Response<Full<Bytes>> {
    respond(
        code,
        "application/json",
        Bytes::from(body.to_string()),
        None,
    )
}

fn paired(ms: u128) -> Value {
    json!({"version":1,"state":"paired","source":"studio","readForMs":ms})
}

fn error(code: u16) -> Response<Full<Bytes>> {
    json(&Reply::error(code))
}

// Nothing from View other than public scene identity, brightness and pause crosses the boundary.
fn selection(view: &View) -> Option<Value> {
    if view.pending
        || view.restoration.is_some()
        || view.mode != Mode::default()
        || view.held != Mode::default()
    {
        return None;
    }
    let index = local_api::scenes().find_map(|(index, sc)| (sc == view.scene).then_some(index))?;
    matches!(index, 1 | 2 | 6 | 8 | 9 | 11 | 17 | 18)
        .then(|| json!({"scene":index,"brightness":view.brightness,"paused":view.paused}))
}

// Seules routes POST du pilote : `handle` répond 404 à toute autre, avant l’origine et le corps.
fn allowed(path: &str) -> bool {
    path.strip_prefix(PREFIX)
        .is_some_and(|op| matches!(op, "claim" | "confirm" | "status" | "effects"))
}

async fn handle(state: Arc<State>, request: Request<Incoming>) -> Response<Full<Bytes>> {
    let (parts, body) = request.into_parts();
    let (uri, h) = (&parts.uri, &parts.headers);
    let size = header(h, "content-length").and_then(|s| s.parse::<usize>().ok());
    // Petit corps annoncé lu avant tout refus, sous le même plafond de 96 octets : fermer un
    // socket Windows sur des octets non lus envoie un RST, qui peut effacer la réponse.
    let body = match size {
        Some(n) if n <= 96 => Limited::new(body, 96).collect().await.ok(),
        _ => None,
    };
    if uri.scheme().is_some()
        || uri.authority().is_some()
        || uri.query().is_some()
        || header(h, "host") != state.origin.strip_prefix("https://")
    {
        return error(403);
    }
    if !state.live() {
        return error(401);
    }
    if parts.method == Method::GET {
        if !state.interactive() {
            return error(401);
        }
        return asset(&state, uri.path())
            .map_or_else(|| error(404), |(kind, b)| respond(200, kind, b, None));
    }
    if parts.method != Method::POST {
        return error(405);
    }

    #[cfg(feature = "mobile-studio-remote")]
    let special = state
        .remote
        .as_ref()
        .filter(|_| remote::allowed(uri.path()));
    #[cfg(feature = "mobile-studio-remote")]
    let remote_route = special.is_some();
    #[cfg(not(feature = "mobile-studio-remote"))]
    let remote_route = false;
    if !(allowed(uri.path()) || remote_route) {
        return error(404);
    }
    if header(h, "origin") != Some(&state.origin) || h.contains_key("cookie") {
        return error(403);
    }
    if header(h, "content-type") != Some("application/json") || h.contains_key("transfer-encoding")
    {
        return error(400);
    }
    let Some(size) = size else {
        return error(411);
    };
    if size > 96 {
        return error(413);
    }
    let Some(body) = body.map(|b| b.to_bytes()).filter(|b| b.len() == size) else {
        return error(400);
    };
    // Authorization, dernier en-tête transmis au cœur, reste facultatif.
    let names = ["host", "origin", "content-type", "authorization"];
    let len = names
        .iter()
        .take_while(|name| h.contains_key(**name))
        .count();
    let pairs = names[..len]
        .iter()
        .map(|name| Some((*name, header(h, name)?)));
    let Some(headers) = pairs.collect::<Option<Vec<_>>>() else {
        return error(400);
    };
    #[cfg(feature = "mobile-studio-remote")]
    if let Some(remote) = special {
        return remote.dispatch(&state, uri.path(), &headers, &body).await;
    }
    let Ok(mut owner) = state.owner.lock() else {
        return error(503);
    };
    let now = Instant::now();
    if !state.interactive() {
        return error(401);
    }
    let reply = answer(&state, &mut owner, now, uri.path(), &headers, &body);
    if state.live() { reply } else { error(401) }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cursor {
    page: u8,
    #[serde(default)]
    query: String,
}

// Réponse à un POST déjà filtré par `handle`, sans socket : l’instant fourni décide de l’autorisation.
fn answer(
    state: &State,
    owner: &mut Owner,
    now: Instant,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Response<Full<Bytes>> {
    // Le cœur partagé ignore le catalogue : celui-ci s’autorise exactement comme une lecture d’état.
    let (index, path, body) = if path.ends_with("/effects") {
        // Comme le cœur : un objet JSON strict, ni tableau ni champ inconnu.
        let cursor = serde_json::from_slice::<Cursor>(body).ok();
        let Some(cursor) =
            cursor.filter(|c| c.query.len() <= 64 && body.trim_ascii_start().starts_with(b"{"))
        else {
            return error(400);
        };
        (Some(cursor), "/api/mobile/token-lab/v1/status", &b"{}"[..])
    } else {
        (None, path, body)
    };
    let mut result = pairing_response(owner, now, path, headers, body);
    #[cfg(feature = "mobile-studio-remote")]
    let mut writer = None;
    if result.status == 200 {
        if path.ends_with("/confirm") {
            let until = state.until.min(now + SAMPLE);
            owner.read_by = Some(until);
            #[cfg(feature = "mobile-studio-remote")]
            if state.remote_enabled()
                && let Some((_, read)) = result.headers().find(|(name, _)| *name == "Prisme-Token")
            {
                writer = owner
                    .scope
                    .confirm(&state.origin, read, until, state.desktop.clone());
            }
        }
        // Fenêtre consultée seulement après un jeton validé par le cœur : sans lui, aucun code ne
        // trahit une lecture ouverte. Échue, elle refuse avant toute page du catalogue.
        let ms = owner.remaining(now);
        if ms == 0 {
            return error(401);
        }
        let mut read = paired(ms);
        #[cfg(feature = "mobile-studio-remote")]
        if state.remote_enabled() {
            read["canSelect"] = json!(false);
            read["access"] = json!(if owner.scope.enabled() {
                "lighting"
            } else {
                "read"
            });
        }
        if let Some(cursor) = index {
            let Some((effects, next)) =
                catalogue_page(cursor.page, &cursor.query, state.remote_enabled())
            else {
                return error(404);
            };
            read["effects"] = effects.into();
            read["next"] = json!(next);
        } else {
            let status = state
                .view
                .try_lock()
                .ok()
                .and_then(|v| {
                    #[cfg(feature = "mobile-studio-remote")]
                    if state.remote_enabled() && owner.scope.enabled() {
                        read["canSelect"] = json!(v.mobile_can_select());
                        return v.mobile_snapshot().map(remote::lighting_status);
                    }
                    selection(&v)
                })
                .unwrap_or(Value::Null);
            read["status"] = status;
        }
        result.body = read;
    }
    let reply = json(&result);
    #[cfg(feature = "mobile-studio-remote")]
    let reply = if let Some(token) = writer {
        let mut reply = reply;
        reply.headers_mut().insert(
            remote::PROOF_HEADER,
            hyper::header::HeaderValue::from_str(&token).expect("fixed hex token"),
        );
        reply
    } else {
        reply
    };
    reply
}

fn pairing_response(
    owner: &mut Owner,
    now: Instant,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Reply {
    owner.pairing.handle(
        now,
        Proof {
            peer: Ipv4Addr::LOCALHOST.into(),
            method: "POST",
            path,
            headers,
            body,
        },
    )
}

pub(crate) fn catalogue_page(
    index: u8,
    query: &str,
    _thumbnails: bool,
) -> Option<(Vec<Value>, Option<u8>)> {
    let query = query.trim().to_lowercase();
    let rows = local_api::scenes().filter(|&(_, scene)| {
        query.is_empty()
            || scene.name().to_lowercase().contains(&query)
            || crate::i18n::english(scene.name())
                .to_lowercase()
                .contains(&query)
    });
    let (page, next) = paged(rows, index)?;
    let effects = page
        .into_iter()
        .map(|entry| {
            let row = local_api::effect_row(entry);
            #[cfg(feature = "mobile-studio-remote")]
            if _thumbnails {
                return remote::with_thumbnail(row, entry.1);
            }
            row
        })
        .collect();
    Some((effects, next))
}

// Au plus 40 effets par page. Seule la page 0 peut être vide ; aucune page après la dernière.
fn paged<T>(rows: impl Iterator<Item = T>, index: u8) -> Option<(Vec<T>, Option<u8>)> {
    const _: () = assert!(crate::studio::SCENES.len() <= 256 * PAGE);
    let mut rows = rows.skip(usize::from(index) * PAGE);
    let page: Vec<_> = rows.by_ref().take(PAGE).collect();
    (index == 0 || !page.is_empty())
        .then(|| (page, index.checked_add(1).filter(|_| rows.next().is_some())))
}

async fn serve(
    listener: tokio::net::TcpListener,
    state: Arc<State>,
    closing: watch::Receiver<Option<Instant>>,
) {
    serve_loopback(&listener, closing, Some(96), move |req| {
        handle(state.clone(), req)
    })
    .await;
}

pub(crate) async fn serve_loopback<F, Reply>(
    listener: &tokio::net::TcpListener,
    mut closing: watch::Receiver<Option<Instant>>,
    mut budget: Option<u8>,
    handle: F,
) where
    F: Fn(Request<Incoming>) -> Reply + Clone + Send + 'static,
    Reply: std::future::Future<Output = Response<Full<Bytes>>> + Send + 'static,
{
    let mut active = JoinSet::new();
    loop {
        let deadline = *closing.borrow_and_update();
        let end = async move {
            if let Some(until) = deadline {
                time::sleep_until(until.into()).await
            } else {
                std::future::pending().await
            }
        };
        tokio::select! {
            biased;
            change = closing.changed() => {
                if change.is_err() { break; }
            },
            _ = end => break,
            _ = active.join_next(), if !active.is_empty() => (),
            connected = listener.accept(), if active.len() < 8 && budget != Some(0) => {
                let Ok((socket, peer)) = connected else {break;};
                if peer.ip() != std::net::IpAddr::V4(Ipv4Addr::LOCALHOST) { continue; }
                if let Some(left) = &mut budget { *left -= 1; }
                let handle = handle.clone();
                active.spawn(async move {
                    let request = service_fn(move |req| {
                        let pending = handle(req);
                        async move { Ok::<_, Infallible>(pending.await) }
                    });
                    let mut http = http1::Builder::new();
                    http.keep_alive(false).max_headers(48).max_header_size(4096).max_buf_size(8192)
                        .timer(TokioTimer::new()).header_read_timeout(Duration::from_secs(1));
                    let _=time::timeout(Duration::from_secs(2),http.serve_connection(TokioIo::new(socket), request)).await;
                });
            }
        }
        if budget == Some(0) && active.is_empty() {
            break;
        }
    }
    active.shutdown().await;
}

#[cfg(test)]
mod tests;
