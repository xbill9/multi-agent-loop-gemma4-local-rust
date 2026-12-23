---
title: "Rust Saves You Memory. Speed Is Driven by the Underlying Model"
published: false
description: "A four-agent ADK app rewritten in Rust on the A2A SDK went from 1,953 MB of memory to 63.0 MB on the same laptop, and the courses took just as long. Moving the model to an RTX 3050 made them 7 times faster. Where the memory was, and how to port one agent at a time."
tags: rust, adk, gemma, a2a
cover_image: https://raw.githubusercontent.com/xbill9/multi-agent-loop-gemma4-local-rust/main/docs/devto-cover.319780be.jpg
---

Rewriting a four-agent ADK app in Rust took its memory from 1,953 MB to 63.0 MB on the same laptop. The work it does takes as long as before: six courses in 826 seconds with Rust and 827 with Python, because nearly all of that time is Gemma 4 generating text on the integrated GPU. Serving the same model from an RTX 3050 made the same Rust app 7 times faster.

So the rewrite buys memory and a fast first request, and the model and its GPU set the speed after that. On a laptop that matters, because the model, the GPU, the browser and the agents all share the same RAM. Here the Python agents take almost 2 GB of it, next to a 2.6 GB model file.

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
| Memory, five services | 1,953 MB | 🥇 **63.0 MB** |
| One agent, start to ready | 1,551 ms | 🥇 **6 ms** |
| Six courses, total | 826.5 s | 825.7 s |
| Share of that spent in the model | 98.1% | 99.0% |
| Time outside the model, per course | 2.7 s | 1.4 s |
| Courses finished | 6 of 6 | 6 of 6 |

The time outside the model differs by 1.3 seconds on a course that takes over two minutes, and Python's figure includes a slow first course, covered in the next section. Single topics went either way: the life cycle of stars was 28.9 seconds faster in Python, and TCP congestion control was 23.7 seconds faster in Rust. The model writes a different amount each time, and that decides the wait.

---

#### The Same App on a Faster GPU

The fair way to compare agent code is the time it controls: everything in a course except the model's own work. A faster GPU makes that time easier to see, so both editions also ran on a desktop with an 8 GB RTX 3050. Each was started fresh five times, in alternating order, and made two courses per start:

| RTX 3050, median of five starts | Python, ADK | Rust |
| :--- | ---: | ---: |
| Memory, five services | 2,029 MB | 🥇 **59.2 MB** |
| First course after a start, time outside the model | 12.3 s | 🥇 **1.0 s** |
| Second course, time outside the model | 0.7 s | 0.5 s |

The first course is where Rust is faster. Python took between 12.3 and 13.1 seconds there and Rust between 0.6 and 2.4, so the slowest Rust start beat the fastest Python one by almost 10 seconds. The cause is LiteLLM: ADK loads it on an agent's first model call, which costs about 3.9 seconds of processor time in each of the three agents that use it.

From the second course on, the two are within a few tenths of a second, on courses that take 16 to 36 seconds. The runs show no clear winner there.

**Can Python load LiteLLM at startup?** Yes, with one line. The first course then spent 3.0 seconds outside the model, the services took 10.3 seconds to come up where they had taken 7.3, and memory stayed at 2,011 MB. Preloading moves most of the wait and keeps the memory.

The Rust app averaged 19.8 seconds per course over twelve courses here, and 137.6 on the laptop. The agent code is the same on both, so that speedup of 7 times comes from the model server and its GPU.

---

#### Where the 1.9 GB Was

The researcher, judge and content builder hold 1,608 MB between them, 82% of the Python total. Those are the three agents that call the model, and they do it through LiteLLM. Loading libraries into a fresh `python3` shows what each one brings:

| Loaded into a new process | Memory |
| :--- | ---: |
| Nothing | 10.8 MB |
| ADK's `LlmAgent` | 100.2 MB |
| `litellm` | 289.7 MB |
| ADK's agent and LiteLLM together | 366.1 MB |

Each agent is its own process, so the app loads all of that three times. Putting the three agents in one process would share it, and that process would still start at 366.1 MB, 5.8 times the whole Rust app. The fourth agent, the orchestrator, calls no model and holds 218 MB.

The Rust agents reach the same model server with a plain HTTP client. Each of the five Rust services holds between 11.1 and 14.7 MB.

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

Every agent publishes an A2A card, and the caller needs only its address. That makes the language of each agent a separate decision. Every agent in both editions serves A2A protocol 1.0, which is what `a2a-sdk` 1.x gives an ADK agent. Both mixes finished the Erie Canal course, and the Python orchestrator also took the Rust agents through a forced second round:

