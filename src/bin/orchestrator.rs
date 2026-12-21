//! Orchestrator agent (A2A, port 8004). Calls no model: it loops researcher →
//! judge over A2A until the judge passes or three rounds are done, then sends
//! the content builder the research. Progress goes out as `working` status
//! updates; the final reply is the course, with a data part recording the run.
//!
//! Env: `RESEARCHER_URL`, `JUDGE_URL`, `CONTENT_BUILDER_URL` (agent base URLs,
//! default http://localhost:8001..8003), `MAX_ROUNDS` (default 3),
//! `BUILDER_CONTEXT` (full | final | final_feedback, default full),
//! `JUDGE_FAIL_FIRST=1` (the first round gets a fixed `fail` without calling the judge).

use std::sync::Arc;

use anyhow::Context;
use multi_agent_loop::a2a_util::{self, AgentInfo, Progress, Remote, Reply};
use multi_agent_loop::env_or;
use multi_agent_loop::pipeline::{
    BuilderContext, Round, builder_message, forced_fail, judge_message, parse_verdict,
    researcher_message,
};
use serde_json::{Value, json};

struct Config {
    researcher: String,
    judge: String,
    builder: String,
    max_rounds: usize,
    context: BuilderContext,
    fail_first: bool,
}

fn data_f64(data: &Option<Value>, key: &str) -> Option<f64> {
    data.as_ref()?.get(key)?.as_f64()
}

async fn run(cfg: Arc<Config>, request: String, progress: Progress) -> anyhow::Result<Reply> {
    let researcher = Remote::connect(&cfg.researcher).await?;
    let judge = Remote::connect(&cfg.judge).await?;
    let builder = Remote::connect(&cfg.builder).await?;

    let mut rounds: Vec<Round> = Vec::new();
    for n in 1..=cfg.max_rounds {
        progress.send(
            "🔍 Researcher is gathering information...",
            Some(json!({"agent": "researcher", "round": n})),
        );
        let research = researcher
            .ask(&researcher_message(&request, &rounds))
            .await
            .context("researcher")?;
        // Data parts travel as protobuf Struct: integers arrive as floats.
        let wiki_calls = data_f64(&research.data, "wiki_calls").unwrap_or(0.0) as u64;

        progress.send(
            "⚖️ Judge is evaluating findings...",
            Some(json!({"agent": "judge", "round": n})),
        );
        let (verdict, forced) = if cfg.fail_first && n == 1 {
            tracing::info!("JUDGE_FAIL_FIRST: first round forced to fail");
            (Some(forced_fail()), true)
        } else {
            let reply = judge
                .ask(&judge_message(&request, &research.text))
                .await
                .context("judge")?;
            (parse_verdict(&reply.text), false)
        };
        tracing::info!(round = n, ?verdict, wiki_calls, "round done");
        let passed = verdict.as_ref().is_some_and(|v| v.passed());
        rounds.push(Round {
            findings: research.text,
            wiki_calls,
            verdict,
            forced,
        });
        if passed {
            break;
        }
    }

    progress.send(
        "✍️ Content Builder is writing the course...",
        Some(json!({"agent": "content_builder"})),
    );
    let course = builder
        .ask(&builder_message(cfg.context, &request, &rounds))
        .await
        .context("content builder")?;

    let record = json!({
        "rounds": rounds.len(),
        "wiki_calls": rounds.iter().map(|r| r.wiki_calls).collect::<Vec<_>>(),
        "verdicts": rounds.iter().map(|r| json!({
            "status": r.verdict.as_ref().map(|v| v.status.clone()),
            "feedback": r.verdict.as_ref().map(|v| v.feedback.clone()),
            "valid_json": r.verdict.is_some(),
            "forced": r.forced,
        })).collect::<Vec<_>>(),
        "builder_context": cfg.context.name(),
        "builder_prompt_tokens": data_f64(&course.data, "prompt_tokens"),
    });
    Ok(Reply {
        text: course.text,
        data: Some(record),
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    multi_agent_loop::init_tracing();
    let context = BuilderContext::parse(&env_or("BUILDER_CONTEXT", "full"))
        .context("BUILDER_CONTEXT must be full, final or final_feedback")?;
    let cfg = Arc::new(Config {
        researcher: env_or("RESEARCHER_URL", "http://localhost:8001"),
        judge: env_or("JUDGE_URL", "http://localhost:8002"),
        builder: env_or("CONTENT_BUILDER_URL", "http://localhost:8003"),
        max_rounds: env_or("MAX_ROUNDS", "3").parse()?,
        context,
        fail_first: env_or("JUDGE_FAIL_FIRST", "0") == "1",
    });
    tracing::info!(
        builder_context = context.name(),
        fail_first = cfg.fail_first,
        "orchestrator config"
    );
    let handler: a2a_util::Handler =
        Arc::new(move |request, progress| Box::pin(run(cfg.clone(), request, progress)));
    a2a_util::serve(
        AgentInfo {
            name: "course_creation_pipeline",
            description: "Researches a topic, has the research judged until it passes (at most three rounds), then builds a course from it.",
            skill_id: "create-course",
            skill_name: "Create a course",
            skill_description: "Returns a Markdown course on the requested topic.",
        },
        8004,
        handler,
    )
    .await
}
