//! One optional loopback generation owned by the local Settings panel.
use super::{
    router::{self, Router},
    *,
};
use crate::mobile_studio::{JS, bind, header, mobile_shell, respond, serve_loopback, shared_asset};
use http_body_util::Full;
use hyper::{
    Method, Request, Response,
    body::{Bytes, Incoming},
};
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread::{self, JoinHandle},
};
use tokio::sync::watch;

type Clock = Arc<dyn Fn() -> Host + Send + Sync>;

// If we cannot verify removal, keep the port unavailable for reuse until
// Prisme exits. No second private transport may be started in this process.
type Listener = Arc<tokio::net::TcpListener>;
static UNCONFIRMED: std::sync::OnceLock<Listener> = std::sync::OnceLock::new();

pub(super) fn unconfirmed() -> bool {
    UNCONFIRMED.get().is_some()
}

struct CloseAccess(Arc<MobileAccess>);
impl Drop for CloseAccess {
    fn drop(&mut self) {
        self.0.close();
    }
}

type Transport = JoinHandle<Result<Option<&'static str>, &'static str>>;

// A TLS proxy must never outlive its target. Keep the loopback port bound until
// Serve has relinquished its foreground session, even if the desktop has locked.
fn serve_private(
    origin: String,
    port: u16,
    desktop: Arc<MobileAccess>,
    ready: Arc<AtomicBool>,
) -> std::io::Result<Transport> {
    thread::Builder::new()
        .name("prisme-iphone".into())
        .spawn(move || {
            let _revoke = CloseAccess(desktop.clone());
            let mut route = match private_route::Route::open(&origin, port, || desktop.confirmed())
            {
                Ok(route) => route,
                Err(reason) => {
                    desktop.close();
                    return if reason == private_route::CLEANUP {
                        Err(reason)
                    } else {
                        Ok(Some(reason))
                    };
                }
            };
            let mut next = Instant::now() + Duration::from_secs(15);
            let mut message = None;
            while desktop.confirmed() {
                if !route.is_alive() {
                    message = Some("La liaison privée avec l’iPhone a été interrompue.");
                    break;
                }
                if Instant::now() >= next {
                    if let Err(reason) = route.verify() {
                        message = Some(reason);
                        break;
                    }
                    next = Instant::now() + Duration::from_secs(15);
                    continue;
                }
                ready.store(true, Ordering::Release);
                thread::park_timeout(Duration::from_millis(250));
            }
            desktop.close();
            ready.store(false, Ordering::Release);
            route.close()?;
            Ok(message)
        })
}

pub(super) struct Running {
    route: Arc<Router>,
    desktop: Arc<MobileAccess>,
    clock: Clock,
    id: Uuid,
    port: u16,
    stop: Option<watch::Sender<Option<Instant>>>,
    worker: Option<JoinHandle<()>>,
    ready: Arc<AtomicBool>,
    transport: Option<Transport>,
    reservation: Option<Listener>,
    halted: Option<bool>,
}

impl Running {
    pub(super) fn start(route: Arc<Router>, private: bool) -> Outcome<Self> {
        if private && unconfirmed() {
            return Err(Denied::Storage);
        }
        #[cfg(feature = "mobile-trust-rgb-owner")]
        if private && route.lighting() {
            return Self::start_with(
                route,
                Arc::new(MobileAccess::lighting()),
                Host::native,
                true,
            );
        }
        let desktop = MobileAccess::capture().ok_or(Denied::Inactive)?;
        Self::start_with(route, Arc::new(desktop), Host::native, private)
    }

