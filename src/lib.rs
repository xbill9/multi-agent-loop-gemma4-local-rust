//! Rust edition of the multi-agent course builder: researcher, judge and
//! content builder as A2A v1.0 agents on the official `a2a-rs` SDK, an
//! orchestrator that loops research and judging over A2A, and a web app.
//! Every model call goes to Gemma 4 on llama.cpp's OpenAI-compatible server.

pub mod a2a_util;
pub mod gemma;
pub mod pipeline;
pub mod wiki;

/// Env var with a default; an empty value counts as unset.
pub fn env_or(key: &str, default: &str) -> String {
    std::env::var(key)
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| default.to_string())
}

/// Logging to stderr, `RUST_LOG` filter, `info` by default.
pub fn init_tracing() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()),
        )
        .init();
}
