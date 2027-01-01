//! Stateless Streamable HTTP. JSON-RPC results are single JSON responses.
//! No web cookies, session secrets or credential management tools on this endpoint.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};

const VERSIONS: [&str; 3] = ["2025-11-25", "2025-06-18", "2025-03-26"];
fn tools() -> Vec<Value> {
    let labels = Messages::from_env(
        "mcp",
        include_str!("../localization/zh-CN.json"),
        include_str!("../localization/en-US.json"),
    );
    let text = json!({"type":"string","minLength":1});
    let toggle = json!({"type":"boolean"});
    let member = json!({"type":"string","pattern":"^player/[0-9a-f]{64}$"});
    let mut list = Vec::new();
    for (name, properties, required) in [
        ("status", json!({}), vec![]),
        (
            "member",
            json!({"id":member,"action":{"enum":["permissions","ban","unban","kick"]},"permissions":{"type":"array","uniqueItems":true,"items":{"enum":["server:permission:build","server:permission:chat"]}}}),
            vec!["id", "action"],
        ),
        (
            "chat",
            json!({"text":{"type":"string","minLength":1,"maxLength":160}}),
            vec!["text"],
        ),
        ("command", json!({"text":text}), vec!["text"]),
        ("save", json!({}), vec![]),
        ("restart", json!({}), vec![]),
        ("export", json!({}), vec![]),
        ("profile", json!({"id":text}), vec!["id"]),
        (
            "resource",
            json!({"id":text,"enabled":toggle}),
            vec!["id", "enabled"],
        ),
    ] {
        list.push(json!({"name":name,"description":labels.text(name),
            "inputSchema":{"type":"object","properties":properties,"required":required,"additionalProperties":false},
            "annotations":{"readOnlyHint":name=="status","destructiveHint":matches!(name,"restart"|"member"|"profile"|"command"),"openWorldHint":false}}));
    }
    list
}
fn failure(id: &Value, code: i32, message: &str) -> Response {
    Json(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})).into_response()
}
pub(super) async fn serve(
    State(p): State<Shared>,
    headers: HeaderMap,
    Json(rpc): Json<Value>,
) -> Response {
    let Some(token) = header(&headers, h::AUTHORIZATION).strip_prefix("Bearer ") else {
        return unauthorized();
    };
    match p.auth.try_lock() {
        Ok(auth) if !auth.agent(token) => return unauthorized(),
        Err(_) => return error("busy"),
        _ => {}
    }
    if let Some(version) = headers.get("mcp-protocol-version")
        && !version.to_str().is_ok_and(|s| VERSIONS.contains(&s))
    {
        return error("invalid");
    }
    let id = &rpc["id"];
    if rpc["jsonrpc"] != "2.0"
        || !rpc["method"].is_string()
        || (rpc.get("id").is_some() && !id.is_string() && !id.is_i64() && !id.is_u64())
    {
        return failure(&Value::Null, -32600, "invalid_request");
    }
    if rpc.get("id").is_none() {
        return Status::ACCEPTED.into_response();
    }
    let params = &rpc["params"];
    let result = match rpc["method"].as_str().unwrap() {
        "initialize" => {
            let Some(v) = params["protocolVersion"].as_str() else {
                return failure(id, -32602, "invalid_params");
            };
            let version = if VERSIONS.contains(&v) {
                v
            } else {
                VERSIONS[0]
            };
            json!({"protocolVersion":version,"capabilities":{"tools":{"listChanged":false}},
             "serverInfo":{"name":"craftverse-server","version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":tools()}),
        "tools/call" => {
            let Some(name) = params["name"].as_str() else {
                return failure(id, -32602, "invalid_params");
            };
            let Some(tool) = tools().into_iter().find(|tool| tool["name"] == name) else {
                return failure(id, -32602, "unknown_tool");
            };
            let empty = json!({});
            let args = params.get("arguments").unwrap_or(&empty);
            if !args.as_object().is_some_and(|obj| {
                obj.keys()
                    .all(|k| tool["inputSchema"]["properties"].get(k).is_some())
            }) {
                return failure(id, -32602, "invalid_params");
            }
            match p.execute("mcp", name, args) {
                Ok(Output::Data(data)) => {
                    json!({"content":[{"type":"text","text":data.to_string()}],"isError":false})
                }
                Ok(Output::File(bytes)) => {
                    json!({"content":[{"type":"resource","resource":{"uri":"craftverse://world/share.cvworld","mimeType":"application/octet-stream","blob":STANDARD.encode(bytes)}}],"isError":false})
                }
                Err(reason) => json!({"content":[{"type":"text","text":reason}],"isError":true}),
            }
        }
        _ => return failure(id, -32601, "method_not_found"),
    };
    Json(json!({"jsonrpc":"2.0","id":id,"result":result})).into_response()
}
fn unauthorized() -> Response {
    (Status::UNAUTHORIZED, [(h::WWW_AUTHENTICATE, "Bearer")]).into_response()
}
