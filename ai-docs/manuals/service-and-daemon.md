---
summary: Prescriptive contracts for DebriefService RPITIT boundary, 3-layer config writes, and daemon/IPC wiring.
---

# Service and Daemon

## Crate Boundary

Declare all domain modules in `src/lib.rs`, not `src/main.rs`, so offline and network integration tests share the public crate surface.

## DebriefService Contract

- `DebriefService` deliberately uses RPITIT (return-position `impl Trait` in traits) instead of `async-trait`. It is non-object-safe by choice; do not "fix" this by switching to `async-trait` or boxing.
- Every method accepts `project_root: &Path` as its first argument.
- `InProcessService` is zero-sized and loads config per call without caching. Do not add cached config state to it.

## Adding a Service Operation

Follow this checklist in order:

1. `src/ipc/protocol.rs` — add the request/response variant.
2. `src/daemon.rs` — add the handler arm.
3. `DaemonClient` impl — add the client method.
4. `Service` — add the try-daemon-then-fallback arm.
5. `src/main.rs` — add the CLI dispatch.

## Phase-1 Multi-Language Fallback Policy

`DaemonClient` methods for `add`, `sources`, `remove`, and `rebuild-index --source` deliberately bail so that `Service` falls back to `InProcessService` until Phase 3 extends the IPC protocol to carry these operations.

## Daemon Workspace-Binding Caveat

Although the `DebriefService` trait docs anticipate multi-workspace serving, the current daemon binds to its startup workspace and `DaemonClient` ignores `_project_root`. Do not assume a running daemon serves other workspaces.

## Config Persistence and Merge Rules

- Writers MUST use `load_layer_single` -> mutate -> `save_config`. Never use `load_config` for writing, because it collapses all 3 layers into one merged view and would bake lower-layer values into the wrong file.
- Source registration writes ONLY to the project-level config (`.debrief/config.toml`), never to the global or local layer.
- `DependencyConfig.exclude` intentionally overlay-replaces lower layers rather than merging lists. This is deliberate, not a bug.
- Adding any field to `Config` requires updating `Config::merge`; a field that `merge` ignores silently drops the lower-layer value.

## Git Worktree `.git`-File Limitation

`config::find_git_root`, `daemon::daemon_dir`, and `service::index_path` check `.git` with `.is_dir()`, so they return `None` inside git worktrees/submodules where `.git` is a file (referenced by the `src/config.rs` errors). This differs from `git::find_git_root`, which checks `.exists()`. Keep this asymmetry in mind before "unifying" the helpers.
