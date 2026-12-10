//! Projetos Cargo: abrir uma pasta, listar binários e arquivos, e onde fica o build.
//!
//! O projeto é lido no lugar. Para compilar, ele é espelhado em
//! [`Config::cache_dir`] com os `.rs` preparados pelo `tracer/instrument.py`
//! (`<cache>/projects/<nome>-<hash>/src`), e o build vai para o mesmo lugar, fora
//! do `target/` do projeto. Se o espelho não compilar, o projeto é compilado no
//! lugar; só aí o `Cargo.lock` pode aparecer na pasta do usuário, se faltar.
//! Compilar roda o `build.rs` do projeto, como um `cargo build` faria.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use serde::Serialize;
use serde_json::Value;
use tokio::process::Command;

use crate::config::Config;
use crate::pipeline::PipelineError;

#[derive(Debug, Clone, Serialize)]
pub struct ProjectInfo {
    /// Raiz do workspace, caminho absoluto. Os caminhos de `files`, dos passos do
    /// trace e dos erros de compilação são relativos a ela.
    pub root: String,
    /// Nome do pacote da raiz (ou da pasta, num workspace virtual).
    pub name: String,
    pub bins: Vec<String>,
    /// Binário escolhido de início: `default-run`, ou o que tem o nome do pacote, ou o primeiro.
    pub default_bin: Option<String>,
    pub files: Vec<ProjectFile>,
    /// Havia mais arquivos ou mais código do que o limite: parte ficou sem conteúdo.
    pub truncated: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectFile {
    /// Caminho relativo à raiz, com `/`.
    pub path: String,
    pub size: u64,
    /// `None` quando o arquivo passa do limite de tamanho.
    pub content: Option<String>,
}

/// As subpastas de uma pasta, para o seletor de projeto da interface.
#[derive(Debug, Serialize)]
pub struct DirListing {
    /// A pasta listada, canônica.
    pub path: String,
    /// A pasta de cima; `None` na raiz.
    pub parent: Option<String>,
    /// A pasta do usuário (o `~`), para o atalho da interface.
    pub home: Option<String>,
    /// A própria pasta tem `Cargo.toml`.
    pub cargo: bool,
    pub entries: Vec<DirEntry>,
    /// Havia mais pastas do que o limite.
    pub truncated: bool,
}

#[derive(Debug, Serialize)]
pub struct DirEntry {
    pub name: String,
    /// A subpasta tem `Cargo.toml`: é um projeto.
    pub cargo: bool,
}

/// Quantas subpastas uma listagem devolve.
const MAX_DIR_ENTRIES: usize = 1000;

/// Lista as subpastas de `path` (vazio: a pasta do usuário). Pula as
/// escondidas, `target` e `node_modules`; segue links para pastas.
pub fn list_dirs(path: &str) -> Result<DirListing, PipelineError> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let dir = if path.trim().is_empty() {
        home.clone()
            .ok_or_else(|| PipelineError::BadRequest("HOME não está definido".into()))?
    } else {
        expand_path(path)?
    };
    let dir = std::fs::canonicalize(&dir).map_err(|e| {
        PipelineError::BadRequest(format!("pasta não encontrada: {} ({e})", dir.display()))
    })?;
    let read = std::fs::read_dir(&dir).map_err(|e| {
        PipelineError::BadRequest(format!("não consegui ler {}: {e}", dir.display()))
    })?;
    let mut entries: Vec<DirEntry> = read
        .filter_map(Result::ok)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if name.starts_with('.') || name == "target" || name == "node_modules" {
                return None;
            }
            let full = e.path();
            // metadata segue links: um link para uma pasta aparece como pasta
            if !std::fs::metadata(&full).is_ok_and(|m| m.is_dir()) {
                return None;
            }
            let cargo = full.join("Cargo.toml").is_file();
            Some(DirEntry { name, cargo })
        })
        .collect();
    entries.sort_by_key(|e| e.name.to_lowercase());
    let truncated = entries.len() > MAX_DIR_ENTRIES;
    entries.truncate(MAX_DIR_ENTRIES);
    Ok(DirListing {
        cargo: dir.join("Cargo.toml").is_file(),
        parent: dir.parent().map(|p| p.display().to_string()),
        home: home
            .and_then(|h| std::fs::canonicalize(h).ok())
            .map(|h| h.display().to_string()),
        path: dir.display().to_string(),
        entries,
        truncated,
    })
}

