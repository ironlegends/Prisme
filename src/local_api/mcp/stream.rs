//! Entrée et sortie standard du pont MCP, un message JSON par ligne.
use super::*;
use std::{
    io::{self, BufRead, Write},
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc::{SyncSender, sync_channel},
    },
};

const LINE: usize = 65536;

// Keep at most LINE bytes, even if the client never sends a delimiter.
fn read_line(reader: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut bytes = Vec::new();
    let mut oversized = false;
    loop {
        let chunk = reader.fill_buf()?;
        if chunk.is_empty() {
            // An unterminated final message is never a command.
            return Ok((oversized || !bytes.is_empty()).then(Vec::new));
        }
        let end = chunk.iter().position(|c| *c == b'\n');
        let count = end.unwrap_or(chunk.len());
        oversized |= bytes.len() + count > LINE;
        if !oversized {
            bytes.extend_from_slice(&chunk[..count]);
        }
        reader.consume(count + usize::from(end.is_some()));
        if end.is_some() {
            if bytes.last() == Some(&b'\r') {
                bytes.pop();
            }
            if oversized || bytes.contains(&b'\r') {
                bytes.clear();
            }
            return Ok(Some(bytes));
        }
    }
}

#[derive(Default)]
struct Pending(Vec<(Value, Weak<AtomicBool>)>);
impl Pending {
    fn track(&mut self, msg: &Value, stop: &Arc<AtomicBool>) {
        self.0.retain(|(_, v)| v.strong_count() > 0);
        if msg["jsonrpc"] != "2.0" {
            return;
        }
        if msg["method"] == "tools/call" && valid_id(&msg["id"]) {
            self.0.push((msg["id"].clone(), Arc::downgrade(stop)));
        } else if msg["method"] == "notifications/cancelled"
            && fields(msg, &["jsonrpc", "method", "params"])
        {
            let params = &msg["params"];
            if valid_params(params)
                && fields(params, &["requestId", "reason", "_meta"])
                && params.get("reason").is_none_or(Value::is_string)
            {
                for (id, v) in &self.0 {
                    if id == &params["requestId"]
                        && let Some(flag) = v.upgrade()
                    {
                        flag.store(true, Ordering::Release);
                    }
                }
            }
        }
    }
}
impl Drop for Pending {
    fn drop(&mut self) {
        for (_, v) in &self.0 {
            if let Some(flag) = v.upgrade() {
                flag.store(true, Ordering::Release);
            }
        }
    }
}

struct Event {
    msg: Option<Value>,
    stop: Arc<AtomicBool>,
    received: Instant,
}

fn read_input(mut reader: impl BufRead, tx: SyncSender<Event>) -> io::Result<()> {
    let mut pending = Pending::default();
    while let Some(bytes) = read_line(&mut reader)? {
        let event = Event {
            msg: strict::decode(&bytes),
            stop: Arc::new(AtomicBool::new(false)),
            received: Instant::now(),
        };
        if let Some(msg) = &event.msg {
            pending.track(msg, &event.stop);
        }
        if tx.send(event).is_err() {
            break;
        }
    }
    Ok(())
}

// Only the reader runs concurrently. Commands and stdout remain strictly ordered.
fn serve(
    reader: impl BufRead + Send + 'static,
    mut writer: impl Write,
    mut call: impl FnMut(&[String], &AtomicBool) -> Result<Value, String>,
) -> io::Result<()> {
    let (tx, rx) = sync_channel(16);
    let input = std::thread::Builder::new()
        .name("mcp-stdin".into())
        .spawn(move || read_input(reader, tx))?;
    let mut session = Session::default();
    for Event {
        msg,
        stop,
        received,
    } in rx
    {
        let reply = match msg {
            Some(value) => session.handle(value, |args| {
                if stop.load(Ordering::Acquire)
                    || received.elapsed() > Duration::from_millis(MAX_AGE_MS)
                {
                    return Err(UNAVAILABLE.into());
                }
                call(args, &stop)
            }),
            None => Some(error(None, -32700, "Parse error.")),
        };
        if let Some(reply) = reply
            && !stop.load(Ordering::Acquire)
        {
            serde_json::to_writer(&mut writer, &reply)?;
            writer.write_all(b"\n")?;
            writer.flush()?;
        }
    }
    input
        .join()
        .map_err(|_| io::Error::other("Input interrupted."))?
}

