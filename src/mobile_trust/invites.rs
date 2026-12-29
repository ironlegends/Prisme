//! A single owner-approved pairing ceremony scoped to the router's exact origin.
use super::{
    owner::OwnerPhase,
    protocol::{Wire, decode},
    *,
};
use crate::mobile_pairing::{Pairing, Request as PairRequest};
use serde_json::json;
use std::net::{IpAddr, Ipv4Addr};

const WINDOW: Duration = Duration::from_secs(120);
pub(super) const PHONE_NAME: &str = "Téléphone approuvé";

pub(super) struct Invites {
    origin: String,
    pair: Pairing<true>,
    current: Option<Invitation>,
}
struct Invitation {
    #[cfg(feature = "mobile-trust-router")]
    id: Uuid,
    until: Instant,
    scope: Scope,
    compared: bool,
    replaces: Option<Uuid>,
    candidate: Option<(Uuid, Verifier)>,
}

// Le modèle annoncé ne sert qu’à distinguer les appareils dans les listes.
#[derive(Deserialize)]
enum Model {
    #[serde(rename = "iPhone")]
    Phone,
    #[serde(rename = "iPad")]
    Tablet,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Enrollment {
    name: Option<Model>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    id: Uuid,
    credential: RegisterPublicKeyCredential,
}

impl Invites {
    pub(super) fn new(origin: &str) -> Outcome<Self> {
        Ok(Self {
            origin: origin.into(),
            pair: Pairing::enable_token(origin, &[]).ok_or(Denied::Invalid)?,
            current: None,
        })
    }

    pub(super) fn clear(&mut self, trust: &mut Trust) {
        self.pair.revoke();
        self.current = None;
        trust.enrollment = None;
    }

    #[cfg(feature = "mobile-trust-router")]
    pub(super) fn id(&self) -> Option<Uuid> {
        self.current.as_ref().map(|invite| invite.id)
    }

    pub(super) fn phase(&self, trust: &Trust, host: Host) -> OwnerPhase {
        use OwnerPhase::*;
        if !trust.arm.as_ref().is_some_and(|arm| arm.live(host.desktop)) {
            return Off;
        }
        let Some(invite) = &self.current else {
            return Ready;
        };
        if host.now >= invite.until {
            return InviteExpired;
        }
        if !invite.compared {
            return Compare;
        }
        match (&invite.candidate, &trust.enrollment) {
            (None, _) => AwaitCandidate,
            (Some((id, _)), Some(candidate))
                if candidate.id == *id && host.now < candidate.until =>
            {
                if matches!(candidate.value.state, EnrollmentState::Compare(_)) {
                    Approve {
                        id: *id,
                        lighting: invite.scope.lighting,
                    }
                } else {
                    AwaitCandidate
                }
            }
            _ => InviteExpired,
        }
    }

    pub(super) fn invite(
        &mut self,
        trust: &mut Trust,
        host: Host,
        lighting: bool,
    ) -> Outcome<String> {
        trust.ready(host)?;
        if self.current.is_some() || trust.registry.grants.len() >= DEVICES {
            return Err(Denied::Conflict);
        }
        let token = self.pair.issue(host.now).ok_or(Denied::Inactive)?;
        self.current = Some(Invitation {
            #[cfg(feature = "mobile-trust-router")]
            id: Uuid::new_v4(),
            until: host.now + WINDOW,
            scope: Scope {
                lighting,
                ..Scope::default()
            },
            compared: false,
            replaces: None,
            candidate: None,
        });
        Ok(token)
    }

    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(super) fn invite_lights(&mut self, trust: &mut Trust, host: Host) -> Outcome<String> {
        let token = self.invite(trust, host, true)?;
        self.current.as_mut().ok_or(Denied::Inactive)?.scope.devices = true;
        Ok(token)
    }

    // Un téléphone connecté ne désigne que son propre accès, avant de créer sa nouvelle clé.
    // Une invitation en lecture seule ne remplace pas un accès à l’éclairage.
    #[cfg(feature = "mobile-trust-rgb-owner")]
    pub(super) fn relink(&mut self, phone: Uuid, host: Host) -> Outcome<()> {
        self.current
            .as_mut()
            .filter(|i| {
                host.now < i.until && i.compared && i.scope.devices && i.candidate.is_none()
            })
            .ok_or(Denied::Conflict)?
            .replaces = Some(phone);
        Ok(())
    }

