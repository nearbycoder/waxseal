//! The on-device models Waxseal can use, and how to pick them for this computer.
//!
//! Every model is permissively licensed for commercial redistribution and downloaded once,
//! from a pinned Hugging Face revision, then verified against its SHA-256 before use.

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
pub enum ModelKind {
    /// Speech-to-text (whisper.cpp, GGML).
    Speech,
    /// Notes (llama.cpp, GGUF).
    Notes,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ModelSpec {
    pub id: &'static str,
    pub kind: ModelKind,
    pub name: &'static str,
    pub detail: &'static str,
    pub file: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub bytes: u64,
    pub license: &'static str,
    pub source: &'static str,
    /// Below this much system memory the model isn't offered.
    pub min_ram_gb: u32,
}

impl ModelSpec {
    pub fn size_label(&self) -> String {
        human_bytes(self.bytes)
    }
}

pub fn human_bytes(bytes: u64) -> String {
    if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1e9)
    } else if bytes >= 1_000_000 {
        format!("{:.0} MB", bytes as f64 / 1e6)
    } else if bytes >= 1_000 {
        format!("{:.0} KB", bytes as f64 / 1e3)
    } else {
        format!("{bytes} B")
    }
}

pub static STT_MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: "whisper-base-q5_1",
        kind: ModelKind::Speech,
        name: "Whisper Base",
        detail: "Fastest. Good for clear audio on older computers.",
        file: "ggml-base-q5_1.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-base-q5_1.bin",
        sha256: "422f1ae452ade6f30a004d7e5c6a43195e4433bc370bf23fac9cc591f01a8898",
        bytes: 59_707_625,
        license: "MIT (OpenAI Whisper weights; whisper.cpp conversion)",
        source: "huggingface.co/ggerganov/whisper.cpp",
        min_ram_gb: 0,
    },
    ModelSpec {
        id: "whisper-small-q5_1",
        kind: ModelKind::Speech,
        name: "Whisper Small",
        detail: "Balanced accuracy and speed. Recommended without a fast GPU.",
        file: "ggml-small-q5_1.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-small-q5_1.bin",
        sha256: "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        bytes: 190_085_487,
        license: "MIT (OpenAI Whisper weights; whisper.cpp conversion)",
        source: "huggingface.co/ggerganov/whisper.cpp",
        min_ram_gb: 4,
    },
    ModelSpec {
        id: "whisper-large-v3-turbo-q5_0",
        kind: ModelKind::Speech,
        name: "Whisper Large v3 Turbo",
        detail: "Most accurate, all languages. Best with Apple silicon or a GPU.",
        file: "ggml-large-v3-turbo-q5_0.bin",
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
        bytes: 574_041_195,
        license: "MIT (OpenAI Whisper weights; whisper.cpp conversion)",
        source: "huggingface.co/ggerganov/whisper.cpp",
        min_ram_gb: 8,
    },
];

pub static LLM_MODELS: &[ModelSpec] = &[
    ModelSpec {
        id: "qwen3-1.7b-q4_k_m",
        kind: ModelKind::Notes,
        name: "Qwen3 1.7B",
        detail: "Compact. For computers with 8 GB of memory.",
        file: "Qwen3-1.7B-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3-1.7B-GGUF/resolve/d7f544eead698dbd1f15126ef60b45a1e1933222/Qwen3-1.7B-Q4_K_M.gguf",
        sha256: "b139949c5bd74937ad8ed8c8cf3d9ffb1e99c866c823204dc42c0d91fa181897",
        bytes: 1_107_409_472,
        license: "Apache-2.0 (Qwen3 by Alibaba Cloud; GGUF by Unsloth)",
        source: "huggingface.co/unsloth/Qwen3-1.7B-GGUF",
        min_ram_gb: 0,
    },
    ModelSpec {
        id: "qwen3-4b-instruct-2507-q4_k_m",
        kind: ModelKind::Notes,
        name: "Qwen3 4B Instruct",
        detail: "Recommended. Clear, well-structured notes with 16 GB of memory.",
        file: "Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/a06e946bb6b655725eafa393f4a9745d460374c9/Qwen3-4B-Instruct-2507-Q4_K_M.gguf",
        sha256: "3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597",
        bytes: 2_497_281_120,
        license: "Apache-2.0 (Qwen3 by Alibaba Cloud; GGUF by Unsloth)",
        source: "huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF",
        min_ram_gb: 8,
    },
    ModelSpec {
        id: "qwen3-30b-a3b-instruct-2507-q4_k_m",
        kind: ModelKind::Notes,
        name: "Qwen3 30B-A3B Instruct",
        detail: "Best quality. For machines with 48 GB of memory or more.",
        file: "Qwen3-30B-A3B-Instruct-2507-Q4_K_M.gguf",
        url: "https://huggingface.co/unsloth/Qwen3-30B-A3B-Instruct-2507-GGUF/resolve/eea7b2be5805a5f151f8847ede8e5f9a9284bf77/Qwen3-30B-A3B-Instruct-2507-Q4_K_M.gguf",
        sha256: "6c997b8af17debdfb01d890214400ccbab00db6acc0ba8da5de1cc906c4774d0",
        bytes: 18_556_686_752,
        license: "Apache-2.0 (Qwen3 by Alibaba Cloud; GGUF by Unsloth)",
        source: "huggingface.co/unsloth/Qwen3-30B-A3B-Instruct-2507-GGUF",
        min_ram_gb: 40,
    },
];

