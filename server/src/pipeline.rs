//! Compilar, executar e traçar um programa, cada um numa pasta temporária própria.
//!
//! A pasta é apagada quando o [`Job`] sai de escopo (`tempfile::TempDir` faz
//! isso no `Drop`).

use std::fmt;
use std::io;
use std::path::PathBuf;
use std::process::{ExitStatus, Stdio};
use std::time::{Duration, Instant};

use serde::Serialize;
use serde_json::Value;
use tempfile::TempDir;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;

use crate::config::Config;
use crate::diagnostics::{self, CompileError};

/// Edição do Rust usada para compilar (a do livro).
pub const EDITION: &str = "2024";
/// Nome do crate do programa do usuário; o traçador começa em `programa::main`.
const CRATE: &str = "programa";
const SOURCE: &str = "main.rs";

#[derive(Debug)]
pub enum PipelineError {
    /// Uma etapa passou do tempo limite.
    Timeout(&'static str),
    /// Falha do próprio servidor (rustc ou gdb ausentes, arquivo que não abriu...).
    Internal(String),
}

impl fmt::Display for PipelineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PipelineError::Timeout(stage) => write!(f, "{stage} passou do tempo limite"),
            PipelineError::Internal(msg) => write!(f, "{msg}"),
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
    /// Avisos do compilador (o programa compilou mesmo assim).
    pub warnings: Vec<CompileError>,
}

pub enum Compiled {
    Ok(Job),
    /// Não compilou; erros e avisos na ordem do `rustc`.
    Failed(Vec<CompileError>),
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

    pub async fn compile(&self, code: &str) -> Result<Compiled, PipelineError> {
        let dir = tempfile::Builder::new().prefix("rust-tutor-").tempdir()?;
        tokio::fs::write(dir.path().join(SOURCE), code).await?;
        let bin = dir.path().join(CRATE);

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
        .current_dir(dir.path())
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
        if !output.status.success() {
            return Ok(Compiled::Failed(diagnostics));
        }
        Ok(Compiled::Ok(Job {
            dir,
            bin,
            warnings: diagnostics,
        }))
    }

    /// Executa o programa sem traçar (modo compilador).
    pub async fn run(&self, job: &Job, stdin: &str) -> Result<RunOutput, PipelineError> {
        let limits = &self.config.limits;
        let mut cmd = Command::new(&job.bin);
        cmd.current_dir(job.dir.path())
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
            .current_dir(dir)
            .env("RT_CRATE", CRATE)
            .env("RT_SOURCE", dir.join(SOURCE))
            .env("RT_OUT", &out)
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

    /// Trace no lugar de um programa que não compilou (mesmo formato, sem passos).
    pub fn compile_error_trace(&self, errors: &[CompileError]) -> Value {
        serde_json::json!({
            "version": 3,
            "source": SOURCE,
            "rustc": self.rustc_version,
            "stop_reason": "compile_error",
            "compile_errors": errors,
            "steps": [],
            "stdout": "",
            "stderr": "",
        })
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
