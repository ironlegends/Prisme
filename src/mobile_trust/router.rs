//! One locally armed private generation. No HTTP operation can arm or approve it.
use super::{
    invites::Invites,
    owner::{OwnerAction, OwnerPhase},
    protocol::{Id, Wire, decode, status},
    *,
};
use crate::{
    mobile_studio::{catalogue_page, header, respond},
    runtime::mobile::{
        TrustedStudio,
        public_preview::{PublicAction, PublicPreview},
    },
};
use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    HeaderMap, Method, Request, Response,
    body::{Body, Bytes, Incoming},
};
use serde_json::json;
use std::sync::{Mutex, MutexGuard};

#[cfg(feature = "mobile-trust-rgb-owner")]
pub(crate) mod app;
#[cfg(feature = "mobile-trust-rgb-owner")]
pub(crate) mod lights;

const PREFIX: &str = "/api/trust/v1/";
const BODY_WAIT: Duration = Duration::from_millis(1500);
type Reply = Response<Full<Bytes>>;

pub(crate) fn recognizes(path: &str) -> bool {
    path.starts_with(PREFIX)
}
fn body_limit(op: &str) -> Option<usize> {
    match op {
        "claim" | "confirm" | "enroll" => Some(96),
        "begin" | "read" | "leave" | "light" => Some(128),
        "effects" => Some(256),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "lights" | "lights/leave" => Some(192),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "lights/app" => Some(8 * 1024),
        "finish" | "register" => Some(16 * 1024),
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(test, feature = "mobile-trust-panel-lab")
        ))]
        "rgb-brightness" => Some(192),
        _ => None,
    }
}

async fn bounded_body<B>(headers: &HeaderMap, body: B, limit: usize) -> Result<Bytes, u16>
where
    B: Body<Data = Bytes>,
    B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    if headers.contains_key("transfer-encoding") {
        return Err(400);
    }
    let size = header(headers, "content-length")
        .and_then(|s| s.parse::<usize>().ok())
        .ok_or(411u16)?;
    if size > limit {
        return Err(413);
    }
    let Ok(Ok(data)) = tokio::time::timeout(BODY_WAIT, Limited::new(body, limit).collect()).await
    else {
        return Err(413);
    };
    let data = data.to_bytes();
    (data.len() == size).then_some(data).ok_or(400)
}

pub(crate) async fn refuse_before_dispatch(request: Request<Incoming>, code: u16) -> Reply {
    let (parts, body) = request.into_parts();
    if parts.method == Method::POST
        && let Some(limit) = parts.uri.path().strip_prefix(PREFIX).and_then(body_limit)
    {
        // A bounded delayed body must not turn the refusal into a Windows TCP reset.
        let _ = bounded_body(&parts.headers, body, limit).await;
    }
    response(Wire::refusal(code))
}

