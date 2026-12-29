//! Le bureau traite les commandes du téléphone dans la même file que ses propres réglages.
use super::{app::Do, *};
use serde_json::Value;
use tokio::sync::oneshot;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Input {
    id: Uuid,
    brightness: Option<u8>,
    on: Option<bool>,
    device: Option<String>,
    lang: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AppInput {
    id: Uuid,
    #[serde(rename = "do")]
    action: Do,
    lang: Option<String>,
}

pub(crate) enum Change {
    Read,
    Brightness(u8, Option<String>),
    Power(bool, Option<String>),
    App(Do),
}

struct Ask {
    id: Uuid,
    change: Change,
    right: Right,
    lang: Option<usize>,
}

fn ask(op: &str, body: &[u8]) -> Outcome<Ask> {
    let (id, change, right, lang) = if op == "lights/app" {
        let input: AppInput = decode(body)?;
        let right = input.action.right();
        (input.id, Change::App(input.action), right, input.lang)
    } else {
        let input: Input = decode(body)?;
        let (change, right) = match (input.brightness, input.on, input.device) {
            (None, None, None) => (Change::Read, Right::Read),
            (Some(level @ 0..=100), None, key) => (Change::Brightness(level, key), Right::Devices),
            (None, Some(on), key) => (Change::Power(on, key), Right::Devices),
            _ => return Err(Denied::Invalid),
        };
        (input.id, change, right, input.lang)
    };
    Ok(Ask {
        id,
        change,
        right,
        lang: lang.as_deref().and_then(crate::i18n::locale),
    })
}

pub(in crate::mobile_trust) struct Request {
    ticket: Queued,
    change: Change,
    lang: Option<usize>,
    reply: oneshot::Sender<Outcome<Value>>,
}
impl Request {
    /// Le téléphone attend encore la réponse, et son droit vient d’être vérifié.
    fn waiting(&self) -> bool {
        !self.reply.is_closed() && self.ticket.issued.elapsed() < QUEUE
    }
}

impl Trust {
    pub(super) fn only_phone(&self, unix: u64) -> Outcome<Uuid> {
        let mut valid = self.registry.grants.iter().filter(|(_, g)| g.valid(unix));
        let (&id, _) = valid.next().ok_or(Denied::Unauthorized)?;
        if valid.next().is_some() {
            return Err(Denied::Conflict);
        }
        Ok(id)
    }

    // Sans sélecteur sauvegardé, seule la clé vérifiée nommera le téléphone.
    pub(super) fn discover(
        &mut self,
        now: Host,
    ) -> Outcome<(Uuid, Uuid, RequestChallengeResponse)> {
        let phones = self
            .registry
            .grants
            .iter()
            .filter(|(_, grant)| {
                grant.valid(now.unix) && (now.desktop.is_some() || grant.scope.devices)
            })
            .map(|(&id, _)| id)
            .collect();
        let selector = Uuid::nil();
        self.begin_login(now, selector, phones)
            .map(|(ceremony, options)| (selector, ceremony, options))
    }
}

const COOKIE: &str = "__Secure-PrismeLights";

fn with_cookie(body: Value, value: &str) -> Outcome<Reply> {
    let mut reply = response(Wire::ok(body));
    let lifetime = if value.is_empty() { 0 } else { 34_560_000 };
    let cookie = format!(
        "{COOKIE}={value}; Secure; HttpOnly; SameSite=Strict; Path=/api/trust/v1/lights; Max-Age={lifetime}"
    );
    reply
        .headers_mut()
        .insert("set-cookie", cookie.parse().map_err(|_| Denied::Invalid)?);
    Ok(reply)
}

impl Router {
    // Safari et l’app de l’écran d’accueil peuvent avoir deux magasins de cookies.
    // Seuls les vérificateurs sont conservés avec la clé d’accès dans le coffre Windows.
    pub(super) fn sign_in_lights(&self, body: &[u8], clock: impl Fn() -> Host) -> Outcome<Reply> {
        let input: protocol::Authentication = decode(body)?;
        let mut state = self.lock()?;
        let trust = &mut state.trust;
        let (id, token) =
            trust.authenticate(&clock, input.id, input.ceremony, &input.credential)?;
        self.phones_changed
            .store(true, std::sync::atomic::Ordering::Release);
        let hash = trust.sessions.get(&id).ok_or(Denied::Inactive)?.hash;
        let now = trust.sample(clock)?;
        if !trust.grant(now, id)?.scope.devices {
            return Ok(response(trust.short_session(now, id, token)?));
        }
        trust.sessions.remove(&id);
        let grant = trust
            .registry
            .grants
            .get_mut(&id)
            .ok_or(Denied::Unauthorized)?;
        if grant.lighting_sessions.len() >= 4 {
            grant.lighting_sessions.remove(0);
        }
        grant.lighting_sessions.push(hash);
        trust.persist()?;
        with_cookie(
            json!({"id":id,"state":"trusted","access":"lighting","remembered":true}),
            &format!("{id}.{token}"),
        )
    }

    pub(super) async fn saved_session(
        &self,
        op: &str,
        headers: &HeaderMap,
        body: &[u8],
        clock: impl Fn() -> Host,
    ) -> Outcome<Reply> {
        let cookie = header(headers, "cookie")
            .and_then(|cookies| {
                cookies
                    .split(';')
                    .filter_map(|item| item.trim().split_once('='))
                    .find_map(|(key, value)| (key == COOKIE).then_some(value))
            })
            .ok_or(Denied::Unauthorized)?;
        let (phone, token) = cookie.split_once('.').ok_or(Denied::Unauthorized)?;
        let id = Uuid::parse_str(phone).map_err(|_| Denied::Unauthorized)?;
        if op == "lights/leave" {
            let mut state = self.lock()?;
            let trust = &mut state.trust;
            trust.sample(&clock)?;
            let hash = verifier(token, Some(&self.origin)).ok_or(Denied::Unauthorized)?;
            if let Some(grant) = trust.registry.grants.get_mut(&id) {
                let before = grant.lighting_sessions.len();
                grant.lighting_sessions.retain(|s| !equal_hash(s, &hash));
                if before != grant.lighting_sessions.len() {
                    trust.persist()?;
                }
            }
            return with_cookie(json!({}), "");
        }
        let wire = self
            .post_lights(op, clock, Some(token), body, Some(id))
            .await?;
        // Renouveler la durée de conservation du navigateur à chaque réouverture.
        if op == "lights" && decode::<Input>(body)?.id.is_nil() {
            with_cookie(wire.1, cookie)
        } else {
            Ok(response(wire))
        }
    }

    pub(in crate::mobile_trust) fn lighting(&self) -> bool {
        self.lights.is_some()
    }

    // Uniquement à la demande locale du propriétaire, une fois pour le téléphone déjà jumelé.
    pub(crate) fn enable_phone_lights(&self) -> Result<(), &'static str> {
        let mut state = self
            .lock()
            .map_err(|_| "Accès aux téléphones indisponible.")?;
        let trust = &mut state.trust;
        let id = trust
            .only_phone(Host::unix_now())
            .map_err(|_| "Choisis un téléphone approuvé sur le PC.")?;
        let grant = trust
            .registry
            .grants
            .get_mut(&id)
            .ok_or("Choisis un téléphone approuvé sur le PC.")?;
        grant.scope.devices = true;
        trust
            .persist()
            .map_err(|_| "Accès aux téléphones indisponible.")
    }

    pub(super) async fn post_lights(
        &self,
        op: &str,
        clock: impl Fn() -> Host,
        bearer: Option<&str>,
        body: &[u8],
        remembered: Option<Uuid>,
    ) -> Outcome<Wire> {
        let mut input = ask(op, body)?;
        if let Some(id) = remembered {
            if !input.id.is_nil() && input.id != id {
                return Err(Denied::Unauthorized);
            }
            input.id = id;
        }
        let token = bearer.ok_or(Denied::Unauthorized)?;
        let right = if remembered.is_some() {
            Right::Devices
        } else {
            input.right
        };
        let ticket = {
            let mut state = self.lock()?;
            let now = state.trust.sample(&clock)?;
            let ticket = state
                .trust
                .queue(now, input.id, token, right)
                .ok_or(Denied::Unauthorized)?;
            if let Change::App(action) = &input.change
                && let Some(answer) = state.phones(input.id, action, now)
            {
                let mut data = answer?;
                if matches!(action, Do::Revoke { .. }) {
                    self.phones_changed
                        .store(true, std::sync::atomic::Ordering::Release);
                }
                data["id"] = json!(input.id);
                return Ok(Wire::ok(data));
            }
            ticket
        };
        let (reply, result) = oneshot::channel();
        {
            // Chacun son tour : deux téléphones ouverts ne se font plus refuser l’un par l’autre.
            let mut queue = self
                .lights
                .as_ref()
                .ok_or(Denied::Inactive)?
                .lock()
                .map_err(|_| Denied::Storage)?;
            queue.retain(Request::waiting);
            queue.push_back(Request {
                ticket,
                change: input.change,
                lang: input.lang,
                reply,
            });
        }
        let mut data = tokio::time::timeout(QUEUE, result)
            .await
            .map_err(|_| Denied::Conflict)?
            .map_err(|_| Denied::Conflict)??;
        let mut state = self.lock()?;
        let now = state.trust.sample(clock)?;
        if !state.trust.permits(now, input.id, token, right) {
            return Err(Denied::Unauthorized);
        }
        data["id"] = json!(input.id);
        Ok(Wire::ok(data))
    }

    pub(crate) fn poll_lights(
        &self,
        apply: impl FnOnce(Change, bool, Option<usize>) -> Option<Value>,
    ) {
        let Some(Request {
            ticket,
            change,
            lang,
            reply,
        }) = self.lights.as_ref().and_then(|queue| {
            let mut queue = queue.lock().ok()?;
            queue.retain(Request::waiting);
            queue.pop_front()
        })
        else {
            return;
        };
        let result = self.lock().and_then(|mut state| {
            let now = state.trust.sample(Host::native)?;
            let writable = state.trust.grant(now, ticket.grant)?.scope.devices;
            state
                .trust
                .commit(now, ticket, || apply(change, writable, lang))
                .ok_or(Denied::Unauthorized)?
                .ok_or(Denied::Conflict)
        });
        let _ = reply.send(result);
    }
}

