# Multi-Agent Course Builder in Rust over A2A, Local Gemma 4 Edition

The four agents of [multi-agent-loop-gemma4-local](https://github.com/xbill9/multi-agent-loop-gemma4-local) (researcher, judge, content builder, and an orchestrator that loops research and judging, then builds a course), written in Rust on the official A2A SDK crates from [a2a-rs](https://github.com/a2aproject/a2a-rs). Every model call goes to Gemma 4 E2B served by llama.cpp on the local machine. No Python, no ADK, no cloud project and no API key.

Measured on host `pika`: Core i5-1340P, Iris Xe, 8 GiB, llama.cpp `7182ef7` Vulkan build, a2a-lf 0.4.4, a2a-server-lf 0.6.1, a2a-client-lf 0.3.1, rustc 1.100.1, 2026-12-21.

---

#### Findings

**All six test topics produce a course end to end** (`make smoke`): every course has an H1 title and 3 to 6 H2 sections, the researcher searched Wikipedia in every round, and every judge reply was a valid JSON verdict. The same flow works in the browser: a topic typed at http://localhost:8000 shows the researcher, judge and writer steps, then the course page.

| Topic | Rounds | Last verdict | Seconds | Builder prompt tokens | H2 sections |
| :--- | ---: | :--- | ---: | ---: | ---: |
| the history of the Erie Canal | 3 | fail | 415.5 | 3,056 | 5 |
| how vaccines train the immune system | 1 | pass | 232.4 | 1,438 | 5 |
| the basics of photosynthesis | 1 | pass | 283.1 | 1,890 | 6 |
| the French Revolution | 1 | pass | 274.7 | 1,545 | 4 |
| how TCP congestion control works | 1 | pass | 239.3 | 1,375 | 5 |
| the life cycle of stars | 1 | pass | 233.3 | 1,173 | 3 |

**The judge passed 5 of 6 topics on the first round; the Erie Canal failed all three rounds**, in this run and in an earlier single run, each time asking for more engineering and labor detail, so the builder wrote from the third round's research. One-round runs took a median 239.3 seconds (232.4 to 283.1). Raw rows, courses included: `results/smoke-irisxe.jsonl`.

**On this iGPU, E2B generates 17 tokens per second** (llama-server's own timing), so the run time is the model's.

**On faster hardware the same agents finish in seconds, and their memory stays put.** Later runs of the same six topics, compared with the Python edition on the same machine (2026-12-22 and 2026-12-23, google-adk 2.17.1, a2a-sdk 1.4.1, A2A protocol 1.0 in both editions):

| Host | Edition | Six courses | Five services after six courses |
| :--- | :--- | ---: | ---: |
| `yoga9i`, i7-1360P, Iris Xe | Rust | 825.7 s | 63.0 MB |
| `yoga9i`, i7-1360P, Iris Xe | Python | 826.5 s | 1,953 MB |
| `gpu`, RTX 3050 OEM, two passes | Rust | 109.6 s, 128.0 s | 60.9 MB |
| `gpu`, RTX 3050 OEM, two passes | Python | 150.5 s, 128.2 s | 2,030 MB |

**The first course after a start spends a median 12.3 s outside the model in Python and 1.0 s in Rust** (five fresh starts each on the RTX 3050); the second course spends 0.7 s and 0.5 s. ADK loads LiteLLM on each agent's first model call. Loading it at startup cut Python's first course to 3.0 s, added 3 s to startup and left memory at 2,011 MB. On this host the judge passed 25 of 25 Python courses and 21 of 23 Rust courses (Fisher's exact p = 0.22). Scripts: `bench/`; statistics: `docs/evidence/audit-3050.txt`, `docs/evidence/stat_audit.json`. Rows: `results/coldstart-3050.jsonl`, `results/preload-pss-3050.jsonl`, `results/smoke-irisxe-yoga9i-current.jsonl`, `results/smoke-irisxe-yoga9i-python.jsonl`, `results/smoke-3050*.jsonl`; arithmetic: `docs/evidence/compare-3050.txt`.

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

`serve.sh e2b [3050|1650ti|irisxe]` picks the hardware: `3050` (CUDA on an 8 GB RTX 3050 OEM with the QAT drafter) when `nvidia-smi` names a 3050, `1650ti` (CUDA on a 4 GB GTX 1650 Ti with the QAT drafter, as in the Python edition, not run with this repo) for any other NVIDIA card, else `irisxe` (Vulkan on an Intel iGPU, flash attention off). Override `LLAMA_SERVER_BIN` and `MODEL_PATH` if your files live elsewhere.

```bash
make serve      # Gemma 4 E2B on :8080
make run        # build, then researcher :8001, judge :8002, builder :8003, orchestrator :8004, web :8000
make smoke      # in a second terminal: six course requests through the web app, scored by code
make stop       # stop llama-server and the five services
make check      # fmt, clippy -D warnings, unit tests
```

Open http://localhost:8000 and ask for a course. Logs are in `logs/`. Orchestrator switches: `BUILDER_CONTEXT=full|final|final_feedback` (how much of the run the builder reads), `JUDGE_FAIL_FIRST=1`, `MAX_ROUNDS`.

---

#### License

Apache 2.0. The frontend comes from [GoogleCloudPlatform/devrel-demos](https://github.com/GoogleCloudPlatform/devrel-demos) by way of multi-agent-loop.
