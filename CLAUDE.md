# CLAUDE.md

Rust sibling of `~/multi-agent-loop-gemma4-local` (the ADK 2.0 + A2A course builder on Gemma 4 E2B): the same four agents and the same web frontend, written in Rust on the official A2A SDK crates. Every model call goes to llama.cpp's OpenAI-compatible server on :8080. No ADK, no Python.

## Commands

`make check` (fmt, clippy `-D warnings`, unit tests), `make serve [M=e4b]`, `make run` (builds, then starts all five services), `make smoke` (needs `make run` going; six topics through :8000, scored by code), `make stop`.

## Layout

- `src/lib.rs` modules: `gemma` (chat completions, retry on an empty turn), `wiki` (the researcher's one tool), `a2a_util` (serve a handler as an A2A agent; `Remote` to call one), `pipeline` (pure orchestration logic and course scoring; the unit tests live here).
- `src/bin/`: `researcher` 8001, `judge` 8002, `content_builder` 8003, `orchestrator` 8004, `web` 8000, `smoke`. llama-server 8080.
- A2A crates: `a2a-lf` as `a2a`, `a2a-server-lf` as `a2a_server`, `a2a-client-lf` as `a2a_client` (github.com/a2aproject/a2a-rs). Agents serve JSON-RPC at `/jsonrpc`, HTTP+JSON at `/rest`, card at `/.well-known/agent-card.json`; `Remote::connect` takes the base URL.
- Every reply is text plus an optional data part. Counts the smoke test scores (searches, verdicts, builder prompt tokens) travel in data parts, never parsed from prose or logs. Data parts round-trip as protobuf `Struct`: integers arrive as floats, read them with `as_f64`.
- Mixing with the ADK edition works both ways. `a2a_util` keeps the earlier turns of each `contextId` (`Memory`), because ADK's `RemoteA2aAgent` sends only what is new since the agent's last reply; `message_reply` skips text parts tagged `adk_thought`. ADK agents' base URL is `http://localhost:<port>/a2a/agent`.
- The researcher's first model call per request uses `tool_choice: "required"`; this replaces the ADK edition's `search_first` callback. After 3 searches it gets `"none"`.
- The judge's output is constrained by a `json_schema` response format (`pipeline::verdict_schema`).
- Orchestrator switches: `BUILDER_CONTEXT=full|final|final_feedback`, `JUDGE_FAIL_FIRST=1`, `MAX_ROUNDS`.
- `frontend/` is the Python edition's `app/frontend`, unchanged; `web` keeps its `/api/chat_stream` NDJSON contract and adds a `run` record to the result line.

## Hardware

`serve.sh e2b [3050|1650ti|irisxe]`: `3050` (CUDA, 8 GB RTX 3050 OEM, paths from the gemma4-dev 3050 OEM `tpu.env`; not run with this repo yet) is picked by GPU name; `1650ti` (CUDA, QAT drafter, paths from the gemma4-dev 1650 Ti `tpu.env`) is used for any other card when `nvidia-smi` exists, else `irisxe` (Vulkan build of llama.cpp `7182ef7`, `-fa 0`, E2B only). Host `pika` (i5-1340P, Iris Xe, 8 GiB) has no NVIDIA GPU.

## Rust

Edition 2024. Keep dependency versions at the latest release; never pin one lower than `Cargo.lock` has.
