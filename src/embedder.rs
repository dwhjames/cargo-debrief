use anyhow::{Context, Result, bail};
use candle_core::{DType, Device};
use fastembed::Qwen3TextEmbedding;
use tracing::warn;

/// Known model identifiers and their HuggingFace repository locations.
pub struct ModelRegistry;

impl ModelRegistry {
    /// Name of the default model used when config has no `embedding_model`.
    pub const DEFAULT_MODEL: &'static str = "qwen3-embedding-0.6b";

    /// Resolve a user-supplied model name to a `ModelSpec`.
    /// Returns `None` for unknown names.
    pub fn lookup(name: &str) -> Option<ModelSpec> {
        KNOWN_MODELS.iter().find(|m| m.name == name).copied()
    }
}

/// Download coordinates for a model. fastembed owns the actual download
/// and caching; this only records the repo and embedding parameters.
#[derive(Debug, Clone, Copy)]
pub struct ModelSpec {
    /// Short user-facing name (e.g. "qwen3-embedding-0.6b").
    pub name: &'static str,
    /// HuggingFace repo ID (e.g. "Qwen/Qwen3-Embedding-0.6B").
    pub hf_repo: &'static str,
    /// Sequence length cap for tokenization.
    pub max_length: usize,
    /// Output embedding dimension.
    pub embedding_dim: usize,
}

static KNOWN_MODELS: &[ModelSpec] = &[ModelSpec {
    name: "qwen3-embedding-0.6b",
    hf_repo: "Qwen/Qwen3-Embedding-0.6B",
    max_length: 1024,
    embedding_dim: 1024,
}];

/// Loaded embedder ready for inference.
pub struct Embedder {
    model: Qwen3TextEmbedding,
    embedding_dim: usize,
}

impl Embedder {
    /// Load or download the named model. Resolution of the cache location
    /// follows `configure_cache_dir`: an explicit `HF_HOME` or
    /// `FASTEMBED_CACHE_DIR` is respected as-is; otherwise the default
    /// HuggingFace cache (`~/.cache/huggingface/hub`) is used so weights
    /// are shared CWD-independently between the CLI and the daemon.
    pub async fn load(model_name: &str) -> Result<Self> {
        let spec = ModelRegistry::lookup(model_name)
            .with_context(|| format!("unknown model: {model_name}"))?;

        configure_cache_dir();

        // Cold load downloads ~600MB and takes about a minute; keep it
        // off the async executor.
        let model = tokio::task::spawn_blocking(move || {
            let device = match Device::new_metal(0) {
                Ok(device) => device,
                Err(error) => {
                    warn!(
                        error = %error,
                        "Metal device unavailable; falling back to CPU \
                         (CPU F32 is ~23x slower than Metal at 512 tokens)"
                    );
                    Device::Cpu
                }
            };
            Qwen3TextEmbedding::from_hf(spec.hf_repo, &device, DType::F32, spec.max_length)
        })
        .await
        .context("embedder load task failed to complete")?
        .map_err(|error| anyhow::anyhow!("failed to load model {model_name}: {error}"))?;

        Ok(Self {
            model,
            embedding_dim: spec.embedding_dim,
        })
    }