| Orchestrator and web app | Researcher, judge, builder | Course | Memory |
| :--- | :--- | ---: | ---: |
| Python | Python | 142.0 s | 1,953 MB |
| Rust | Python | 130.4 s | 1,632 MB |
| **Python** | **Rust** | 128.1 s | **404 MB** |
| Rust | Rust | 141.4 s | 60.4 MB |

The third row is the one to try first. The ADK orchestrator is unchanged and points at three Rust agents through the environment variables it already reads:

```bash
export RESEARCHER_AGENT_CARD_URL=http://localhost:8001/.well-known/agent-card.json
export JUDGE_AGENT_CARD_URL=http://localhost:8002/.well-known/agent-card.json
export CONTENT_BUILDER_AGENT_CARD_URL=http://localhost:8003/.well-known/agent-card.json
```

That removes 79% of the memory and keeps ADK's sessions and tooling around the loop. Porting only the orchestrator and web app, the second row, removes 16%, because the three LiteLLM agents stay.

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

You need [llama.cpp](https://github.com/ggml-org/llama.cpp) built for your GPU (Vulkan for the Iris Xe, CUDA for the RTX 3050), a Rust toolchain with edition 2024, and [the Gemma 4 E2B model file](https://huggingface.co/xbill9/gemma-4-E2B-it-qat-q4_0-exact-gguf).

```bash
make serve      # Gemma 4 E2B on :8080
make run        # build, then the four agents and the web app
make smoke      # in a second terminal: six topics, scored by code
```

Then open http://localhost:8000 and type a topic:

![The finished course page: a table of contents on the left and the Erie Canal course on the right](https://raw.githubusercontent.com/xbill9/multi-agent-loop-gemma4-local-rust/main/docs/ui-erie-canal-course.jpg)

---

#### So, Which One?

- **Stay with ADK in Python** while the agents are still changing, or when memory is plentiful. Sessions, callbacks and a developer API come with it, and after the first course they arrive just as fast.
- **Port the agents that call the model** when memory is short. They hold 82% of it.
- **Go all Rust** when the app has to start at once or fit in a small space. The price is writing the A2A wiring yourself: 416 lines here with its tests, shared by all four agents.

---

#### Summary

The goal of this article was to rewrite the ADK research and judge loop in Rust and compare the two on a laptop and on a desktop GPU. The key to the solution was A2A, which let each agent be replaced behind the same card. The results were:

- 🟢 Memory for the five services went from 1,953 MB to 63.0 MB on the laptop, and from 2,029 MB to 59.2 MB on the RTX 3050 desktop.
- 🟢 The first course after a start spent 1.0 seconds outside the model in Rust and 12.3 in Python.
- 🟢 The three agents that load LiteLLM held 82% of the Python total.
- 🟢 Rust and Python agents finished a course together in both directions.
- 🟢 The RTX 3050 made the Rust app 7 times faster with the same agent code.
- ⚠️ Six courses on the laptop took 825.7 seconds in Rust and 826.5 in Python. Course time follows the model and the GPU.
- ⚠️ A Rust agent working with ADK has to remember each `contextId`, and a client has to skip parts marked `adk_thought`.

Scope: a laptop with a Core i7-1360P, Iris Xe and 15 GiB of memory, and a desktop with a Core i7-5820K and an RTX 3050 OEM. Both used llama.cpp `7182ef7`, the same Gemma 4 E2B exact Q4_0 file at its default sampling settings, google-adk 2.17.1, LiteLLM 1.114.1 and a2a-sdk 1.4.1, on 2026-12-22 and 2026-12-23. The desktop served the model through CUDA with flash attention, a larger context and a small drafter model, so the 7 times compares two whole setups; some supporting Python packages and the `rustc` release (1.100.1 and 1.99.1) also differ between the machines. Each edition ran six topics once on the laptop. The desktop table is one topic, the Erie Canal, and the 19.8-second average is two runs of the six topics. Time outside the model is the course's wall time minus the prompt and generation time that llama.cpp reports, so it includes the Wikipedia searches. Each row of the mixing table is one Erie Canal course. Memory is resident memory summed over the services, read after six courses on the laptop and two on the desktop, except in the mixing table, where the three rows with Rust services were read after one course. It counts shared library pages once per process; with those pages split between the processes, one start of each on the desktop measured 1,775 MB for Python and 46 MB for Rust. The model server is left out because both editions share it. Startup is the median of five starts of the judge. On the desktop the judge passed 25 of 25 Python courses and 21 of 23 Rust ones, a gap within chance at these counts (Fisher's exact test, p = 0.22); the two Rust misses ran out of rounds and still produced a course. The scores check that a course has a title and sections, and leave its facts unchecked. The app runs on local machines only; there is no hosted deployment.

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
