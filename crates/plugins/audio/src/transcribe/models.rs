//! Os modelos que transformam fala em texto. O Scriba não distribui nenhum:
//! cada um vem do endereço do autor, sempre da mesma revisão.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub struct Model {
    /// O nome nas configurações.
    pub id: &'static str,
    pub name: &'static str,
    pub license: &'static str,
    /// A página do autor.
    pub page: &'static str,
    pub url: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
    /// O que ocupa na memória enquanto transcreve.
    pub memory: u64,
}

pub const LIGHT: Model = Model {
    id: "light",
    name: "Cohere Transcribe 2 Nano",
    license: "Apache-2.0",
    page: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf",
    url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-nano-gguf/resolve/e964315c3683c5c767418452ccce0819f455ac11/cohere-transcribe-2.0-nano-Q4_K_M.gguf",
    bytes: 334_728_224,
    sha256: "96685bb54510d43e6cd7c729d02931a232466721cc4de3cec5d5d4f3438bcf81",
    memory: 720_000_000,
};

pub const PRECISE: Model = Model {
    id: "precise",
    name: "Cohere Transcribe 2",
    license: "Apache-2.0",
    page: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf",
    url: "https://huggingface.co/handy-computer/cohere-transcribe-2.0-gguf/resolve/c5ee570b152bafdede71a08da15a10526d889209/cohere-transcribe-2.0-Q4_K_M.gguf",
    bytes: 1_404_711_296,
    sha256: "27ce7f9d9a69bf00353e8d69a17a4a79f070fad993a3e836ab76514589da8890",
    memory: 1_810_000_000,
};

/// Diz quem falou quando, numa reunião; não escreve nada. Soma e memória são as
/// medidas em `docs/plano-0.2.12.md`.
pub static VOICES: Model = Model {
    id: "voices",
    name: "Nemotron 3 Diarization",
    license: "OpenMDW 1.1",
    page: "https://huggingface.co/handy-computer/Nemotron-3-Diarization-gguf",
    url: "https://huggingface.co/handy-computer/Nemotron-3-Diarization-gguf/resolve/dfb4385f5adcd8a108821404b787dbf3835b4590/Nemotron-3-Diarization-Q8_0.gguf",
    bytes: 108_664_384,
    sha256: "8bb6dbb3de10c94f2b413e83e0219f6a7c4a86e3a9be3074e2b46e17b9770028",
    memory: 300_000_000,
};

/// Na ordem em que aparecem; o primeiro é o recomendado.
pub static MODELS: [Model; 2] = [LIGHT, PRECISE];

impl Model {
    /// Onde fica em `folder`. O nome leva o começo da soma: um modelo trocado
    /// numa versão nova não se confunde com o que já estava lá.
    pub fn file(&self, folder: &Path) -> PathBuf {
        folder.join(format!("{}-{}.gguf", self.id, &self.sha256[..8]))
    }

    /// Onde fica enquanto não chegou inteiro.
    pub(super) fn part(&self, folder: &Path) -> PathBuf {
        self.file(folder).with_extension("part")
    }

    /// Já foi baixado e conferido.
    pub fn is_ready(&self, folder: &Path) -> bool {
        fs::metadata(self.file(folder)).is_ok_and(|file| file.len() == self.bytes)
    }

    /// Quanto já chegou de um download que parou.
    pub fn received(&self, folder: &Path) -> u64 {
        fs::metadata(self.part(folder)).map_or(0, |part| part.len().min(self.bytes))
    }

    /// Apaga o modelo e o que sobrou de um download.
    pub fn remove(&self, folder: &Path) -> io::Result<()> {
        for path in [self.file(folder), self.part(folder)] {
            match fs::remove_file(path) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
                _ => {}
            }
        }
        Ok(())
    }
}
