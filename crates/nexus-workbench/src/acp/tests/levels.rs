use super::*;

fn reply(driver: &mut Driver, request: &Value, result: Value) -> Vec<Out> {
    driver.read(&json!({"jsonrpc": "2.0", "id": request["id"], "result": result}).to_string())
}

fn select_model(driver: &mut Driver) -> Value {
    sent(&driver.say(Say::Model {
        request: "change-model".into(),
        model: Some("model-b".into()),
    }))
    .remove(0)
}

fn select_default(driver: &mut Driver) -> Vec<Out> {
    driver.say(Say::Effort {
        request: "default-level".into(),
        effort: None,
    })
}

fn model_b() -> Value {
    json!({"configOptions": [
        {"id": "model", "type": "select", "currentValue": "model-b"},
        {
            "id": "thought_level", "category": "thought_level", "type": "select",
            "currentValue": "medium",
            "options": [{"value": "low"}, {"value": "medium"}]
        }
    ]})
}

#[test]
fn default_waiting_for_a_model_change_uses_the_new_models_level() {
    let mut driver = antigravity(&start());
    opened(&mut driver);
    let model = select_model(&mut driver);
    assert!(select_default(&mut driver).is_empty());

    let out = reply(&mut driver, &model, model_b());
    let requests = sent(&out);
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["params"]["configId"], "thought_level");
    assert_eq!(requests[0]["params"]["value"], "medium");
    assert!(matches!(
        &driver.say(Say::Effort { request: "high".into(), effort: Some(Effort::High) })[..],
        [Out::Ack { request_id, error: Some(_) }] if request_id == "high"
    ));
}

#[test]
fn model_config_notification_supplies_levels_when_the_reply_has_none() {
    for before_reply in [true, false] {
        let mut driver = antigravity(&start());
        opened(&mut driver);
        let model = select_model(&mut driver);
        let update = json!({
            "jsonrpc": "2.0",
            "method": "session/update",
            "params": {"sessionId": SESSION, "update": {
                "sessionUpdate": "config_option_update", "configOptions": model_b()["configOptions"]
            }}
        });
        if before_reply {
            driver.read(&update.to_string());
        }
        reply(&mut driver, &model, json!({}));
        if !before_reply {
            driver.read(&update.to_string());
        }
        let requests = sent(&select_default(&mut driver));
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0]["params"]["value"], "medium");
    }
}

#[test]
fn default_on_load_clears_a_restored_override_before_the_first_prompt() {
    for (current, default, values) in [
        ("low", Some("medium"), vec!["low", "medium", "high"]),
        ("low", None, vec!["default", "low", "high"]),
        ("medium", Some("medium"), vec!["low", "medium", "high"]),
    ] {
        let mut driver = Driver::new(
            &Start {
                resume: true,
                ..start()
            },
            crate::harness::opencode::ACP_PROFILE,
        );
        assert!(driver.prompt("hello".into(), vec![]).is_empty());
        let init = sent(&driver.open()).remove(0);
        let load = sent(&reply(&mut driver, &init, json!({"protocolVersion": 1}))).remove(0);
        assert_eq!(load["method"], "session/load");
        let mut level = json!({
            "id": "effort", "category": "thought_level", "type": "select",
            "currentValue": current,
            "options": values.iter().map(|value| json!({"value": value})).collect::<Vec<_>>()
        });
        if let Some(default) = default {
            level["defaultValue"] = json!(default);
        }
        let out = reply(&mut driver, &load, json!({"configOptions": [level]}));
        let [request]: [Value; 1] = sent(&out).try_into().expect("one request after load");
        let target = default.unwrap_or("default");
        if current == target {
            assert_eq!(request["method"], "session/prompt");
        } else {
            assert_eq!(request["method"], "session/set_config_option");
            assert_eq!(request["params"]["configId"], "effort");
            assert_eq!(request["params"]["value"], target);
            assert_eq!(methods(&reply(&mut driver, &request, json!({}))), ["session/prompt"]);
        }
    }
}

#[test]
fn a_model_refusal_rejects_all_held_levels_without_sending_them() {
    let mut driver = antigravity(&start());
    opened(&mut driver);
    let model = select_model(&mut driver);
    assert!(
        driver
            .say(Say::Effort {
                request: "xhigh".into(),
                effort: Some(Effort::Xhigh),
            })
            .is_empty()
    );
    assert!(select_default(&mut driver).is_empty());
    let out = driver.read(
        &json!({
            "jsonrpc": "2.0", "id": model["id"],
            "error": {"code": -32602, "message": "No such model"}
        })
        .to_string(),
    );

    assert!(sent(&out).is_empty());
    for expected in ["xhigh", "default-level"] {
        assert!(out.iter().any(|out| matches!(out,
            Out::Ack { request_id, error: Some(error) }
                if request_id == expected && error.contains("model change was refused")
        )));
    }
}

#[test]
fn default_on_a_model_without_thinking_levels_requires_no_rpc() {
    let mut driver = antigravity(&start());
    opened(&mut driver);
    let model = select_model(&mut driver);
    assert!(select_default(&mut driver).is_empty());
    let out = reply(
        &mut driver,
        &model,
        json!({"configOptions": [
            {"id": "model", "currentValue": "model-b"}
        ]}),
    );
    assert!(sent(&out).is_empty());
    assert!(out.contains(&Out::Ack {
        request_id: "default-level".into(),
        error: None,
    }));
}
