//! Content builder agent (A2A, port 8003): turns approved research into a
//! Markdown course. Its reply's data part carries the prompt and completion
//! token counts llama-server reported, for comparing what the builder is sent.

use std::sync::Arc;

use multi_agent_loop::a2a_util::{self, AgentInfo, Reply};
use multi_agent_loop::gemma::{self, Gemma};
use serde_json::json;

const INSTRUCTION: &str = "You are an expert course creator.
Take the approved 'research_findings' and transform them into a well-structured, engaging course module.

**Formatting Rules:**
1. Start with a main title using a single `#` (H1).
2. Use `##` (H2) for main section headings. These will be used for the Table of Contents.
3. Use bullet points and clear paragraphs.
4. Maintain a professional but engaging tone.

Ensure the content directly addresses the user's original request.";

async fn build(model: Gemma, request: String) -> anyhow::Result<Reply> {
    let turn = model
        .chat(
            &[gemma::system(INSTRUCTION), gemma::user(&request)],
            json!({}),
        )
        .await?;
    println!(
        "[content_builder] prompt_tokens={}",
        turn.prompt_tokens.unwrap_or(0)
    );
    Ok(Reply {
        text: turn.text,
        data: Some(json!({
            "prompt_tokens": turn.prompt_tokens,
            "completion_tokens": turn.completion_tokens,
        })),
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    multi_agent_loop::init_tracing();
    let model = Gemma::from_env();
    let handler: a2a_util::Handler =
        Arc::new(move |request, _progress| Box::pin(build(model.clone(), request)));
    a2a_util::serve(
        AgentInfo {
            name: "content_builder",
            description: "Transforms research findings into a structured course.",
            skill_id: "build-course",
            skill_name: "Build a course",
            skill_description: "Writes a Markdown course with an H1 title and H2 sections.",
        },
        8003,
        handler,
    )
    .await
}