#[inline]
pub fn find(id: &str) -> Option<&'static ModelSpec> {
    STT_MODELS.iter().chain(LLM_MODELS.iter()).find(|m| m.id == id)
}

/// What this computer has, as far as model choice is concerned.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Hardware {
    pub ram_bytes: u64,
    pub cores: usize,
    /// Apple silicon: unified memory and Metal, so larger models run well.
    pub apple_silicon: bool,
}

impl Hardware {
    pub fn detect() -> Hardware {
        let ram_bytes = sysinfo::System::new()
            .map(|mut sys| {
                sys.refresh_memory_specifics(sysinfo::MemoryRefreshKind::nothing().with_ram());
                sys.total_memory()
            })
            .unwrap_or(8 << 30);
        let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4);
        Hardware { ram_bytes, cores, apple_silicon: cfg!(all(target_os = "macos", target_arch = "aarch64")) }
    }

    #[inline]
    pub fn ram_gb(&self) -> u32 {
        (self.ram_bytes as f64 / (1u64 << 30) as f64).round() as u32
    }

    /// Worker threads for CPU inference: physical-ish cores, leaving room for the UI and audio.
    #[inline]
    pub fn threads(&self) -> usize {
        (self.cores.saturating_sub(2)).clamp(2, 8)
    }
}

/// Models offered on this machine (enough memory for them).
pub fn offered(kind: ModelKind, hw: &Hardware) -> Vec<&'static ModelSpec> {
    let list = match kind {
        ModelKind::Speech => STT_MODELS,
        ModelKind::Notes => LLM_MODELS,
    };
    list.iter().filter(|m| hw.ram_gb() >= m.min_ram_gb).collect()
}

/// The defaults Waxseal picks for this computer.
pub fn recommend(hw: &Hardware) -> (&'static ModelSpec, &'static ModelSpec) {
    let gb = hw.ram_gb();
    let stt = if hw.apple_silicon && gb >= 16 {
        "whisper-large-v3-turbo-q5_0"
    } else if gb >= 8 {
        "whisper-small-q5_1"
    } else {
        "whisper-base-q5_1"
    };
    let llm = if gb >= 12 { "qwen3-4b-instruct-2507-q4_k_m" } else { "qwen3-1.7b-q4_k_m" };
    (find(stt).expect("stt model"), find(llm).expect("llm model"))
}

/// Context window for the notes model: enough for long chunks, bounded by memory. Long
/// meetings never need more than this — they are summarized in sections (`summarize`).
pub fn llm_context(hw: &Hardware, model: &ModelSpec) -> u32 {
    let gb = hw.ram_gb();
    match model.id {
        "qwen3-30b-a3b-instruct-2507-q4_k_m" => 16_384,
        _ if gb >= 24 => 16_384,
        _ if gb >= 12 => 8_192,
        _ => 6_144,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hw(gb: u64, apple: bool) -> Hardware {
        Hardware { ram_bytes: gb << 30, cores: 8, apple_silicon: apple }
    }

    #[test]
    fn registry_is_well_formed() {
        for m in STT_MODELS.iter().chain(LLM_MODELS.iter()) {
            assert!(m.url.starts_with("https://huggingface.co/"), "{}", m.id);
            assert!(m.url.ends_with(m.file), "{} url/file mismatch", m.id);
            assert_eq!(m.sha256.len(), 64, "{}", m.id);
            assert!(m.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(m.bytes > 10_000_000);
            assert!(!m.license.is_empty());
        }
    }

    #[test]
    fn recommendations_follow_memory() {
        assert_eq!(recommend(&hw(8, false)).1.id, "qwen3-1.7b-q4_k_m");
        assert_eq!(recommend(&hw(16, false)).0.id, "whisper-small-q5_1");
        assert_eq!(recommend(&hw(16, true)).0.id, "whisper-large-v3-turbo-q5_0");
        assert_eq!(recommend(&hw(32, true)).1.id, "qwen3-4b-instruct-2507-q4_k_m");
        assert_eq!(recommend(&hw(4, false)).0.id, "whisper-base-q5_1");
        assert!(offered(ModelKind::Notes, &hw(16, true)).iter().all(|m| m.min_ram_gb <= 16));
        assert_eq!(offered(ModelKind::Notes, &hw(64, true)).len(), 3);
        assert_eq!(llm_context(&hw(8, false), find("qwen3-1.7b-q4_k_m").unwrap()), 6_144);
    }

    #[test]
    fn sizes_read_well() {
        assert_eq!(human_bytes(2_497_281_120), "2.5 GB");
        assert_eq!(human_bytes(59_707_625), "60 MB");
    }
}
