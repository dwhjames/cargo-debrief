---
summary: Prescriptive contracts for chunkers, index serialization, embedder construction, and search scoring.
---

# Indexing Pipeline

## Serialization Contract

`Chunk`, `ChunkMetadata`, and `IndexData` are the shared serialization contract between the writer and every reader of the on-disk index (bincode).

- Any schema change to these types requires bumping `store::INDEX_VERSION` (currently `8`).
- `version` must remain the first serialized bincode field of `IndexData` so readers can reject stale indexes before decoding the rest.

## Chunker Invariants

- Chunkers always emit `embedding: None` and `origin: ChunkOrigin::Project`. Embedding and dependency tagging happen downstream; a chunker must never set either field itself.
- `derive_module_path` requires repo-relative paths; do not pass absolute paths.

## Extension Checklists

Adding a language chunker:

1. Implement the `Chunker` trait for the new language.
2. Wire the new variant into the `Language` enum.
3. Add dispatch for it in `src/chunker/mod.rs`.

Adding a new Rust AST item kind:

1. Update both passes in `src/chunker/rust.rs` (the item-discovery pass and the chunk-emission pass) so the kind is both found and chunked.

## Embedder Contract

- `service::build_embedder` is the sole embedder construction point. Never construct an embedder inline elsewhere.
- Model cache path convention: `dirs::data_dir()/debrief/models/<model>/<backend>/`, where `<backend>` is `burn/` or `ort/`.
- Adding a model architecture requires matching pooling and L2-normalization parity with the reference implementation, and verifying that `embed_batch` returns L2-normalized vectors.

## Search Scoring Contract

- Symbol-name boosts (`+0.3` for an exact match, `+0.1` for a prefix match) intentionally allow scores above `1.0`. Do not clamp scores to `1.0`.
- The dependency origin penalty (`-0.1`, applied after boosting) is a soft preference, not a filter; dependency chunks remain in results, ranked lower.

## Dependency Residue (Phase-3 Note)

`src/deps.rs` was removed in `4a494f3`. `ChunkOrigin::Dependency` remains in the schema as residue until `260409-epic-multi-language-sources` Phase 3 introduces `.debrief/deps/<key>.bin`.