    /// Embed a batch of texts. Returns one `Vec<f32>` per input text.
    /// Empty input returns `Ok(vec![])`. Texts exceeding the model's
    /// `max_length` tokens are truncated by fastembed. Every returned
    /// vector is validated (count, dim, finiteness, unit norm) before
    /// it reaches the index — a silent NaN here previously saturated
    /// all search scores to 1.0.
    pub fn embed_batch(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>> {
        if texts.is_empty() {
            return Ok(vec![]);
        }

        let embeddings = self
            .model
            .embed(texts)
            .map_err(|error| anyhow::anyhow!("embedding failed: {error}"))?;

        if embeddings.len() != texts.len() {
            bail!(
                "embed_batch returned {} vectors for {} input texts",
                embeddings.len(),
                texts.len()
            );
        }
        for (index, embedding) in embeddings.iter().enumerate() {
            if embedding.len() != self.embedding_dim {
                bail!(
                    "embedding {index} has dim {}, expected {}",
                    embedding.len(),
                    self.embedding_dim
                );
            }
            if !embedding.iter().all(|value| value.is_finite()) {
                bail!("embedding {index} contains a non-finite value");
            }
            let norm: f32 = embedding
                .iter()
                .map(|value| value * value)
                .sum::<f32>()
                .sqrt();
            if (norm - 1.0).abs() > 1e-3 {
                bail!("embedding {index} has norm {norm}, expected unit norm");
            }
        }

        Ok(embeddings)
    }

    /// Convenience wrapper around `embed_batch` for a single text.
    pub fn embed(&self, text: &str) -> Result<Vec<f32>> {
        let mut batch = self.embed_batch(&[text])?;
        batch
            .pop()
            .context("embed_batch returned empty result for single text")
    }
}

/// Point fastembed at the conventional HuggingFace cache when the user
/// has not configured one. fastembed's `pull_from_hf` prefers `HF_HOME`
/// (used as the cache root directly), then `FASTEMBED_CACHE_DIR`, then
/// a relative `.fastembed_cache` in the CWD; the last option would
/// split weights between the CLI's and the daemon's working
/// directories, so materialize the default cache dir here instead.
fn configure_cache_dir() {
    if std::env::var_os("HF_HOME").is_some() || std::env::var_os("FASTEMBED_CACHE_DIR").is_some() {
        return;
    }
    if let Some(home_dir) = dirs::home_dir() {
        let default_cache = home_dir.join(".cache").join("huggingface").join("hub");
        // SAFETY: called from `Embedder::load` before the first
        // `from_hf`; no other thread reads these env vars concurrently
        // at this point in process startup.
        unsafe {
            std::env::set_var("FASTEMBED_CACHE_DIR", default_cache);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_registry_lookup_known() {
        let spec = ModelRegistry::lookup("qwen3-embedding-0.6b");
        assert!(spec.is_some(), "qwen3-embedding-0.6b should be in registry");
        let spec = spec.unwrap();
        assert_eq!(spec.name, "qwen3-embedding-0.6b");
        assert_eq!(spec.hf_repo, "Qwen/Qwen3-Embedding-0.6B");
        assert_eq!(spec.max_length, 1024);
        assert_eq!(spec.embedding_dim, 1024);
    }

    #[test]
    fn model_registry_lookup_unknown() {
        assert!(ModelRegistry::lookup("not-a-model").is_none());
        assert!(ModelRegistry::lookup("retired-model-v1").is_none());
    }

    #[tokio::test]
    #[ignore]
    async fn embed_batch_returns_normalized_vectors() {
        let embedder = Embedder::load(ModelRegistry::DEFAULT_MODEL)
            .await
            .expect("failed to load embedder");

        let texts = [
            "fn main() { println!(\"hello\"); }",
            "struct Foo { x: i32 }",
        ];
        let embeddings = embedder.embed_batch(&texts).expect("embed failed");

        assert_eq!(embeddings.len(), 2);
        for emb in &embeddings {
            assert_eq!(emb.len(), 1024, "embedding dim should be 1024");
            assert!(
                emb.iter().all(|v| v.is_finite()),
                "embedding should contain only finite values"
            );
            let norm: f32 = emb.iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!(
                (norm - 1.0).abs() < 1e-5,
                "vector should be L2-normalized, got norm={norm}"
            );
        }
    }

    #[tokio::test]
    #[ignore]
    async fn embed_batch_truncates_long_input() {
        let embedder = Embedder::load(ModelRegistry::DEFAULT_MODEL)
            .await
            .expect("failed to load embedder");

        // 1200 tokens worth of text (beyond max_length=1024), should not panic
        let long_text = "token ".repeat(1200);
        let result = embedder.embed(&long_text);
        assert!(result.is_ok(), "long input should not panic: {:?}", result);
        assert_eq!(result.unwrap().len(), 1024);
    }
}