/// Troca `~` pela pasta do usuário e confere que o caminho é absoluto.
pub fn expand_path(path: &str) -> Result<PathBuf, PipelineError> {
    let path = path.trim();
    let expanded = match path.strip_prefix("~") {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            let home = std::env::var_os("HOME")
                .ok_or_else(|| PipelineError::BadRequest("HOME não está definido".into()))?;
            PathBuf::from(home).join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(path),
    };
    if !expanded.is_absolute() {
        return Err(PipelineError::BadRequest(format!(
            "use um caminho absoluto (ou começando com ~): {path}"
        )));
    }
    Ok(expanded)
}

/// Lê os metadados (`cargo metadata`) e os arquivos do projeto em `path`.
///
/// `path` pode ser a pasta do projeto, qualquer pasta dentro dela, ou o `Cargo.toml`.
pub async fn open(config: &Config, path: &Path) -> Result<ProjectInfo, PipelineError> {
    let dir = if path.file_name().is_some_and(|n| n == "Cargo.toml") {
        path.parent().unwrap_or(path).to_path_buf()
    } else {
        path.to_path_buf()
    };
    if !dir.is_dir() {
        return Err(PipelineError::BadRequest(format!(
            "pasta não encontrada: {}",
            dir.display()
        )));
    }

    let mut cmd = Command::new("cargo");
    cmd.args([
        "metadata",
        "--no-deps",
        "--format-version",
        "1",
        "--offline",
    ])
    .current_dir(&dir)
    .stdin(Stdio::null())
    .kill_on_drop(true);
    if let Some(toolchain) = &config.toolchain {
        cmd.env("RUSTUP_TOOLCHAIN", toolchain);
    }
    let output = tokio::time::timeout(config.limits.compile_timeout, cmd.output())
        .await
        .map_err(|_| PipelineError::Timeout("o cargo metadata"))??;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let reason = stderr
            .lines()
            .find(|l| l.starts_with("error"))
            .unwrap_or("o cargo não reconheceu a pasta como projeto");
        return Err(PipelineError::BadRequest(format!(
            "{}: {reason}",
            dir.display()
        )));
    }
    let meta: Value = serde_json::from_slice(&output.stdout)
        .map_err(|e| PipelineError::Internal(format!("cargo metadata inválido: {e}")))?;

    let root = PathBuf::from(meta["workspace_root"].as_str().unwrap_or_default());
    let root = std::fs::canonicalize(&root).unwrap_or(root);
    let (name, bins, default_bin) = read_targets(&meta, &root);
    let limits = &config.limits;
    let (max_files, max_bytes) = (limits.max_project_files, limits.max_project_bytes);
    let walk_root = root.clone();
    let (files, truncated) =
        tokio::task::spawn_blocking(move || list_files(&walk_root, max_files, max_bytes))
            .await
            .map_err(|e| PipelineError::Internal(e.to_string()))?;
    Ok(ProjectInfo {
        root: root.to_string_lossy().into_owned(),
        name,
        bins,
        default_bin,
        files,
        truncated,
    })
}

