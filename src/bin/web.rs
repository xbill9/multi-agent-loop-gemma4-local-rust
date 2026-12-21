//! Web app (port 8000): the codelab's frontend, and `POST /api/chat_stream`,
//! which streams the orchestrator's A2A task as NDJSON lines the frontend
//! already reads: `{"type":"progress","text":...}` per status update, then
//! `{"type":"result","text":<course>,"run":<the orchestrator's run record>}`.
//!
//! Env: `ORCHESTRATOR_URL` (default http://localhost:8004), `PORT` (8000),
//! `HOST` (127.0.0.1), `FRONTEND_DIR` (default `frontend` beside Cargo.toml).

use std::convert::Infallible;

use a2a::TaskState;
use a2a::event::StreamResponse;
use axum::{Json, Router, body::Body, http::header, response::Response, routing::post};
use futures::StreamExt;
use multi_agent_loop::a2a_util::{Remote, message_reply, task_reply};
use multi_agent_loop::env_or;
use serde::Deserialize;
use serde_json::{Value, json};
use tower_http::services::ServeDir;

#[derive(Deserialize)]
struct ChatRequest {
    message: String,
}

fn line(v: Value) -> Result<String, Infallible> {
    Ok(format!("{v}\n"))
}

fn result_line(text: String, run: Option<Value>) -> Result<String, Infallible> {
    line(json!({"type": "result", "text": text.trim(), "run": run}))
}

/// Map one orchestrator event to an NDJSON line, if it carries anything to show.
fn to_line(ev: StreamResponse) -> Option<Result<String, Infallible>> {
    match ev {
        StreamResponse::StatusUpdate(u) => {
            let text = message_reply(&u.status.message?.parts).text;
            (!text.is_empty()).then(|| line(json!({"type": "progress", "text": text})))
        }
        // Only a finished task is a result: the stream opens with the task
        // in `submitted`, and the frontend acts on the first result line.
        StreamResponse::Task(t)
            if !matches!(
                t.status.state,
                TaskState::Completed
                    | TaskState::Failed
                    | TaskState::Canceled
                    | TaskState::Rejected
            ) =>
        {
            None
        }
        StreamResponse::Task(t) => Some(match task_reply(&t) {
            Ok(r) => result_line(r.text, r.data),
            Err(e) => result_line(format!("Error: {e}"), None),
        }),
        _ => None,
    }
}

async fn chat_stream(Json(req): Json<ChatRequest>) -> Response {
    let orchestrator = env_or("ORCHESTRATOR_URL", "http://localhost:8004");
    let lines: futures::stream::BoxStream<'static, Result<String, Infallible>> =
        match Remote::connect(&orchestrator).await {
            Err(e) => Box::pin(futures::stream::once(async move {
                result_line(format!("Error: {e:#}"), None)
            })),
            Ok(remote) => match remote.stream(&req.message).await {
                Err(e) => Box::pin(futures::stream::once(async move {
                    result_line(format!("Error: {e:#}"), None)
                })),
                Ok(events) => Box::pin(events.filter_map(|ev| async move {
                    match ev {
                        Ok(ev) => to_line(ev),
                        Err(e) => Some(result_line(format!("Error: {e}"), None)),
                    }
                })),
            },
        };
    Response::builder()
        .header(header::CONTENT_TYPE, "application/x-ndjson")
        .body(Body::from_stream(lines))
        .expect("static response parts")
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    multi_agent_loop::init_tracing();
    let frontend = env_or(
        "FRONTEND_DIR",
        concat!(env!("CARGO_MANIFEST_DIR"), "/frontend"),
    );
    let app = Router::new()
        .route("/api/chat_stream", post(chat_stream))
        .fallback_service(ServeDir::new(&frontend).append_index_html_on_directories(true));
    let addr = format!("{}:{}", env_or("HOST", "127.0.0.1"), env_or("PORT", "8000"));
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!("web app on http://{addr}, frontend {frontend}");
    axum::serve(listener, app).await?;
    Ok(())
}
