//! What can be downloaded: fixed versions with size and checksum, so that
//! nobody gets anything else than what was tried out here.

use std::path::{Path, PathBuf};

const MIB: u64 = 1024 * 1024;
/// Graphics memory that Windows, the figure and other programs need.
const RESERVED: u64 = 1500 * MIB;

/// A file on the internet.
#[derive(Debug, PartialEq, Eq)]
pub struct File {
    pub url: &'static str,
    pub size: u64,
    /// SHA-256, lower case.
    pub sha256: &'static str,
}

/// A program: some archives that go into one folder.
#[derive(Debug, PartialEq, Eq)]
pub struct Runtime {
    /// What it is called for the user.
    pub title: &'static str,
    /// Folder in `runtimes`.
    pub folder: &'static str,
    pub archives: &'static [File],
    /// The program in that folder.
    pub program: &'static str,
    /// Bytes on the disk once unpacked.
    pub unpacked: u64,
}

/// What a model is for; also its folder in `models`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Mind,
    Eyes,
    Voice,
    /// Turns the voice's output into sound.
    Codec,
    Ears,
}

impl Role {
    const fn folder(self) -> &'static str {
        match self {
            Self::Mind | Self::Eyes => "llm",
            Self::Voice | Self::Codec => "tts",
            Self::Ears => "stt",
        }
    }
}

/// A model in one file.
#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    pub title: &'static str,
    pub licence: &'static str,
    pub role: Role,
    /// Its name on the disk.
    pub name: &'static str,
    pub file: File,
}

impl Model {
    /// Where it belongs in the data directory.
    #[must_use]
    pub fn path(&self, data_dir: &Path) -> PathBuf {
        data_dir
            .join("models")
            .join(self.role.folder())
            .join(self.name)
    }
}

impl Runtime {
    #[must_use]
    pub fn folder(&self, data_dir: &Path) -> PathBuf {
        data_dir.join("runtimes").join(self.folder)
    }

    #[must_use]
    pub fn program(&self, data_dir: &Path) -> PathBuf {
        self.folder(data_dir).join(self.program)
    }

    #[must_use]
    pub fn size(&self) -> u64 {
        self.archives.iter().map(|f| f.size).sum()
    }
}

/// Microsoft's libraries, which the programs below need and a fresh Windows
/// lacks. The address never changes its content.
pub const LIBRARIES: File = File {
    url: "https://download.visualstudio.microsoft.com/download/pr/ced55bd0-7b56-4221-832d-ba87f2f40e8c/CC0FF0EB1DC3F5188AE6300FAEF32BF5BEEBA4BDD6E8E445A9184072096B713B/VC_redist.x64.exe",
    size: 25_635_768,
    sha256: "cc0ff0eb1dc3f5188ae6300faef32bf5beeba4bdd6e8e445a9184072096b713b",
};
/// What they are called for the user.
pub const LIBRARIES_TITLE: &str = "Microsoft Visual C++ Redistributable";

