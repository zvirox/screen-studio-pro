//! RFC 6455 companion transport (API §8). Loopback TCP, JSON text frames,
//! and the same tool dispatcher as the UDS bridge.
//!
//! Audit S1 hardening: browsers are rejected at handshake (any `Origin`
//! header, or a `Host` that is not this loopback port), at most
//! `MAX_CLIENTS` connections are served, the handshake times out after 5 s,
//! per-client outbound queues are bounded, and every client must present
//! the per-run token as its first frame before any tool runs.
//!
//! No media bytes, no HTTP routes, no subscriptions other than the §3 topics.

use std::collections::HashSet;
use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::accept_hdr_async_with_config;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::{Message, protocol::WebSocketConfig};

use super::ClientRegistry;
use crate::util::error::CoreError;

/// Async seam for the §7 dispatcher. Production calls `invoke_tool` with the
/// real `AppHandle`; tests use a stub so the framing can be proven without a
/// desktop runtime.
#[async_trait::async_trait]
pub(crate) trait ToolInvoker: Clone + Send + Sync + 'static {
    async fn invoke(&self, name: &str, params: &Value) -> Result<Value, CoreError>;
}

#[derive(Clone)]
pub(crate) struct AppInvoker(tauri::AppHandle);

impl AppInvoker {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self(app)
    }
}

#[async_trait::async_trait]
impl ToolInvoker for AppInvoker {
    async fn invoke(&self, name: &str, params: &Value) -> Result<Value, CoreError> {
        super::invoke_tool(name, params, &self.0).await
    }
}

/// API §8 transport limits: a control frame is tiny; anything larger is an
/// abuse attempt, not a macro.
const MAX_FRAME_BYTES: usize = 64 * 1024;
const MAX_BATCH_CALLS: usize = 32;
/// Audit S1: a slow-loris handshake must not hold a task open forever.
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(5);

fn forbidden() -> ErrorResponse {
    // http 1.x only exposes builder() on Response<()>; build through the
    // Builder directly (it is generic over the body type).
    tokio_tungstenite::tungstenite::http::Response::builder()
        .status(403)
        .body(Some("Forbidden".to_string()))
        .expect("static 403 response")
}

/// Audit S1 handshake gate: reject browsers outright (any `Origin`) and
/// DNS-rebinding/host confusion (only this loopback authority is valid).
/// Non-browser local clients send no `Origin` and the listener's own Host.
// The Err variant is tungstenite's mandated ErrorResponse type; boxing is
// not possible through the Callback trait, so the lint is allowed here.
#[allow(clippy::result_large_err)]
fn check_handshake(request: &Request, port: u16) -> Result<Response, ErrorResponse> {
    if request.headers().contains_key("origin") {
        return Err(forbidden());
    }
    let host = request
        .headers()
        .get("host")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    if host != format!("127.0.0.1:{port}") && host != format!("localhost:{port}") {
        return Err(forbidden());
    }
    Ok(Response::new(()))
}

/// Bind ONLY the loopback interface. Factored out for the test that proves
/// no companion listener can be reached from another host.
pub(crate) fn bind_loopback(port: u16) -> std::io::Result<std::net::TcpListener> {
    std::net::TcpListener::bind(("127.0.0.1", port))
}

pub(crate) async fn serve<D: ToolInvoker>(
    listener: TcpListener,
    invoker: D,
    clients: Arc<ClientRegistry>,
    auth_token: Arc<String>,
) {
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                if clients.count() >= super::MAX_CLIENTS {
                    tracing::warn!(%peer, "companion connection refused: client cap reached");
                    drop(stream);
                    continue;
                }
                let invoker = invoker.clone();
                let clients = clients.clone();
                let auth_token = auth_token.clone();
                tokio::spawn(async move {
                    handle_connection(stream, invoker, clients, auth_token, port).await;
                    tracing::debug!(%peer, "companion connection closed");
                });
            }
            Err(err) => {
                tracing::warn!(%err, "companion accept failed; listener stopping");
                break;
            }
        }
    }
}