/// Nome do pacote da raiz, binários de todos os membros e o binário padrão.
fn read_targets(meta: &Value, root: &Path) -> (String, Vec<String>, Option<String>) {
    let packages = meta["packages"].as_array().cloned().unwrap_or_default();
    let root_manifest = root.join("Cargo.toml");
    let root_package = packages.iter().find(|p| {
        p["manifest_path"]
            .as_str()
            .is_some_and(|m| Path::new(m) == root_manifest)
    });
    let name = root_package
        .and_then(|p| p["name"].as_str())
        .map(str::to_string)
        .or_else(|| root.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_default();

    let mut bins = Vec::new();
    for package in &packages {
        for target in package["targets"].as_array().into_iter().flatten() {
            let is_bin = target["kind"]
                .as_array()
                .is_some_and(|k| k.iter().any(|k| k == "bin"));
            if let (true, Some(n)) = (is_bin, target["name"].as_str()) {
                bins.push(n.to_string());
            }
        }
    }
    let default_run = root_package.and_then(|p| p["default_run"].as_str());
    let default_bin = default_run
        .filter(|d| bins.iter().any(|b| b == d))
        .map(str::to_string)
        .or_else(|| bins.iter().find(|b| **b == name).cloned())
        .or_else(|| bins.first().cloned());
    (name, bins, default_bin)
}

/// Arquivos `.rs` e `Cargo.toml` do projeto, fora de `target/` e de pastas ocultas.
fn list_files(root: &Path, max_files: usize, max_bytes: usize) -> (Vec<ProjectFile>, bool) {
    let mut found = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    let mut truncated = false;
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_dir() {
                if !(name.starts_with('.') || name == "target" || name == "node_modules") {
                    stack.push(entry.path());
                }
            } else if kind.is_file() && (name.ends_with(".rs") || name == "Cargo.toml") {
                if found.len() >= max_files {
                    truncated = true;
                    continue;
                }
                let size = entry.metadata().map(|m| m.len()).unwrap_or(0);
                found.push((entry.path(), size));
            }
        }
    }
    // src/main.rs primeiro, depois o resto de src/, depois o resto em ordem alfabética.
    let rel = |p: &Path| {
        p.strip_prefix(root)
            .unwrap_or(p)
            .to_string_lossy()
            .replace('\\', "/")
    };
    found.sort_by_key(|(p, _)| {
        let r = rel(p);
        let rank = if r == "src/main.rs" {
            0
        } else if r.starts_with("src/") {
            1
        } else if r == "Cargo.toml" {
            2
        } else {
            3
        };
        (rank, r)
    });

    let mut budget = max_bytes as u64;
    let files = found
        .into_iter()
        .map(|(path, size)| {
            let content = if size <= budget {
                std::fs::read_to_string(&path).ok()
            } else {
                truncated = true;
                None
            };
            if content.is_some() {
                budget -= size;
            }
            ProjectFile {
                path: rel(&path),
                size,
                content,
            }
        })
        .collect();
    (files, truncated)
}

/// Pasta de build do projeto: `<cache>/projects/<nome>-<hash da raiz>/`.
///
/// Dentro dela, `build/` recebe o `cargo build` e `mir/` o build com o dump da MIR
/// (opções diferentes; no mesmo diretório, um invalidaria o outro).
pub fn build_dir(config: &Config, root: &Path) -> PathBuf {
    let mut h = DefaultHasher::new();
    root.hash(&mut h);
    let name: String = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    config
        .cache_dir
        .join("projects")
        .join(format!("{name}-{:016x}", h.finish()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expande_o_til() {
        let home = std::env::var("HOME").unwrap();
        assert_eq!(
            expand_path("~/Projects/x").unwrap(),
            Path::new(&home).join("Projects/x")
        );
        assert!(expand_path("relativo/x").is_err());
    }

    #[test]
    fn lista_rs_fora_do_target() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for (p, c) in [
            ("Cargo.toml", "[package]"),
            ("src/main.rs", "fn main() {}"),
            ("src/a/b.rs", "pub fn b() {}"),
            ("target/debug/build/x/out/gerado.rs", ""),
            (".git/x.rs", ""),
            ("README.md", ""),
        ] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), c).unwrap();
        }
        let (files, truncated) = list_files(root, 10, 1024);
        let paths: Vec<_> = files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(paths, ["src/main.rs", "src/a/b.rs", "Cargo.toml"]);
        assert!(!truncated);
        let (files, truncated) = list_files(root, 10, 12);
        assert!(truncated);
        assert_eq!(files[0].content.as_deref(), Some("fn main() {}"));
        assert!(files[1].content.is_none());
    }
}