const LLAMA_CUDA: Runtime = Runtime {
    title: "llama.cpp b13665",
    folder: "llama.cpp-b13665-cuda-13.5",
    archives: &[
        File {
            url: "https://github.com/ggml-org/llama.cpp/releases/download/b13665/llama-b13665-bin-win-cuda-13.5-x64.zip",
            size: 241_011_812,
            sha256: "41102be790b0ea5c574b076d26a7ae59d4277e9ea25c43042842c22e00178c00",
        },
        File {
            url: "https://github.com/ggml-org/llama.cpp/releases/download/b13665/cudart-llama-bin-win-cuda-13.5-x64.zip",
            size: 426_314_199,
            sha256: "c2bf4cc202bfbaaa7a0b75f5082457c3811326947bb216059b72839d844e9cba",
        },
    ],
    program: "llama-server.exe",
    unpacked: 820 * MIB,
};
const LLAMA_VULKAN: Runtime = Runtime {
    title: "llama.cpp b13665",
    folder: "llama.cpp-b13665-vulkan",
    archives: &[File {
        url: "https://github.com/ggml-org/llama.cpp/releases/download/b13665/llama-b13665-bin-win-vulkan-x64.zip",
        size: 31_157_494,
        sha256: "c34fe372c6ff1917e379fdc6a6a1577e1fd833064efb4731f43ce807aa79ebd0",
    }],
    program: "llama-server.exe",
    unpacked: 80 * MIB,
};
const SPEECH_CUDA: Runtime = Runtime {
    title: "CrispASR 0.8.61",
    folder: "crispasr-v0.8.61-cuda13",
    archives: &[File {
        url: "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.61/crispasr-windows-x86_64-cuda13.zip",
        size: 615_309_198,
        sha256: "3de98a08ba70cc2f4ff89faba7c421eda56b12bd042307db2f2483b4cd316009",
    }],
    program: "crispasr-windows-x86_64-cuda13/crispasr.exe",
    unpacked: 760 * MIB,
};
const SPEECH_VULKAN: Runtime = Runtime {
    title: "CrispASR 0.8.61",
    folder: "crispasr-v0.8.61-vulkan",
    archives: &[File {
        url: "https://github.com/CrispStrobe/CrispASR/releases/download/v0.8.61/crispasr-windows-x86_64-vulkan.zip",
        size: 38_348_609,
        sha256: "528de6bcf1c98691a7c6900ab2599c194725b62613b77429ea534b43b70a8071",
    }],
    program: "crispasr-windows-x86_64-vulkan/crispasr.exe",
    unpacked: 100 * MIB,
};

const APACHE: &str = "Apache 2.0";
const GEMMA_LICENCE: &str = "Gemma";
const MIT: &str = "MIT";

