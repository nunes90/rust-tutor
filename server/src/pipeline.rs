//! Compilar, executar e traçar um programa, cada um numa pasta temporária própria.
//!
//! A pasta é apagada quando o [`Job`] sai de escopo (`tempfile::TempDir` faz
//! isso no `Drop`). Um projeto Cargo compila no lugar, com o build num diretório
//! do cache ([`crate::project::build_dir`]); a pasta temporária guarda só o trace.

use std::ffi::OsStr;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tempfile::TempDir;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::config::Config;
use crate::diagnostics::{self, CompileError};
use crate::project;

/// Edição do Rust usada para compilar (a do livro).
pub const EDITION: &str = "2024";
/// Nome do crate do programa do usuário; o traçador começa em `programa::main`.
const CRATE: &str = "programa";
const SOURCE: &str = "main.rs";

#[derive(Debug)]
pub enum PipelineError {
    /// Uma etapa passou do tempo limite.
    Timeout(&'static str),
    /// Pedido inválido (pasta que não é um projeto, binário que não existe...).
    BadRequest(String),
    /// Falha do próprio servidor (rustc ou gdb ausentes, arquivo que não abriu...).
    Internal(String),
}

impl fmt::Display for PipelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PipelineError::Timeout(stage) => write!(f, "{stage} passou do tempo limite"),
            PipelineError::BadRequest(msg) | PipelineError::Internal(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for PipelineError {}

impl From<io::Error> for PipelineError {
    fn from(e: io::Error) -> Self {
        PipelineError::Internal(e.to_string())
    }
}

/// Um programa compilado, pronto para executar ou traçar.
pub struct Job {
    dir: TempDir,
    bin: PathBuf,
    /// Pasta onde o programa roda: a temporária, ou a raiz do projeto (como no `cargo run`).
    cwd: PathBuf,
    kind: JobKind,
    /// Avisos do compilador (o programa compilou mesmo assim).
    pub warnings: Vec<CompileError>,
}

enum JobKind {
    /// Um arquivo, compilado com o `rustc` numa pasta temporária.
    Single,
    Project {
        /// Onde estão os fontes que foram compilados: o espelho preparado no
        /// cache, ou o próprio projeto.
        root: PathBuf,
        bin: String,
        /// Diretório de build só para a MIR (análise de ownership).
        mir_target: PathBuf,
    },
}

pub enum Compiled {
    Ok(Job),
    /// Não compilou; erros e avisos na ordem do `rustc`.
    Failed(Vec<CompileError>),
}

/// O layout dos tipos com `#[repr(C)]`, para comparar com o do Rust.
pub enum ReprC {
    /// A lista de tipos, no formato do campo `types` do trace.
    Types(Value),
    /// Por que não deu (o código não compila com `repr(C)`, por exemplo).
    Failed(String),
}

#[derive(Debug, Serialize)]
pub struct RunOutput {
    pub stdout: String,
    pub stderr: String,
    /// Código de saída; `None` se o processo morreu por um sinal.
    pub exit_code: Option<i32>,
    pub signal: Option<i32>,
    pub timed_out: bool,
    /// A saída passou de `max_output_bytes` e foi cortada.
    pub truncated: bool,
    pub duration_ms: u128,
}

pub struct Pipeline {
    pub config: Config,
    pub rustc_version: String,
    pub gdb_version: String,
}

impl Pipeline {
    /// Confere que `rustc` e `gdb` existem e guarda as versões.
    pub async fn new(config: Config) -> Result<Self, PipelineError> {
        let rustc = command_output(rustc_command(&config).arg("--version"))
            .await
            .map_err(|e| PipelineError::Internal(format!("não consegui rodar o rustc: {e}")))?;
        let gdb = command_output(Command::new("gdb").arg("--version"))
            .await
            .map_err(|e| PipelineError::Internal(format!("não consegui rodar o gdb: {e}")))?;
        Ok(Pipeline {
            config,
            rustc_version: rustc.trim().to_string(),
            gdb_version: gdb.lines().next().unwrap_or_default().trim().to_string(),
        })
    }

    /// Compila o código. O traçador recebe uma versão preparada por
    /// `tracer/instrument.py` (o último `let` de cada bloco fica visível ao GDB,
    /// com as mesmas linhas); se ela não compilar, vale o código original, que
    /// também dá as mensagens de erro.
    pub async fn compile(&self, code: &str) -> Result<Compiled, PipelineError> {
        let dir = tempfile::Builder::new().prefix("rust-tutor-").tempdir()?;
        let source = dir.path().join(SOURCE);
        tokio::fs::write(&source, code).await?;
        let bin = dir.path().join(CRATE);

        if self.instrument(&source).await {
            match self.rustc(dir.path()).await? {
                (true, diagnostics) => {
                    return Ok(Compiled::Ok(Job {
                        cwd: dir.path().to_path_buf(),
                        dir,
                        bin,
                        kind: JobKind::Single,
                        warnings: diagnostics,
                    }));
                }
                (false, _) => tokio::fs::write(&source, code).await?,
            }
        }
        let (ok, diagnostics) = self.rustc(dir.path()).await?;
        if !ok {
            return Ok(Compiled::Failed(diagnostics));
        }
        Ok(Compiled::Ok(Job {
            cwd: dir.path().to_path_buf(),
            dir,
            bin,
            kind: JobKind::Single,
            warnings: diagnostics,
        }))
    }

    /// O layout dos tipos do código com `#[repr(C)]` em cada struct e enum
    /// (os que já têm um `repr` ficam como estão). Compila sem executar.
    pub async fn repr_c_types(&self, code: &str) -> Result<ReprC, PipelineError> {
        let dir = tempfile::Builder::new().prefix("rust-tutor-").tempdir()?;
        let source = dir.path().join(SOURCE);
        tokio::fs::write(&source, code).await?;
        if !self
            .instrument_with(&[OsStr::new("--repr-c"), source.as_os_str(), source.as_os_str()])
            .await
        {
            return Ok(ReprC::Failed("não consegui pôr o #[repr(C)] no código".into()));
        }
        let (ok, diagnostics) = self.rustc(dir.path()).await?;
        if !ok {
            return Ok(ReprC::Failed(repr_c_error(&diagnostics)));
        }
        self.describe_types(&dir.path().join(CRATE), CRATE, dir.path())
            .await
    }

    /// O mesmo, num projeto Cargo: um segundo espelho no cache, com o `repr(C)`,
    /// compilado à parte (a primeira vez compila as dependências de novo).
    pub async fn repr_c_types_project(&self, root: &Path, bin: &str) -> Result<ReprC, PipelineError> {
        let build = project::build_dir(&self.config, root).join("repr-c");
        let mirror = build.join("src");
        if !self
            .instrument_with(&[
                OsStr::new("--tree"),
                OsStr::new("--repr-c"),
                root.as_os_str(),
                mirror.as_os_str(),
            ])
            .await
        {
            return Ok(ReprC::Failed(
                "o projeto é grande demais para a comparação com #[repr(C)]".into(),
            ));
        }
        let mirror = tokio::fs::canonicalize(&mirror).await.unwrap_or(mirror);
        match self.cargo_build(&mirror, root, bin, &build).await? {
            Ok(job) => {
                self.describe_types(&job.bin, &bin.replace('-', "_"), job.dir.path())
                    .await
            }
            Err(diagnostics) => Ok(ReprC::Failed(repr_c_error(&diagnostics))),
        }
    }

    /// Lê o layout dos tipos do crate no binário, com o GDB, sem executar.
    async fn describe_types(&self, bin: &Path, krate: &str, dir: &Path) -> Result<ReprC, PipelineError> {
        let out = dir.join("tipos.json");
        let mut cmd = Command::new("gdb");
        cmd.args(["-batch", "-nx", "-x"])
            .arg(self.config.root.join("tracer").join("type_layout.py"))
            .arg(bin)
            .env("RT_CRATE", krate)
            .env("RT_OUT", &out)
            .env_remove("RT_SOURCE")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true);
        let status = tokio::time::timeout(self.config.limits.trace_timeout, cmd.status())
            .await
            .map_err(|_| PipelineError::Timeout("a leitura dos tipos"))??;
        let text = match tokio::fs::read_to_string(&out).await {
            Ok(text) if status.success() => text,
            _ => return Ok(ReprC::Failed("o GDB não leu os tipos".into())),
        };
        let value: Value = serde_json::from_str(&text)
            .map_err(|e| PipelineError::Internal(format!("tipos inválidos: {e}")))?;
        Ok(ReprC::Types(value.get("types").cloned().unwrap_or(Value::Array(vec![]))))
    }

    /// Roda `tracer/instrument.py` com estes argumentos; `false` se falhou.
    async fn instrument_with(&self, args: &[&OsStr]) -> bool {
        let status = Command::new("python3")
            .arg(self.config.root.join("tracer").join("instrument.py"))
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status();
        matches!(
            tokio::time::timeout(Duration::from_secs(30), status).await,
            Ok(Ok(s)) if s.success()
        )
    }

    /// Prepara `source` no lugar; `false` se o script falhou (o original fica).
    async fn instrument(&self, source: &Path) -> bool {
        let status = Command::new("python3")
            .arg(self.config.root.join("tracer").join("instrument.py"))
            .arg(source)
            .arg(source)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status();
        matches!(
            tokio::time::timeout(std::time::Duration::from_secs(10), status).await,
            Ok(Ok(s)) if s.success()
        )
    }

    /// Roda o rustc em `dir` sobre `main.rs`: (compilou?, diagnósticos).
    async fn rustc(&self, dir: &Path) -> Result<(bool, Vec<CompileError>), PipelineError> {
        let mut cmd = rustc_command(&self.config);
        cmd.args([
            "-g",
            "-C",
            "opt-level=0",
            "--edition",
            EDITION,
            "--crate-name",
            CRATE,
        ])
        .args(["--error-format=json", SOURCE, "-o", CRATE])
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
        let child = cmd.spawn()?;
        let output =
            tokio::time::timeout(self.config.limits.compile_timeout, child.wait_with_output())
                .await
                .map_err(|_| PipelineError::Timeout("a compilação"))??;
        let diagnostics = diagnostics::parse(&String::from_utf8_lossy(&output.stderr));
        Ok((output.status.success(), diagnostics))
    }

    /// Compila o binário `bin` do projeto Cargo em `root` (a raiz do workspace).
    ///
    /// O build e o traçador usam um espelho do projeto no cache, com os `.rs`
    /// preparados por `tracer/instrument.py` (as variáveis de cada bloco ficam
    /// visíveis até o `}`), com os mesmos caminhos relativos e as mesmas linhas.
    /// Se o espelho não der certo (projeto grande demais, dependência por caminho
    /// fora da pasta...), vale o original, que também dá as mensagens de erro. O
    /// programa sempre roda na pasta do projeto, como no `cargo run`.
    pub async fn compile_project(&self, root: &Path, bin: &str) -> Result<Compiled, PipelineError> {
        let build = project::build_dir(&self.config, root);
        let mirror = build.join("src");
        if self.mirror_project(root, &mirror).await {
            let mirror = tokio::fs::canonicalize(&mirror).await.unwrap_or(mirror);
            if let Ok(job) = self.cargo_build(&mirror, root, bin, &build).await? {
                return Ok(Compiled::Ok(job));
            }
        }
        Ok(match self.cargo_build(root, root, bin, &build).await? {
            Ok(job) => Compiled::Ok(job),
            Err(diagnostics) => Compiled::Failed(diagnostics),
        })
    }

    /// Espelha o projeto em `mirror` com os `.rs` preparados; `false` se não deu.
    async fn mirror_project(&self, root: &Path, mirror: &Path) -> bool {
        let status = Command::new("python3")
            .arg(self.config.root.join("tracer").join("instrument.py"))
            .arg("--tree")
            .arg(root)
            .arg(mirror)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .status();
        matches!(
            tokio::time::timeout(Duration::from_secs(30), status).await,
            Ok(Ok(s)) if s.success()
        )
    }

    /// `cargo build` em `dir` (o projeto ou o espelho); o programa vai rodar em `cwd`.
    async fn cargo_build(
        &self,
        dir: &Path,
        cwd: &Path,
        bin: &str,
        build: &Path,
    ) -> Result<Result<Job, Vec<CompileError>>, PipelineError> {
        let mut cmd = cargo_command(&self.config);
        cmd.args(["build", "--bin", bin, "--message-format=json"])
            .current_dir(dir)
            .env("CARGO_TARGET_DIR", build.join("build"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        let child = cmd.spawn()?;
        let output = tokio::time::timeout(
            self.config.limits.project_build_timeout,
            child.wait_with_output(),
        )
        .await
        .map_err(|_| PipelineError::Timeout("o cargo build"))??;

        let result = diagnostics::parse_cargo(&String::from_utf8_lossy(&output.stdout), bin);
        let mut diagnostics = result.diagnostics;
        let executable = result.executable.filter(|_| output.status.success());
        let Some(executable) = executable else {
            if !diagnostics.iter().any(|d| d.level == "error") {
                // Erro do próprio cargo (Cargo.toml inválido, dependência que não
                // baixou...): vem como texto no stderr, sem JSON.
                diagnostics.push(cargo_failure(&String::from_utf8_lossy(&output.stderr)));
            }
            return Ok(Err(diagnostics));
        };
        let tmp = tempfile::Builder::new().prefix("rust-tutor-").tempdir()?;
        Ok(Ok(Job {
            dir: tmp,
            bin: PathBuf::from(executable),
            cwd: cwd.to_path_buf(),
            kind: JobKind::Project {
                root: dir.to_path_buf(),
                bin: bin.to_string(),
                mir_target: build.join("mir"),
            },
            warnings: diagnostics,
        }))
    }

    /// Executa o programa sem traçar (modo compilador).
    pub async fn run(&self, job: &Job, stdin: &str) -> Result<RunOutput, PipelineError> {
        let limits = &self.config.limits;
        let mut cmd = Command::new(&job.bin);
        cmd.current_dir(&job.cwd)
            .env("RUST_BACKTRACE", "0")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        apply_limits(
            &mut cmd,
            Some(limits.memory_bytes),
            limits.run_timeout.as_secs() + 1,
            limits.max_file_bytes,
        );

        let started = Instant::now();
        let mut child = cmd.spawn()?;
        let mut child_stdin = child.stdin.take().expect("stdin configurado como pipe");
        let input = stdin.as_bytes().to_vec();
        // A entrada é escrita numa tarefa separada: se o programa não ler tudo,
        // a escrita não trava a leitura da saída.
        tokio::spawn(async move {
            let _ = child_stdin.write_all(&input).await;
        });
        let stdout = child.stdout.take().expect("stdout configurado como pipe");
        let stderr = child.stderr.take().expect("stderr configurado como pipe");
        let max = limits.max_output_bytes;

        let finished = tokio::time::timeout(limits.run_timeout, async {
            let (out, err) = tokio::join!(read_limited(stdout, max), read_limited(stderr, max));
            let status = child.wait().await;
            (out, err, status)
        })
        .await;

        let (out, err, status, timed_out) = match finished {
            Ok((out, err, status)) => (out?, err?, Some(status?), false),
            Err(_) => {
                let _ = child.kill().await;
                ((Vec::new(), false), (Vec::new(), false), None, true)
            }
        };
        let (exit_code, signal) = status.map(exit_info).unwrap_or((None, None));
        Ok(RunOutput {
            stdout: String::from_utf8_lossy(&out.0).into_owned(),
            stderr: String::from_utf8_lossy(&err.0).into_owned(),
            exit_code,
            signal,
            timed_out,
            truncated: out.1 || err.1,
            duration_ms: started.elapsed().as_millis(),
        })
    }

    /// Roda o traçador (GDB + tracer/trace.py) e devolve o trace, com a saída do programa.
    pub async fn trace(&self, job: &Job, stdin: &str) -> Result<Value, PipelineError> {
        let limits = &self.config.limits;
        let dir = job.dir.path();
        let (out, stdout_path, stderr_path) = (
            dir.join("trace.json"),
            dir.join("stdout.txt"),
            dir.join("stderr.txt"),
        );
        let stdin_path = if stdin.is_empty() {
            None
        } else {
            let p = dir.join("stdin.txt");
            tokio::fs::write(&p, stdin).await?;
            Some(p)
        };
        let log = std::fs::File::create(dir.join("gdb.log"))?;

        let mut cmd = Command::new("gdb");
        cmd.args(["-batch", "-nx", "-x"])
            .arg(self.config.tracer_script())
            .arg(&job.bin)
            .current_dir(&job.cwd);
        match &job.kind {
            JobKind::Single => {
                cmd.env("RT_CRATE", CRATE)
                    .env("RT_SOURCE", dir.join(SOURCE));
            }
            JobKind::Project {
                root,
                bin,
                mir_target,
            } => {
                let ownership = dir.join("ownership.json");
                self.project_ownership(root, bin, mir_target, &ownership)
                    .await?;
                cmd.env("RT_CRATE", bin.replace('-', "_"))
                    .env("RT_SOURCE_ROOT", root)
                    .env("RT_CARGO_BIN", bin)
                    .env("RT_OWNERSHIP_FILE", &ownership);
            }
        }
        cmd.env("RT_OUT", &out)
            .env("RT_STDOUT", &stdout_path)
            .env("RT_STDERR", &stderr_path)
            .env(
                "RT_STDIN",
                stdin_path
                    .as_deref()
                    .map(|p| p.as_os_str())
                    .unwrap_or_default(),
            )
            .env("RT_MAX_STEPS", limits.max_steps.to_string())
            .env("RT_TIMEOUT", limits.trace_timeout.as_secs().to_string())
            .env("RT_RUSTC", &self.rustc_version)
            .env("RT_MEMORY_BYTES", limits.memory_bytes.to_string())
            // O traçador roda o rustc de novo para obter a MIR (move e drop): mesma
            // edição e mesma toolchain da compilação.
            .env("RT_EDITION", EDITION)
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .kill_on_drop(true);
        // Sem limite de memória no GDB: ele precisa de bem mais memória virtual que
        // o programa, e o GDB 18 nem inicia com 1 GB. O limite de memória vai só
        // para o programa, pelo traçador (RT_MEMORY_BYTES).
        apply_limits(
            &mut cmd,
            None,
            limits.trace_timeout.as_secs() + 30,
            limits.max_file_bytes,
        );

        if let Some(toolchain) = &self.config.toolchain {
            cmd.env("RUSTUP_TOOLCHAIN", toolchain);
        }
        let mut child = cmd.spawn()?;
        // Margem além do RT_TIMEOUT: o traçador para sozinho e ainda grava o JSON.
        let hard_limit = limits.trace_timeout + Duration::from_secs(15);
        if tokio::time::timeout(hard_limit, child.wait())
            .await
            .is_err()
        {
            let _ = child.kill().await;
            return Err(PipelineError::Timeout("o traçador"));
        }

        let text = tokio::fs::read_to_string(&out).await.map_err(|_| {
            let log = std::fs::read_to_string(dir.join("gdb.log")).unwrap_or_default();
            let tail: Vec<&str> = log.lines().rev().take(15).collect();
            let tail: Vec<&str> = tail.into_iter().rev().collect();
            PipelineError::Internal(format!(
                "o traçador não gravou o trace:\n{}",
                tail.join("\n")
            ))
        })?;
        let mut trace: Value = serde_json::from_str(&text)
            .map_err(|e| PipelineError::Internal(format!("trace inválido: {e}")))?;

        let (stdout, out_cut) = read_file_limited(&stdout_path, limits.max_output_bytes).await;
        let (stderr, err_cut) = read_file_limited(&stderr_path, limits.max_output_bytes).await;
        if let Value::Object(map) = &mut trace {
            map.insert("stdout".into(), Value::String(stdout));
            map.insert("stderr".into(), Value::String(stderr));
            map.insert("output_truncated".into(), Value::Bool(out_cut || err_cut));
            map.insert(
                "warnings".into(),
                serde_json::to_value(&job.warnings).unwrap_or_default(),
            );
        }
        Ok(trace)
    }

    /// Análise de ownership de um projeto, gravada em `out` para o traçador.
    ///
    /// Roda antes do GDB e fora dos limites dele: na primeira vez, o build da MIR
    /// compila também as dependências. Se falhar, grava `{"error": ...}` e o trace
    /// segue sem ownership.
    async fn project_ownership(
        &self,
        root: &Path,
        bin: &str,
        mir_target: &Path,
        out: &Path,
    ) -> Result<(), PipelineError> {
        let mut cmd = Command::new("python3");
        cmd.arg(self.config.root.join("tracer").join("ownership.py"))
            .arg("--cargo")
            .arg(root)
            .arg(bin)
            .arg(mir_target)
            .current_dir(root)
            .stdin(Stdio::null())
            .kill_on_drop(true);
        for (key, value) in cargo_env(&self.config) {
            cmd.env(key, value);
        }
        let result =
            tokio::time::timeout(self.config.limits.project_build_timeout, cmd.output()).await;
        let text = match result {
            Ok(Ok(output)) if output.status.success() => {
                String::from_utf8_lossy(&output.stdout).into_owned()
            }
            Ok(Ok(output)) => {
                let stderr = String::from_utf8_lossy(&output.stderr);
                let reason = stderr.trim().lines().last().unwrap_or("a análise falhou");
                serde_json::json!({ "error": reason }).to_string()
            }
            Ok(Err(e)) => serde_json::json!({ "error": e.to_string() }).to_string(),
            Err(_) => {
                serde_json::json!({ "error": "a análise passou do tempo limite" }).to_string()
            }
        };
        tokio::fs::write(out, text).await?;
        Ok(())
    }

    /// Trace no lugar de um programa que não compilou (mesmo formato, sem passos).
    ///
    /// `project`: o binário, num projeto Cargo (aí `source` fica nulo: os erros
    /// dizem o arquivo de cada um).
    pub fn compile_error_trace(&self, errors: &[CompileError], project: Option<&str>) -> Value {
        serde_json::json!({
            "version": 5,
            "source": if project.is_some() { None } else { Some(SOURCE) },
            "project": project.map(|bin| serde_json::json!({ "bin": bin })),
            "rustc": self.rustc_version,
            "stop_reason": "compile_error",
            "compile_errors": errors,
            "steps": [],
            "stdout": "",
            "stderr": "",
        })
    }
}

/// Ambiente do `cargo`: toolchain do rust-tutor e perfil de desenvolvimento sem
/// otimização e com informação de depuração completa, mesmo que o `Cargo.toml` do
/// projeto diga outra coisa (vale só para o diretório de build do rust-tutor).
fn cargo_env(config: &Config) -> Vec<(&'static str, String)> {
    let mut env = vec![
        ("CARGO_PROFILE_DEV_OPT_LEVEL", "0".to_string()),
        ("CARGO_PROFILE_DEV_DEBUG", "true".to_string()),
        ("CARGO_TERM_COLOR", "never".to_string()),
    ];
    if let Some(toolchain) = &config.toolchain {
        env.push(("RUSTUP_TOOLCHAIN", toolchain.clone()));
    }
    env
}

fn cargo_command(config: &Config) -> Command {
    let mut cmd = Command::new("cargo");
    for (key, value) in cargo_env(config) {
        cmd.env(key, value);
    }
    cmd
}

/// Erro de compilação sintético com a mensagem de texto do cargo.
fn cargo_failure(stderr: &str) -> CompileError {
    let message = stderr
        .lines()
        .find(|l| l.trim_start().starts_with("error"))
        .unwrap_or("o cargo build falhou")
        .trim()
        .to_string();
    CompileError {
        level: "error".into(),
        code: None,
        message,
        file: None,
        line: None,
        column: None,
        end_line: None,
        end_column: None,
        label: None,
        rendered: Some(stderr.trim().to_string()),
    }
}

/// A primeira mensagem de erro de uma compilação com `repr(C)`.
fn repr_c_error(diagnostics: &[CompileError]) -> String {
    match diagnostics.iter().find(|d| d.level == "error") {
        Some(d) => format!("com #[repr(C)] o código não compila: {}", d.message),
        None => "com #[repr(C)] o código não compila".into(),
    }
}

fn rustc_command(config: &Config) -> Command {
    let mut cmd = Command::new("rustc");
    if let Some(toolchain) = &config.toolchain {
        cmd.env("RUSTUP_TOOLCHAIN", toolchain);
    }
    cmd
}

async fn command_output(cmd: &mut Command) -> io::Result<String> {
    let output = cmd.stdin(Stdio::null()).output().await?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Limites do sistema operacional para o processo filho (valem também para os netos).
fn apply_limits(cmd: &mut Command, memory: Option<u64>, cpu_seconds: u64, file_bytes: u64) {
    let set = |resource, value: u64| -> io::Result<()> {
        let limit = libc::rlimit {
            rlim_cur: value as libc::rlim_t,
            rlim_max: value as libc::rlim_t,
        };
        // SAFETY: setrlimit só lê a struct passada.
        if unsafe { libc::setrlimit(resource, &limit) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    };
    // SAFETY: a closure roda no filho, entre o fork e o exec, e só chama
    // setrlimit, que é seguro nesse momento (não aloca nem trava).
    unsafe {
        cmd.pre_exec(move || {
            if let Some(memory) = memory {
                set(libc::RLIMIT_AS, memory)?;
            }
            set(libc::RLIMIT_CPU, cpu_seconds)?;
            set(libc::RLIMIT_FSIZE, file_bytes)?;
            Ok(())
        });
    }
}

/// Lê até `max` bytes; o resto é descartado. Devolve (bytes, cortou?).
async fn read_limited(mut pipe: impl AsyncRead + Unpin, max: usize) -> io::Result<(Vec<u8>, bool)> {
    let mut buf = Vec::new();
    (&mut pipe)
        .take(max as u64 + 1)
        .read_to_end(&mut buf)
        .await?;
    let truncated = buf.len() > max;
    buf.truncate(max);
    if truncated {
        // Continua lendo e descartando, para o programa não travar com o pipe cheio.
        tokio::io::copy(&mut pipe, &mut tokio::io::sink()).await?;
    }
    Ok((buf, truncated))
}

async fn read_file_limited(path: &std::path::Path, max: usize) -> (String, bool) {
    match tokio::fs::read(path).await {
        Ok(mut bytes) => {
            let truncated = bytes.len() > max;
            bytes.truncate(max);
            (String::from_utf8_lossy(&bytes).into_owned(), truncated)
        }
        Err(_) => (String::new(), false),
    }
}

fn exit_info(status: ExitStatus) -> (Option<i32>, Option<i32>) {
    use std::os::unix::process::ExitStatusExt;
    (status.code(), status.signal())
}
