//! Tool arguments are translated to one bounded request. Never echo pipe payloads.
use super::*;

fn descriptor(
    name: &str,
    description: &str,
    properties: Value,
    required: &[&str],
    read_only: bool,
) -> Value {
    json!({
        "name":name,"description":description,
        "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
        "annotations":{"readOnlyHint":read_only,"openWorldHint":false}
    })
}

pub(super) fn list() -> Value {
    let level = json!({"type":"integer","minimum":0,"maximum":100});
    let ids = scenes().map(|(id, _)| id).collect::<Vec<_>>();
    json!({"tools":[
        descriptor("prisme_status","Read the public effect ID, brightness and pause state.",json!({}),&[],true),
        descriptor("prisme_effects","List built-in generated effects. Pass next as the following offset.",json!({
            "offset":{"type":"integer","minimum":0,"maximum":ids.len()-1,"default":0},
            "limit":{"type":"integer","minimum":1,"maximum":40,"default":20}
        }),&[],true),
        descriptor("prisme_scene","Select a generated effect by ID and optionally set brightness. Changes active lighting.",json!({
            "index":{"type":"integer","enum":ids},"brightness":level
        }),&["index"],false),
        descriptor("prisme_color","Switch to a solid RGB color and clear lighting layers. Changes active lighting.",json!({
            "hex":{"type":"string","pattern":"^[0-9A-Fa-f]{6}$"},"brightness":level
        }),&["hex"],false),
        descriptor("prisme_brightness","Set lighting brightness in percent. Changes active lighting.",json!({"brightness":level}),&["brightness"],false),
        descriptor("prisme_pause","Pause capture and outputs. Resume manually in Prisme.",json!({}),&[],false)
    ]})
}

fn args(name: &str, v: &Value) -> Option<Vec<String>> {
    let mut wire = match name {
        "prisme_status" if fields(v, &[]) => vec!["status-lite".into()],
        "prisme_pause" if fields(v, &[]) => vec!["pause".into()],
        "prisme_effects" if fields(v, &["offset", "limit"]) => vec![
            "effects".into(),
            v.get("offset").unwrap_or(&json!(0)).as_u64()?.to_string(),
            v.get("limit").unwrap_or(&json!(20)).as_u64()?.to_string(),
        ],
        "prisme_scene" if fields(v, &["index", "brightness"]) => {
            vec!["scene".into(), v["index"].as_u64()?.to_string()]
        }
        "prisme_color" if fields(v, &["hex", "brightness"]) => {
            vec!["color".into(), v["hex"].as_str()?.to_owned()]
        }
        "prisme_brightness" if fields(v, &["brightness"]) => vec!["brightness".into()],
        _ => return None,
    };
    if let Some(level) = v.get("brightness") {
        wire.push(level.as_u64()?.to_string());
    }
    parse(&wire).ok()?;
    Some(wire)
}

fn project(wire: &[String], value: &Value) -> Option<Value> {
    if value["ok"] != true {
        return None;
    }
    if let Some((offset, limit)) = page_args(wire) {
        // Only names compiled into this binary may reach the client.
        let known = page(offset, limit);
        let supplied = value["effects"].as_array()?;
        let list = known["effects"].as_array()?;
        if supplied.len() != list.len()
            || supplied
                .iter()
                .zip(list)
                .any(|(a, b)| a["index"] != b["index"])
        {
            return None;
        }
        return Some(known);
    }
    let scene = match value.get("scene")? {
        Value::Null => None,
        v => {
            let id = if wire[0] == "status-lite" {
                v
            } else {
                v.get("index")?
            }
            .as_u64()?;
            if !scenes().any(|(n, _)| n as u64 == id) {
                return None;
            }
            Some(id)
        }
    };
    let brightness = value["brightness"].as_u64().filter(|&v| v <= 100)?;
    let paused = value["paused"].as_bool()?;
    Some(json!({"scene":scene,"brightness":brightness,"paused":paused}))
}

fn failure(message: &str) -> Value {
    json!({"isError":true,"content":[{"type":"text","text":message}]})
}

pub(super) fn run(
    name: &str,
    v: &Value,
    call: impl FnOnce(&[String]) -> Result<Value, String>,
) -> Option<Value> {
    let Some(wire) = args(name, v) else {
        let listing = list();
        return listing["tools"]
            .as_array()?
            .iter()
            .any(|t| t["name"] == name)
            .then(|| failure("Invalid tool arguments. Check the input schema."));
    };
    let Some(result) = call(&wire).ok().and_then(|reply| project(&wire, &reply)) else {
        return Some(failure(
            "Request failed. Check Prisme and its Local API setting before retrying.",
        ));
    };
    Some(
        json!({"content":[{"type":"text","text":result.to_string()}],"structuredContent":result,"isError":false}),
    )
}
