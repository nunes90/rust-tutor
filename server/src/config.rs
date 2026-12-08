//! Configuração: onde ficam o traçador e os exemplos, e os limites de cada execução.

use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct Config {
    /// Raiz do repositório (onde ficam `tracer/`, `examples/` e `web/`).
    pub root: PathBuf,
    /// Toolchain do Rust passada ao `rustc` via `RUSTUP_TOOLCHAIN`.
    /// O programa compila numa pasta temporária, fora do repositório, então o
    /// `rust-toolchain.toml` não valeria sozinho.
    pub toolchain: Option<String>,
    /// Builds de projetos Cargo, um diretório por projeto, para não mexer no
    /// `target/` do usuário (`$XDG_CACHE_HOME/rust-tutor` ou `~/.cache/rust-tutor`).
    pub cache_dir: PathBuf,
    pub limits: Limits,
}

#[derive(Debug, Clone)]
pub struct Limits {
    /// Tamanho máximo do código recebido.
    pub max_code_bytes: usize,
    /// Tamanho máximo da entrada padrão recebida.
    pub max_stdin_bytes: usize,
    pub compile_timeout: Duration,
    /// Tempo máximo do `cargo build` de um projeto (a primeira vez compila as dependências).
    pub project_build_timeout: Duration,
    /// Quanto do código de um projeto é enviado para a interface.
    pub max_project_bytes: usize,
    /// Quantos arquivos de um projeto são listados.
    pub max_project_files: usize,
    /// Tempo máximo de uma execução sem trace (`/api/run`).
    pub run_timeout: Duration,
    /// Tempo máximo do traçador (passado ao GDB como `RT_TIMEOUT`).
    pub trace_timeout: Duration,
    pub max_steps: u32,
    /// Quanto da saída do programa é devolvido; o resto é cortado.
    pub max_output_bytes: usize,
    /// Limite de memória virtual do processo (`RLIMIT_AS`).
    pub memory_bytes: u64,
    /// Maior arquivo que o processo pode escrever (`RLIMIT_FSIZE`).
    pub max_file_bytes: u64,
    /// Quantas compilações ou execuções rodam ao mesmo tempo.
    pub max_parallel_jobs: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_code_bytes: 64 * 1024,
            max_stdin_bytes: 64 * 1024,
            compile_timeout: Duration::from_secs(30),
            project_build_timeout: Duration::from_secs(600),
            max_project_bytes: 4 * 1024 * 1024,
            max_project_files: 400,
            run_timeout: Duration::from_secs(5),
            trace_timeout: Duration::from_secs(20),
            max_steps: 500,
            max_output_bytes: 256 * 1024,
            memory_bytes: 2 * 1024 * 1024 * 1024,
            max_file_bytes: 64 * 1024 * 1024,
            max_parallel_jobs: 2,
        }
    }
}

impl Config {
    /// Configuração padrão para o repositório em `root`.
    ///
    /// A toolchain vem de `RUSTUP_TOOLCHAIN`, se estiver definida; se não, do
    /// `rust-toolchain.toml` da raiz.
    pub fn for_root(root: impl Into<PathBuf>) -> Self {
        let root = root.into();
        let toolchain = std::env::var("RUSTUP_TOOLCHAIN")
            .ok()
            .or_else(|| read_toolchain_channel(&root.join("rust-toolchain.toml")));
        Config {
            root,
            toolchain,
            cache_dir: default_cache_dir(),
            limits: Limits::default(),
        }
    }

    /// Raiz do repositório quando o servidor roda a partir dele (`cargo run`).
    pub fn default_root() -> PathBuf {
        if let Ok(root) = std::env::var("RT_ROOT") {
            return PathBuf::from(root);
        }
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("server/ fica dentro do repositório")
            .to_path_buf()
    }

    pub fn tracer_script(&self) -> PathBuf {
        self.root.join("tracer").join("trace.py")
    }

    pub fn examples_dir(&self) -> PathBuf {
        self.root.join("examples")
    }

    pub fn web_dist(&self) -> PathBuf {
        self.root.join("web").join("dist")
    }
}

fn default_cache_dir() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("rust-tutor")
}

/// Lê `channel = "..."` de um `rust-toolchain.toml`, sem dependência de um parser TOML.
fn read_toolchain_channel(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    text.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        if key.trim() != "channel" {
            return None;
        }
        Some(value.trim().trim_matches('"').to_string())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_o_canal_do_toolchain() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("rust-toolchain.toml");
        std::fs::write(&path, "[toolchain]\nchannel = \"1.99.1\"\n").unwrap();
        assert_eq!(read_toolchain_channel(&path).as_deref(), Some("1.99.1"));
    }
}