pub(crate) struct Router {
    origin: String,
    state: Mutex<Mutable>,
    preview: Mutex<PublicPreview>,
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(super) lights: Option<Mutex<std::collections::VecDeque<lights::Request>>>,
    // Un téléphone a changé la liste : le panneau du PC doit la relire.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(super) phones_changed: std::sync::atomic::AtomicBool,
    studio: Option<TrustedStudio>,
    #[cfg(any(
        feature = "mobile-trust-rgb-owner",
        all(test, feature = "mobile-trust-panel-lab")
    ))]
    pub(super) rgb: Option<rgb::TargetedRgb>,
}
struct Mutable {
    trust: Trust,
    invites: Invites,
}
impl Mutable {
    fn disarm(&mut self) {
        self.trust.stop_local();
        self.invites.clear(&mut self.trust);
    }
}
impl Router {
    pub(super) fn open(dir: &Path, origin: &str, studio: Option<TrustedStudio>) -> Outcome<Self> {
        if studio.is_some() != studio_vault(dir) {
            return Err(Denied::Invalid);
        }
        Ok(Self {
            origin: origin.into(),
            state: Mutex::new(Mutable {
                trust: Trust::open(dir, origin)?,
                invites: Invites::new(origin)?,
            }),
            preview: Mutex::new(PublicPreview::new()),
            #[cfg(feature = "mobile-trust-rgb-owner")]
            lights: None,
            #[cfg(feature = "mobile-trust-rgb-owner")]
            phones_changed: Default::default(),
            studio,
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(test, feature = "mobile-trust-panel-lab")
            ))]
            rgb: None,
        })
    }
    pub(super) fn studio(&self) -> bool {
        self.studio.is_some()
    }

    #[cfg(feature = "mobile-trust-thermal-owner")]
    pub(super) fn approve_thermals(
        &self,
        generation: Uuid,
        clock: impl FnOnce() -> Host,
        phone: Uuid,
        feed: ThermalFeed,
    ) -> Outcome<()> {
        if !self.studio() {
            return Err(Denied::Inactive);
        }
        let (mut state, now) = self.current(generation, clock)?;
        state.trust.grant(now, phone)?;
        let lease = state
            .trust
            .sessions
            .get_mut(&phone)
            .filter(|lease| now.now < lease.until)
            .ok_or(Denied::Unauthorized)?;
        lease.thermals = Some(feed);
        Ok(())
    }

    fn lock(&self) -> Outcome<MutexGuard<'_, Mutable>> {
        let state = self.state.lock().map_err(|_| Denied::Storage)?;
        // Après l’attente du mutex : une requête en attente n’est pas encore admise.
        #[cfg(feature = "mobile-trust-rgb-owner")]
        let state = crate::desktop::PHONE_SESSION
            .admit(state)
            .ok_or(Denied::Inactive)?;
        Ok(state)
    }
    pub(super) fn devices(&self) -> Outcome<Vec<owner::OwnerDevice>> {
        Ok(owner::devices(Some(&self.lock()?.trust.registry)))
    }
    pub(super) fn revoke(&self, id: Uuid) -> Outcome<()> {
        self.lock()?.trust.revoke_local(id)
    }
    pub(super) fn disarm(&self) {
        self.state
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .disarm();
        *self.preview.lock().unwrap_or_else(|e| e.into_inner()) = PublicPreview::new();
    }
    pub(super) fn origin(&self) -> &str {
        &self.origin
    }
    fn current(
        &self,
        id: Uuid,
        sample: impl FnOnce() -> Host,
    ) -> Outcome<(MutexGuard<'_, Mutable>, Host)> {
        let mut state = self.lock()?;
        if state.trust.listener != Some(id) {
            return Err(Denied::Inactive);
        }
        if state.trust.storage_fault {
            return Err(Denied::Storage);
        }
        let host = state.trust.sample(sample)?;
        Ok((state, host))
    }
    pub(super) fn active(&self, id: Uuid, sample: impl FnOnce() -> Host) -> Outcome<()> {
        self.current(id, sample).map(drop)
    }
    pub(super) fn reserve(
        &self,
        access: Arc<MobileAccess>,
        clock: impl Fn() -> Host,
    ) -> Outcome<Uuid> {
        let mut state = self.lock()?;
        if state.trust.listener.is_some() || !access.check(clock().desktop) {
            return Err(Denied::Inactive);
        }
        let id = state.trust.before_bind()?;
        if let Err(error) = state.trust.arm_for_desktop(clock(), access) {
            state.trust.listener_joined(id)?;
            state.trust.clean_stop()?;
            return Err(error);
        }
        Ok(id)
    }
    pub(super) fn halt(&self, id: Uuid) -> Outcome<()> {
        let lock = self.state.lock();
        let healthy = lock.is_ok();
        let mut state = lock.unwrap_or_else(|error| error.into_inner());
        if state.trust.listener != Some(id) {
            return Err(Denied::Inactive);
        }
        state.disarm();
        drop(state);
        *self.preview.lock().unwrap_or_else(|e| e.into_inner()) = PublicPreview::new();
        healthy.then_some(()).ok_or(Denied::Storage)
    }
    pub(super) fn joined(&self, id: Uuid) -> Outcome<()> {
        // La fermeture doit pouvoir confirmer la fin du journal après le dernier refus.
        let mut state = self.state.lock().map_err(|_| Denied::Storage)?;
        state.trust.listener_joined(id)?;
        state.trust.clean_stop()
    }
    pub(super) fn owner_phase(
        &self,
        id: Uuid,
        sample: impl FnOnce() -> Host,
    ) -> Outcome<(OwnerPhase, Option<Uuid>)> {
        let (state, now) = self.current(id, sample)?;
        Ok((state.invites.phase(&state.trust, now), state.invites.id()))
    }
    pub(super) fn owner_enrollment(
        &self,
        generation: Uuid,
        sample: impl FnOnce() -> Host,
        expected: Option<Uuid>,
        action: OwnerAction,
    ) -> Outcome<Option<String>> {
        let (mut state, now) = self.current(generation, sample)?;
        let Mutable { trust, invites } = &mut *state;
        match action {
            #[cfg(feature = "mobile-trust-rgb-owner")]
            OwnerAction::Invite { lighting: true } if self.lighting() => {
                return invites.invite_lights(trust, now).map(Some);
            }
            OwnerAction::Invite { lighting } => {
                return invites.invite(trust, now, lighting).map(Some);
            }
            OwnerAction::Compare { code } if expected.is_some() && expected == invites.id() => {
                invites.compare(trust, now, &code)?
            }
            OwnerAction::CancelInvite if expected.is_some() && expected == invites.id() => {
                invites.clear(trust)
            }
            OwnerAction::Approve(id) if expected == invites.id() => {
                invites.approve(trust, now, id)?
            }
            _ => return Err(Denied::Unauthorized),
        }
        Ok(None)
    }
    pub(super) async fn receive(
        &self,
        generation: Uuid,
        request: Request<Incoming>,
        clock: impl Fn() -> Host,
    ) -> Reply {
        self.request_inner(request, clock, Some(generation)).await
    }

    #[cfg(all(test, feature = "mobile-trust-lab"))]
    async fn request<B>(&self, request: Request<B>, clock: impl Fn() -> Host) -> Reply
    where
        B: Body<Data = Bytes>,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        self.request_inner(request, clock, None).await
    }

    async fn request_inner<B>(
        &self,
        request: Request<B>,
        clock: impl Fn() -> Host,
        generation: Option<Uuid>,
    ) -> Reply
    where
        B: Body<Data = Bytes>,
        B::Error: Into<Box<dyn std::error::Error + Send + Sync>>,
    {
        let (p, body) = request.into_parts();
        let headers = &p.headers;
        let refuse = |code| response(Wire::refusal(code));
        let op = p.uri.path().strip_prefix(PREFIX).unwrap_or_default();
        let Some(limit) = body_limit(op) else {
            return refuse(404);
        };
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(test, feature = "mobile-trust-panel-lab")
        ))]
        if op == "rgb-brightness" && self.rgb_endpoint().is_none() {
            return refuse(404);
        }
        // As with the supervised route, drain a bounded body before rejecting
        // headers so unread bytes cannot hide the refusal on Windows.
        let body = match bounded_body(headers, body, limit).await {
            Ok(data) => data,
            Err(status) => return refuse(status),
        };
        #[cfg(feature = "mobile-trust-rgb-owner")]
        let cookie_route =
            self.lighting() && matches!(op, "lights" | "lights/app" | "lights/leave");
        #[cfg(not(feature = "mobile-trust-rgb-owner"))]
        let cookie_route = false;
        if p.method != Method::POST
            || p.uri.scheme().is_some()
            || p.uri.authority().is_some()
            || p.uri.query().is_some()
            || header(headers, "host") != self.origin.strip_prefix("https://")
            || header(headers, "origin") != Some(&self.origin)
            || (headers.contains_key("cookie") && !cookie_route)
        {
            return refuse(403);
        }
        if header(headers, "content-type") != Some("application/json") {
            return refuse(400);
        }
        let bearer = header(headers, "authorization").and_then(|s| s.strip_prefix("Bearer "));
        if headers.contains_key("authorization") && bearer.is_none() {
            return refuse(401);
        }
        if let Some(id) = generation
            && let Err(error) = self.active(id, &clock)
        {
            return refuse(status(error));
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if self.lighting() {
            if op == "finish" && bearer.is_none() {
                return self
                    .sign_in_lights(&body, &clock)
                    .unwrap_or_else(|error| refuse(status(error)));
            }
            if cookie_route && bearer.is_none() {
                return self
                    .saved_session(op, headers, &body, &clock)
                    .await
                    .unwrap_or_else(|err| refuse(status(err)));
            }
            if !matches!(
                op,
                "begin"
                    | "finish"
                    | "lights"
                    | "lights/app"
                    | "leave"
                    | "claim"
                    | "confirm"
                    | "enroll"
                    | "register"
            ) {
                return refuse(403);
            }
        }
        let result = self.route(op, headers, bearer, &body, clock).await;
        response(result.unwrap_or_else(|err| Wire::refusal(status(err))))
    }

    async fn route(
        &self,
        op: &str,
        headers: &HeaderMap,
        bearer: Option<&str>,
        body: &[u8],
        clock: impl Fn() -> Host,
    ) -> Outcome<Wire> {
        if matches!(op, "claim" | "confirm" | "enroll" | "register") {
            let checked = ["Host", "Origin", "Content-Type", "Authorization"]
                .into_iter()
                .filter_map(|key| header(headers, key).map(|value| (key, value)))
                .collect::<Vec<_>>();
            let Mutable { trust, invites } = &mut *self.lock()?;
            return invites.exchange(trust, op, &checked, bearer, body, clock);
        }
        #[cfg(any(
            feature = "mobile-trust-rgb-owner",
            all(test, feature = "mobile-trust-panel-lab")
        ))]
        if op == "rgb-brightness" {
            return self.post_rgb(clock, bearer, body).await;
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if self.lighting() {
            if matches!(op, "lights" | "lights/app") {
                return self.post_lights(op, &clock, bearer, body, None).await;
            }
            // L’app iOS peut avoir un stockage distinct de celui de Safari.
            if op == "begin" && bearer.is_none() && decode::<Id>(body)?.id.is_nil() {
                let (id, ceremony, options) = self.lock()?.trust.discover(clock())?;
                return Ok(Wire::ok(
                    json!({"id":id,"ceremony":ceremony,"options":options}),
                ));
            }
        }
        if op == "light" {
            let edit: Edit = decode(body)?;
            let token = bearer.ok_or(Denied::Unauthorized)?;
            let receipt = self.lock()?.trust.preview_access(clock(), edit.id, token)?;
            let status = if let Some(studio) = &self.studio {
                studio.edit(edit.action, receipt.permit.clone()).await
            } else {
                self.preview.lock().map_err(|_| Denied::Storage)?.commit(
                    edit.action,
                    &receipt.permit,
                    |epoch| clock().desktop == Some(epoch),
                )
            }
            .map_err(preview::engine_denied)?;
            self.lock()?.trust.preview_confirm(clock(), &receipt)?;
            return Ok(Wire::ok(status));
        }
        if op == "read" || op == "effects" {
            let token = bearer.ok_or(Denied::Unauthorized)?;
            let (id, build) = if op == "read" {
                (decode::<Id>(body)?.id, None)
            } else {
                let query: Search = decode(body)?;
                if query.query.len() > 64 {
                    return Err(Denied::Invalid);
                }
                (query.id, Some(query))
            };
            if !self.lock()?.trust.permits(clock(), id, token, Right::Read) {
                return Err(Denied::Unauthorized);
            }
            let data = if let Some(query) = build {
                let (effects, next) =
                    catalogue_page(query.page, &query.query, false).ok_or(Denied::Invalid)?;
                json!({"effects":effects,"next":next})
            } else if let Some(studio) = &self.studio {
                json!({"status":studio.status(clock().desktop).map_err(preview::engine_denied)?})
            } else {
                json!({"status":self.preview.lock().map_err(|_| Denied::Storage)?.snapshot()})
            };
            let mut state = self.lock()?;
            if !state.trust.permits(clock(), id, token, Right::Read) {
                return Err(Denied::Unauthorized);
            }
            #[cfg(feature = "mobile-trust-thermal-owner")]
            let thermal = if op == "read" && self.studio() {
                state
                    .trust
                    .sessions
                    .get(&id)
                    .and_then(|lease| lease.thermals.clone())
            } else {
                None
            };
            drop(state);
            #[cfg(feature = "mobile-trust-thermal-owner")]
            let data = if let Some(thermal) = thermal {
                // Read the existing cache without holding the authorization lock.
                let cached = thermal();
                let now = clock();
                let mut state = self.lock()?;
                if !state.trust.permits(now, id, token, Right::Read) {
                    return Err(Denied::Unauthorized);
                }
                let mut data = data;
                if state
                    .trust
                    .sessions
                    .get(&id)
                    .and_then(|lease| lease.thermals.as_ref())
                    .is_some_and(|current| Arc::ptr_eq(&thermal, current))
                {
                    data["thermals"] =
                        crate::mobile_telemetry::cached_thermals(cached.as_ref(), now.unix);
                }
                data
            } else {
                data
            };
            #[cfg(any(
                feature = "mobile-trust-rgb-owner",
                all(test, feature = "mobile-trust-panel-lab")
            ))]
            let data = if op == "read" && self.targeted_rgb_authorized(&clock, id, token)? {
                let mut data = data;
                data["targetedRgb"] = json!({"authorized": true});
                data
            } else {
                data
            };
            return Ok(Wire::ok(data));
        }
        self.lock()?.trust.exchange(op, bearer, body, clock)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Edit {
    id: Uuid,
    action: PublicAction,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Search {
    id: Uuid,
    page: u8,
    #[serde(default)]
    query: String,
}

fn response(wire: Wire) -> Reply {
    respond(
        wire.0,
        "application/json",
        Bytes::from(wire.1.to_string()),
        wire.2.as_deref(),
    )
}

#[cfg(any(
    feature = "mobile-trust-rgb-owner",
    all(test, feature = "mobile-trust-panel-lab")
))]
pub(super) mod rgb;
#[cfg(all(test, feature = "mobile-trust-lab"))]
pub(crate) mod tests;
