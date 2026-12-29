#![windows_subsystem = "windows"]
// Separate, locally armed mock only. No Prisme device, process or pipe API.
#[allow(dead_code, unexpected_cfgs)]
#[path = "../../../src/mobile_origin.rs"]
mod mobile_origin;
#[path = "../../../src/mobile_pairing.rs"]
mod mobile_pairing;

use http_body_util::{BodyExt, Full, Limited};
use hyper::{
    Method, Request, Response,
    body::{Bytes, Incoming},
    header::HeaderMap,
    server::conn::http1,
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use mobile_pairing::{Pairing, equal_hash, opaque_credential, verifier};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    convert::Infallible,
    io::{self, BufRead, Read, Write},
    net::Ipv4Addr,
    os::windows::io::AsRawHandle,
    process::ExitCode,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tokio::{net::TcpListener, sync::oneshot, time};
use windows_sys::Win32::Storage::FileSystem::{FILE_TYPE_PIPE, GetFileType};

type ResponseBody = Response<Full<Bytes>>;
struct Lab {
    origin: String,
    hop: [u8; 32],
    pairing: Mutex<Pairing<true>>,
}

fn header<'a>(all: &'a HeaderMap, name: &str) -> Option<&'a str> {
    let mut values = all.get_all(name).iter();
    let first = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(first)
}

fn answer(status: u16, mime: &'static str, bytes: Bytes, token: Option<&str>) -> ResponseBody {
    let builder = Response::builder()
        .status(status)
        .header("Content-Type", mime)
        .header("Cache-Control", "no-store")
        .header(
            "Content-Security-Policy",
            "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'",
        )
        .header("Cross-Origin-Resource-Policy", "same-origin")
        .header("X-Content-Type-Options", "nosniff")
        .header("Referrer-Policy", "no-referrer");
    let builder = match token {
        Some(value) => builder.header("Prisme-Token", value),
        None => builder,
    };
    builder.body(Full::new(bytes)).expect("fixed lab response")
}

fn json_answer(status: u16, result: Value, token: Option<&str>) -> ResponseBody {
    answer(
        status,
        "application/json",
        Bytes::from(result.to_string()),
        token,
    )
}

fn refused(status: u16) -> ResponseBody {
    json_answer(status, json!({"version":1,"state":"unavailable"}), None)
}