#[allow(clippy::result_large_err)] // tungstenite Callback mandates ErrorResponse
async fn handle_connection<D: ToolInvoker>(
    stream: TcpStream,
    invoker: D,
    clients: Arc<ClientRegistry>,
    auth_token: Arc<String>,
    port: u16,
) {
    // Audit S1: Origin/Host gate at handshake (browsers and rebinding
    // cannot reach the tools), then a per-run token first frame below.
    // SO_PEERCRED does not work on AF_INET sockets (it reports uid = MAX),
    // so the token file (0600, same-uid readable) is the peer credential.
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES));
    let handshake = accept_hdr_async_with_config(
        stream,
        |req: &Request, resp: Response| check_handshake(req, port).map(|_| resp),
        Some(config),
    );
    let ws: WebSocketStream<TcpStream> =
        match tokio::time::timeout(HANDSHAKE_TIMEOUT, handshake).await {
            Ok(Ok(ws)) => ws,
            Ok(Err(err)) => {
                tracing::warn!(%err, "companion WebSocket handshake rejected");
                return;
            }
            Err(_) => {
                tracing::warn!("companion WebSocket handshake timed out");
                return;
            }
        };

    let (mut sink, mut source) = ws.split();
    let (tx, mut rx) = mpsc::channel::<String>(super::CLIENT_QUEUE_FRAMES);
    let id = clients.add(tx);
    let mut authenticated = false;
    let writer = tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if sink.send(Message::Text(frame.into())).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });

    while let Some(message) = source.next().await {
        match message {
            Ok(Message::Text(text)) => {
                if !authenticated {
                    // Audit S1: the first frame MUST be the auth frame.
                    let presented = serde_json::from_str::<Value>(text.as_ref())
                        .ok()
                        .filter(|v| v.get("type").and_then(Value::as_str) == Some("auth"))
                        .and_then(|v| {
                            v.get("token")
                                .and_then(Value::as_str)
                                .map(ToOwned::to_owned)
                        });
                    if presented.as_deref() == Some(auth_token.as_str()) {
                        authenticated = true;
                        clients.send(id, json!({ "type": "auth-ok" }).to_string());
                    } else {
                        tracing::warn!("companion client failed token auth");
                        break;
                    }
                    continue;
                }
                let frame = dispatch(text.as_ref(), &invoker, &clients, id).await;
                clients.send(id, frame);
            }
            Ok(Message::Close(_)) | Err(_) => break,
            // Ping/Pong are consumed by tungstenite; binary is not a control
            // frame and gets the same typed error as malformed JSON.
            Ok(_) => {
                clients.send(
                    id,
                    error_frame(
                        None,
                        &CoreError::ipc(
                            "ipc.bad_state",
                            false,
                            "Companion frames must be JSON text.",
                        ),
                    ),
                );
            }
        }
    }

    clients.remove(id);
    writer.abort();
}

/// One inbound frame → one outbound reply frame. Kept free of socket I/O so
/// the protocol law can be unit-tested without a live Tauri app.
async fn dispatch<D: ToolInvoker>(
    text: &str,
    invoker: &D,
    clients: &ClientRegistry,
    id: u64,
) -> String {
    let frame: Value = match serde_json::from_str(text) {
        Ok(frame) => frame,
        Err(_) => {
            return error_frame(
                None,
                &CoreError::ipc("ipc.bad_state", false, "Malformed companion frame."),
            );
        }
    };
    let request_id = frame.get("id").cloned().unwrap_or(Value::Null);
    let request_type = frame.get("type").and_then(Value::as_str).unwrap_or("");
    let params = frame.get("params").cloned().unwrap_or_else(|| json!({}));

    match request_type {
        "tools/list" => {
            let tools: Vec<Value> = crate::starship_bridge::tool_definitions()
                .into_iter()
                .map(|tool| {
                    json!({
                        "name": tool.name,
                        "description": tool.description,
                        "riskTier": tool.risk_tier,
                        "parameters": tool.parameters,
                    })
                })
                .collect();
            result_frame(&request_id, &json!({ "tools": tools }))
        }
        "tools/call" => {
            let name = frame.get("name").and_then(Value::as_str).unwrap_or("");
            match invoker.invoke(name, &params).await {
                Ok(result) => result_frame(&request_id, &result),
                Err(err) => error_frame(Some(&request_id), &err),
            }
        }
        "batch" => batch(&frame, &request_id, invoker).await,
        "subscribe" | "unsubscribe" => {
            let topics = frame
                .get("topics")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(ToOwned::to_owned)
                        .collect::<HashSet<_>>()
                })
                .unwrap_or_default();
            let known = super::all_topics();
            if topics.iter().any(|t| !known.contains(&t.as_str())) {
                return error_frame(
                    Some(&request_id),
                    &CoreError::ipc("ipc.bad_state", false, "Unknown event topic."),
                );
            }
            let subscribe = request_type == "subscribe";
            clients.set_topics(id, topics, subscribe);
            result_frame(&request_id, &json!({ "subscribed": subscribe }))
        }
        _ => error_frame(
            Some(&request_id),
            &CoreError::ipc(
                "ipc.unknown_command",
                false,
                "Unknown companion request type.",
            ),
        ),
    }
}

