//! A2A plumbing shared by the four agents: serve an async handler as an A2A
//! v1.0 agent (JSON-RPC at `/jsonrpc`, HTTP+JSON at `/rest`, card at
//! `/.well-known/agent-card.json`), and call a remote agent.
//!
//! A reply is text plus an optional JSON data part. The data part carries the
//! numbers the orchestrator and the smoke test score (tool calls, verdicts,
//! prompt tokens), so nothing downstream parses prose or scrapes logs.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use a2a::event::StreamResponse;
use a2a::*;
use a2a_client::{A2AClient, A2AClientFactory, Transport, agent_card::AgentCardResolver};
use a2a_server::*;
use futures::channel::mpsc;
use futures::future::BoxFuture;
use futures::stream::{BoxStream, StreamExt};
use serde_json::Value;

/// What a handler returns.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Reply {
    pub text: String,
    pub data: Option<Value>,
}

/// Sends `working` status updates while a handler runs.
#[derive(Clone)]
pub struct Progress(mpsc::UnboundedSender<Event>);

impl Progress {
    pub fn send(&self, text: impl Into<String>, data: Option<Value>) {
        let _ = self.0.unbounded_send(Event::Progress(text.into(), data));
    }
}

enum Event {
    Progress(String, Option<Value>),
    Done(anyhow::Result<Reply>),
}

pub type Handler =
    Arc<dyn Fn(String, Progress) -> BoxFuture<'static, anyhow::Result<Reply>> + Send + Sync>;

/// Identity of a served agent.
pub struct AgentInfo {
    pub name: &'static str,
    pub description: &'static str,
    pub skill_id: &'static str,
    pub skill_name: &'static str,
    pub skill_description: &'static str,
}

/// What was said in each A2A context, newest context last. ADK's
/// `RemoteA2aAgent` sends only what is new since the agent's last reply and
/// expects the agent to hold the rest under the `contextId` it returned.
#[derive(Clone, Default)]
struct Memory(Arc<Mutex<VecDeque<(String, String)>>>);

/// Contexts kept; the oldest is dropped first.
const MAX_CONTEXTS: usize = 64;

impl Memory {
    /// The new message, after the earlier turns of its context if there are any.
    fn recall(&self, context_id: &str, text: &str) -> String {
        let held = self.0.lock().expect("memory lock");
        match held.iter().find(|(id, _)| id == context_id) {
            Some((_, past)) => format!("Earlier in this conversation:\n{past}\n\nNow:\n{text}"),
            None => text.to_string(),
        }
    }

    fn remember(&self, context_id: &str, text: &str, reply: &str) {
        let mut held = self.0.lock().expect("memory lock");
        let turn = format!("{text}\n\nYour reply:\n{reply}");
        let past = match held.iter().position(|(id, _)| id == context_id) {
            Some(i) => held.remove(i).map(|(_, p)| format!("{p}\n\n{turn}")),
            None => None,
        };
        held.push_back((context_id.to_string(), past.unwrap_or(turn)));
        if held.len() > MAX_CONTEXTS {
            held.pop_front();
        }
    }
}

struct HandlerExecutor(Handler, Memory);

fn status(state: TaskState, message: Option<Message>) -> TaskStatus {
    TaskStatus {
        state,
        message,
        timestamp: Some(chrono::Utc::now()),
    }
}

fn parts(text: String, data: Option<Value>) -> Vec<Part> {
    let mut p = vec![Part::text(text)];
    if let Some(d) = data {
        p.push(Part::data(d));
    }
    p
}

fn agent_message(task_id: &TaskId, context_id: &str, parts: Vec<Part>) -> Message {
    let mut m = Message::new(Role::Agent, parts);
    m.task_id = Some(task_id.clone());
    m.context_id = Some(context_id.to_string());
    m
}

/// All text parts of the request, joined.
pub fn request_text(message: Option<&Message>) -> String {
    message
        .map(|m| {
            m.parts
                .iter()
                .filter_map(|p| p.as_text())
                .collect::<Vec<_>>()
                .join("\n")
        })
        .unwrap_or_default()
}

