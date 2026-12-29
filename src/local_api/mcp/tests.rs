use super::*;

fn request(id: Value, method: &str, params: Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"method":method,"params":params})
}
fn init() -> Value {
    request(
        json!(1),
        "initialize",
        json!({"protocolVersion":"2025-11-25","clientInfo":{"name":"test","version":"1"},"capabilities":{}}),
    )
}
fn ready() -> Session {
    let mut s = Session::default();
    let reply = s.handle(init(), |_| panic!()).unwrap();
    assert_eq!(reply["result"]["protocolVersion"], "2025-11-25");
    assert_eq!(reply["result"]["capabilities"], json!({"tools":{}}));
    assert!(
        s.handle(
            json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            |_| panic!()
        )
        .is_none()
    );
    s
}
fn tool(id: usize, name: &str, args: Value) -> Value {
    request(
        json!(id),
        "tools/call",
        json!({"name":name,"arguments":args}),
    )
}

#[test]
fn lifecycle_requires_full_handshake_and_unique_ids() {
    let mut s = Session::default();
    let mut handle = |m| s.handle(m, |_| panic!());
    assert!(handle(json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    assert!(
        handle(tool(7, "prisme_pause", json!({})))
            .unwrap()
            .get("error")
            .is_some()
    );
    let mut bad = init();
    bad["id"] = json!(2);
    bad["params"]["clientInfo"] = json!(false);
    assert_eq!(handle(bad).unwrap()["error"]["code"], -32602);
    let mut first = init();
    first["params"]["protocolVersion"] = json!("2099-01-01");
    assert_eq!(
        handle(first).unwrap()["result"]["protocolVersion"],
        "2025-11-25"
    );
    assert!(
        handle(tool(8, "prisme_pause", json!({})))
            .unwrap()
            .get("error")
            .is_some()
    );
    assert_eq!(
        handle(request(json!("p"), "ping", json!({}))).unwrap()["result"],
        json!({})
    );
    assert!(handle(json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
    assert!(handle(init()).unwrap().get("error").is_some());
    assert!(
        handle(tool(8, "prisme_pause", json!({})))
            .unwrap()
            .get("error")
            .is_some()
    );
    let list = handle(request(json!("catalogue"), "tools/list", json!({}))).unwrap();
    assert_eq!(list["id"], "catalogue");
    let tools = list["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 6);
    assert!(
        tools
            .iter()
            .all(|t| t["inputSchema"]["additionalProperties"] == false)
    );
}

#[test]
fn no_mutation_for_notifications_invalid_params_or_unsupported_tools() {
    let mut s = ready();
    for mut m in [
        tool(2, "prisme_pause", json!({})),
        tool(3, "prisme_brightness", json!({"brightness":100})),
    ] {
        m.as_object_mut().unwrap().remove("id");
        assert!(s.handle(m, |_| panic!()).is_none());
    }
    for id in [
        json!(null),
        json!(1.5),
        json!([1]),
        json!(false),
        json!("x".repeat(129)),
    ] {
        let mut m = tool(4, "prisme_pause", json!({}));
        m["id"] = id;
        assert_eq!(s.handle(m, |_| panic!()).unwrap()["error"]["code"], -32600);
    }
    for (i, (name, args)) in [
        ("prisme_brightness", json!({"brightness":101})),
        ("prisme_brightness", json!({"brightness":"11"})),
        ("prisme_scene", json!({"index":0})),
        ("prisme_scene", json!({"index":12,"brightness":1})),
        ("prisme_scene", json!({"index":1,"brightness":null})),
        ("prisme_color", json!({"hex":"#ffffaa"})),
        ("prisme_effects", json!({"limit":41})),
        ("prisme_status", json!({"secret":"hidden"})),
        ("prisme_pause", json!({"resume":true})),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = s.handle(tool(10 + i, name, args), |_| panic!()).unwrap();
        assert_eq!(reply["result"]["isError"], true, "{reply}");
        assert!(!reply.to_string().contains("hidden"));
    }
    assert_eq!(
        s.handle(tool(60, "prisme_resume", json!({})), |_| panic!())
            .unwrap()["error"]["code"],
        -32602
    );
    assert_eq!(
        s.handle(
            request(json!(62), "resources/read", json!({})),
            |_| panic!()
        )
        .unwrap()["error"]["code"],
        -32601
    );
}

#[test]
fn output_is_stable_for_null_private_scenes_and_complete_catalogue() {
    let mut s = ready();
    let result = s
        .handle(tool(2, "prisme_status", json!({})), |_| {
            Ok(json!({"ok":true,"scene":null,"brightness":100,"paused":true,"profile":"private"}))
        })
        .unwrap();
    assert_eq!(
        result["result"]["structuredContent"],
        json!({"scene":null,"brightness":100,"paused":true})
    );
    assert!(!result.to_string().contains("private"));
    let mut offset = 0;
    let mut listed = Vec::new();
    loop {
        let reply = s
            .handle(
                tool(offset + 3, "prisme_effects", json!({"offset":offset})),
                |args| {
                    let wire = Request {
                        sent_ms: 100,
                        args: args.to_owned(),
                    };
                    Ok(respond(
                        &serde_json::to_vec(&wire).unwrap(),
                        || 101,
                        |_| panic!(),
                    ))
                },
            )
            .unwrap();
        let returned = &reply["result"]["structuredContent"];
        listed.extend_from_slice(returned["effects"].as_array().unwrap());
        let Some(next) = returned["next"].as_u64() else {
            break;
        };
        assert!(next as usize > offset);
        offset = next as usize;
    }
    assert_eq!(Value::Array(listed), catalogue()["effects"]);
}

#[test]
fn calls_use_one_authorized_request_and_rebuild_output_from_known_fields() {
    let mut s = ready();
    for (i, (name, args, wire)) in [
        (
            "prisme_brightness",
            json!({"brightness":0}),
            vec!["brightness", "0"],
        ),
        (
            "prisme_scene",
            json!({"index":1,"brightness":51}),
            vec!["scene", "1", "51"],
        ),
        (
            "prisme_color",
            json!({"hex":"bbaa00"}),
            vec!["color", "bbaa00"],
        ),
        ("prisme_status", json!({}), vec!["status-lite"]),
        ("prisme_pause", json!({}), vec!["pause"]),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = s
            .handle(tool(i + 2, name, args), |a| {
                assert_eq!(a, wire);
                let scene = if name == "prisme_status" {
                    json!(1)
                } else {
                    json!({"index":1,"name":"secret"})
                };
                Ok(json!({"ok":true,"scene":scene,"brightness":2,"paused":false,"path":"secret"}))
            })
            .unwrap();
        let status = json!({"scene":1,"brightness":2,"paused":false});
        assert_eq!(reply["result"]["structuredContent"], status);
        assert_eq!(reply["result"]["content"][0]["text"], status.to_string());
        assert!(!reply.to_string().contains("secret"));
    }
    let page = s
        .handle(
            tool(20, "prisme_effects", json!({"offset":0,"limit":1})),
            |a| {
                assert_eq!(a, ["effects", "0", "1"]);
                Ok(json!({"ok":true,"effects":[{"index":1,"name":"secret"}]}))
            },
        )
        .unwrap();
    assert_eq!(
        page["result"]["structuredContent"]["effects"][0]["name"],
        "Northern lights"
    );
    assert!(!page.to_string().contains("secret"));
    for (i, result) in [
        Err("secret".into()),
        Ok(json!({"ok":true,"scene":12,"brightness":2,"paused":false})),
        Ok(json!({"error":"secret"})),
    ]
    .into_iter()
    .enumerate()
    {
        let reply = s
            .handle(tool(30 + i, "prisme_status", json!({})), |_| result)
            .unwrap();
        assert_eq!(reply["result"]["isError"], true);
        assert!(!reply.to_string().contains("secret"));
    }
}
