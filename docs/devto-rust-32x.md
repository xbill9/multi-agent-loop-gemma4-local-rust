---
title: "An ADK Agent Loop in Rust: 32x Less Memory, Same Wait for Gemma 4"
published: false
description: "A four-agent ADK app rewritten in Rust on the A2A SDK went from 1,953 MB of memory to 60.4 MB on the same laptop. Six courses took 831 seconds in Rust and 827 in Python, because Gemma 4 is 98% to 99% of the time. Where the memory was, and how to port one agent at a time."
tags: rust, adk, gemma, a2a
cover_image: https://raw.githubusercontent.com/xbill9/multi-agent-loop-gemma4-local-rust/main/docs/devto-cover.319780be.jpg
---

Rewriting a four-agent ADK app in Rust took its memory from 1,953 MB to 60.4 MB on the same laptop. The work it does takes as long as before: six courses in 831 seconds with Rust and 827 with Python, because nearly all of that time is Gemma 4 generating text on the integrated GPU.

So the rewrite buys memory. On a laptop that matters, because the model, the GPU, the browser and the agents all share the same RAM. Here the Python agents take almost 2 GB of it, next to a 2.6 GB model file.

You can also get most of the saving without rewriting everything. The agents talk A2A, so a Rust agent can replace a Python one while the ADK orchestrator stays as it is. This article covers where the memory was, what the Rust version looks like, and what happened when the two were mixed.

https://github.com/xbill9/multi-agent-loop-gemma4-local-rust

---

#### The App

It is the course creator from Google's ADK codelab. You type a topic, a researcher searches Wikipedia, and a judge passes the research or sends it back with feedback, for up to three rounds. A content builder then writes the course. Four agents and a web app make five services, and every model call goes to Gemma 4 E2B on the laptop's Iris Xe GPU through llama.cpp.

Both editions use the same prompts, the same web page and the same model server.

---

#### The Same Six Topics, Twice

| | Python, ADK | Rust |
| :--- | ---: | ---: |
| Memory, five services | 1,953 MB | 🥇 **60.4 MB** |
| One agent, start to ready | 1,534 ms | 🥇 **10 ms** |
| Six courses, total | 826.5 s | 831.1 s |
| Share of that spent in the model | 98.1% | 99.0% |
| Time outside the model, per course | 2.7 s | 1.4 s |
| Courses finished | 6 of 6 | 6 of 6 |

Rust halves the time spent outside the model, and that saves 1.3 seconds on a course that takes over two minutes. Single topics went either way: photosynthesis was 46.8 seconds faster in Python, and TCP congestion control was 30.5 seconds faster in Rust. The model writes a different amount each time, and that decides the wait.

---

#### Where the 1.9 GB Was

The researcher, judge and content builder hold 1,608 MB between them, 82% of the Python total. Those are the three agents that call the model, and they do it through LiteLLM. Loading libraries into a fresh `python3` shows what each one brings:

| Loaded into a new process | Memory |
| :--- | ---: |
| Nothing | 10.8 MB |
| ADK's `LlmAgent` | 100.2 MB |
| `litellm` | 289.7 MB |
| ADK's agent and LiteLLM together | 366.1 MB |

Each agent is its own process, so the app loads all of that three times. The fourth agent, the orchestrator, calls no model and holds 218 MB.

The Rust agents reach the same model server with a plain HTTP client. Each one holds between 10.9 and 13.2 MB.

---

#### The Loop Is a `for` Loop

ADK builds this from a `LoopAgent` with an escalation checker, inside a `SequentialAgent`. In Rust it is a loop with a `break`. Here it is with the progress messages, logging and test switch left out:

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

`researcher`, `judge` and `builder` are remote agents, and each `ask` is one A2A message. The whole state of a run is the `rounds` vector. When an agent fails, the `?` ends the run with an error that names it.

The loop does its job. In a run where the first round was made to fail with "Add specific dates, the key people involved, and figures with numbers", the researcher changed its search:

```plaintext
search_wikipedia query="history of the Erie Canal"
search_wikipedia query="history of the Erie Canal specific dates and figures"
```

The judge passed the second round.

---

#### Two Settings That Keep a 2B Model on Track