const GEMMA: Model = Model {
    title: "Gemma 4 12B",
    licence: APACHE,
    role: Role::Mind,
    name: "gemma-4-12b-it-Q4_K_M.gguf",
    file: File {
        url: "https://huggingface.co/unsloth/gemma-4-12B-it-GGUF/resolve/fc034cfff751157913579611efad8462ac1be606/gemma-4-12b-it-Q4_K_M.gguf",
        size: 7_121_861_440,
        sha256: "0a270ec9fe6b34f4a0d33992b6135117b484ebc4766ab76b51d4ae8c457e4c42",
    },
};
const GEMMA_SMALL: Model = Model {
    title: "Gemma 4 12B (Q3)",
    licence: APACHE,
    role: Role::Mind,
    name: "gemma-4-12b-it-Q3_K_M.gguf",
    file: File {
        url: "https://huggingface.co/unsloth/gemma-4-12B-it-GGUF/resolve/fc034cfff751157913579611efad8462ac1be606/gemma-4-12b-it-Q3_K_M.gguf",
        size: 5_693_872_960,
        sha256: "dbf58f4c413b82b27106867eb42f7087e4172a172f6f201e2e11598a6582e504",
    },
};
const GEMMA_EYES: Model = Model {
    title: "Gemma 4 12B (mmproj)",
    licence: APACHE,
    role: Role::Eyes,
    name: "gemma-4-12b-it-mmproj-F16.gguf",
    file: File {
        url: "https://huggingface.co/unsloth/gemma-4-12B-it-GGUF/resolve/fc034cfff751157913579611efad8462ac1be606/mmproj-F16.gguf",
        size: 175_115_840,
        sha256: "91f086971e56d7a7d8d39e271873fccdb49541bd259d6e02c401a4f1cb7a219e",
    },
};
const QWEN: Model = Model {
    title: "Qwen3.5 4B",
    licence: APACHE,
    role: Role::Mind,
    name: "Qwen3.5-4B-Q4_K_M.gguf",
    file: File {
        url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/Qwen3.5-4B-Q4_K_M.gguf",
        size: 2_740_937_888,
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
    },
};
const QWEN_EYES: Model = Model {
    title: "Qwen3.5 4B (mmproj)",
    licence: APACHE,
    role: Role::Eyes,
    name: "Qwen3.5-4B-mmproj-F16.gguf",
    file: File {
        url: "https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/e87f176479d0855a907a41277aca2f8ee7a09523/mmproj-F16.gguf",
        size: 672_423_616,
        sha256: "cd88edcf8d031894960bb0c9c5b9b7e1fea6ebee02b9f7ce925a00d12891f864",
    },
};
const GEMMA_UNCENSORED: Model = Model {
    title: "Gemma 4 12B (uncensored)",
    licence: GEMMA_LICENCE,
    role: Role::Mind,
    name: "Gemma4-12B-QAT-Uncensored-HauhauCS-Balanced-Q4_K_M.gguf",
    file: File {
        url: "https://huggingface.co/HauhauCS/Gemma4-12B-QAT-Uncensored-HauhauCS-Balanced/resolve/ae8045ac2bd216293ca49a3065da2c942dde4b68/Gemma4-12B-QAT-Uncensored-HauhauCS-Balanced-Q4_K_M.gguf",
        size: 7_381_381_760,
        sha256: "59656d7494d6376ca97e9e20b64ea2e16cd97f12ec6d47bfccba91cb785b5134",
    },
};
const GEMMA_UNCENSORED_EYES: Model = Model {
    title: "Gemma 4 12B (uncensored, mmproj)",
    licence: GEMMA_LICENCE,
    role: Role::Eyes,
    name: "mmproj-Gemma4-12B-QAT-Uncensored-HauhauCS-Balanced-BF16.gguf",
    file: File {
        url: "https://huggingface.co/HauhauCS/Gemma4-12B-QAT-Uncensored-HauhauCS-Balanced/resolve/ae8045ac2bd216293ca49a3065da2c942dde4b68/mmproj-Gemma4-12B-QAT-Uncensored-HauhauCS-Balanced-BF16.gguf",
        size: 175_115_264,
        sha256: "b59e815479b7e5f0665bd29e6784c104a368092bcbc63120148c606f9276ab8e",
    },
};
const GEMMA_SMALL_UNCENSORED: Model = Model {
    title: "Gemma 4 12B (IQ3, uncensored)",
    licence: APACHE,
    role: Role::Mind,
    name: "gemma-4-12b-heretic-IQ3_XS.gguf",
    file: File {
        url: "https://huggingface.co/culturerevolt/gemma-4-12b-heretic-abliterated-GGUF/resolve/ca1e60be3a69f79a699ff85c9c3f97a1614e5617/gemma-4-12b-heretic-IQ3_XS.gguf",
        size: 5_272_393_056,
        sha256: "e3b989172aeca98f32200c8031c603cd7191d8d487acd3cfde59c26ba4d4f4b7",
    },
};
const GEMMA_SMALL_UNCENSORED_EYES: Model = Model {
    title: "Gemma 4 12B (IQ3, uncensored, mmproj)",
    licence: APACHE,
    role: Role::Eyes,
    name: "gemma-4-12b-heretic-mmproj-f16.gguf",
    file: File {
        url: "https://huggingface.co/culturerevolt/gemma-4-12b-heretic-abliterated-GGUF/resolve/ca1e60be3a69f79a699ff85c9c3f97a1614e5617/gemma-4-12b-heretic-mmproj-f16.gguf",
        size: 175_115_840,
        sha256: "2e269f906eb15169ee9ce880ea649bd6d42d4964c21f8ede10d0d0efc738bcbb",
    },
};
const QWEN_UNCENSORED: Model = Model {
    title: "Qwen3.5 4B (uncensored)",
    licence: APACHE,
    role: Role::Mind,
    name: "Qwen3.5-4B-Uncensored-HauhauCS-Aggressive-Q4_K_M.gguf",
    file: File {
        url: "https://huggingface.co/HauhauCS/Qwen3.5-4B-Uncensored-HauhauCS-Aggressive/resolve/c09cdbcdb1fefad6d335809d445621b5f5ba0c6e/Qwen3.5-4B-Uncensored-HauhauCS-Aggressive-Q4_K_M.gguf",
        size: 2_707_513_696,
        sha256: "79e28ecacf84e75b6056cf4059636d435aa9eb67795780f7b7dbc7d32a962741",
    },
};
const QWEN_UNCENSORED_EYES: Model = Model {
    title: "Qwen3.5 4B (uncensored, mmproj)",
    licence: APACHE,
    role: Role::Eyes,
    name: "mmproj-Qwen3.5-4B-Uncensored-HauhauCS-Aggressive-BF16.gguf",
    file: File {
        url: "https://huggingface.co/HauhauCS/Qwen3.5-4B-Uncensored-HauhauCS-Aggressive/resolve/c09cdbcdb1fefad6d335809d445621b5f5ba0c6e/mmproj-Qwen3.5-4B-Uncensored-HauhauCS-Aggressive-BF16.gguf",
        size: 675_568_768,
        sha256: "a1e32e86ea99aa7a56f3dcfe7e63c1d0be9439d31fd07087099f15bc0fda0f22",
    },
};
const VOICE: Model = Model {
    title: "Qwen3-TTS 1.7B",
    licence: APACHE,
    role: Role::Voice,
    name: "qwen3-tts-12hz-1.7b-customvoice-q8_0.gguf",
    file: File {
        url: "https://huggingface.co/cstr/qwen3-tts-1.7b-customvoice-GGUF/resolve/4b5b1f6433ab161098601c0bcdc8a69dbf0830ad/qwen3-tts-12hz-1.7b-customvoice-q8_0.gguf",
        size: 2_042_225_952,
        sha256: "3985813e21a3f27407110ba3afcd8f12ebc19734a5160ec31992637cd62aa67e",
    },
};
const VOICE_SMALL: Model = Model {
    title: "Qwen3-TTS 0.6B",
    licence: APACHE,
    role: Role::Voice,
    name: "qwen3-tts-12hz-0.6b-customvoice-q8_0.gguf",
    file: File {
        url: "https://huggingface.co/cstr/qwen3-tts-0.6b-customvoice-GGUF/resolve/29094dcb46f19b0898616aa9aeb876aa9aa6e086/qwen3-tts-12hz-0.6b-customvoice-q8_0.gguf",
        size: 967_980_192,
        sha256: "5227dcbc4df7c5533341d111cc469fa491a48e722b23dd10f553181b52dff2d9",
    },
};
const CODEC: Model = Model {
    title: "Qwen3-TTS Tokenizer",
    licence: APACHE,
    role: Role::Codec,
    name: "qwen3-tts-tokenizer-12hz.gguf",
    file: File {
        url: "https://huggingface.co/cstr/qwen3-tts-tokenizer-12hz-GGUF/resolve/344e279551177654762e5c7d39e217834325f222/qwen3-tts-tokenizer-12hz.gguf",
        size: 358_453_280,
        sha256: "70dc95dbfdd9aa5d9d406236ff771d061bf17b0cda02a72513953355606e719b",
    },
};
const EARS: Model = Model {
    title: "Whisper large-v3-turbo",
    licence: MIT,
    role: Role::Ears,
    name: "ggml-large-v3-turbo-q5_0.bin",
    file: File {
        url: "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1/ggml-large-v3-turbo-q5_0.bin",
        size: 574_041_195,
        sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2",
    },
};

