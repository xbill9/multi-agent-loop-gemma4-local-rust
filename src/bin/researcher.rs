//! Researcher agent (A2A, port 8001): searches Wikipedia, then summarises.
//!
//! The first model call of each request is sent with `tool_choice: "required"`,
//! the equivalent of the ADK edition's `search_first` callback: asked in words
//! alone, Gemma 4 E2B sometimes answers from its own knowledge.

use std::sync::Arc;

use anyhow::bail;
use multi_agent_loop::a2a_util::{self, AgentInfo, Reply};
use multi_agent_loop::gemma::{self, Gemma};
use multi_agent_loop::wiki;
use serde_json::{Value, json};

const INSTRUCTION: &str = "You are an expert researcher. Your goal is to find comprehensive and accurate information on the user's topic.
Always call the search_wikipedia tool first, even when you already know the topic, then summarize what it returned clearly.
If you receive feedback that your research is insufficient, use the feedback to refine your next search.
After searching, provide your research directly as text.";

/// Searches allowed per request before the model must answer.
const MAX_SEARCHES: u64 = 3;

async fn research(model: Gemma, http: reqwest::Client, request: String) -> anyhow::Result<Reply> {
    let mut messages = vec![gemma::system(INSTRUCTION), gemma::user(&request)];
    let mut queries: Vec<String> = Vec::new();
    for _ in 0..(MAX_SEARCHES + 2) {
        let after_tool = messages.last().and_then(|m| m.get("role")) == Some(&json!("tool"));
        let choice = if queries.len() as u64 >= MAX_SEARCHES {
            "none"
        } else if after_tool {
            "auto"
        } else {
            "required"
        };
        let turn = model
            .chat(
                &messages,
                json!({"tools": [wiki::tool_spec()], "tool_choice": choice}),
            )
            .await?;
        if turn.tool_calls.is_empty() {
            tracing::info!(searches = queries.len(), "research done");
            return Ok(Reply {
                text: turn.text,
                data: Some(json!({"wiki_calls": queries.len(), "queries": queries})),
            });
        }
        messages.push(turn.message.clone());
        for call in &turn.tool_calls {
            let result = if call.name == "search_wikipedia" {
                let q = call
                    .arguments
                    .get("query")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                tracing::info!(query = q, "search_wikipedia");
                queries.push(q.to_string());
                wiki::search_wikipedia(&http, q).await
            } else {
                json!({"status": "error", "error_message": format!("unknown tool {}", call.name)})
            };
            messages.push(gemma::tool_result(&call.id, &result));
        }
    }
    bail!("no answer after {} searches", queries.len())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    multi_agent_loop::init_tracing();
    let model = Gemma::from_env();
    let http = reqwest::Client::new();
    let handler: a2a_util::Handler = Arc::new(move |request, _progress| {
        Box::pin(research(model.clone(), http.clone(), request))
    });
    a2a_util::serve(
        AgentInfo {
            name: "researcher",
            description: "Gathers information on a topic using Wikipedia search.",
            skill_id: "research",
            skill_name: "Research a topic",
            skill_description: "Searches English Wikipedia and summarises what it found.",
        },
        8001,
        handler,
    )
    .await
}
