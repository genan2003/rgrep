#!/usr/bin/env bash
PATTERN="error"
DATASET="../../../../usr/src/linux-headers-6.12.10-76061203/"

echo "Testing rgrep..."
/usr/bin/time -p ./target/release/rgrep "$PATTERN" "$DATASET" >/dev/null

echo "Testing GNU grep..."
/usr/bin/time -p grep -R "$PATTERN" "$DATASET" >/dev/null