/// Everything there is, to find it again when it is removed.
pub const MODELS: [&Model; 15] = [
    &GEMMA,
    &GEMMA_SMALL,
    &GEMMA_EYES,
    &QWEN,
    &QWEN_EYES,
    &GEMMA_UNCENSORED,
    &GEMMA_UNCENSORED_EYES,
    &GEMMA_SMALL_UNCENSORED,
    &GEMMA_SMALL_UNCENSORED_EYES,
    &QWEN_UNCENSORED,
    &QWEN_UNCENSORED_EYES,
    &VOICE,
    &VOICE_SMALL,
    &CODEC,
    &EARS,
];
pub const RUNTIMES: [&Runtime; 4] = [&LLAMA_CUDA, &LLAMA_VULKAN, &SPEECH_CUDA, &SPEECH_VULKAN];

/// Who thinks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Brain {
    Gemma,
    /// The same, compressed more.
    GemmaSmall,
    Qwen,
    /// Uncensored community variant of Gemma 4 12B (QAT, HauhauCS Balanced).
    GemmaUncensored,
    /// Uncensored community variant of Gemma 4 12B, compressed more (Heretic, IQ3_XS).
    GemmaSmallUncensored,
    /// Uncensored community variant of Qwen3.5 4B (HauhauCS Aggressive).
    QwenUncensored,
    /// A provider on the internet, with the user's key.
    Provider,
    /// Fixed phrases only.
    None,
}

