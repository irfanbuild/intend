#!/usr/bin/env bash
# Measure Intend idle CPU/memory and capture latency on Linux.
# See scripts/measure/measure.py for the sampler.
# Common flags:
#   --quick                    warm-up 2 s, sample 5 s, 5 latency attempts
#   --warmup SECONDS           warm-up before sampling (default 60)
#   --sample SECONDS           idle sample window (default 300)
#   --attempts N               capture latency attempts (default 30)
#   --scenarios strip,strip-hover,day-closed
#   --binary PATH              binary under test (default release, else debug)
#   --latency-binary PATH      debug binary with the capture-ready marker
#   --latency-mode warm|cold|both|none
#   --no-latency
#   --out PATH                 markdown output (default docs/measurements.md)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
PYTHON="${PYTHON:-python3}"

if ! command -v "$PYTHON" >/dev/null 2>&1; then
  echo "python3 is required" >&2
  exit 1
fi

if [[ -z "${DISPLAY:-}" ]]; then
  if command -v xvfb-run >/dev/null 2>&1; then
    exec xvfb-run -a "$0" "$@"
  elif command -v Xvfb >/dev/null 2>&1; then
    display=":98"
    Xvfb "$display" -screen 0 1920x1200x24 -ac +extension GLX +render -noreset >/dev/null 2>&1 &
    xvfb_pid=$!
    trap 'kill "$xvfb_pid" 2>/dev/null || true' EXIT
    for _ in $(seq 1 50); do
      [[ -S "/tmp/.X11-unix/X${display#:}" ]] && break
      sleep 0.1
    done
    export DISPLAY="$display"
  else
    # Fall back to an already running display (for example Xvfb :99 in CI).
    for socket in /tmp/.X11-unix/X*; do
      [[ -S "$socket" ]] || continue
      candidate=":${socket##*X}"
      if command -v xdpyinfo >/dev/null 2>&1 && xdpyinfo -display "$candidate" >/dev/null 2>&1; then
        export DISPLAY="$candidate"
        break
      fi
    done
    if [[ -z "${DISPLAY:-}" ]]; then
      echo "no display: set DISPLAY or install Xvfb/xvfb-run" >&2
      exit 1
    fi
  fi
fi

binary=""
latency_binary=""
default_release="$ROOT/src-tauri/target/release/intend"
default_debug="$ROOT/src-tauri/target/debug/intend"
prev=""
for arg in "$@"; do
  if [[ "$prev" == "--binary" ]]; then binary="$arg"; fi
  if [[ "$prev" == "--latency-binary" ]]; then latency_binary="$arg"; fi
  prev="$arg"
done

if [[ -n "$binary" ]]; then
  idle_bin="$binary"
elif [[ -x "$default_release" ]]; then
  idle_bin="$default_release"
elif [[ -x "$default_debug" ]]; then
  idle_bin="$default_debug"
else
  echo "no built binary found; run npm run tauri build or cargo build first" >&2
  exit 1
fi

if [[ -n "$latency_binary" ]]; then
  latency_bin="$latency_binary"
elif [[ -x "$default_debug" ]]; then
  latency_bin="$default_debug"
else
  latency_bin="$idle_bin"
fi

PYTHONDONTWRITEBYTECODE=1 "$PYTHON" "$ROOT/scripts/measure/measure.py" \
  "$@" --binary "$idle_bin" --latency-binary "$latency_bin"
