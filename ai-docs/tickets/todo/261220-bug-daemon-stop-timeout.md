---
title: "Daemon Stop request times out — daemon_spawn_status_stop integration test fails"
category: bug
priority: high
related:
  261220-refactor-fastembed-qwen3-embedder: Phase 2 daemon gate cannot pass until this is understood; the failure is unrelated to the embedder change (reproduces on the pre-Phase-1 baseline)
---

# Daemon Stop request times out

## Background

`tests/integration.rs::daemon_spawn_status_stop` fails consistently:
the daemon becomes ready, answers `Status`, then the `Stop` request
times out after 5 s (`send_command`: "timed out waiting for daemon
response (5s per-message limit)").

Observed 2026-12-20 on three runs: in the full offline suite and
run alone, both with the default `wgpu` build and on the unmodified
baseline (verified via `git stash` during Phase 1 of
`261220-refactor-fastembed-qwen3-embedder`). Not a flake, not
embedder-related.

The `Stop` path reads correctly on inspection: `handle_request`
(`src/daemon.rs:94`) returns `DaemonResponse::Ok { message:
"stopping" }` with `shutdown = true`, and `ipc_loop` sends the
response before breaking (`src/daemon.rs:273`). `Status` over the
same FIFO transport works seconds earlier in the same test, so
transport setup and the service dispatcher are at least
partially functional. The failure is therefore somewhere between
"Stop request written" and "response read by client" — framing,
drain, dispatcher handling, or shutdown sequencing — and needs
instrumentation rather than a guess-fix.

## Ruled out

- **Embedder / Phase 1 changes** — reproduces identically on the
  pre-Phase-1 baseline.
- **Transport setup** — ready indicator appears; `Status` round-trip
  succeeds in the same test run.
- **Stale daemon state** — each run uses a fresh `tempfile::tempdir`
  git repo and daemon dir.

## Agenda

1. Reproduce with the daemon's stderr captured (currently piped but
   never read in the test) and timestamped: does `ipc_loop` see the
   Stop request? Does it forward to the service dispatcher? Does
   `send_response` succeed?
2. Check `read_message`/`write_message` framing in `src/ipc/unix.rs`
   for a case where the second request/response pair desyncs after
   a first successful round-trip (e.g. partial drain in
   `send_command` step 4a, or a leftover Progress frame).
3. Check the service dispatcher: does the `Stop` arm (`handle_request`
   + shutdown propagation in `src/daemon.rs::run`) block on a
   channel join or pending task before the response is written, or
   does `ipc_loop`'s break wait on something the test's 5 s
   deadline doesn't cover?
4. Decide fix vs. test-tolerance: if the daemon genuinely drops
   Stop under some state, fix the daemon; only if the daemon is
   proven correct and the 5 s deadline is simply tight on a loaded
   machine, consider raising the test's per-message timeout (with
   evidence, not as a first resort).

## Non-goals

- Fixing the embedder or any Phase 2/3 work of
  `261220-refactor-fastembed-qwen3-embedder` — this investigation
  is independent; Phase 2's daemon gate stays blocked until it
  lands or is shown to be a test-only artifact.
- Windows IPC (`src/ipc/windows.rs`) — this failure is macOS/unix
  FIFO; port the fix only if the root cause is shared.
