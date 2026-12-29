//! Private stdio fixture. Only the ignored TLS smoke driver starts it.
use super::*;
use std::io::{self, BufRead, Read, Write};

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
enum Operation {
    Issue,
    Approve {
        code: String,
    },
    Revoke,
    Request {
        method: String,
        path: String,
        headers: Vec<(String, String)>,
        body: String,
    },
}

#[ignore = "stdio fixture for the opt-in Node TLS smoke, not a normal test"]
#[test]
fn rust_tls_worker() {
    let origin = std::env::var("PRISME_MOBILE_RUST_ORIGIN").expect("fixture origin required");
    assert!(origin.starts_with("https://prisme.wire-test.ts.net:"));
    let mut state =
        Pairing::<true>::enable_token(&origin, &["https://prisme.wire-test.ts.net:10000"])
            .expect("invalid fixture origin");
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    for _ in 0..128 {
        let mut frame = Vec::new();
        if (&mut input)
            .take(32768)
            .read_until(b'\n', &mut frame)
            .is_err()
            || frame.last() != Some(&b'\n')
        {
            break;
        }
        let Ok(command) = serde_json::from_slice::<Operation>(&frame) else {
            break;
        };
        let now = Instant::now();
        let result = match command {
            Operation::Issue => json!(state.issue(now)),
            Operation::Approve { code } => json!(state.approve(now, &code)),
            Operation::Revoke => {
                state.revoke();
                Value::Null
            }
            Operation::Request {
                method,
                path,
                headers,
                body,
            } => {
                let pairs = headers
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.as_str()))
                    .collect::<Vec<_>>();
                // The separate HTTP fixture checks the real socket peer first.
                let reply = state.handle(
                    now,
                    Request {
                        peer: Ipv4Addr::LOCALHOST.into(),
                        method: &method,
                        path: &path,
                        headers: &pairs,
                        body: body.as_bytes(),
                    },
                );
                let headers = reply
                    .headers()
                    .map(|(k, v)| (k.to_ascii_lowercase(), Value::from(v)))
                    .collect::<serde_json::Map<_, _>>();
                json!({"status":reply.status,"headers":headers,"body":reply.body})
            }
        };
        // Protocol over private pipes only. No diagnostics contain payloads.
        if writeln!(output, "PRISME_WIRE {result}").is_err() || output.flush().is_err() {
            break;
        }
    }
}
