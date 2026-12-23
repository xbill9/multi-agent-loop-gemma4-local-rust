---
title: "The ADK Research and Judge Loop in Rust: Four A2A Agents on Gemma 4 and an Intel Iris Xe"
published: false
description: "The multi-agent course creator (researcher, judge, content builder, orchestrator) written in Rust on the official A2A SDK crates, with Gemma 4 E2B served by llama.cpp on a laptop's Iris Xe. Six of six topics produced a course, and the five services use 50.8 MB of memory together."
tags: rust, a2a, gemma, agents
cover_image: https://raw.githubusercontent.com/xbill9/multi-agent-loop-gemma4-local-rust/main/docs/devto-cover.319780be.jpg
---

The four-agent course creator from Google's ADK codelab runs as five small Rust programs on a laptop with integrated graphics. A researcher searches Wikipedia, a judge passes or fails the research, an orchestrator repeats that for up to three rounds, and a content builder writes the course. The agents talk A2A, and every model call goes to Gemma 4 E2B on the laptop's own Iris Xe GPU.

Six of six test topics produced a course, at a median of 140.45 seconds each. The five Rust services hold 50.8 MB of memory together. The Python edition of the same app holds 1,942 MB on the same machine.

This article provides a step by step guide to building the loop in Rust: serving an agent with the official A2A SDK, calling one agent from another, constraining the judge to a JSON verdict, and writing the loop itself.

https://github.com/xbill9/multi-agent-loop-gemma4-local-rust

---

#### The Findings

**The loop works end to end on a 2B model.** All six topics gave a course with one title and 4 to 6 sections. The researcher searched Wikipedia in every round, and the judge passed all six on the first round.

**The model takes 99.0% of the time.** The six runs took 831.1 seconds, and 822.6 of those were model calls. Everything else, including the Wikipedia searches and all the A2A traffic, comes to 1.4 seconds per course.

**Rust's gain is in memory and startup.** The five services use 50.8 MB against 1,942 MB in Python, 38.2x less. One agent is ready in a median of 10 ms against 1,534 ms.

**A course takes about as long in either language.** One Erie Canal course took 133.9 seconds in Rust and 138.3 in Python.

**The feedback steers the next search.** In a run with a forced first fail, told to add "specific dates, the key people involved, and figures with numbers", the researcher changed its query from `history of the Erie Canal` to `history of the Erie Canal specific dates and figures`.

---

#### At This Point You Should Have…

