//! Test-only pairing core. No socket, desktop API, or hardware access.
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    borrow::Cow,
    net::{IpAddr, Ipv4Addr},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use subtle::ConstantTimeEq;
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_SHA256_ALG_HANDLE, BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom, BCryptHash,
};

const PAIR_TTL: Duration = Duration::from_secs(120);
const SESSION_TTL: Duration = Duration::from_secs(3600);
const TOKEN_TTL: Duration = Duration::from_secs(600);
const COOKIE: &str = "__Host-PrismeMobile";
pub(crate) type Verifier = [u8; 32];

pub(crate) fn equal_hash(a: &Verifier, b: &Verifier) -> bool {
    bool::from(a.ct_eq(b))
}

fn random<const N: usize>() -> Option<[u8; N]> {
    let mut bytes = [0; N];
    // SAFETY: the output buffer is writable for its checked length.
    (unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            N.try_into().ok()?,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    } == 0)
        .then_some(bytes)
}

pub(crate) fn verifier(value: &str, authority: Option<&str>) -> Option<Verifier> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    let bound = authority.map(|host| format!("Prisme Mobile bearer v1\0https://{host}\0{value}"));
    let input = bound.as_deref().unwrap_or(value).as_bytes();
    let mut hash = [0; 32];
    // SAFETY: valid input and output buffers for the checked lengths.
    (unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            null(),
            0,
            input.as_ptr(),
            input.len().try_into().ok()?,
            hash.as_mut_ptr(),
            32,
        )
    } == 0)
        .then_some(hash)
}

pub(crate) fn opaque_credential() -> Option<String> {
    const HEX: &[u8] = b"0123456789abcdef";
    let mut token = String::with_capacity(64);
    for b in random::<32>()? {
        token.push(HEX[usize::from(b >> 4)] as char);
        token.push(HEX[usize::from(b & 15)] as char);
    }
    Some(token)
}

struct Lease {
    hash: Verifier,
    until: Instant,
}
impl Lease {
    fn mint(now: Instant, ttl: Duration, authority: Option<&str>) -> Option<(String, Self)> {
        let token = opaque_credential()?;
        let lease = Self {
            hash: verifier(&token, authority)?,
            until: now.checked_add(ttl)?,
        };
        Some((token, lease))
    }
}

#[derive(Default)]
enum Slot {
    #[default]
    Idle,
    Invite(Lease),
    Pending {
        lease: Lease,
        code: String,
        failed: u8,
        approved: bool,
    },
    Active(Lease),
}

#[derive(Default)]
pub(crate) struct Pairing<const TOKEN: bool = false> {
    host: Option<String>,
    slot: Slot,
}

#[cfg(test)]
impl Pairing {
    /// Local owner opt-in with a dedicated cookie hostname.
    fn enable(host: &str) -> Option<Self> {
        crate::mobile_origin::tailnet_host(host).then(|| Self {
            host: Some(host.into()),
            slot: Slot::Idle,
        })
    }
}

#[cfg(feature = "mobile-token-lab")]
impl Pairing<true> {
    /// Synthetic ingress policy for this test; this does not discover private routes.
    pub(crate) fn enable_token(origin: &str, public_origins: &[&str]) -> Option<Self> {
        use crate::mobile_origin::authority;
        let host = authority(origin)?;
        if public_origins
            .iter()
            .any(|other| authority(other).is_none_or(|value| value == host))
        {
            return None;
        }
        Some(Self {
            host: Some(host.into()),
            slot: Slot::Idle,
        })
    }
}

impl<const TOKEN: bool> Pairing<TOKEN> {
    fn token_audience(&self) -> Option<&str> {
        if TOKEN { self.host.as_deref() } else { None }
    }

    fn expire(&mut self, now: Instant) {
        if let Slot::Invite(lease) | Slot::Pending { lease, .. } | Slot::Active(lease) = &self.slot
            && now >= lease.until
        {
            self.revoke();
        }
    }

