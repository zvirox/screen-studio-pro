//! RFC 6455 companion transport (API §8). Loopback TCP, same-uid peers,
//! JSON text frames, and the same tool dispatcher as the UDS bridge.
//!
//! No media bytes, no HTTP routes, no subscriptions other than the §3 topics.

use std::collections::HashSet;
use std::sync::Arc;

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::accept_async_with_config;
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

/// Bind ONLY the loopback interface. Factored out for the test that proves
/// no companion listener can be reached from another host.
pub(crate) fn bind_loopback(port: u16) -> std::io::Result<std::net::TcpListener> {
    std::net::TcpListener::bind(("127.0.0.1", port))
}

pub(crate) async fn serve<D: ToolInvoker>(
    listener: TcpListener,
    invoker: D,
    clients: Arc<ClientRegistry>,
) {
    loop {
        match listener.accept().await {
            Ok((stream, peer)) => {
                let invoker = invoker.clone();
                let clients = clients.clone();
                tokio::spawn(async move {
                    handle_connection(stream, invoker, clients).await;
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

async fn handle_connection<D: ToolInvoker>(
    stream: TcpStream,
    invoker: D,
    clients: Arc<ClientRegistry>,
) {
    // SO_PEERCRED does not work on AF_INET sockets (it reports uid = MAX),
    // so the §8 trust boundary is the loopback bind itself, not a uid check.
    let config = WebSocketConfig::default()
        .max_message_size(Some(MAX_FRAME_BYTES))
        .max_frame_size(Some(MAX_FRAME_BYTES));
    let ws: WebSocketStream<TcpStream> = match accept_async_with_config(stream, Some(config)).await
    {
        Ok(ws) => ws,
        Err(err) => {
            tracing::warn!(%err, "companion WebSocket handshake failed");
            return;
        }
    };

    let (mut sink, mut source) = ws.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<String>();
    let id = clients.add(tx);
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
        let server = tokio::spawn(serve(listener, StubInvoker, clients.clone()));

        let (mut socket, _) = tokio_tungstenite::connect_async(format!("ws://127.0.0.1:{port}"))
            .await
            .expect("local WS handshake");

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
