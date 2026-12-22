---
summary: Build profiles (wgpu/ort-cpu), offline vs network test commands, and manual smoke-test protocol.
---

# Testing

## Build Profiles

Exactly one embedding backend must be enabled at compile time; the two features are mutually exclusive:

- `wgpu` (default): `cargo build` — `burn` with the GPU (`wgpu`) backend.
- `ort-cpu`: `cargo build --no-default-features --features ort-cpu` — `ort` (ONNX Runtime) CPU-only build.

Do not enable both features or neither; the build requires exactly one.

## Test Commands

- Default offline suite: `CARGO_DEBRIEF_SKIP_NETWORK=1 cargo test` — skips the network integration tests and needs no model download.
- Full suite: `cargo test` — additionally runs the network integration tests, which download the embedding model (~130MB) on first use and cache it under the platform data dir (see `ai-docs/manuals/testing.local.md` on machines that have one; the cache path convention is `dirs::data_dir()/debrief/models/<model>/<backend>/`).

## Test Layers

| Layer | Location |
|---|---|
| Unit | `src/*.rs` (`#[cfg(test)]` modules in each source file) |
| Offline integration | `tests/integration.rs`, `tests/integration_multi_language_sources.rs` |
| Network integration | `tests/integration_network.rs` (requires model download; skipped when `CARGO_DEBRIEF_SKIP_NETWORK=1`) |

Run the offline suite by default. Run the network suite explicitly when a change touches embedding, model loading, or search quality.

## Smoke Test

For end-to-end verification against real codebases, follow the manual protocol in `ai-docs/smoke-test.md`.

## Debug Environment Variable

- `CARGO_DEBRIEF_NO_DAEMON=1` — disables the background daemon, forcing the in-process service path. Use it to debug daemon/IPC issues in isolation.