**Require the first search.** Told only in its instructions to search first, Gemma 4 E2B skipped the search on 2 of 6 topics in [the Python edition's tests](https://github.com/xbill9/multi-agent-loop-gemma4-local). The Rust researcher sends `tool_choice: "required"` on its first call, and it searched on all six.

**Give the judge a schema.** The judge's request carries a JSON schema that allows `pass` or `fail`, and llama.cpp holds the model to it. All six verdicts parsed.

---

#### Port One Agent at a Time

Every agent publishes an A2A card, and the caller needs only its address. That makes the language of each agent a separate decision. Both mixes finished the Erie Canal course, and the Python orchestrator also took the Rust agents through a forced second round:

| Orchestrator and web app | Researcher, judge, builder | Course | Memory |
| :--- | :--- | ---: | ---: |
| Python | Python | 142.0 s | 1,953 MB |
| Rust | Python | 136.9 s | not measured |
| **Python** | **Rust** | 128.1 s | **404 MB** |
| Rust | Rust | 141.4 s | 60.4 MB |

The third row is the one to try first. The ADK orchestrator is unchanged and points at three Rust agents through the environment variables it already reads:

```bash
export RESEARCHER_AGENT_CARD_URL=http://localhost:8001/.well-known/agent-card.json
export JUDGE_AGENT_CARD_URL=http://localhost:8002/.well-known/agent-card.json
export CONTENT_BUILDER_AGENT_CARD_URL=http://localhost:8003/.well-known/agent-card.json
```

That removes 79% of the memory and keeps ADK's sessions and tooling around the loop.

---

#### What ADK Expects From the Other Side

A2A carries the messages. Two ADK habits decide whether the agents understand each other, and both only show up in a mixed run.

**ADK expects a remote agent to remember.** On the first round it sends the whole conversation. After that it sends only what is new since that agent's last reply, along with the `contextId` the agent returned. An agent that keeps no history gets the judge's feedback in round 2 without the request it belongs to. So the Rust agents keep the earlier turns of each context and put them in front of the new message:

```rust
fn recall(&self, context_id: &str, text: &str) -> String {
    let held = self.0.lock().expect("memory lock");
    match held.iter().find(|(id, _)| id == context_id) {
        Some((_, past)) => format!("Earlier in this conversation:\n{past}\n\nNow:\n{text}"),
        None => text.to_string(),
    }
}
```

**ADK replies can include the model's reasoning.** It arrives as a text part ahead of the answer, marked in the part's metadata:

```plaintext
{"text": "Thinking Process: ...", "metadata": {"adk_thought": true}}
{"text": "{\"status\": \"fail\", \"feedback\": \"...\"}"}
```

A client that joins every text part gets a verdict that no longer parses as JSON, and the loop runs an extra round. The Rust client drops the marked parts before it reads the reply.

Both rules hold for an A2A agent in any language that works with ADK.

---

#### Run It

You need a Vulkan build of [llama.cpp](https://github.com/ggml-org/llama.cpp), a Rust toolchain with edition 2024, and [the Gemma 4 E2B model file](https://huggingface.co/xbill9/gemma-4-E2B-it-qat-q4_0-exact-gguf).

```bash
make serve      # Gemma 4 E2B on :8080
make run        # build, then the four agents and the web app
make smoke      # in a second terminal: six topics, scored by code
```

Then open http://localhost:8000 and type a topic:

![The finished course page: a table of contents on the left and the Erie Canal course on the right](https://raw.githubusercontent.com/xbill9/multi-agent-loop-gemma4-local-rust/main/docs/ui-erie-canal-course.jpg)

---

#### So, Which One?

- **Stay with ADK in Python** while the agents are still changing, or when memory is plentiful. Sessions, callbacks and a developer API come with it, and the courses arrive just as fast.
- **Port the agents that call the model** when memory is short. They hold 82% of it.
- **Go all Rust** when the app has to start at once or fit in a small space. The price is writing the A2A wiring yourself: 416 lines here with its tests, shared by all four agents.

---

#### Summary

The goal of this article was to rewrite the ADK research and judge loop in Rust and compare the two on one laptop. The key to the solution was A2A, which let each agent be replaced behind the same card. The results were:

- 🟢 Memory for the five services went from 1,953 MB to 60.4 MB.
- 🟢 The three agents that load LiteLLM held 82% of the Python total.
- 🟢 Rust and Python agents finished a course together in both directions.
- ⚠️ Six courses took 831.1 seconds in Rust and 826.5 in Python. Course time follows the model and the GPU.
- ⚠️ A Rust agent working with ADK has to remember each `contextId`, and a client has to skip parts marked `adk_thought`.

Scope: one laptop with a Core i7-1360P, Iris Xe and 15 GiB of memory, llama.cpp `7182ef7` with Vulkan, Gemma 4 E2B exact Q4_0 at its default sampling settings, google-adk 2.17.1, LiteLLM 1.114.1, a2a-sdk 1.4.1 and `rustc` 1.100.1, on 2026-12-22. Each edition ran six topics once for the timings, and each row of the mixing table is one Erie Canal course. Memory is resident memory summed over the services, read after six courses for Python (1,942 MB after one) and after one course for Rust and for the mix. It counts shared library pages once per process; the model server is left out because both editions share it. Startup is the median of five starts of the judge. The six Rust timings and the startup times were taken before the agents gained their context memory, which the all-Rust app does not draw on. The scores check that a course has a title and sections, and leave its facts unchecked. The app runs on the laptop only; there is no hosted deployment.

The strategy for moving an ADK agent loop to Rust was validated with an incremental step by step approach.

---

#### References

- [multi-agent-loop-gemma4-local-rust on GitHub](https://github.com/xbill9/multi-agent-loop-gemma4-local-rust)
- [multi-agent-loop-gemma4-local: the Python edition](https://github.com/xbill9/multi-agent-loop-gemma4-local)
- [multi-agent-loop: the ADK codelab and its code](https://github.com/xbill9/multi-agent-loop)
- [The A2A Rust SDK](https://github.com/a2aproject/a2a-rs)
- [The codelab's original source](https://github.com/GoogleCloudPlatform/devrel-demos)
- [Exact Q4_0 Gemma 4 E2B GGUF on Hugging Face](https://huggingface.co/xbill9/gemma-4-E2B-it-qat-q4_0-exact-gguf)

Hope you enjoyed it!
