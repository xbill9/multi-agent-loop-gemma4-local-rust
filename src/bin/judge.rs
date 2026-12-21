//! Judge agent (A2A, port 8002): returns `{"status": "pass"|"fail", "feedback": ...}`.
//! The response is constrained by a JSON schema response format, as ADK's
//! `output_schema` is in the Python edition.

use std::sync::Arc;

use multi_agent_loop::a2a_util::{self, AgentInfo, Reply};
use multi_agent_loop::gemma::{self, Gemma};
use multi_agent_loop::pipeline::{parse_verdict, verdict_schema};
use serde_json::json;

const INSTRUCTION: &str = "You are a strict editor and fact-checker.
Evaluate the 'research_findings' against the user's original request.
Determine if the findings are sufficient to create a high-quality course.
If they are good enough, output status='pass'.
If they are missing key information, are too vague, or likely inaccurate, output status='fail' and provide specific, constructive 'feedback' on what to research next.";

async fn judge(model: Gemma, request: String) -> anyhow::Result<Reply> {
    let turn = model
        .chat(
            &[gemma::system(INSTRUCTION), gemma::user(&request)],
            json!({"response_format": {"type": "json_schema", "json_schema": {
                "name": "JudgeFeedback", "strict": true, "schema": verdict_schema()}}}),
        )
        .await?;
    let verdict = parse_verdict(&turn.text);
    tracing::info!(status = ?verdict.as_ref().map(|v| v.status.clone()), "verdict");
    Ok(Reply {
        data: verdict.map(|v| serde_json::to_value(v).expect("verdict serialises")),
        text: turn.text,
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    multi_agent_loop::init_tracing();
    let model = Gemma::from_env();
    let handler: a2a_util::Handler =
        Arc::new(move |request, _progress| Box::pin(judge(model.clone(), request)));
    a2a_util::serve(
        AgentInfo {
            name: "judge",
            description: "Evaluates research findings for completeness and accuracy.",
            skill_id: "judge",
            skill_name: "Judge research",
            skill_description: "Returns a pass or fail verdict with feedback, as JSON.",
        },
        8002,
        handler,
    )
    .await
}