    pub(super) fn start_with(
        route: Arc<Router>,
        desktop: Arc<MobileAccess>,
        clock: impl Fn() -> Host + Send + Sync + 'static,
        private: bool,
    ) -> Outcome<Self> {
        let clock: Clock = Arc::new(clock);
        let id = route.reserve(desktop.clone(), || clock())?;
        let result = (|| {
            // The journal and exact Windows access gate precede any listener.
            route.active(id, || clock())?;
            let (runtime, bound, port) = bind().map_err(|_| Denied::Inactive)?;
            if port == 10443 {
                return Err(Denied::Inactive);
            }
            route.active(id, || clock())?;
            let (stop, close) = watch::channel(None);
            let (service, sample) = (route.clone(), clock.clone());
            let (title, note) = if route.studio() {
                (
                    "Studio without outputs</title>",
                    "Studio status · No device controlled",
                )
            } else {
                (
                    "Private preview</title>",
                    "Isolated preview · No device controlled",
                )
            };
            let mut html = mobile_shell(title, "src=\"/trust-client.mjs\"")
                .replace("Hardware discovery off · Cooling unavailable", note);
            if route.studio() {
                html = html.replace("<body>", "<body data-trusted-target=\"studio\">");
            }
            #[cfg(feature = "mobile-trust-rgb-owner")]
            if route.lighting() {
                html = include_str!("../../mobile/app.html").into();
            }
            let html = Bytes::from(html);
            let ready = Arc::new(AtomicBool::new(!private));
            let admitted = ready.clone();
            let bound = Arc::new(bound);
            let reservation = private.then(|| bound.clone());
            let revoke = CloseAccess(desktop.clone());
            let worker = thread::Builder::new()
                .name("prisme-trusted-preview".into())
                .spawn(move || {
                    let _revoke = revoke;
                    runtime.block_on(serve_loopback(&bound, close, None, move |req| {
                        let (route, clock, html) = (service.clone(), sample.clone(), html.clone());
                        let available = admitted.load(Ordering::Acquire);
                        async move {
                            if !available {
                                return respond(503, "text/plain", Bytes::new(), None);
                            }
                            handle(&route, id, req, &clock, html).await
                        }
                    }))
                })
                .map_err(|_| Denied::Inactive)?;
            let transport = if private {
                match serve_private(
                    route.origin().to_owned(),
                    port,
                    desktop.clone(),
                    ready.clone(),
                ) {
                    Ok(link) => Some(link),
                    Err(_) => {
                        desktop.close();
                        drop(stop);
                        let _ = worker.join();
                        return Err(Denied::Inactive);
                    }
                }
            } else {
                None
            };
            Ok(Self {
                ready,
                transport,
                reservation,
                halted: None,
                route: route.clone(),
                desktop,
                clock,
                id,
                port,
                stop: Some(stop),
                worker: Some(worker),
            })
        })();
        if result.is_err() {
            // No worker has been started, and a partially constructed socket has already dropped.
            // If only the transport thread failed to spawn, the listener was joined above.
            route.halt(id)?;
            route.joined(id)?;
        }
        result
    }

    pub(super) fn id(&self) -> Uuid {
        self.id
    }
    pub(super) fn port(&self) -> u16 {
        self.port
    }
    pub(super) fn host(&self) -> Host {
        (self.clock)()
    }
    pub(super) fn finished(&self) -> bool {
        self.worker.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub(super) fn ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    pub(super) fn link_ended(&self) -> bool {
        self.transport.as_ref().is_some_and(JoinHandle::is_finished)
    }

    // Révoquer avant de rendre la main. Le port reste réservé jusqu’au retrait du transport.
    pub(super) fn begin_stop(&mut self) {
        if self.halted.is_some() || self.worker.is_none() {
            return;
        }
        let expected = !self.finished();
        self.desktop.close();
        self.halted = Some(self.route.halt(self.id).is_ok() && expected);
        if let Some(link) = &self.transport {
            link.thread().unpark();
        } else {
            self.stop.take();
        }
    }

    pub(super) fn drained(&mut self) -> bool {
        if self
            .transport
            .as_ref()
            .is_some_and(|link| !link.is_finished())
        {
            return false;
        }
        self.stop.take();
        self.finished()
    }

    pub(super) fn stop(&mut self) -> Outcome<Option<&'static str>> {
        self.close(true)
    }
    fn close(&mut self, clean: bool) -> Outcome<Option<&'static str>> {
        self.begin_stop();
        let Some(worker) = self.worker.take() else {
            return Ok(None);
        };
        let connection = self
            .transport
            .take()
            .map(|link| {
                link.join()
                    .map_err(|_| Denied::Storage)?
                    .map_err(|_| Denied::Storage)
            })
            .transpose();
        if connection.is_err()
            && let Some(bound) = self.reservation.take()
        {
            let _ = UNCONFIRMED.set(bound);
        }
        self.stop.take();
        let joined = worker.join().is_ok();
        self.reservation.take();
        if !clean || self.halted != Some(true) || !joined {
            return Err(Denied::Storage); // A lost generation retains the durable journal.
        }
        let reason = connection?.flatten();
        self.route.joined(self.id)?;
        Ok(reason)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.close(!thread::panicking());
    }
}