    pub(super) fn compare(&mut self, trust: &mut Trust, host: Host, code: &str) -> Outcome<()> {
        trust.ready(host)?;
        let invite = self
            .current
            .as_mut()
            .filter(|i| host.now < i.until && !i.compared)
            .ok_or(Denied::Unauthorized)?;
        if !self.pair.approve(host.now, code) {
            return Err(Denied::Unauthorized);
        }
        invite.compared = true;
        Ok(())
    }

    pub(super) fn approve(&mut self, trust: &mut Trust, host: Host, id: Uuid) -> Outcome<()> {
        if !matches!(self.phase(trust, host), OwnerPhase::Approve { id: actual, .. } if actual == id)
        {
            return Err(Denied::Unauthorized);
        }
        let result = trust.approve_local(host, id);
        self.clear(trust);
        result
    }

    fn pairing(
        &mut self,
        host: Host,
        path: &'static str,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> Wire {
        let reply = self.pair.handle(
            host.now,
            PairRequest {
                peer: IpAddr::V4(Ipv4Addr::LOCALHOST),
                method: "POST",
                path,
                headers,
                body,
            },
        );
        let proof = reply
            .headers()
            .find(|(key, _)| *key == "Prisme-Token")
            .map(|(_, value)| value.to_owned());
        let body = if reply.status == 200 {
            json!({"state":"paired"}) // Enrollment grants no Studio state.
        } else {
            reply.body
        };
        Wire(reply.status, body, proof)
    }

    pub(super) fn exchange(
        &mut self,
        trust: &mut Trust,
        op: &str,
        headers: &[(&str, &str)],
        bearer: Option<&str>,
        body: &[u8],
        clock: impl Fn() -> Host,
    ) -> Outcome<Wire> {
        let host = trust.sample(&clock)?;
        if host.desktop.is_none() {
            return Ok(Wire::refusal(403));
        }
        if !self.current.as_ref().is_some_and(|i| host.now < i.until) {
            return Err(Denied::Unauthorized);
        }
        match op {
            "claim" => {
                let mut wire = self.pairing(host, "/api/mobile/token-lab/v1/claim", headers, body);
                if wire.0 == 202
                    && let Some(invite) = &self.current
                {
                    let left = invite.until.saturating_duration_since(host.now);
                    wire.1["expiresInMs"] = json!(left.as_millis() as u64);
                }
                return Ok(wire);
            }
            "confirm" => {
                return Ok(self.pairing(host, "/api/mobile/token-lab/v1/confirm", headers, body));
            }
            "enroll" | "register" => (),
            _ => return Err(Denied::Invalid),
        }
        let proof = bearer
            .and_then(|token| verifier(token, Some(&self.origin)))
            .ok_or(Denied::Unauthorized)?;
        if self
            .pairing(host, "/api/mobile/token-lab/v1/status", headers, b"{}")
            .0
            != 200
        {
            return Err(Denied::Unauthorized);
        }
        let invite = self
            .current
            .as_mut()
            .filter(|i| i.compared)
            .ok_or(Denied::Unauthorized)?;
        if op == "enroll" {
            let name = match decode::<Enrollment>(body)?.name {
                Some(Model::Phone) => "iPhone",
                Some(Model::Tablet) => "iPad",
                None => PHONE_NAME,
            };
            if invite.candidate.is_some() {
                return Err(Denied::Conflict);
            }
            let (id, options) = trust.enroll_local(host, name, invite.scope, invite.replaces)?;
            if let Some(candidate) = &mut trust.enrollment {
                candidate.until = candidate.until.min(invite.until);
            }
            invite.candidate = Some((id, proof));
            return Ok(Wire::ok(json!({"id":id,"options":options})));
        }
        let input: Registration = decode(body)?;
        let (id, expected) = invite.candidate.as_ref().ok_or(Denied::Unauthorized)?;
        if *id != input.id || !equal_hash(expected, &proof) {
            return Err(Denied::Unauthorized);
        }
        trust.register(clock, input.id, &input.credential)?;
        Ok(Wire(202, json!({"id":input.id}), None))
    }
}