impl AgentExecutor for HandlerExecutor {
    fn execute(
        &self,
        ctx: ExecutorContext,
    ) -> BoxStream<'static, Result<StreamResponse, A2AError>> {
        let (tx, rx) = mpsc::unbounded();
        let text = request_text(ctx.message.as_ref());
        let (memory, context) = (self.1.clone(), ctx.context_id.clone());
        let fut = (self.0)(memory.recall(&context, &text), Progress(tx.clone()));
        tokio::spawn(async move {
            let result = fut.await;
            if let Ok(reply) = &result {
                memory.remember(&context, &text, &reply.text);
            }
            let _ = tx.unbounded_send(Event::Done(result));
        });
        let (task_id, context_id) = (ctx.task_id.clone(), ctx.context_id.clone());
        let working = StreamResponse::StatusUpdate(TaskStatusUpdateEvent {
            task_id: task_id.clone(),
            context_id: context_id.clone(),
            status: status(TaskState::Working, None),
            metadata: None,
        });
        let updates = rx.map(move |ev| {
            Ok(match ev {
                Event::Progress(text, data) => {
                    StreamResponse::StatusUpdate(TaskStatusUpdateEvent {
                        task_id: task_id.clone(),
                        context_id: context_id.clone(),
                        status: status(
                            TaskState::Working,
                            Some(agent_message(&task_id, &context_id, parts(text, data))),
                        ),
                        metadata: None,
                    })
                }
                Event::Done(Ok(reply)) => StreamResponse::Task(Task {
                    id: task_id.clone(),
                    context_id: context_id.clone(),
                    status: status(
                        TaskState::Completed,
                        Some(agent_message(
                            &task_id,
                            &context_id,
                            vec![Part::text(reply.text.clone())],
                        )),
                    ),
                    artifacts: Some(vec![Artifact {
                        artifact_id: new_artifact_id(),
                        name: Some("reply".into()),
                        description: None,
                        parts: parts(reply.text, reply.data),
                        metadata: None,
                        extensions: None,
                    }]),
                    history: None,
                    metadata: None,
                }),
                Event::Done(Err(e)) => {
                    tracing::error!("handler failed: {e:#}");
                    StreamResponse::Task(Task {
                        id: task_id.clone(),
                        context_id: context_id.clone(),
                        status: status(
                            TaskState::Failed,
                            Some(agent_message(
                                &task_id,
                                &context_id,
                                vec![Part::text(format!("{e:#}"))],
                            )),
                        ),
                        artifacts: None,
                        history: None,
                        metadata: None,
                    })
                }
            })
        });
        Box::pin(futures::stream::once(async { Ok(working) }).chain(updates))
    }

    fn cancel(&self, ctx: ExecutorContext) -> BoxStream<'static, Result<StreamResponse, A2AError>> {
        let event = StreamResponse::StatusUpdate(TaskStatusUpdateEvent {
            task_id: ctx.task_id.clone(),
            context_id: ctx.context_id.clone(),
            status: status(TaskState::Canceled, None),
            metadata: None,
        });
        Box::pin(futures::stream::once(async { Ok(event) }))
    }
}

pub fn agent_card(info: &AgentInfo, base: &str) -> AgentCard {
    AgentCard {
        name: info.name.into(),
        description: info.description.into(),
        version: env!("CARGO_PKG_VERSION").into(),
        provider: None,
        capabilities: AgentCapabilities {
            streaming: Some(true),
            push_notifications: Some(false),
            extensions: None,
            extended_agent_card: None,
        },
        skills: vec![AgentSkill {
            id: info.skill_id.into(),
            name: info.skill_name.into(),
            description: info.skill_description.into(),
            tags: vec!["course".into(), "gemma".into()],
            examples: None,
            input_modes: None,
            output_modes: None,
            security_requirements: None,
        }],
        default_input_modes: vec!["text/plain".into()],
        default_output_modes: vec!["text/plain".into(), "application/json".into()],
        supported_interfaces: vec![
            AgentInterface::new(format!("{base}/jsonrpc"), TRANSPORT_PROTOCOL_JSONRPC),
            AgentInterface::new(format!("{base}/rest"), TRANSPORT_PROTOCOL_HTTP_JSON),
        ],
        security_schemes: None,
        security_requirements: None,
        documentation_url: None,
        icon_url: None,
        signatures: None,
    }
}

/// Serve `handler` as an A2A agent. Env: `HOST` (default 127.0.0.1), `PORT`
/// (default `default_port`), `ADVERTISE_URL` (default http://localhost:$PORT).
pub async fn serve(info: AgentInfo, default_port: u16, handler: Handler) -> anyhow::Result<()> {
    let port: u16 = crate::env_or("PORT", &default_port.to_string()).parse()?;
    let host = crate::env_or("HOST", "127.0.0.1");
    let base = crate::env_or("ADVERTISE_URL", &format!("http://localhost:{port}"))
        .trim_end_matches('/')
        .to_string();
    let request_handler = Arc::new(DefaultRequestHandler::new(
        HandlerExecutor(handler, Memory::default()),
        InMemoryTaskStore::new(),
    ));
    let card = Arc::new(StaticAgentCard::new(agent_card(&info, &base)));
    let app = axum::Router::new()
        .nest(
            "/jsonrpc",
            a2a_server::jsonrpc::jsonrpc_router(request_handler.clone()),
        )
        .nest("/rest", a2a_server::rest::rest_router(request_handler))
        .merge(a2a_server::agent_card::agent_card_router(card));
    let addr = format!("{host}:{port}");
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(
        "{} on {addr}, card {base}/.well-known/agent-card.json",
        info.name
    );
    axum::serve(listener, app).await?;
    Ok(())
}