#[cfg(all(test, feature = "mobile-trust-lab"))]
#[test]
fn phones_complete_their_own_parallel_sign_ins() {
    use crate::mobile_trust::tests::{FixtureDir, ORIGIN, enroll, host};
    use webauthn_authenticator_rs::WebauthnAuthenticator;

    let dir = FixtureDir::new();
    let now = host(1);
    let mut trust = Trust::open(&dir.0, ORIGIN).unwrap();
    trust.arm_local(now).unwrap();
    let [(a, mut first), (b, mut second)] =
        ["A", "B"].map(|name| enroll(&mut trust, now, name, Scope::default()));
    let (named, options) = trust.auth_options(now, a).unwrap();
    let (nil, one, options_a) = trust.discover(now).unwrap();
    let (_, two, options_b) = trust.discover(now).unwrap();
    for (phone, challenge, selector, expected, options) in [
        (&mut second, two, nil, b, options_b),
        (&mut first, one, nil, a, options_a),
    ] {
        let answer = phone
            .do_authentication(ORIGIN.parse().unwrap(), options)
            .unwrap();
        let (id, token) = trust
            .authenticate(|| now, selector, challenge, &answer)
            .unwrap();
        let session = trust.short_session(now, id, token).unwrap();
        assert_eq!(session.1["id"], json!(expected));
        assert!(session.2.is_some());
    }
    let answer = first
        .do_authentication(ORIGIN.parse().unwrap(), options)
        .unwrap();
    assert_eq!(trust.authenticate(|| now, a, named, &answer).unwrap().0, a);
}