pub(crate) fn mcp_stdio() -> std::process::ExitCode {
    let reader = io::BufReader::new(io::stdin());
    let result = serve(reader, io::stdout().lock(), |args, stop| {
        exchange(args, &|| stop.load(Ordering::Acquire))
    });
    if result.is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn ready() -> Vec<u8> {
        let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"unit","version":"1"}}});
        let notification = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        format!("{init}\r\n{notification}\n").into_bytes()
    }
    fn ping() -> &'static [u8] {
        b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"ping\"}\n"
    }
    fn parse(bytes: &[u8]) -> Vec<Value> {
        assert!(bytes.ends_with(b"\n"));
        std::str::from_utf8(bytes)
            .unwrap()
            .lines()
            .map(|line| serde_json::from_str(line).unwrap())
            .collect()
    }

    #[test]
    fn strict_lines_drain_overflow_and_reject_duplicate_keys_utf8_and_unterminated_commands() {
        let mut input = ready();
        input.extend(vec![b'a'; LINE + 1000]);
        input.extend(b"\n\xff\n{}{}\n");
        input.extend(br#"{"jsonrpc":"2.0","method":"tools/call","id":2,"params":{"name":"prisme_brightness","arguments":{"brightness":0,"brigh\u0074ness":80}}}"#);
        input.extend(b"\n");
        input.extend(ping());
        input.extend(
            br#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"prisme_pause"}}"#,
        );
        let mut output = vec![];
        serve(Cursor::new(input), &mut output, |_, _| panic!()).unwrap();
        let replies = parse(&output);
        assert_eq!(replies.len(), 7, "{replies:?}");
        for i in [1, 2, 3, 4, 6] {
            assert_eq!(replies[i]["error"]["code"], -32700);
        }
        assert_eq!(replies[5]["result"], json!({}));
    }

    #[test]
    fn matching_cancellation_suppresses_reply_and_preserves_next_request() {
        let mut input = ready();
        input.extend(
            br#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"prisme_pause"}}
{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2}}
"#,
        );
        input.extend(ping());
        let mut output = vec![];
        serve(Cursor::new(input), &mut output, |_, stop| {
            let until = Instant::now() + Duration::from_secs(1);
            while !stop.load(Ordering::Acquire) && Instant::now() < until {
                std::thread::yield_now();
            }
            assert!(stop.load(Ordering::Acquire));
            Err("cancelled".into())
        })
        .unwrap();
        let replies = parse(&output);
        assert_eq!(replies.len(), 2);
        assert_eq!(replies[1]["id"], 3);
    }

    #[test]
    fn only_matching_in_flight_calls_can_be_cancelled_and_eof_stops_the_rest() {
        let mut pending = Pending::default();
        let flags = [
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        ];
        let cancel = |id: Value| json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":id}});
        pending.track(&cancel(json!(3)), &flags[1]);
        for (id, flag) in [json!(3), json!("3")].iter().zip(&flags) {
            pending.track(
                &json!({"jsonrpc":"2.0","method":"tools/call","id":id}),
                flag,
            );
        }
        let mut wrong = cancel(json!(3));
        wrong["id"] = json!(4);
        pending.track(&wrong, &flags[1]);
        assert!(flags.iter().all(|f| !f.load(Ordering::Acquire)));
        pending.track(&cancel(json!(3)), &flags[1]);
        assert!(flags[0].load(Ordering::Acquire));
        assert!(!flags[1].load(Ordering::Acquire));
        drop(pending);
        assert!(flags[1].load(Ordering::Acquire));
    }

    #[test]
    fn broken_output_stops_before_later_calls() {
        let mut input = ready();
        input.extend(ping());
        let mut empty = [0u8; 0];
        assert!(serve(Cursor::new(input), &mut empty[..], |_, _| panic!()).is_err());
    }
}
