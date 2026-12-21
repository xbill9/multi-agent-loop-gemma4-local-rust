//! End-to-end check of the running stack (`make run`): one course request per
//! topic through the web app, scored by code. Every figure comes from the
//! orchestrator's run record or is counted here; nothing is read from prose.
//!
//!     smoke ["topic" ...]
//!     SMOKE_OUT=results/x.jsonl SMOKE_REPS=2 SMOKE_ARM=name smoke   (also keeps each course)
//!
//! Exit 0 when every topic produced a course with an H1 and an H2 and the
//! researcher searched Wikipedia at least once in every round.

use std::io::Write;
use std::time::Instant;

use futures::StreamExt;
use multi_agent_loop::env_or;
use multi_agent_loop::pipeline::course_stats;
use serde_json::{Value, json};

const DEFAULT_TOPICS: [&str; 3] = [
    "the history of the Erie Canal",
    "how vaccines train the immune system",
    "the basics of photosynthesis",
];

async fn run(http: &reqwest::Client, app: &str, topic: &str) -> anyhow::Result<Value> {
    let t0 = Instant::now();
    let resp = http
        .post(format!("{app}/api/chat_stream"))
        .json(&json!({"message": format!("Create a short course about {topic}.")}))
        .send()
        .await?
        .error_for_status()?;
    let mut body = resp.bytes_stream();
    let (mut buf, mut result, mut results) = (Vec::new(), Value::Null, 0);
    while let Some(chunk) = body.next().await {
        buf.extend_from_slice(&chunk?);
        while let Some(i) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            if let Ok(v) = serde_json::from_slice::<Value>(&line)
                && v["type"] == "result"
            {
                // The frontend acts on the first result line: keep the first,
                // and count them, since more than one is a bug.
                results += 1;
                if results == 1 {
                    result = v;
                }
            }
        }
    }
    let secs = (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0;
    let course = result["text"].as_str().unwrap_or("").to_string();
    let run = &result["run"];
    let stats = course_stats(&course);
    let wiki: Vec<u64> = run["wiki_calls"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(Value::as_f64)
                .map(|n| n as u64)
                .collect()
        })
        .unwrap_or_default();
    let last = run["verdicts"].as_array().and_then(|a| a.last());
    Ok(json!({
        "arm": env_or("SMOKE_ARM", ""),
        "topic": topic,
        "seconds": secs,
        "rounds": run["rounds"].as_f64().map(|n| n as u64),
        "wiki_calls": wiki,
        "judge": last.and_then(|v| v["status"].as_str()).unwrap_or("not-json"),
        "builder_context": run["builder_context"],
        "builder_prompt_tokens": run["builder_prompt_tokens"].as_f64().map(|n| n as u64),
        "result_lines": results,
        "course_chars": stats.chars,
        "h1": stats.h1,
        "h2": stats.h2,
        "numbers": stats.numbers,
        "course": course,
    }))
}

fn ok(row: &Value) -> bool {
    let searched = row["wiki_calls"]
        .as_array()
        .is_some_and(|a| !a.is_empty() && a.iter().all(|n| n.as_u64() > Some(0)));
    row["result_lines"] == 1
        && row["course_chars"].as_u64() > Some(0)
        && row["h1"] == true
        && row["h2"].as_u64() > Some(0)
        && searched
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let topics: Vec<String> = if args.is_empty() {
        DEFAULT_TOPICS.iter().map(|s| s.to_string()).collect()
    } else {
        args
    };
    let app = env_or("APP_URL", "http://localhost:8000");
    let reps: usize = env_or("SMOKE_REPS", "1").parse()?;
    let out = std::env::var("SMOKE_OUT").ok();
    let http = reqwest::Client::new();
    let (mut total, mut good) = (0, 0);
    for _ in 0..reps {
        for t in &topics {
            let row = run(&http, &app, t).await?;
            total += 1;
            if ok(&row) {
                good += 1;
            }
            let mut brief = row.clone();
            brief.as_object_mut().map(|o| o.remove("course"));
            println!("{brief}");
            if let Some(path) = &out {
                let mut f = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(path)?;
                writeln!(f, "{row}")?;
            }
        }
    }
    println!(
        "{good} of {total} topics: course with H1 and H2, researcher searched Wikipedia every round"
    );
    std::process::exit(if good == total { 0 } else { 1 })
}