    /// The raw invitation is for local transfer; never issue it as a URL or response.
    pub(crate) fn issue(&mut self, now: Instant) -> Option<String> {
        self.expire(now);
        if !matches!(self.slot, Slot::Idle) {
            return None;
        }
        self.host.as_ref()?;
        let (token, lease) = Lease::mint(now, PAIR_TTL, self.token_audience())?;
        self.slot = Slot::Invite(lease);
        Some(token)
    }

    /// Owner types the comparison code shown by the phone. Never dispatched by HTTP.
    pub(crate) fn approve(&mut self, now: Instant, phone_code: &str) -> bool {
        self.expire(now);
        let Slot::Pending {
            code,
            failed,
            approved,
            ..
        } = &mut self.slot
        else {
            return false;
        };
        if phone_code == code {
            *approved = true;
            return true;
        }
        if !*approved {
            *failed += 1;
            if *failed == 3 {
                self.revoke();
            }
        }
        false
    }

    pub(crate) fn revoke(&mut self) {
        self.slot = Slot::Idle;
    }

    fn claim(&mut self, now: Instant, invite: &str) -> Option<Reply> {
        let Slot::Invite(current) = &self.slot else {
            return None;
        };
        if !equal_hash(&verifier(invite, self.token_audience())?, &current.hash) {
            return None;
        }
        let (token, lease) = Lease::mint(now, PAIR_TTL, self.token_audience())?;
        if equal_hash(&current.hash, &lease.hash) {
            return None;
        }
        let code = format!("{:06}", u32::from_le_bytes(random::<4>()?) % 1_000_000);
        let response = Reply::pending(&code).with_credential::<TOKEN>(token, PAIR_TTL);
        self.slot = Slot::Pending {
            lease,
            code,
            failed: 0,
            approved: false,
        };
        Some(response)
    }

    fn confirm(&mut self, now: Instant, offered: Option<Verifier>) -> Option<Reply> {
        let Slot::Pending {
            lease,
            code,
            approved,
            ..
        } = &self.slot
        else {
            return None;
        };
        if !equal_hash(&offered?, &lease.hash) {
            return None;
        }
        if !*approved {
            return Some(Reply::pending(code));
        }
        let ttl = if TOKEN { TOKEN_TTL } else { SESSION_TTL };
        let (token, next) = Lease::mint(now, ttl, self.token_audience())?;
        if equal_hash(&next.hash, &lease.hash) {
            return None;
        }
        self.slot = Slot::Active(next);
        Some(Reply::paired().with_credential::<TOKEN>(token, ttl))
    }

