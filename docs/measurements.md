# Measurements

**Current figure (Ubuntu GNOME test machine, 29-12):** 107 MB private, 0.15% idle CPU. The memory target is 100 MB private (set 29-12).

- OS: Ubuntu 26.04.1 LTS (x86_64)
- Kernel: 7.3.8-1-t2-resolute
- CPU: Intel(R) Core(TM) i9-9880H CPU @ 2.30GHz
- Date: 2026-12-29
- Tool: `/proc/<pid>/smaps_rollup` (Pss, Private_Clean + Private_Dirty) and `/proc/<pid>/stat` (utime + stime), summed over the Intend process tree including WebKit children.
- Idle run: 5 s warm-up, 20 s sample; build release (`src-tauri/target/release/intend`); display `:97`.
- Capture latency: `intend --capture` to shown and focused capture window, debug-only stderr marker (no capture text), 10 attempts; latency build debug (`src-tauri/target/debug/intend`).
- Short run: shorter than the 60 s warm-up, 300 s sample and 30 attempts of a full measurement.

| State | Processes | Idle CPU (% of one core) | Pss (MiB) | Private Clean+Dirty (MiB) |
| --- | ---: | ---: | ---: | ---: |
| Strip only (day window closed) | 8 (WebKitNetworkPr, WebKitWebProces, bwrap, glycin-image-rs, intend) | 0.10 | 387.5 | 258.9 |
| Day closed (tray only) | 8 (WebKitNetworkPr, WebKitWebProces, bwrap, glycin-image-rs, intend) | 0.30 | 347.5 | 231.9 |

| Capture latency | Attempts | Failures | Min (ms) | p50 (ms) | p95 (ms) | Max (ms) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Warm invocation (running app) | 10 | 0 | 154.6 | 159.4 | 193.7 | 193.7 |
| Cold launch (`--capture` starts app) | 10 | 0 | 1292.1 | 1365.4 | 1393.0 | 1393.0 |

## Destroy the day window when closed

A/B on one machine, same Xvfb (`:95`), same flags (`--warmup 5 --sample 20`, two runs each, runs agree within 2 MiB). Before is origin/main at 4794aee, after destroys the day window once its drafts are flushed and rebuilds it on demand. Release builds for idle, debug builds for latency.

| State | Build | Processes | Idle CPU (% of one core) | Pss (MiB) | Private Clean+Dirty (MiB) |
| --- | --- | ---: | ---: | ---: | ---: |
| Strip only (day closed) | before | 8 | 1.40 / 1.25 | 439.0 / 438.5 | 294.0 / 293.0 |
| Strip only (day closed) | after | 7 | 1.05 / 1.10 | 359.7 / 361.3 | 218.4 / 219.0 |
| Day closed (tray only) | before | 8 | 0.60 / 0.65 | 395.0 / 393.5 | 259.8 / 258.2 |
| Day closed (tray only) | after | 7 | 0.45 / 0.50 | 316.0 / 316.5 | 183.4 / 184.1 |

Strip only: about 80 MiB Pss and 75 MiB private saved (18%, 26%). The later 29-12 test-machine figure is 107 MB private at 0.15% idle CPU, against the 100 MB private target in `docs/03-Pilot.md`. Capture stays warm, so the next step for the target is sharing one WebKit web process between windows, not measured here.

| Capture latency (warm, 20 attempts, 2 runs each) | p50 (ms) | p95 (ms) | Max (ms) |
| --- | ---: | ---: | ---: |
| Before | 150.3 / 150.5 | 158.6 / 164.2 | 169.6 / 181.6 |
| After | 148.5 / 149.3 | 181.1 / 174.6 | 203.6 / 193.7 |

Cold launch (`--capture` starts the app), 10 attempts: p50 1225.8 ms before, 1064.3 ms after.
