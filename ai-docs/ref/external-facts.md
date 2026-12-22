# External Facts

Non-derivable facts about external systems that this project's code depends on. Keep entries here when a fact cannot be re-derived from the source tree.

- **`ort = "=2.0.0-rc.12"`.** All stable `ort` releases are yanked, so the exact pre-release pin is load-bearing. `Error<SessionBuilder>` is `!Send + !Sync`, requiring `map_err(|e| anyhow!(...))` instead of `.context(...)`. The CoreML execution provider exhibited 41-110GB RSS blowups, so `ort-cpu` uses the CPU EP only.
- **`nomic-embed-text-v1.5` ONNX graph inputs.** The graph requires all three inputs: `input_ids`, `attention_mask`, and a zero-filled `token_type_ids` (BERT single-segment encoding). Omitting `token_type_ids` fails at session run time.
- **`burn` + `wgpu` backend.** Uses `Int = i64`, requiring `u32 -> i64` token ID widening before tensor construction. `Default::default()` device discovery silently selects Metal/Vulkan/DX12. Retired alternatives: `candle` Metal lacked `layer-norm`, and `burn` NdArray CPU was ~9x slower and OOM-prone — both retired.
- **`tree-sitter-cpp` template specializations.** For template class specializations, `template_argument_list` is a `next_sibling` of the class name node, not a child of it.
- **`hnsw_rs` `DistCosine`.** Does not validate vector dimensions and panics on dimension mismatch.
- **`dirs::config_dir()` / `dirs::data_dir()`.** Return `None` in stripped environments without home/XDG directories; callers must handle the `None` case.
- **Git worktrees and submodules.** `.git` is a regular file (`gitdir: ...`), not a directory.
- **Platform IPC quirks.** Unix FIFOs need `O_NONBLOCK` toggling (`EAGAIN` handling), stale response FIFO draining, and `flock` client serialization. Windows uses atomic-rename files and `LockFileEx`.
