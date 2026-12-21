# Multi-Agent Course Builder in Rust over A2A, Local Gemma 4 Edition

The four agents of [multi-agent-loop-gemma4-local](https://github.com/xbill9/multi-agent-loop-gemma4-local) (researcher, judge, content builder, and an orchestrator that loops research and judging, then builds a course), written in Rust on the official A2A SDK crates from [a2a-rs](https://github.com/a2aproject/a2a-rs). Every model call goes to Gemma 4 E2B served by llama.cpp on the local machine. No Python, no ADK, no cloud project and no API key.

Measured on host `pika`: Core i5-1340P, Iris Xe, 8 GiB, llama.cpp `7182ef7` Vulkan build, a2a-lf 0.4.4, a2a-server-lf 0.6.1, a2a-client-lf 0.3.1, rustc 1.100.1, 2026-12-21.

---

#### Findings

**A course comes back end to end over four A2A hops.** One request, "the history of the Erie Canal", produced a 7,564-character course with an H1 title and 7 H2 sections in 524.1 seconds. The researcher searched Wikipedia in every round (1, 3 and 3 searches), and the judge returned a valid JSON verdict each round.

**The judge failed all three rounds of that run**, asking each time for more engineering and labor detail, so the builder wrote from the third round's research. The six-topic smoke run that measures how often this happens is in progress; its rows will go in `results/`.

**On this iGPU, E2B generates 17 tokens per second** (llama-server's own timing, first request), so a three-round run spends most of its time in the model.

---

#### Architecture

| Service | Port | What it does |
| :--- | ---: | :--- |
| `researcher` | 8001 | Calls Gemma with a `search_wikipedia` tool; the first call of each request uses `tool_choice: "required"` |
| `judge` | 8002 | Returns `{"status": "pass"\|"fail", "feedback": ...}`, constrained by a JSON schema response format |
| `content_builder` | 8003 | Writes a Markdown course from the research; reports its prompt tokens |
| `orchestrator` | 8004 | Calls no model: loops researcher → judge (at most 3 rounds) over A2A, then the builder |
| `web` | 8000 | The codelab's frontend, and `/api/chat_stream`, which streams the orchestrator's A2A task as NDJSON |
| llama-server | 8080 | Gemma 4 E2B, OpenAI-compatible API |

Each agent serves A2A v1.0 over JSON-RPC (`/jsonrpc`) and HTTP+JSON (`/rest`), with its card at `/.well-known/agent-card.json`. Every reply carries the text plus a JSON data part with the counts the orchestrator and the smoke test score (searches, verdicts, prompt tokens), so nothing downstream parses prose or logs.

---

#### Run It

You need llama.cpp and the Gemma 4 E2B exact Q4_0 GGUF ([xbill9/gemma-4-E2B-it-qat-q4_0-exact-gguf](https://huggingface.co/xbill9/gemma-4-E2B-it-qat-q4_0-exact-gguf), `gemma-4-E2B-it-q4_0-exact.gguf`, SHA-256 `419db9a6bf3bc15d770c85ccf9216827aa88c64fe8f3d72fbe5674f48efe2dc8`), and a Rust toolchain with edition 2024.

`serve.sh e2b [1650ti|irisxe]` picks the hardware: `1650ti` (CUDA on a 4 GB GTX 1650 Ti with the QAT drafter, as in the Python edition, not run with this repo) when `nvidia-smi` is present, else `irisxe` (Vulkan on an Intel iGPU, flash attention off). Override `LLAMA_SERVER_BIN` and `MODEL_PATH` if your files live elsewhere.

```bash
make serve      # Gemma 4 E2B on :8080
make run        # build, then researcher :8001, judge :8002, builder :8003, orchestrator :8004, web :8000
make smoke      # in a second terminal: six course requests through the web app, scored by code
make check      # fmt, clippy -D warnings, unit tests
```

Open http://localhost:8000 and ask for a course. Logs are in `logs/`. Orchestrator switches: `BUILDER_CONTEXT=full|final|final_feedback` (how much of the run the builder reads), `JUDGE_FAIL_FIRST=1`, `MAX_ROUNDS`.

---

#### License

Apache 2.0. The frontend comes from [GoogleCloudPlatform/devrel-demos](https://github.com/GoogleCloudPlatform/devrel-demos) by way of multi-agent-loop.