impl Brain {
    /// All local language models that can be chosen here.
    pub const LOCAL: [Self; 6] = [
        Self::Gemma,
        Self::GemmaSmall,
        Self::Qwen,
        Self::GemmaUncensored,
        Self::GemmaSmallUncensored,
        Self::QwenUncensored,
    ];

    /// Whether this model is a community-modified uncensored variant.
    #[must_use]
    pub const fn is_uncensored(self) -> bool {
        matches!(
            self,
            Self::GemmaUncensored | Self::GemmaSmallUncensored | Self::QwenUncensored
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Voice {
    Large,
    Small,
    /// It only writes.
    Off,
}

/// How the programs reach the graphics card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Backend {
    /// NVIDIA cards with a recent driver.
    Cuda,
    /// All others.
    Vulkan,
}

/// What the user wants to have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    pub brain: Brain,
    pub voice: Voice,
    pub ears: bool,
    pub backend: Backend,
    /// Memory of the graphics card in bytes, 0 if unknown.
    pub memory: u64,
}

impl Plan {
    /// The best that fits onto a card with `memory` bytes.
    #[must_use]
    pub fn recommended(memory: u64, backend: Backend) -> Self {
        let plan = |brain, voice, ears| Self {
            brain,
            voice,
            ears,
            backend,
            memory,
        };
        [
            plan(Brain::Gemma, Voice::Large, true),
            plan(Brain::GemmaSmall, Voice::Large, true),
            plan(Brain::GemmaSmall, Voice::Small, true),
            plan(Brain::Qwen, Voice::Large, true),
            plan(Brain::Qwen, Voice::Small, true),
            plan(Brain::None, Voice::Small, true),
        ]
        .into_iter()
        .find(|plan| plan.fits())
        .unwrap_or_else(|| plan(Brain::None, Voice::Off, false))
    }

    /// Graphics memory in bytes, as measured with these programs.
    #[must_use]
    pub fn needs(&self) -> u64 {
        self.needs_with(self.sees())
    }

    fn needs_with(&self, sees: bool) -> u64 {
        let brain = match self.brain {
            Brain::Gemma => 7950,
            Brain::GemmaUncensored => 8200,
            Brain::GemmaSmall => 6600,
            Brain::GemmaSmallUncensored => 6200,
            Brain::Qwen | Brain::QwenUncensored if sees => 4210,
            Brain::Qwen | Brain::QwenUncensored => 3320,
            Brain::Provider | Brain::None => 0,
        };
        let voice = match self.voice {
            Voice::Large => 3230,
            Voice::Small => 2210,
            Voice::Off => 0,
        };
        (brain + voice + if self.ears { 1020 } else { 0 }) * MIB
    }

