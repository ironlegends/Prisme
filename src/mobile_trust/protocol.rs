//! Session messages shared by the dormant product route and the browser fixture.
use super::*;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Id {
    pub id: Uuid,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Authentication {
    pub(super) id: Uuid,
    pub(super) ceremony: Uuid,
    pub(super) credential: PublicKeyCredential,
}

pub(super) fn decode<T: DeserializeOwned>(body: &[u8]) -> Outcome<T> {
    if body.trim_ascii_start().first() != Some(&b'{') {
        return Err(Denied::Invalid);
    }
    serde_json::from_slice(body).map_err(|_| Denied::Invalid)
}

pub(super) fn status(error: Denied) -> u16 {
    match error {
        Denied::Inactive | Denied::Unauthorized => 401,
        Denied::Storage => 503,
        Denied::Invalid => 400,
        Denied::Conflict => 409,
    }
}

pub(super) struct Wire(pub u16, pub Value, pub Option<String>);
impl Wire {
    pub(super) fn ok(body: Value) -> Self {
        Self(200, body, None)
    }
    pub(super) fn refusal(code: u16) -> Self {
        Self(code, json!({"status":code}), None)
    }
}

impl Trust {
    pub(super) fn exchange(
        &mut self,
        op: &str,
        proof: Option<&str>,
        body: &[u8],
        clock: impl Fn() -> Host,
    ) -> Outcome<Wire> {
        let h = clock();
        self.ready(h)?;
        match op {
            "begin" if proof.is_none() => {
                let (ceremony, options) = self.auth_options(h, decode::<Id>(body)?.id)?;
                Ok(Wire::ok(json!({"ceremony":ceremony,"options":options})))
            }
            "finish" if proof.is_none() => {
                let input: Authentication = decode(body)?;
                let (id, token) =
                    self.authenticate(&clock, input.id, input.ceremony, &input.credential)?;
                self.short_session(clock(), id, token)
            }
            "read" | "leave" => {
                let id = decode::<Id>(body)?.id;
                let token = proof.ok_or(Denied::Unauthorized)?;
                if !self.permits(h, id, token, Right::Read) {
                    return Err(Denied::Unauthorized);
                }
                if op == "leave" {
                    self.leave(id, token);
                }
                Ok(Wire::ok(json!({})))
            }
            _ => Err(Denied::Invalid),
        }
    }
    pub(super) fn short_session(&mut self, after: Host, id: Uuid, token: String) -> Outcome<Wire> {
        if !self.permits(after, id, &token, Right::Read) {
            return Err(Denied::Unauthorized);
        }
        let grant = self.grant(after, id)?;
        let until = self.sessions.get(&id).ok_or(Denied::Unauthorized)?.until;
        let remaining = until
            .saturating_duration_since(after.now)
            .min(Duration::from_secs(
                grant
                    .issued
                    .saturating_add(GRANT_SECS)
                    .saturating_sub(after.unix),
            ))
            .as_millis();
        if remaining == 0 {
            return Err(Denied::Unauthorized);
        }
        let access = if grant.scope.lighting {
            "lighting"
        } else {
            "read"
        };
        Ok(Wire(
            200,
            json!({"id":id,"state":"trusted","access":access,"readForMs":remaining}),
            Some(token),
        ))
    }
}
