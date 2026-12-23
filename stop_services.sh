#!/bin/bash
# Stop whatever listens on the five service ports (8000-8004) and wait until the ports are free.
PORTS='sport >= :8000 and sport <= :8004'
pids() { ss -ltnpH "$PORTS" | grep -oE 'pid=[0-9]+' | cut -d= -f2 | sort -u; }
P=$(pids); [ -z "$P" ] || kill $P 2>/dev/null
for i in $(seq 50); do [ -z "$(ss -ltnH "$PORTS")" ] && exit 0; sleep 0.1; done
P=$(pids); [ -z "$P" ] || kill -9 $P 2>/dev/null
sleep 0.5
[ -z "$(ss -ltnH "$PORTS")" ] || { echo "ports 8000-8004 still in use:"; ss -ltnpH "$PORTS"; exit 1; }