/// Validate a batch before executing any call, so an oversized or malformed
/// macro cannot partially mutate recording state.
fn plan_batch(frame: &Value) -> Result<Vec<(String, Value)>, CoreError> {
    let calls = frame
        .get("calls")
        .and_then(Value::as_array)
        .ok_or_else(|| CoreError::ipc("ipc.bad_state", false, "A batch needs a calls array."))?;
    if calls.is_empty() || calls.len() > MAX_BATCH_CALLS {
        return Err(CoreError::ipc(
            "ipc.bad_state",
            false,
            "A batch must hold 1–32 calls.",
        ));
    }
    calls
        .iter()
        .map(|call| {
            let name = call
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| {
                    CoreError::ipc("ipc.bad_state", false, "Every batch call needs a name.")
                })?
                .to_owned();
            let params = call.get("params").cloned().unwrap_or_else(|| json!({}));
            Ok((name, params))
        })
        .collect()
}

/// Ordered, non-interleaved and fail-fast — NOT a transaction (API §8).
async fn batch<D: ToolInvoker>(frame: &Value, request_id: &Value, invoker: &D) -> String {
    let calls = match plan_batch(frame) {
        Ok(calls) => calls,
        Err(err) => return error_frame(Some(request_id), &err),
    };
    let mut results = Vec::with_capacity(calls.len());
    for (index, (name, params)) in calls.into_iter().enumerate() {
        match invoker.invoke(&name, &params).await {
            Ok(result) => results.push(json!({ "ok": true, "result": result })),
            Err(err) => {
                results.push(json!({
                    "ok": false,
                    "error": serde_json::to_value(err.to_ipc()).unwrap_or(Value::Null),
                    "stoppedAt": index,
                }));
                break;
            }
        }
    }
    result_frame(request_id, &json!({ "results": results }))
}

fn result_frame(id: &Value, result: &Value) -> String {
    json!({ "type": "result", "id": id, "result": result }).to_string()
}