- A Linux laptop with an Intel Iris Xe GPU and the Mesa Vulkan driver
- llama.cpp built with Vulkan
- Rust with edition 2024 support; here `rustc` 1.100.1
- About 2.6 GB of disk for the model
- A clone of [multi-agent-loop-gemma4-local-rust](https://github.com/xbill9/multi-agent-loop-gemma4-local-rust)

---

#### Step 1 — The Shape of the App

| Service | Port | What it does |
| :--- | ---: | :--- |
| `researcher` | 8001 | Searches Wikipedia, then summarizes what it read |
| `judge` | 8002 | Returns pass or fail, with feedback |
| `content_builder` | 8003 | Writes a Markdown course from the research |
| `orchestrator` | 8004 | Runs the loop; calls no model |
| `web` | 8000 | The codelab's web page, unchanged |
| `llama-server` | 8080 | Gemma 4 E2B |

Each agent is its own binary of about 15 to 17 MB. All of the Rust comes to 1,473 lines, including the test client.

---

#### Step 2 — The Dependencies

Three crates come from the [A2A Rust SDK](https://github.com/a2aproject/a2a-rs): the protocol types, a server and a client.

```toml
[dependencies]
a2a = { version = "0.4.4", package = "a2a-lf" }
a2a_client = { version = "0.3.1", package = "a2a-client-lf" }
a2a_server = { version = "0.6.1", package = "a2a-server-lf" }
axum = "0.8.9"
reqwest = { version = "0.13.5", default-features = false, features = ["json", "rustls", "stream"] }
tokio = { version = "1.55.0", features = ["full"] }
```

There is no agent framework in the list. The model is reached with `reqwest`, over the OpenAI-compatible API that llama.cpp serves.

---

#### Step 3 — Serve the Model

```bash
make serve
```

On a machine with no NVIDIA card, that runs:

```bash
llama-server -m gemma-4-E2B-it-q4_0-exact.gguf --alias gemma-4-e2b \
  --host 127.0.0.1 --port 8080 -ngl 99 -c 16384 -fa 0 -t 8 --parallel 1 \
  --jinja --reasoning off --metrics --temp 1.0 --top-k 64 --top-p 0.95
```

The model file is [the exact Q4_0 repack](https://huggingface.co/xbill9/gemma-4-E2B-it-qat-q4_0-exact-gguf) of Google's QAT weights. All the agents share this one server, one request at a time.

---

#### Step 4 — Make Any Async Function an A2A Agent

An agent in this repo is an async function that takes text and returns a reply:

```rust
pub struct Reply {
    pub text: String,
    pub data: Option<Value>,
}

pub type Handler =
    Arc<dyn Fn(String, Progress) -> BoxFuture<'static, anyhow::Result<Reply>> + Send + Sync>;
```

One `serve` function turns that into an A2A 1.0 server. The SDK supplies the routers, the task store and the agent card endpoint, and `axum` hosts them:

```rust
let request_handler = Arc::new(DefaultRequestHandler::new(
    HandlerExecutor(handler),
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
```

`HandlerExecutor` implements the SDK's `AgentExecutor` trait. It returns a stream of events: a `working` status, any progress messages the function sends, then a finished or failed task. An `Err` from the function becomes a failed task carrying the error text.

---

#### Step 5 — Read the Card and Call the Judge

With the services up (`make run`), each agent publishes its card:

```console
$ curl -s localhost:8002/.well-known/agent-card.json | jq .supportedInterfaces
[
  {
    "url": "http://localhost:8002/jsonrpc",
    "protocolBinding": "JSONRPC",
    "protocolVersion": "1.0"
  },
  {
    "url": "http://localhost:8002/rest",
    "protocolBinding": "HTTP+JSON",
    "protocolVersion": "1.0"
  }
]
```

Any A2A client can call it, including `curl`. Here the judge gets one thin sentence of research about the Erie Canal, using the request saved in the repo:

```console
$ curl -s localhost:8002/jsonrpc -H "content-type: application/json" \
    -H "A2A-Version: 1.0" -d @docs/evidence/ask.json \
    | jq '.result.task.artifacts[0].parts[1].data'
{
  "feedback": "The research findings are insufficient. They provide only the most basic identification of the Erie Canal but lack the historical depth and detail required to create a high-quality course. To develop a comprehensive history course, you need to research the following areas:",
  "status": "fail"
}
```

---

#### Step 6 — The Researcher Always Searches First

Told only in its instructions to search first, Gemma 4 E2B answered from memory on 2 of 6 topics in [the Python edition's tests](https://github.com/xbill9/multi-agent-loop-gemma4-local). The researcher settles that with the `tool_choice` field of each request: a search is required on the first call, optional after a result, and switched off after three searches.

```rust
let choice = if queries.len() as u64 >= MAX_SEARCHES {
    "none"
} else if after_tool {
    "auto"
} else {
    "required"
};
```

The tool returns the introductions of the top three English Wikipedia articles. When the model replies with text and no tool call, that text is the research.

---

#### Step 7 — The Judge Can Only Answer Pass or Fail

The judge sends a JSON schema with its request, and llama.cpp holds the model's output to it:

```rust
json!({"response_format": {"type": "json_schema", "json_schema": {
    "name": "JudgeFeedback", "strict": true, "schema": verdict_schema()}}})
```

The schema allows two values for `status`. On the Rust side the reply becomes a struct, and anything unreadable becomes `None`:

```rust
pub struct Verdict {
    pub status: String,
    pub feedback: String,
}
```

The orchestrator treats `None` as another round, so an unreadable verdict can never pass the research.

---

#### Step 8 — The Loop

In ADK this is a `LoopAgent` with an escalation checker, inside a `SequentialAgent`. In Rust it is a `for` loop with a `break`. This is the orchestrator's loop with the progress messages, logging and test switch left out:

```rust
let mut rounds: Vec<Round> = Vec::new();
for n in 1..=cfg.max_rounds {
    let research = researcher
        .ask(&researcher_message(&request, &rounds))
        .await
        .context("researcher")?;
    let reply = judge
        .ask(&judge_message(&request, &research.text))
        .await
        .context("judge")?;
    let verdict = parse_verdict(&reply.text);
    let passed = verdict.as_ref().is_some_and(|v| v.passed());
    rounds.push(Round { findings: research.text, wiki_calls, verdict, forced });
    if passed {
        break;
    }
}
let course = builder
    .ask(&builder_message(cfg.context, &request, &rounds))
    .await
    .context("content builder")?;
```

`researcher`, `judge` and `builder` are remote agents, connected from their cards. Each `ask` is one A2A message, and each `?` ends the run with an error that names the agent that failed.

The state of the run is the `rounds` vector. `researcher_message` reads the last entry, so a second round gets the original request, its own earlier research and the judge's feedback. These functions do no I/O, so the unit tests cover them without a model.

---

#### Step 9 — Run a Second Round on Purpose

`JUDGE_FAIL_FIRST=1` gives the first round a fixed fail, which exercises the loop on demand:

```bash
JUDGE_FAIL_FIRST=1 make run
```

The orchestrator and researcher logs for the Erie Canal, shortened:

```plaintext
researcher: search_wikipedia query="history of the Erie Canal"
orchestrator: round done round=1 verdict=Some(Verdict { status: "fail", feedback: "Too general. Add specific dates, the key people involved, and figures with numbers." })
researcher: search_wikipedia query="history of the Erie Canal specific dates and figures"
orchestrator: round done round=2 verdict=Some(Verdict { status: "pass", feedback: "The research findings are excellent and significantly surpass the initial vague state. ...
```

The judge passed the second round, and its feedback cites the specific dates (1808, 1817, October 26, 1825) and Governor DeWitt Clinton. The run took 209.1 seconds, and the builder read 2,680 tokens against 1,203 in the one-round run, because by default it receives every round's research.

---

#### Step 10 — Six Topics

`make smoke` sends six requests through the web app and scores each course in code:

| Topic | Seconds | Rounds | Verdict | Sections |
| :--- | ---: | ---: | :--- | ---: |
| The history of the Erie Canal | 133.9 | 1 | pass | 6 |
| How vaccines train the immune system | 114.6 | 1 | pass | 4 |
| The basics of photosynthesis | 166.5 | 1 | pass | 5 |
| The French Revolution | 157.0 | 1 | pass | 4 |
| How TCP congestion control works | 147.0 | 1 | pass | 5 |
| The life cycle of stars | 112.1 | 1 | pass | 5 |

The time inside a course, as the median model call for each job:

| Model call | Seconds |
| :--- | ---: |
| Choose a search | 1.7 |
| Write the research | 50.3 |
| Judge it | 22.2 |
| Write the course | 64.3 |

The same test on a second laptop, a Core i5-1340P with 8 GB, also produced six courses. The Erie Canal failed all three rounds there, and the builder wrote that course from the third round's research.

---

#### Step 11 — The Web Page

The codelab's web page runs unchanged. It reads progress lines as JSON, and the Rust `web` service makes one from each A2A status update, so the researcher, judge and writer steps light up as they happen. The finished course:

![The course page in the browser: a table of contents on the left and the Erie Canal course on the right](https://raw.githubusercontent.com/xbill9/multi-agent-loop-gemma4-local-rust/main/docs/ui-erie-canal-course.jpg)

---

#### 🔎 Tip: Send Counts as Data

Every agent reply carries text for the next model and a JSON data part for the code:

```rust
data: Some(json!({"wiki_calls": queries.len(), "queries": queries})),
```

The orchestrator collects these into a record of the run, and the test client scores that record. Rounds, searches and token counts are never read out of a model's prose.

---

#### 🔎 Tip: Integers Arrive as Floats

A2A data parts are carried as a protobuf `Struct`, which has one number type. A count sent as `1` comes back as `1.0`, and `as_u64()` returns `None` for it. Read counts with `as_f64()`:

```rust
let wiki_calls = data_f64(&research.data, "wiki_calls").unwrap_or(0.0) as u64;
```

---

#### Compare and Contrast

The same app, prompts, web page and model server, on the same laptop:

| | Rust edition | Python edition |
| :--- | :--- | :--- |
| Framework | A2A SDK crates | google-adk 2.17.1, LiteLLM 1.114.1 |
| Loop | `for` and `break` | `LoopAgent` in a `SequentialAgent` |
| Memory, five services | 🥇 50.8 MB | 1,942 MB |
| One agent, start to ready | 🥇 10 ms | 1,534 ms |
| One Erie Canal course | 133.9 s | 138.3 s |

- **Rust.** 🟢 Memory left over for the model, which shares the laptop's RAM with the GPU. 🟢 Five binaries to copy, with no Python packages to install. ⚠️ The A2A wiring is yours to write: 339 lines here, shared by all four agents.
- **Python with ADK.** 🟢 Sessions, callbacks and a developer API come with the framework, and they account for part of its memory. 🟢 Changing the loop means editing a list of agents. ⚠️ Close to 2 GB of memory before counting the model.

---

#### So, Which One?

On a laptop with 8 GB, where a 2.6 GB model and the desktop share the same memory, the Rust edition is the one that leaves room. For trying out new agent designs, ADK gives you more to start from. A2A keeps the choice open for each agent, since either edition is reached through its agent card. Mixing the two in one run was not tested here.

---

#### Summary

The goal of this article was to build the ADK research and judge loop in Rust against a local Gemma 4 E2B. The key to the solution was one function that serves any async handler as an A2A agent, a JSON schema on the judge, and a plain `for` loop in the orchestrator. The results were:

- 🟢 Six of six topics produced a course, at a median of 140.45 seconds.
- 🟢 The five services use 50.8 MB of memory, 38.2x less than the Python edition.
- 🟢 A failed round's feedback changed the researcher's next search, and the second round passed.
- ⚠️ Model calls are 99.0% of the run time, so course time depends on the GPU and the model.
- ⚠️ The courses come from a 2B model and Wikipedia introductions; check the facts before teaching from one.

Scope: one laptop with a Core i7-1360P, Iris Xe and 15 GiB of memory, llama.cpp `7182ef7` with Vulkan, Gemma 4 E2B exact Q4_0 with thinking off, on 2026-12-22. Six topics with one sampled run each, one forced second round, and one Python course. Startup is the median of five starts of the judge. Memory is resident memory summed over the five services, read after seven courses in Rust and one in Python. The scores check the structure of a course and leave its accuracy unchecked. The app runs on the laptop only; there is no hosted deployment.

The strategy for running the ADK multi-agent loop in Rust with a local Gemma 4 was validated with an incremental step by step approach.

---

#### References

- [multi-agent-loop-gemma4-local-rust on GitHub](https://github.com/xbill9/multi-agent-loop-gemma4-local-rust)
- [multi-agent-loop-gemma4-local: the Python edition](https://github.com/xbill9/multi-agent-loop-gemma4-local)
- [multi-agent-loop: the ADK codelab and its code](https://github.com/xbill9/multi-agent-loop)
- [The A2A Rust SDK](https://github.com/a2aproject/a2a-rs)
- [Exact Q4_0 Gemma 4 E2B GGUF on Hugging Face](https://huggingface.co/xbill9/gemma-4-E2B-it-qat-q4_0-exact-gguf)
- [llama.cpp](https://github.com/ggml-org/llama.cpp)
- [MediaWiki Action API](https://www.mediawiki.org/wiki/API:Main_page)
- [The codelab's original source](https://github.com/GoogleCloudPlatform/devrel-demos)

Hope you enjoyed it!