    /// Whether the card has room for it beside everything else.
    #[must_use]
    pub fn fits(&self) -> bool {
        self.needs_with(false) + if self.is_local() { RESERVED } else { 0 } <= self.memory
    }

    /// Anything runs on this computer.
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.has_mind() || self.speaks()
    }

    /// Its language model runs here.
    #[must_use]
    pub const fn has_mind(&self) -> bool {
        matches!(
            self.brain,
            Brain::Gemma
                | Brain::GemmaSmall
                | Brain::Qwen
                | Brain::GemmaUncensored
                | Brain::GemmaSmallUncensored
                | Brain::QwenUncensored
        )
    }

    /// It needs the program for voice or ears.
    #[must_use]
    pub fn speaks(&self) -> bool {
        self.ears || self.voice != Voice::Off
    }

    /// It can look at windows. For the small model this takes much of the
    /// memory, so only if there is room.
    #[must_use]
    pub fn sees(&self) -> bool {
        match self.brain {
            Brain::Gemma
            | Brain::GemmaSmall
            | Brain::GemmaUncensored
            | Brain::GemmaSmallUncensored => true,
            Brain::Qwen | Brain::QwenUncensored => self.needs_with(true) + RESERVED <= self.memory,
            Brain::Provider | Brain::None => false,
        }
    }