fn error_frame(id: Option<&Value>, err: &CoreError) -> String {
    json!({
        "type": "error",
        "id": id.cloned().unwrap_or(Value::Null),
        "error": serde_json::to_value(err.to_ipc()).unwrap_or(Value::Null),
    })
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loopback_bind_cannot_reach_an_external_interface() {
        let listener = bind_loopback(0).expect("ephemeral loopback port");
        let addr = listener.local_addr().expect("bound address");
        assert!(
            addr.ip().is_loopback(),
            "companion must never bind a WAN address"
        );
    }

    #[test]
    fn batch_plan_rejects_empty_oversized_and_unnamed_calls() {
        assert!(plan_batch(&json!({ "calls": [] })).is_err());
        let too_many: Vec<Value> = (0..MAX_BATCH_CALLS + 1)
            .map(|_| json!({ "name": "ssp.capture.status" }))
            .collect();
        assert!(plan_batch(&json!({ "calls": too_many })).is_err());
        assert!(plan_batch(&json!({ "calls": [{}] })).is_err());
        let good = plan_batch(&json!({
            "calls": [
                { "name": "ssp.capture.status" },
                { "name": "ssp.capture.flag", "params": { "label": "intro" } }
            ]
        }))
        .expect("valid batch");
        assert_eq!(good.len(), 2);
        assert_eq!(good[1].1["label"], "intro");
    }

    #[derive(Clone)]
    struct StubInvoker;

    #[async_trait::async_trait]
    impl ToolInvoker for StubInvoker {
        async fn invoke(&self, name: &str, _params: &Value) -> Result<Value, CoreError> {
            if name == "ssp.capture.status" {
                Ok(json!({ "sourceReady": false, "recordingId": null }))
            } else {
                Err(CoreError::ipc(
                    "ipc.unknown_command",
                    false,
                    "Unknown automation tool.",
                ))
            }
        }
    }

    async fn reply<S>(socket: &mut WebSocketStream<S>) -> Value
    where
        S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
    {
        let frame = socket.next().await.expect("reply frame").expect("no error");
        serde_json::from_str(frame.to_text().expect("text frame")).expect("JSON reply")
    }

    #[tokio::test]
    async fn local_client_can_list_tools_run_a_batch_and_receive_events() {
        let std_listener = bind_loopback(0).expect("ephemeral loopback port");
        let port = std_listener.local_addr().expect("bound address").port();
        std_listener.set_nonblocking(true).expect("nonblocking");
        let listener = TcpListener::from_std(std_listener).expect("tokio listener");
        let clients = Arc::new(ClientRegistry::default());
        let server = tokio::spawn(serve(
            listener,
            StubInvoker,
            clients.clone(),
            Arc::new("test-token".to_string()),
        ));

        let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}"))
            .await
            .expect("local WS handshake");

        // Audit S1: the first frame must carry the per-run token.
        socket
            .send(Message::Text(
                json!({ "type": "auth", "token": "test-token" })
                    .to_string()
                    .into(),
            ))
            .await
            .expect("send auth");
        let auth = reply(&mut socket).await;
        assert_eq!(auth["type"], "auth-ok");

        socket
            .send(Message::Text(
                json!({ "type": "tools/list", "id": 1 }).to_string().into(),
            ))
            .await
            .expect("send tools/list");
        let ack = reply(&mut socket).await;
        assert_eq!(ack["type"], "result");
        assert_eq!(ack["id"], 1);
        assert!(
            ack["result"]["tools"]
                .as_array()
                .is_some_and(|t| !t.is_empty())
        );

        socket
            .send(Message::Text(
                json!({
                    "type": "batch",
                    "id": 2,
                    "calls": [
                        { "name": "ssp.capture.status" },
                        { "name": "ssp.capture.status" }
                    ]
                })
                .to_string()
                .into(),
            ))
            .await
            .expect("send batch");
        let ack = reply(&mut socket).await;
        assert_eq!(ack["type"], "result");
        assert_eq!(ack["id"], 2);
        let results = ack["result"]["results"].as_array().expect("batch results");
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r["ok"] == true));

        socket
            .send(Message::Text(
                json!({ "type": "subscribe", "id": 3, "topics": ["recording/tick"] })
                    .to_string()
                    .into(),
            ))
            .await
            .expect("send subscribe");
        let ack = reply(&mut socket).await;
        assert_eq!(ack["id"], 3);

        clients.broadcast("recording/tick", "{\"elapsedMs\":1000}");
        let event = reply(&mut socket).await;
        assert_eq!(event["type"], "event");
        assert_eq!(event["topic"], "recording/tick");
        assert_eq!(event["payload"]["elapsedMs"], 1000);

        server.abort();
    }

    async fn raw_handshake_response(port: u16, host: &str, extra: &str) -> String {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("raw connect");
        let request = format!(
            "GET / HTTP/1.1\r\nHost: {host}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n{extra}\r\n"
        );
        stream
            .write_all(request.as_bytes())
            .await
            .expect("write request");
        let mut buf = [0u8; 512];
        let n = tokio::time::timeout(Duration::from_secs(2), stream.read(&mut buf))
            .await
            .expect("handshake response in time")
            .expect("read response");
        String::from_utf8_lossy(&buf[..n]).into_owned()
    }

    async fn spawn_test_server() -> (u16, tokio::task::JoinHandle<()>) {
        let std_listener = bind_loopback(0).expect("ephemeral loopback port");
        let port = std_listener.local_addr().expect("bound address").port();
        std_listener.set_nonblocking(true).expect("nonblocking");
        let listener = TcpListener::from_std(std_listener).expect("tokio listener");
        let server = tokio::spawn(serve(
            listener,
            StubInvoker,
            Arc::new(ClientRegistry::default()),
            Arc::new("test-token".to_string()),
        ));
        (port, server)
    }

    #[tokio::test]
    async fn handshake_with_origin_header_is_rejected_403() {
        let (port, server) = spawn_test_server().await;
        let resp = raw_handshake_response(
            port,
            &format!("127.0.0.1:{port}"),
            "Origin: https://evil.example\r\n",
        )
        .await;
        assert!(resp.contains("403"), "unexpected response: {resp}");
        server.abort();
    }

    #[tokio::test]
    async fn handshake_with_foreign_host_is_rejected_403() {
        let (port, server) = spawn_test_server().await;
        let resp = raw_handshake_response(port, "evil.example:8765", "").await;
        assert!(resp.contains("403"), "unexpected response: {resp}");
        server.abort();
    }

    #[tokio::test]
    async fn client_without_token_is_closed_before_any_tool_runs() {
        let (port, server) = spawn_test_server().await;
        let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}"))
            .await
            .expect("handshake itself is allowed pre-auth");
        socket
            .send(Message::Text(
                json!({ "type": "tools/list", "id": 1 }).to_string().into(),
            ))
            .await
            .expect("send unauthenticated frame");
        // Server must close without answering the tool call.
        let next = tokio::time::timeout(Duration::from_secs(2), socket.next()).await;
        let closed = matches!(next, Err(_) | Ok(None) | Ok(Some(Err(_))))
            || matches!(next, Ok(Some(Ok(Message::Close(_)))));
        assert!(
            closed,
            "unauthenticated client must be disconnected, got: {next:?}"
        );
        server.abort();
    }

    #[test]
    fn error_frames_use_the_api_section_1_shape() {
        let err = CoreError::ipc(
            "ipc.unknown_command",
            false,
            "Unknown companion request type.",
        );
        let frame: Value = serde_json::from_str(&error_frame(Some(&json!(7)), &err)).unwrap();
        assert_eq!(frame["type"], "error");
        assert_eq!(frame["id"], 7);
        assert_eq!(frame["error"]["code"], "ipc.unknown_command");
        assert_eq!(frame["error"]["kind"], "ipc");
        assert!(frame["error"]["userMessage"].as_str().is_some());
    }
}