    pub(crate) fn handle(&mut self, now: Instant, req: Request<'_>) -> Reply {
        let Some(host) = &self.host else {
            return Reply::error(404);
        };
        if req.peer != IpAddr::V4(Ipv4Addr::LOCALHOST)
            || req.headers.len() > 64
            || TOKEN && req.present("Cookie")
            || req
                .headers
                .iter()
                .any(|(k, v)| k.len() > 128 || v.len() > 8192)
            || req
                .headers
                .iter()
                .map(|(k, v)| k.len() + v.len())
                .sum::<usize>()
                > 16 * 1024
            || req.header("Host") != Some(host.as_str())
            || req
                .header("Origin")
                .and_then(|value| value.strip_prefix("https://"))
                != Some(host.as_str())
        {
            return Reply::error(403);
        }
        if req.method != "POST" {
            return Reply::error(405);
        }
        let prefix = if TOKEN {
            "/api/mobile/token-lab/v1/"
        } else {
            "/api/mobile/v1/"
        };
        let op = req.path.strip_prefix(prefix).unwrap_or_default();
        if !matches!(op, "claim" | "confirm" | "status") {
            return Reply::error(404);
        }
        if req.header("Content-Type") != Some("application/json")
            || TOKEN && op == "claim" && req.present("Authorization")
            || req.body.len() > 96
            || req.body.trim_ascii_start().first() != Some(&b'{')
        {
            return Reply::error(400);
        }
        self.expire(now);
        let response = if op == "claim" {
            let Ok(input) = serde_json::from_slice::<Claim<'_>>(req.body) else {
                return Reply::error(400);
            };
            self.claim(now, &input.invite)
        } else {
            if serde_json::from_slice::<Empty>(req.body).is_err() {
                return Reply::error(400);
            }
            let proof = if TOKEN {
                req.header("Authorization")
                    .and_then(|value| value.strip_prefix("Bearer "))
            } else {
                req.cookie_token()
            }
            .and_then(|value| verifier(value, self.token_audience()));
            match (&self.slot, op) {
                (_, "confirm") => self.confirm(now, proof),
                (Slot::Active(lease), "status")
                    if proof.is_some_and(|offered| equal_hash(&offered, &lease.hash)) =>
                {
                    Some(Reply::paired())
                }
                _ => None,
            }
        };
        response.unwrap_or_else(|| Reply::error(401))
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Claim<'a> {
    #[serde(borrow)]
    invite: Cow<'a, str>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Empty {}

pub(crate) struct Request<'a> {
    // The trusted adapter supplies the socket peer, not a forwarded address.
    pub(crate) peer: IpAddr,
    pub(crate) method: &'a str,
    pub(crate) path: &'a str,
    pub(crate) headers: &'a [(&'a str, &'a str)],
    pub(crate) body: &'a [u8],
}
impl<'a> Request<'a> {
    fn header(&self, name: &str) -> Option<&'a str> {
        let mut matches = self
            .headers
            .iter()
            .filter(|(key, _)| key.eq_ignore_ascii_case(name));
        let (_, value) = matches.next()?;
        matches.next().is_none().then_some(*value)
    }

    fn present(&self, name: &str) -> bool {
        self.headers
            .iter()
            .any(|(key, _)| key.eq_ignore_ascii_case(name))
    }

    fn cookie_token(&self) -> Option<&'a str> {
        let mut tokens = self.header("Cookie")?.split(';').filter_map(|part| {
            let (key, value) = part.trim().split_once('=')?;
            (key.trim_ascii() == COOKIE).then_some(value)
        });
        tokens.next().filter(|_| tokens.next().is_none())
    }
}

pub(crate) struct Reply {
    pub(crate) status: u16,
    pub(crate) body: Value,
    credential: Option<(&'static str, String)>,
}
impl Reply {
    pub(crate) fn error(status: u16) -> Self {
        Self {
            status,
            body: json!({"version":1, "state": if status == 401 {"unpaired"} else {"unavailable"}}),
            credential: None,
        }
    }
    fn pending(code: &str) -> Self {
        Self {
            status: 202,
            body: json!({"version":1,"state":"pending","code":code}),
            credential: None,
        }
    }
    fn paired() -> Self {
        Self {
            status: 200,
            body: json!({"version":1,"state":"paired","source":"mock","status":{"scene":1,"brightness":65,"paused":false}}),
            credential: None,
        }
    }
    fn with_credential<const TOKEN: bool>(mut self, token: String, ttl: Duration) -> Self {
        self.credential = Some(if TOKEN {
            ("Prisme-Token", token)
        } else {
            (
                "Set-Cookie",
                format!(
                    "{COOKIE}={token}; Secure; HttpOnly; SameSite=Strict; Path=/; Max-Age={}",
                    ttl.as_secs()
                ),
            )
        });
        self
    }
    pub(crate) fn headers(&self) -> impl Iterator<Item = (&str, &str)> {
        [
            ("Content-Type", "application/json"),
            ("Cache-Control", "no-store"),
            (
                "Content-Security-Policy",
                "default-src 'none'; frame-ancestors 'none'",
            ),
            ("Cross-Origin-Resource-Policy", "same-origin"),
            ("Referrer-Policy", "no-referrer"),
            ("X-Content-Type-Options", "nosniff"),
        ]
        .into_iter()
        .chain(
            self.credential
                .as_ref()
                .map(|(name, value)| (*name, value.as_str())),
        )
    }
}

#[cfg(test)]
#[path = "mobile_pairing/tests.rs"]
mod tests;

#[cfg(all(test, feature = "mobile-token-lab"))]
#[path = "mobile_pairing/wire_fixture.rs"]
mod wire_fixture;