async fn handle(
    route: &Router,
    id: Uuid,
    request: Request<Incoming>,
    clock: &Clock,
    html: Bytes,
) -> Response<Full<Bytes>> {
    // Serve can terminate TLS. Neither its address nor any forwarded identity is an app grant.
    if router::recognizes(request.uri().path()) {
        if let Err(denied) = route.active(id, || clock()) {
            return router::refuse_before_dispatch(request, super::protocol::status(denied)).await;
        }
        return route.receive(id, request, || clock()).await;
    }
    let denied = |code| respond(code, "text/plain; charset=utf-8", Bytes::new(), None);
    let uri = request.uri();
    if request.method() != Method::GET
        || uri.query().is_some()
        || uri.authority().is_some()
        || uri.scheme().is_some()
        || request.headers().contains_key("cookie")
        || header(request.headers(), "host") != route.origin().strip_prefix("https://")
    {
        return denied(403);
    }
    if let Err(error) = route.active(id, || clock()) {
        return denied(super::protocol::status(error));
    }
    let (kind, bytes) = match uri.path() {
        "/" => ("text/html; charset=utf-8", html),
        "/manifest.webmanifest" => (
            "application/manifest+json",
            Bytes::from_static(include_bytes!("../../mobile/manifest.webmanifest")),
        ),
        "/apple-touch-icon.png" | "/apple-touch-icon-precomposed.png" => (
            "image/png",
            Bytes::from_static(include_bytes!("../../mobile/apple-touch-icon.png")),
        ),
        "/prisme-192.png" => (
            "image/png",
            Bytes::from_static(include_bytes!("../../mobile/prisme-192.png")),
        ),
        "/prisme-512.png" => (
            "image/png",
            Bytes::from_static(include_bytes!("../../mobile/prisme-512.png")),
        ),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "/app.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/app.mjs")),
        ),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "/app-link.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/app-link.mjs")),
        ),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "/app-kit.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/app-kit.mjs")),
        ),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "/app-frame.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/app-frame.mjs")),
        ),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "/app-profiles.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/app-profiles.mjs")),
        ),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "/app-rules.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/app-rules.mjs")),
        ),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "/app-usage.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/app-usage.mjs")),
        ),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "/app-curves.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/app-curves.mjs")),
        ),
        #[cfg(feature = "mobile-trust-rgb-owner")]
        "/app.css" => (
            "text/css; charset=utf-8",
            Bytes::from_static(include_bytes!("../../mobile/app.css")),
        ),
        "/trust-client.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/trust-client.mjs")),
        ),
        "/studio-remote.mjs" => (
            JS,
            Bytes::from_static(include_bytes!("../../mobile/studio-remote.mjs")),
        ),
        path => match shared_asset(path) {
            Some(asset) => asset,
            None => return denied(404),
        },
    };
    respond(200, kind, bytes, None)
}

#[test]
fn worker_failure_closes_access_but_keeps_the_proxy_port_reserved() {
    use std::net::{Ipv4Addr, TcpListener};
    let (runtime, bound, port) = bind().unwrap();
    let address = (Ipv4Addr::LOCALHOST, port);
    let reserved = Arc::new(bound);
    let bound = reserved.clone();
    let desktop = Arc::new(MobileAccess::simulated(15));
    let close = CloseAccess(desktop.clone());
    assert!(desktop.check(Some(15)));
    let worker = thread::spawn(move || {
        let _guard = close;
        drop(bound);
        drop(runtime);
        panic!("listener failure");
    });
    assert!(worker.join().is_err());
    assert!(!desktop.check(Some(15)));
    assert!(TcpListener::bind(address).is_err());
    drop(reserved);
    assert!(TcpListener::bind(address).is_ok());
}
