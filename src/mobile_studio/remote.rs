//! Scope for the phone's explicitly approved Studio controls.
use super::*;
use crate::{
    mobile_pairing::{Verifier, equal_hash, opaque_credential, verifier},
    mobile_telemetry::Telemetry,
    monitor::Metrics,
    runtime::mobile::{Action, Control, Permit, Snapshot},
};

pub(super) const LIGHTING: &str = "/api/mobile/token-lab/v1/lighting";
const MONITOR: &str = "/api/mobile/token-lab/v1/monitor";
const FORGET: &str = "/api/mobile/token-lab/v1/forget";
pub(super) const PROOF_HEADER: &str = "prisme-lighting-token";

fn thumbnail(look: &crate::studio::Look) -> String {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut pixels = [0; 12 * 6 * 3];
    for (i, pixel) in pixels.as_chunks_mut::<3>().0.iter_mut().enumerate() {
        *pixel = look.cover_pixel((i % 12) as f32 / 11., (i / 12) as f32 / 5.);
    }
    STANDARD.encode(pixels)
}

pub(super) fn with_thumbnail(mut row: Value, scene: crate::studio::Scene) -> Value {
    row["thumbnail"] = json!(thumbnail(&crate::studio::Look::default_cover(scene)));
    row
}

pub(super) fn lighting_status(snapshot: Snapshot) -> Value {
    let mut status = json!(&snapshot);
    if let Some(&scene) = crate::studio::SCENES.get(snapshot.scene) {
        let mut look = crate::studio::Look::default_cover(scene);
        [look.first, look.second] = snapshot.colors;
        look.vertical = snapshot.vertical;
        status["thumbnail"] = json!(thumbnail(&look));
    }
    status
}

pub(super) fn allowed(path: &str) -> bool {
    matches!(path, LIGHTING | MONITOR | FORGET)
}

#[derive(Default)]
pub(super) enum Scope {
    #[default]
    Read,
    Approved,
    Lighting(Verifier, Arc<Permit>),
}

impl Scope {
    pub(super) fn enabled(&self) -> bool {
        matches!(self, Self::Lighting(..))
    }

    pub(super) fn confirm(
        &mut self,
        origin: &str,
        read: &str,
        until: Instant,
        desktop: Arc<desktop::MobileAccess>,
    ) -> Option<String> {
        if !matches!(self, Self::Approved) {
            return None;
        }
        *self = Self::Read; // The local decision is consumed even if random generation fails.
        let token = opaque_credential().filter(|v| v != read)?;
        *self = Self::Lighting(
            verifier(&token, Some(origin))?,
            Arc::new(Permit::for_desktop(until, desktop)),
        );
        Some(token)
    }

    fn permit(&self, origin: &str, headers: &[(&str, &str)]) -> Option<Arc<Permit>> {
        let Self::Lighting(expected, permit) = self else {
            return None;
        };
        let bearer = headers.iter().find(|(key, _)| *key == "authorization")?.1;
        let offered = verifier(bearer.strip_prefix("Bearer ")?, Some(origin))?;
        equal_hash(expected, &offered).then(|| permit.clone())
    }

    fn is(&self, permit: &Arc<Permit>) -> bool {
        matches!(self, Self::Lighting(_, active) if Arc::ptr_eq(active, permit))
    }

    pub(super) fn revoke(&mut self) {
        if let Self::Lighting(_, permit) = self {
            permit.revoke();
        }
        *self = Self::Read;
    }
}

pub(super) struct Remote {
    control: Control,
    fresh_metrics: Box<dyn Fn() -> Option<Metrics> + Send + Sync>,
    telemetry: Mutex<Telemetry>,
}

impl Remote {
    pub(super) fn new(
        control: Control,
        metrics: impl Fn() -> Option<Metrics> + Send + Sync + 'static,
    ) -> Self {
        Self {
            control,
            fresh_metrics: Box::new(metrics),
            telemetry: Mutex::default(),
        }
    }