async fn handle(lab: Arc<Lab>, request: Request<Incoming>) -> ResponseBody {
    if request.uri().scheme().is_some() || request.uri().authority().is_some() {
        return refused(400);
    }
    let h = request.headers();
    let proof = header(h, "prisme-lab-hop").and_then(|value| verifier(value, None));
    if header(h, "host") != lab.origin.strip_prefix("https://")
        || !proof.is_some_and(|hash| equal_hash(&hash, &lab.hop))
    {
        return refused(403);
    }
    if request.method() == Method::GET
        && request
            .uri()
            .path_and_query()
            .is_some_and(|path| path.as_str() == "/")
    {
        // The landing page does not access Cookie or require an Origin.
        return answer(200,"text/html; charset=utf-8",Bytes::from_static(
            b"<!doctype html><meta charset=utf-8><title>Prisme Mobile Lab</title><h1>Prisme Mobile Lab</h1><p>Read-only sample data. Not connected to the desktop.</p>"),None);
    }
    if request.method() != Method::POST {
        return refused(405);
    }
    if header(h, "origin") != Some(lab.origin.as_str()) || h.contains_key("cookie") {
        return refused(403);
    }
    if header(h, "content-type") != Some("application/json") || h.contains_key("transfer-encoding")
    {
        return refused(400);
    }
    if !request.uri().path_and_query().is_some_and(|path| {
        matches!(
            path.as_str(),
            "/api/mobile/token-lab/v1/claim"
                | "/api/mobile/token-lab/v1/confirm"
                | "/api/mobile/token-lab/v1/status"
        )
    }) {
        return refused(404);
    }
    let Some(size) = header(h, "content-length").and_then(|value| value.parse::<usize>().ok())
    else {
        return refused(411);
    };
    if size > 96 {
        return refused(413);
    }
    let (parts, body) = request.into_parts();
    let Ok(body) = Limited::new(body, 96).collect().await else {
        return refused(400);
    };
    let body = body.to_bytes();
    if body.len() != size {
        return refused(400);
    }
    let pairs = parts
        .headers
        .iter()
        .filter(|(name, _)| {
            matches!(
                name.as_str(),
                "host" | "origin" | "authorization" | "content-type"
            )
        })
        .map(|(name, value)| value.to_str().ok().map(|value| (name.as_str(), value)))
        .collect::<Option<Vec<_>>>();
    let (Some(headers), Ok(mut pairing)) = (pairs, lab.pairing.lock()) else {
        return refused(400);
    };
    let result = pairing.handle(
        Instant::now(),
        mobile_pairing::Request {
            peer: Ipv4Addr::LOCALHOST.into(),
            method: "POST",
            path: parts.uri.path(),
            headers: &headers,
            body: &body,
        },
    );
    let credential = result
        .headers()
        .find(|(name, _)| *name == "Prisme-Token")
        .map(|(_, value)| value.to_owned());
    json_answer(result.status, result.body, credential.as_deref())
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Owner {
    Port,
    Issue,
    Approve { code: String },
    Revoke,
}

fn owner(lab: Arc<Lab>, port: u16, hop: String) {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    let mut hop = Some(hop);
    for _ in 0..64 {
        let mut frame = Vec::new();
        if (&mut input)
            .take(512)
            .read_until(b'\n', &mut frame)
            .is_err()
            || frame.last() != Some(&b'\n')
        {
            break;
        }
        let Ok(action) = serde_json::from_slice::<Owner>(&frame) else {
            break;
        };
        let Ok(mut state) = lab.pairing.lock() else {
            break;
        };
        let now = Instant::now();
        let result = match action {
            Owner::Port => hop
                .take()
                .map(|secret| json!({"port":port,"hop":secret}))
                .unwrap_or(Value::Null),
            Owner::Issue => json!(state.issue(now)),
            Owner::Approve { code } => json!(state.approve(now, &code)),
            Owner::Revoke => {
                state.revoke();
                Value::Null
            }
        };
        drop(state);
        if writeln!(output, "PRISME_WIRE {result}").is_err() || output.flush().is_err() {
            break;
        }
    }
}

async fn serve(listener: TcpListener, lab: Arc<Lab>) -> io::Result<()> {
    let mut remaining = 96;
    while remaining > 0 {
        let (socket, peer) = listener.accept().await?;
        if peer.ip() != std::net::IpAddr::V4(Ipv4Addr::LOCALHOST) {
            continue;
        }
        remaining -= 1;
        let lab = Arc::clone(&lab);
        let mut protocol = http1::Builder::new();
        protocol
            .keep_alive(false)
            .max_header_size(4096)
            .max_buf_size(8192)
            .max_headers(64)
            .timer(TokioTimer::new())
            .header_read_timeout(Duration::from_secs(1));
        let conn = protocol.serve_connection(
            TokioIo::new(socket),
            service_fn(move |req| {
                let lab = Arc::clone(&lab);
                async move { Ok::<_, Infallible>(handle(lab, req).await) }
            }),
        );
        let _ = time::timeout(Duration::from_secs(2), conn).await;
    }
    Ok(())
}

async fn run(lab: Arc<Lab>, hop: String) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?;
    let port = listener.local_addr()?.port();
    let (done, closed) = oneshot::channel();
    let owner_lab = Arc::clone(&lab);
    std::thread::spawn(move || {
        owner(owner_lab, port, hop);
        let _ = done.send(());
    });
    tokio::select! {
        result=serve(listener,lab)=>result,
        _=closed=>Ok(()),
        _=time::sleep(Duration::from_secs(300))=>Ok(()),
    }
}

fn main() -> ExitCode {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let [arm, origin] = args.as_slice() else {
        return ExitCode::from(2);
    };
    if arm != "--enable-mock"
        || !origin.starts_with("https://prisme.wire-test.ts.net:")
        || origin.ends_with(":10443")
    {
        return ExitCode::from(2);
    }
    // SAFETY: GetFileType only queries the valid handles held by the process.
    let private_pipes = unsafe {
        GetFileType(io::stdin().as_raw_handle()) == FILE_TYPE_PIPE
            && GetFileType(io::stdout().as_raw_handle()) == FILE_TYPE_PIPE
    };
    if !private_pipes {
        return ExitCode::from(2);
    }
    let Some(pairing) = Pairing::enable_token(origin, &["https://prisme.wire-test.ts.net:10000"])
    else {
        return ExitCode::from(2);
    };
    let Some(secret) = opaque_credential() else {
        return ExitCode::FAILURE;
    };
    let Some(hop) = verifier(&secret, None) else {
        return ExitCode::FAILURE;
    };
    let Ok(runtime) = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    else {
        return ExitCode::FAILURE;
    };
    let lab = Arc::new(Lab {
        origin: origin.clone(),
        hop,
        pairing: Mutex::new(pairing),
    });
    if runtime.block_on(run(lab, secret)).is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
