---
title: "Replace burn/ort embedding backends with fastembed Qwen3 (Metal)"
category: refactor
priority: high
related:
  260412-bug-search-score-saturation: root cause investigation — this ticket supersedes its Options A–D with a backend replacement
---

# Replace burn/ort embedding backends with fastembed Qwen3 (Metal)

## Goal

Embeddings come from a single backend — `fastembed` 8.0.0 running
`Qwen/Qwen3-Embedding-0.6B` on candle/Metal (CPU fallback) — behind the
existing `Embedder` seam, with the burn and ort-cpu backends removed.
This eliminates the NaN-embedding failure that saturated every search
score to `1.0000` (see `260412-bug-search-score-saturation`) and
retires the `wgpu` / `ort-cpu` feature split.

## Motivation

The root cause is not a fixable knob in the current stack: burn
0.21.0-pre.3 `Wgpu` produces NaN or corrupted embeddings at seq ≥ 512
(batch-shape dependent), and `anndists` maps NaN-norm vectors to
distance 0, so `search` returns score exactly `1.0000` with arbitrary
ranking. Option D (burn upgrade) is unproven; Options A–C (448 cap,
ort-cpu default, NaN guard) keep a broken backend or sacrifice
throughput. Both replacement candidates keep nomic v1.5 as ONNX/CPU
only — a GPU upgrade requires switching models. `fastembed` + Qwen3
was spiked and passed every gate (see Research):

- 0 non-finite at seq 448/511/512/600/768, batches 1/32/64, both
  devices; Metal↔CPU cos ≥ 0.999999, unit norms, dim 1024.
- Throughput: Metal 155.6 chunks/s short texts, 23.14 chunks/s at
  64×512-token (CPU F32 collapses to 0.99 chunks/s at long lengths).
- Search quality on this repo's real `RustChunker` output (305 chunks,
  18 hand-labeled queries, brute-force cosine, no boosting): file-level
  recall@5 18/18 under both bare and `Instruct:` variants; scores
  varied, well below 1.0 — no saturation.

## Spike evidence (2026-12-19)

Evaluated in an isolated crate outside this repo (not committed),
pinned to `fastembed = "=8.0.0"` features `["qwen3", "metal"]`,
`candle-core = "=0.11.0"`, `tokenizers = "1.0.0"`, model
`Qwen/Qwen3-Embedding-0.6B`, F32, Apple M4 Max. No `src/` changes.

