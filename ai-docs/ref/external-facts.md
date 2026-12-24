# External Facts

Non-derivable facts about external systems that this project's code depends on. Keep entries here when a fact cannot be re-derived from the source tree.

- **`ort = "=2.0.0-rc.12"`.** All stable `ort` releases are yanked, so the exact pre-release pin is load-bearing. `Error<SessionBuilder>` is `!Send + !Sync`, requiring `map_err(|e| anyhow!(...))` instead of `.context(...)`. The CoreML execution provider exhibited 41-110GB RSS blowups, so `ort-cpu` uses the CPU EP only.
- **`nomic-embed-text-v1.5` ONNX graph inputs.** The graph requires all three inputs: `input_ids`, `attention_mask`, and a zero-filled `token_type_ids` (BERT single-segment encoding). Omitting `token_type_ids` fails at session run time.
- **`burn` + `wgpu` backend.** Uses `Int = i64`, requiring `u32 -> i64` token ID widening before tensor construction. `Default::default()` device discovery silently selects Metal/Vulkan/DX12. Retired alternatives: `candle` Metal lacked `layer-norm`, and `burn` NdArray CPU was ~9x slower and OOM-prone — both retired.
- **`tree-sitter-cpp` template specializations.** For template class specializations, `template_argument_list` is a `next_sibling` of the class name node, not a child of it.
- **`hnsw_rs` `DistCosine`.** Does not validate vector dimensions and panics on dimension mismatch.
- **`burn 0.21.0-pre.3` (Wgpu backend; investigated 2026-12-19).** Produces NaN or corrupted embeddings at `seq >= 512` tokens, with a sharp power-of-two boundary: `seq=511` is clean, `seq=512` is all NaN at `batch=1`, padded `batch=2` is NaN, unpadded `batch=2` is clean, `batch=32` is finite but semantically corrupted at approximately `0.125`, and `batch=64` produces NaN for 57–64 of 64 items. Sequences at `seq <= ~448` were clean across tested batch sizes.
- **`anndists 0.1.5` (`DistCosine`; investigated 2026-12-19).** Maps NaN-norm vectors to distance `0.0`, causing downstream cosine scores to saturate at `1.0000` across all search results.
- **`dirs::config_dir()` / `dirs::data_dir()`.** Return `None` in stripped environments without home/XDG directories; callers must handle the `None` case.
- **Git worktrees and submodules.** `.git` is a regular file (`gitdir: ...`), not a directory.
- **Platform IPC quirks.** Unix FIFOs need `O_NONBLOCK` toggling (`EAGAIN` handling), stale response FIFO draining, and `flock` client serialization. Windows uses atomic-rename files and `LockFileEx`.