    pub(super) async fn dispatch(
        &self,
        state: &State,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Response<Full<Bytes>> {
        match self.route(state, path, headers, body).await {
            Ok(reply) => json_body(200, reply),
            Err(status) => error(status),
        }
    }

    async fn route(
        &self,
        state: &State,
        path: &str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Result<Value, u16> {
        if !live(state) {
            return Err(401);
        }
        if path == LIGHTING {
            let (permit, action) = {
                let owner = state.owner.lock().map_err(|_| 503u16)?;
                if owner.remaining(Instant::now()) == 0 {
                    return Err(401);
                }
                let permit = owner.scope.permit(&state.origin, headers).ok_or(401u16)?;
                if !body.trim_ascii_start().starts_with(b"{") {
                    return Err(400);
                }
                let action = serde_json::from_slice::<Action>(body).map_err(|_| 400u16)?;
                (permit, action)
            };
            let status = self
                .control
                .commit(action, permit.clone())
                .await
                .map_err(|err| err.status())?;
            let owner = state.owner.lock().map_err(|_| 503u16)?;
            if !owner.scope.is(&permit) || !live(state) {
                return Err(401);
            }
            let mut reply = lighting_envelope(owner.remaining(Instant::now()))?;
            reply["status"] = lighting_status(status);
            reply["canSelect"] = json!(state.view.try_lock().is_ok_and(|v| v.mobile_can_select()));
            return Ok(reply);
        }
        if body.trim_ascii() != b"{}" {
            return Err(400);
        }
        if path == FORGET {
            let mut owner = state.owner.lock().map_err(|_| 503u16)?;
            if !live(state) || !read_allowed(&mut owner, headers) {
                return Err(401);
            }
            owner.revoke();
            owner.phone_disconnected = true;
            return Ok(json!({"version":1,"state":"unpaired"}));
        }
        if path != MONITOR {
            return Err(404);
        }
        let left = {
            let mut owner = state.owner.lock().map_err(|_| 503u16)?;
            if !owner.scope.enabled() || !read_allowed(&mut owner, headers) {
                return Err(401);
            }
            owner.remaining(Instant::now())
        };
        if left == 0 {
            return Err(401);
        }
        let pending = self
            .telemetry
            .try_lock()
            .map_err(|_| 409u16)?
            .request()
            .ok_or(409u16)?;
        let result = time::timeout(Duration::from_millis(left.min(1600) as u64), pending).await;
        let mut owner = state.owner.lock().map_err(|_| 503u16)?;
        if !live(state) || !owner.scope.enabled() || !read_allowed(&mut owner, headers) {
            return Err(401);
        }
        let metrics = result
            .map_err(|_| 409u16)?
            .map_err(|_| 409u16)?
            .json((self.fresh_metrics)().as_ref());
        let mut reply = lighting_envelope(owner.remaining(Instant::now()))?;
        reply["metrics"] = metrics;
        Ok(reply)
    }
}

fn lighting_envelope(ms: u128) -> Result<Value, u16> {
    if ms == 0 {
        return Err(401);
    }
    let mut reply = paired(ms);
    reply["access"] = json!("lighting");
    Ok(reply)
}

fn live(state: &State) -> bool {
    state.interactive()
}

fn read_allowed(owner: &mut Owner, headers: &[(&str, &str)]) -> bool {
    let now = Instant::now();
    pairing_response(
        owner,
        now,
        "/api/mobile/token-lab/v1/status",
        headers,
        b"{}",
    )
    .status
        == 200
        && owner.remaining(now) != 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lighting_proof_is_distinct_bound_and_consumes_local_approval() {
        assert_eq!(lighting_envelope(0), Err(401));
        assert_eq!(lighting_envelope(1).unwrap()["readForMs"], 1);
        let origin = "https://mobile.fixture.ts.net:10443";
        let read = "1".repeat(64);
        let end = Instant::now() + SAMPLE;
        let authorization = |token| format!("Bearer {token}");
        let mut scope = Scope::Read;
        let desktop = Arc::new(desktop::MobileAccess::simulated(5));
        assert!(scope.confirm(origin, &read, end, desktop.clone()).is_none());
        scope = Scope::Approved;
        let token = scope.confirm(origin, &read, end, desktop.clone()).unwrap();
        let read = authorization(&read);
        let offered = authorization(&token);
        assert!(!offered.eq(&read));
        assert!(scope.permit(origin, &[("authorization", &read)]).is_none());
        let headers = [("authorization", offered.as_str())];
        let permit = scope.permit(origin, &headers).unwrap();
        assert!(scope.is(&permit));
        assert!(scope.confirm(origin, &token, end, desktop).is_none());
        assert!(
            scope
                .permit("https://other.fixture.ts.net:10443", &headers)
                .is_none()
        );
        scope.revoke();
        assert!(scope.permit(origin, &headers).is_none());
    }
}