/// A connected remote agent.
pub struct Remote {
    pub name: String,
    client: A2AClient<Box<dyn Transport>>,
}

impl Remote {
    /// Resolve the card at `base_url` and connect with the first transport it offers.
    pub async fn connect(base_url: &str) -> anyhow::Result<Self> {
        let card = AgentCardResolver::new(None)
            .resolve(base_url)
            .await
            .map_err(|e| anyhow::anyhow!("agent card at {base_url}: {e}"))?;
        let client = A2AClientFactory::builder()
            .build()
            .create_from_card(&card)
            .await
            .map_err(|e| anyhow::anyhow!("connect to {}: {e}", card.name))?;
        Ok(Self {
            name: card.name,
            client,
        })
    }

    fn request(text: &str) -> SendMessageRequest {
        SendMessageRequest {
            message: Message::new(Role::User, vec![Part::text(text)]),
            configuration: None,
            metadata: None,
            tenant: None,
        }
    }

    /// Send one message and wait for the finished task.
    pub async fn ask(&self, text: &str) -> anyhow::Result<Reply> {
        let resp = self
            .client
            .send_message(&Self::request(text))
            .await
            .map_err(|e| anyhow::anyhow!("{}: {e}", self.name))?;
        match resp {
            SendMessageResponse::Task(t) => {
                task_reply(&t).map_err(|e| anyhow::anyhow!("{}: {e}", self.name))
            }
            SendMessageResponse::Message(m) => Ok(message_reply(&m.parts)),
        }
    }

    /// Send one message and stream status updates and the final task.
    pub async fn stream(
        &self,
        text: &str,
    ) -> anyhow::Result<BoxStream<'static, Result<StreamResponse, A2AError>>> {
        self.client
            .send_streaming_message(&Self::request(text))
            .await
            .map_err(|e| anyhow::anyhow!("{}: {e}", self.name))
    }
}

/// ADK agents send the model's reasoning as text parts tagged `adk_thought`.
fn is_thought(p: &Part) -> bool {
    p.metadata
        .as_ref()
        .and_then(|m| m.get("adk_thought"))
        .and_then(Value::as_bool)
        .unwrap_or(false)
}

/// Text and data parts of a part list, without an ADK agent's reasoning.
pub fn message_reply(parts: &[Part]) -> Reply {
    let text = parts
        .iter()
        .filter(|p| !is_thought(p))
        .filter_map(|p| p.as_text())
        .collect::<Vec<_>>()
        .join("\n");
    let data = parts.iter().find_map(|p| match &p.content {
        PartContent::Data(v) => Some(v.clone()),
        _ => None,
    });
    Reply { text, data }
}

/// The reply of a finished task: its first artifact, else its status message.
/// A failed task is an error carrying the agent's message.
pub fn task_reply(t: &Task) -> anyhow::Result<Reply> {
    let status_text = t
        .status
        .message
        .as_ref()
        .map(|m| message_reply(&m.parts).text)
        .unwrap_or_default();
    if t.status.state != TaskState::Completed {
        anyhow::bail!("task {:?}: {status_text}", t.status.state);
    }
    if let Some(a) = t.artifacts.as_ref().and_then(|a| a.first()) {
        return Ok(message_reply(&a.parts));
    }
    Ok(Reply {
        text: status_text,
        data: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_context_is_remembered_and_others_are_not_mixed_in() {
        let m = Memory::default();
        assert_eq!(m.recall("a", "canals"), "canals");
        m.remember("a", "canals", "draft one");
        m.remember("a", "add dates", "draft two");
        let seen = m.recall("a", "again");
        assert!(seen.contains("canals") && seen.contains("draft one"));
        assert!(seen.contains("draft two") && seen.ends_with("Now:\nagain"));
        assert_eq!(m.recall("b", "stars"), "stars");
        for i in 0..MAX_CONTEXTS {
            m.remember(&format!("c{i}"), "x", "y");
        }
        assert_eq!(m.recall("a", "canals"), "canals");
    }

    #[test]
    fn adk_reasoning_parts_are_skipped() {
        let mut thought = Part::text("Thinking Process: ...");
        thought.metadata = Some([("adk_thought".to_string(), Value::Bool(true))].into());
        let reply = message_reply(&[thought, Part::text(r#"{"status":"pass","feedback":""}"#)]);
        assert_eq!(reply.text, r#"{"status":"pass","feedback":""}"#);
    }
}