    /// The program of the language model.
    #[must_use]
    pub fn mind_runtime(&self) -> Option<&'static Runtime> {
        self.has_mind().then_some(match self.backend {
            Backend::Cuda => &LLAMA_CUDA,
            Backend::Vulkan => &LLAMA_VULKAN,
        })
    }

    /// The program of voice and ears.
    #[must_use]
    pub fn speech_runtime(&self) -> Option<&'static Runtime> {
        self.speaks().then_some(match self.backend {
            Backend::Cuda => &SPEECH_CUDA,
            Backend::Vulkan => &SPEECH_VULKAN,
        })
    }

    #[must_use]
    pub fn runtimes(&self) -> Vec<&'static Runtime> {
        [self.mind_runtime(), self.speech_runtime()]
            .into_iter()
            .flatten()
            .collect()
    }

    #[must_use]
    pub fn models(&self) -> Vec<&'static Model> {
        let (mind, eyes) = match self.brain {
            Brain::Gemma => (Some(&GEMMA), Some(&GEMMA_EYES)),
            Brain::GemmaSmall => (Some(&GEMMA_SMALL), Some(&GEMMA_EYES)),
            Brain::Qwen => (Some(&QWEN), Some(&QWEN_EYES)),
            Brain::GemmaUncensored => (Some(&GEMMA_UNCENSORED), Some(&GEMMA_UNCENSORED_EYES)),
            Brain::GemmaSmallUncensored => (
                Some(&GEMMA_SMALL_UNCENSORED),
                Some(&GEMMA_SMALL_UNCENSORED_EYES),
            ),
            Brain::QwenUncensored => (Some(&QWEN_UNCENSORED), Some(&QWEN_UNCENSORED_EYES)),
            Brain::Provider | Brain::None => (None, None),
        };
        let (voice, codec) = match self.voice {
            Voice::Large => (Some(&VOICE), Some(&CODEC)),
            Voice::Small => (Some(&VOICE_SMALL), Some(&CODEC)),
            Voice::Off => (None, None),
        };
        let eyes = eyes.filter(|_| self.sees());
        let ears = self.ears.then_some(&EARS);
        [mind, eyes, voice, codec, ears]
            .into_iter()
            .flatten()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn best(gib: u64) -> (Brain, Voice, bool) {
        let plan = Plan::recommended(gib * 1024 * MIB, Backend::Cuda);
        assert!(plan.fits() || plan.brain == Brain::None);
        (plan.brain, plan.voice, plan.sees())
    }

    #[test]
    fn recommends_what_fits() {
        assert_eq!(best(24), (Brain::Gemma, Voice::Large, true));
        assert_eq!(best(16), (Brain::Gemma, Voice::Large, true));
        assert_eq!(best(12), (Brain::GemmaSmall, Voice::Small, true));
        assert_eq!(best(10), (Brain::Qwen, Voice::Large, true));
        assert_eq!(best(8), (Brain::Qwen, Voice::Small, false));
        assert_eq!(best(6), (Brain::None, Voice::Small, false));
        assert_eq!(best(0), (Brain::None, Voice::Off, false));
    }

    #[test]
    fn every_file_is_complete_and_safe() {
        let files = MODELS.iter().map(|m| &m.file);
        let programs = RUNTIMES.iter().flat_map(|r| r.archives);
        for file in files.chain(programs).chain([&LIBRARIES]) {
            assert!(file.url.starts_with("https://"), "{}", file.url);
            assert!(file.size > MIB);
            assert_eq!(file.sha256.len(), 64, "{}", file.url);
            assert!(
                file.sha256
                    .chars()
                    .all(|c| matches!(c, '0'..='9' | 'a'..='f'))
            );
        }
        let mut names: Vec<&str> = MODELS.iter().map(|m| m.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), MODELS.len());
    }

    #[test]
    fn takes_only_what_is_wanted() {
        let mut plan = Plan::recommended(24 * 1024 * MIB, Backend::Vulkan);
        assert_eq!((plan.runtimes().len(), plan.models().len()), (2, 5));
        plan.brain = Brain::Provider;
        plan.voice = Voice::Off;
        assert_eq!((plan.runtimes().len(), plan.models().len()), (1, 1));
        plan.ears = false;
        assert!(plan.runtimes().is_empty() && plan.models().is_empty());
        assert!(!plan.is_local() && plan.fits());
    }

    #[test]
    fn uncensored_models_are_never_recommended_and_include_matching_eyes() {
        for gib in [0, 6, 8, 10, 12, 16, 24] {
            let plan = Plan::recommended(gib * 1024 * MIB, Backend::Cuda);
            assert!(!plan.brain.is_uncensored());
        }
        for brain in [
            Brain::Gemma,
            Brain::GemmaSmall,
            Brain::Qwen,
            Brain::Provider,
            Brain::None,
        ] {
            assert!(!brain.is_uncensored());
        }
        for (brain, mind, eyes) in [
            (
                Brain::GemmaUncensored,
                &GEMMA_UNCENSORED,
                &GEMMA_UNCENSORED_EYES,
            ),
            (
                Brain::GemmaSmallUncensored,
                &GEMMA_SMALL_UNCENSORED,
                &GEMMA_SMALL_UNCENSORED_EYES,
            ),
        ] {
            assert!(brain.is_uncensored());
            let plan = Plan {
                brain,
                voice: Voice::Off,
                ears: false,
                backend: Backend::Cuda,
                memory: 16 * 1024 * MIB,
            };
            assert!(plan.has_mind() && plan.sees());
            assert_eq!(plan.models(), vec![mind, eyes]);
        }
        assert!(Brain::QwenUncensored.is_uncensored());
        let qwen_8gb = Plan {
            brain: Brain::QwenUncensored,
            voice: Voice::Small,
            ears: true,
            backend: Backend::Cuda,
            memory: 8 * 1024 * MIB,
        };
        assert!(qwen_8gb.has_mind() && !qwen_8gb.sees());
        assert!(qwen_8gb.models().contains(&&QWEN_UNCENSORED));
        assert!(!qwen_8gb.models().contains(&&QWEN_UNCENSORED_EYES));
        let qwen_10gb = Plan {
            voice: Voice::Large,
            memory: 10 * 1024 * MIB,
            ..qwen_8gb
        };
        assert!(qwen_10gb.sees());
        assert!(qwen_10gb.models().contains(&&QWEN_UNCENSORED));
        assert!(qwen_10gb.models().contains(&&QWEN_UNCENSORED_EYES));
    }
}
