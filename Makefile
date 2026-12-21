# The multi-agent course builder (researcher, judge, content builder, orchestrator over A2A)
# in Rust on the official a2a-rs SDK, with every model call served by Gemma 4 on the
# local GPU through llama.cpp.

M ?= e2b
TOPICS = "the history of the Erie Canal" "how vaccines train the immune system" \
  "the basics of photosynthesis" "the French Revolution" "how TCP congestion control works" \
  "the life cycle of stars"

.PHONY: help build serve stop run smoke lint test check

help:
	@echo "make build          cargo build --release (five services and the smoke client)"
	@echo "make serve [M=e4b]  serve Gemma 4 E2B (default) or E4B on :8080 in the background"
	@echo "make stop           stop llama-server and the five services"
	@echo "make run            build, then start the four agents and the web app (http://localhost:8000)"
	@echo "make smoke          with make run going: six course requests, scored by code"
	@echo "make lint | test | check"

build:
	cargo build --release

serve:
	mkdir -p logs
	$$(command -v setsid) nohup ./serve.sh $(M) > logs/server-$(M).log 2>&1 < /dev/null &
	@for i in $$(seq 120); do curl -sf localhost:8080/health >/dev/null && echo "gemma-4-$(M) up on :8080" && exit 0; sleep 1; done; echo "server not up, see logs/server-$(M).log"; exit 1

stop:
	-fuser -k 8000/tcp 8001/tcp 8002/tcp 8003/tcp 8004/tcp
	-pkill -x llama-server

run: build
	GEMMA_MODEL=gemma-4-$(M) ./run_local.sh

smoke:
	target/release/smoke $(TOPICS)

lint:
	cargo fmt --check
	cargo clippy --release --all-targets -- -D warnings
	bash -n serve.sh run_local.sh

test:
	cargo test --release

check: lint test