#[cfg(all(test, feature = "mobile-trust-lab"))]
#[tokio::test]
async fn two_phones_take_turns_and_a_stranger_never_joins_the_queue() {
    use crate::mobile_trust::tests::{FixtureDir, ORIGIN, enroll, host, sign_in};
    let dir = FixtureDir::new();
    let now = host(1);
    let mut router = Router::open(&dir.0, ORIGIN, None).unwrap();
    router.lights = Some(Default::default());
    let trust = &mut router.state.get_mut().unwrap().trust;
    trust.arm_local(now).unwrap();
    let [(a, first), (b, second)] = ["A", "B"].map(|name| {
        let (id, mut phone) = enroll(trust, now, name, Scope::default());
        (id, sign_in(trust, now, id, &mut phone))
    });
    let router = &router;
    let ask = |id: Uuid, token| async move {
        let body = json!({"id":id}).to_string();
        let now = Host {
            now: Instant::now(),
            ..now
        };
        router
            .post_lights("lights", || now, Some(token), body.as_bytes(), None)
            .await
    };
    let queue = || router.lights.as_ref().unwrap().lock().unwrap();
    let desk = async {
        while queue().len() < 2 {
            tokio::task::yield_now().await;
        }
        // La session de A ne permet pas de se dire B : refus immédiat, sans place dans la file.
        assert!(matches!(ask(b, &first).await, Err(Denied::Unauthorized)));
        assert_eq!(queue().len(), 2);
        for turn in 1..=2 {
            let next = queue().pop_front().unwrap();
            next.reply.send(Ok(json!({"turn":turn}))).unwrap();
        }
    };
    let (one, two, ()) = tokio::join!(ask(a, &first), ask(b, &second), desk);
    assert_eq!(one.unwrap().1, json!({"id":a,"turn":1}));
    assert_eq!(two.unwrap().1, json!({"id":b,"turn":2}));
}