**Correctness** (`max_length=1024`, so truncation cannot mask the
boundary; exact token counts via the model's `tokenizer.json`):
`Device::new_metal(0)` ok; warm loads CPU 1.84 s / Metal 0.46 s.
Metal vs CPU parity min cos 0.999999, 0 non-finite, unit norms, dim
1024. Length boundary: 0 non-finite at 448/511/512/600/768, batches
1/32/64, both devices; min cos(alone vs batch64) ≥ 0.999999. The burn
failure (57–64/64 NaN at 512, batch 64) does not reproduce. Throughput
(median of 3, batch 64): short texts Metal 155.6 vs CPU 9.72 chunks/s;
64×512-token Metal 23.14 vs CPU 0.99 chunks/s — CPU F32 collapses at
long lengths; Metal is the viable path.

**`max_length` ceiling.** `from_hf` accepts any `max_length` with no
validation against the config (only a special-token minimum check);
`config.max_position_embeddings` is 32768 and RoPE is computed
analytically from `seq_len`. Empirically, `max_length=8192` embeds
2048- and 4096-token texts finite and unit-norm. The practical
ceiling is dense-attention memory (no sliding window), not the API.

**Search quality.** Real `RustChunker` over `src/**/*.rs`: 305 chunks
from 18 files, embedded on Metal at `max_length=512`, batch 64
(12.84 s, 23.75 chunks/s, 0 non-finite). Token audit: 21/305 chunks
exceed 512 tokens (max 2,440; right-truncated, head preserved);
224/305 fit in ≤384, 19 in 513–1024, none in 1025–2048. Eighteen
hand-labeled queries, brute-force cosine only (no HNSW, no metadata
boosting — a floor for production search):

| variant | recall@5 strict | recall@5 file-only | MRR strict | MRR file-only |
|---|---|---|---|---|
| bare | 17/18 | 18/18 | 0.707 | 0.917 |
| `Instruct:` | 18/18 | 18/18 | 0.671 | 0.944 |

Scores varied, well below 1.0 — no saturation. The instructed prompt
rescues the one bare miss (`RustChunker::chunk`, rank 12 → 2) and
improves file-level MRR; bare keeps higher strict MRR. Prompt choice
is marginal. Most strict rank-2/3 results are file-correct but lose to
module-overview catch-alls or test functions — a chunking property,
not an embedding failure. The two largest chunks are single ~300-line
functions (`apply_incremental_updates` 2,440 tok,
`run_index_for_sources` 2,411 tok); the chunker has no oversized-
function splitting (only `MIN_METHOD_CHUNK_LINES = 5`, a minimum).

**Fastembed facts relevant to integration.** `Qwen3TextEmbedding::from_hf`
and `embed` are sync; `embed` groups texts by token length into
unpadded batches and returns L2-normalized `Vec<Vec<f32>>` (dim =
`hidden_size`, 1024); `embed` runs texts as given — no query/document
prefixes are added. Caching: first load downloads ~1.2 GB into the HF
cache (`HF_HUB_CACHE`); `get_cache_dir()` returns
`$FASTEMBED_CACHE_DIR` or a relative `.fastembed_cache`. Dependency
conflicts: fastembed pins `ort =2.0.0-rc.15` and `tokenizers = "1.0.0"`
(this project: `ort =2.0.0-rc.12`, `tokenizers = "0.19"`) — they
cannot share one dependency graph; integration removes `ort` entirely.
`embed_anything` was rejected: async `embed` returning an enum, no
`max_length` override, and its `metal` feature does not affect the
ONNX path (silent CPU fallback).

## Agenda (resolve, then promote to ready/)

Each item gates the first implementation phase and must land before
the ticket moves to `ready/`. Record each resolution in this ticket
(annotate `**RESOLVED**`) and re-run the quality harness at the
chosen settings where noted.

1. **`max_length` decision.** 512 is spike-proven; 1024 covers 303/305
   real chunks (21/305 exceed 512, max 2,440 tokens, all
   right-truncated). Re-run the quality harness at 1024 and compare
   recall@5/MRR against the 512 baseline. Decide 1024 vs 2048 (2048
   only matters for two ~300-line functions).
2. **Prompt decision.** `Instruct:` for queries only, documents bare:
   instructed improved strict recall@5 (18/18 vs 17/18) and file-level
   MRR (0.944 vs 0.917); bare kept higher strict MRR. Re-measure on
   the ripgrep eval protocol (`ai-docs/ref/search-quality-eval.md`)
   before locking.
3. **Cache location.** `Embedder::load(name, cache_dir)` does not map
   cleanly onto fastembed: `from_hf` uses the HF cache
   (`HF_HUB_CACHE`) and `get_cache_dir()` returns
   `$FASTEMBED_CACHE_DIR` or a relative `.fastembed_cache`. Decide
   whether `cache_dir` sets `FASTEMBED_CACHE_DIR`, is dropped, or
   stays for unrelated files; verify where files land after the first
   integration run.
4. **Feature removal.** Removing both backends retires `wgpu` /
   `ort-cpu` and the `compile_error!` guards in `src/lib.rs`. Confirm
   no other module is `#[cfg]`-gated on those features
   (`nomic_bert_burn` is; check `store.rs` backend constants).

## Sketch (not yet a design — becomes Phases on promotion)

1. Add `fastembed = "=8.0.0"` (features `["qwen3", "metal"]`) and
   `candle-core = "=0.11.0"` behind the existing
   `Embedder::load(name, cache_dir)` / `embed_batch(&[&str])` seam;
   sync load via `spawn_blocking`; Metal → CPU device fallback with a
   logged warning; NaN guard in `embed_batch`; new `BackendTag`
   variant + `INDEX_VERSION` 8 → 9; `Instruct:` prefix at the single
   query-embedding call site in `src/search.rs`.
2. Verification gate: `cargo test` green,
   `integration_network` semantic smoke test passes, manual rebuild +
   `search "GitRepoState"` returns `src/store.rs` with varied scores,
   no NaN in the rebuilt index.
3. Remove `src/nomic_bert_burn.rs`, both old `Embedder`
   implementations, `burn`/`burn-store`/`ort`/`tokenizers = "0.19"`
   deps, and the feature guards; update
   `ai-docs/mental-model/embedder.md` and `_index.md`. Move
   `260412-bug-search-score-saturation` to `done/` in the same pass.

## Non-goals

- Signature-only chunks (separate hypothesis; A/B via the quality
  harness before any chunker change).
- BF16 dtype (untested; stay F32 unless parity is re-verified).
- Linux/Windows integration testing (Metal is macOS-only; CPU path
  correctness is established, performance is not).
- Burn upgrade (Option D) — fallback only if this ticket stalls.

## Constraints

- Never mix embeddings from different backends in one index; the
  `INDEX_VERSION` bump + new `BackendTag` enforce a rebuild. The
  current on-disk index contains NaN embeddings and must be rebuilt.
- Pin `fastembed`, `candle-core`, and `tokenizers` with `=` — the
  candle feature graph is version-sensitive.
- `ort` cannot coexist with fastembed in one dependency graph
  (rc.12 vs rc.15); integration removes `ort`, it does not work
  around it.
