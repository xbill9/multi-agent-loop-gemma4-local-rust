#!/bin/bash
# Start the four A2A agents and the web app on this machine. Every model call goes
# to Gemma 4 on llama-server at $GEMMA_API (start it first: make serve).
cd "$(dirname "$0")"
LOGS=$PWD/logs; mkdir -p "$LOGS"
BIN=$PWD/target/release
fuser -k 8000/tcp 8001/tcp 8002/tcp 8003/tcp 8004/tcp 2>/dev/null

export GEMMA_MODEL=${GEMMA_MODEL:-gemma-4-e2b}
export GEMMA_API=${GEMMA_API:-http://127.0.0.1:8080/v1}
curl -sf "${GEMMA_API%/v1}/health" >/dev/null || { echo "llama-server not answering at $GEMMA_API; run make serve"; exit 1; }

PIDS=()
start() {  # binary port
  PORT=$2 "$BIN/$1" > "$LOGS/$1.log" 2>&1 &
  PIDS+=($!)
}
wait_card() {
  for i in $(seq 60); do curl -sf "http://localhost:$1/.well-known/agent-card.json" >/dev/null && return; sleep 0.5; done
  echo "agent on :$1 did not come up; see logs/"; exit 1
}
start researcher 8001
start judge 8002
start content_builder 8003
for p in 8001 8002 8003; do wait_card $p; done
start orchestrator 8004
wait_card 8004
start web 8000
for i in $(seq 60); do curl -sf localhost:8000/ >/dev/null && break; sleep 0.5; done

echo "Researcher :8001  Judge :8002  Content builder :8003  Orchestrator :8004"
echo "Web app: http://localhost:8000   (model $GEMMA_MODEL at $GEMMA_API, logs in logs/)"
trap 'kill ${PIDS[*]} 2>/dev/null; exit' INT TERM
wait
