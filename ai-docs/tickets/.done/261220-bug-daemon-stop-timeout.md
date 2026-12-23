---
title: "Daemon Stop request times out — daemon_spawn_status_stop integration test fails"
category: bug
priority: high
completed: 2026-12-20
related:
  261220-refactor-fastembed-qwen3-embedder: Phase 2 daemon gate cannot pass until this is understood; the failure is unrelated to the embedder change (reproduces on the pre-Phase-1 baseline)
---

# Daemon Stop request times out

**Resolved (2026-12-20)** — root cause was client-side: `send_command`
(`src/ipc/unix.rs`) drained the response FIFO *after* writing the
request, so the daemon could answer before the drain finished and
the drain discarded (or partially discarded, desyncing framing) the
live response. Fix: open and drain the response FIFO *before*
writing the request. `daemon_spawn_status_stop` passes 10/10; new
regression test `daemon_multiple_status_round_trips` fails 3/3 on
the old ordering. This was the same root cause behind the user's
`daemon status` timeout against a warm daemon — not a separate
liveness issue, and not a blocking-op wedge in the daemon.

## Investigation

- **Repro with stderr captured:** manual CLI repro against a fresh
daemon (debug binary, stderr to a file) worked on the first attempt;
a 6-run loop with `CARGO_DEBRIEF_DAEMON_TIMEOUT=10` reproduced the
failure 4/6 times on Stop, including one
`message too large: 1800348283 bytes` — a garbage length prefix
proving the client read mid-stream bytes after a partial drain.
The daemon logged clean shutdowns and never errored, ruling out a
dispatcher/shutdown wedge.
- **Framing (`read_message`/`write_message`):** correct; all
  roundtrip unit tests pass. The desync came from the drain eating
  a prefix of a live message, not from the framing itself.
- **Race mechanics:** `poll_request` wakes as soon as data arrives
  (not after the 100 ms poll interval), so the daemon answers
  within ~1 ms of the client's write — before the client opens the
  resp FIFO and drains. The first round trip usually wins because
  the daemon is still starting up; subsequent round trips lose it
  often. Hence Status succeeds and Stop times out in the test, and
  any request against a warm daemon can time out in practice.
- **Fix decision:** reorder open+drain before the request write —
  the daemon cannot respond to a request it has not received, so
  drained bytes are provably stale. No timeout increase was needed;
  the daemon was correct. Removing the drain entirely was rejected
  (stale responses from crashed clients would be misread as live
  answers).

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

## Non-goals (as filed)

- Fixing the embedder or any Phase 2/3 work of
  `261220-refactor-fastembed-qwen3-embedder` — this investigation
  is independent; Phase 2's daemon gate stays blocked until it
  lands or is shown to be a test-only artifact.
- Windows IPC (`src/ipc/windows.rs`) — this failure is macOS/unix
  FIFO; port the fix only if the root cause is shared.
