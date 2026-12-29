//! MCP 2025-11-25. This adapter never opens an API server.
use super::*;
use std::collections::HashSet;
mod stream;
mod strict;
mod tools;
pub(crate) use stream::mcp_stdio;

const VERSION: &str = "2025-11-25";
const REQUESTS: usize = 8192;

#[derive(Default, PartialEq)]
enum Phase {
    #[default]
    New,
    Negotiating,
    Ready,
}
#[derive(Default)]
struct Session {
    phase: Phase,
    used: HashSet<Value>,
}

fn fields(obj: &Value, allowed: &[&str]) -> bool {
    obj.as_object()
        .is_some_and(|m| m.keys().all(|k| allowed.contains(&k.as_str())))
}
fn valid_id(id: &Value) -> bool {
    id.is_i64() || id.is_u64() || id.as_str().is_some_and(|s| s.len() <= 128)
}

fn error(id: Option<&Value>, code: i32, message: &str) -> Value {
    let mut reply = json!({"jsonrpc":"2.0","error":{"code":code,"message":message}});
    if let Some(id) = id {
        reply["id"] = id.clone();
    }
    reply
}
fn ok(id: &Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":result})
}
fn valid_params(params: &Value) -> bool {
    params.is_object() && params.get("_meta").is_none_or(Value::is_object)
}
fn initialize(params: &Value) -> bool {
    let text = |v: &Value| v.as_str().is_some_and(|s| !s.is_empty());
    text(&params["protocolVersion"])
        && params["capabilities"].is_object()
        && text(&params["clientInfo"]["name"])
        && text(&params["clientInfo"]["version"])
}
impl Session {
    fn handle(
        &mut self,
        m: Value,
        call: impl FnOnce(&[String]) -> Result<Value, String>,
    ) -> Option<Value> {
        let id = m.get("id").filter(|id| valid_id(id));
        if m["jsonrpc"] != "2.0"
            || !m["method"].is_string()
            || !fields(&m, &["jsonrpc", "id", "method", "params"])
            || m.get("id").is_some() && id.is_none()
        {
            return Some(error(id, -32600, "Invalid request."));
        }
        let method = m["method"].as_str()?;
        let empty = json!({});
        let params = m.get("params").unwrap_or(&empty);
        let Some(id) = id else {
            if method == "notifications/initialized"
                && self.phase == Phase::Negotiating
                && valid_params(params)
                && fields(params, &["_meta"])
            {
                self.phase = Phase::Ready;
            }
            return None;
        };
        if self.used.len() >= REQUESTS {
            return Some(error(Some(id), -32000, "Session limit reached. Reconnect."));
        }
        if !self.used.insert(id.clone()) {
            return Some(error(Some(id), -32600, "Duplicate request ID."));
        }
        let fail = |code, msg| error(Some(id), code, msg);
        let invalid = || fail(-32602, "Invalid parameters.");
        if !valid_params(params) {
            return Some(invalid());
        }
        Some(match method {
            "initialize" => {
                if self.phase != Phase::New {
                    return Some(fail(-32600, "Already initialized."));
                }
                if !initialize(params) {
                    return Some(invalid());
                }
                self.phase = Phase::Negotiating;
                ok(
                    id,
                    json!({
                        "protocolVersion":VERSION,
                        "capabilities":{"tools":{}},
                        "serverInfo":{"name":"prisme","version":env!("CARGO_PKG_VERSION")}
                    }),
                )
            }
            "ping" if self.phase != Phase::New => ok(id, json!({})),
            _ if self.phase != Phase::Ready => fail(-32002, "Initialization required."),
            "tools/list" if fields(params, &["_meta"]) => ok(id, tools::list()),
            "tools/list" => invalid(),
            "tools/call" => {
                if !fields(params, &["name", "arguments", "_meta"]) || !params["name"].is_string() {
                    return Some(invalid());
                }
                let args = params.get("arguments").unwrap_or(&empty);
                if !args.is_object() {
                    return Some(invalid());
                }
                match tools::run(params["name"].as_str()?, args, call) {
                    Some(result) => ok(id, result),
                    None => fail(-32602, "Unknown tool."),
                }
            }
            _ => fail(-32601, "Method not found."),
        })
    }
}

#[cfg(test)]
mod tests;
