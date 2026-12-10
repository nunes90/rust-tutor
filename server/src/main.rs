//! `rust-tutor`: linha de comando do servidor local.
//!
//! ```text
//! rust-tutor serve [--port 4000] [--open] [--project pasta]   sobe o servidor
//! rust-tutor trace arquivo.rs [--stdin f]                     imprime o trace JSON
//! rust-tutor trace --project pasta [--bin nome] [--stdin f]   o mesmo, num projeto Cargo
//! rust-tutor run arquivo.rs [--stdin f]                       executa e mostra a saída
//! rust-tutor run --project pasta [--bin nome] [--stdin f]
//! ```

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rust_tutor::app::{AppState, router};
use rust_tutor::config::Config;
use rust_tutor::pipeline::{Compiled, Pipeline};
use rust_tutor::project;

#[derive(Parser)]
#[command(
    name = "rust-tutor",
    version,
    about = "Visualizador passo a passo para Rust"
)]
struct Cli {
    #[command(subcommand)]
    command: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Sobe o servidor HTTP local.
    Serve {
        #[arg(long, default_value_t = 4000)]
        port: u16,
        /// Endereço de escuta. Fora de 127.0.0.1, qualquer um na rede pode
        /// executar código na sua máquina.
        #[arg(long, default_value = "127.0.0.1")]
        host: String,
        /// Abre o navegador.
        #[arg(long)]
        open: bool,
        /// Projeto Cargo que a interface abre de início.
        #[arg(long)]
        project: Option<PathBuf>,
    },
    /// Compila e traça um arquivo (ou um projeto); imprime o trace JSON.
    Trace {
        #[arg(required_unless_present = "project")]
        arquivo: Option<PathBuf>,
        #[command(flatten)]
        target: ProjectArgs,
        #[arg(long)]
        stdin: Option<PathBuf>,
    },
    /// Compila e executa um arquivo (ou um projeto), sem trace.
    Run {
        #[arg(required_unless_present = "project")]
        arquivo: Option<PathBuf>,
        #[command(flatten)]
        target: ProjectArgs,
        #[arg(long)]
        stdin: Option<PathBuf>,
    },
}

#[derive(clap::Args)]
struct ProjectArgs {
    /// Pasta de um projeto Cargo, no lugar de um arquivo.
    #[arg(long, conflicts_with = "arquivo")]
    project: Option<PathBuf>,
    /// Binário do projeto (padrão: o do pacote, ou o primeiro).
    #[arg(long, requires = "project")]
    bin: Option<String>,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let pipeline = match Pipeline::new(Config::for_root(Config::default_root())).await {
        Ok(p) => p,
        Err(e) => {
            eprintln!("erro: {e}");
            return ExitCode::FAILURE;
        }
    };
    let result = match cli.command {
        Cmd::Serve {
            port,
            host,
            open,
            project,
        } => serve(pipeline, &host, port, open, project).await,
        Cmd::Trace {
            arquivo,
            target,
            stdin,
        } => trace(&pipeline, arquivo, target, stdin.as_ref()).await,
        Cmd::Run {
            arquivo,
            target,
            stdin,
        } => run(&pipeline, arquivo, target, stdin.as_ref()).await,
    };
    match result {
        Ok(code) => code,
        Err(e) => {
            eprintln!("erro: {e}");
            ExitCode::FAILURE
        }
    }
}

type AnyError = Box<dyn std::error::Error>;

async fn serve(
    pipeline: Pipeline,
    host: &str,
    port: u16,
    open: bool,
    project: Option<PathBuf>,
) -> Result<ExitCode, AnyError> {
    let project = match project {
        Some(p) => {
            let p = std::fs::canonicalize(&p).map_err(|e| format!("{}: {e}", p.display()))?;
            println!("projeto: {}", p.display());
            Some(p)
        }
        None => None,
    };
    // Na imagem Docker o servidor escuta em 0.0.0.0 para a porta publicada
    // chegar até ele; quem decide quem alcança é o `-p 127.0.0.1:4000:4000`.
    let container = std::env::var_os("RT_CONTAINER").is_some();
    if host != "127.0.0.1" && host != "localhost" && !container {
        eprintln!(
            "aviso: escutando em {host}; qualquer um que alcance esse endereço pode executar código aqui"
        );
    }
    println!("{}", pipeline.rustc_version);
    println!("{}", pipeline.gdb_version);
    let web = pipeline.config.web_dist();
    if !web.is_dir() {
        println!("(sem frontend em {}: só a API responde)", web.display());
    }
    let listener = tokio::net::TcpListener::bind((host, port)).await?;
    let url = format!("http://{host}:{port}/");
    if container {
        println!("rust-tutor no contêiner: abra http://localhost:{port}/ (a porta publicada pelo docker)");
    } else {
        println!("rust-tutor em {url}");
    }
    if open {
        // Se não houver navegador, segue sem ele.
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }
    axum::serve(listener, router(AppState::with_project(pipeline, project))).await?;
    Ok(ExitCode::SUCCESS)
}

async fn read_stdin(stdin: Option<&PathBuf>) -> Result<String, AnyError> {
    Ok(match stdin {
        Some(p) => tokio::fs::read_to_string(p).await?,
        None => String::new(),
    })
}

/// Compila o arquivo ou o projeto. Num projeto, devolve também o binário escolhido.
async fn compile(
    pipeline: &Pipeline,
    arquivo: Option<PathBuf>,
    target: ProjectArgs,
) -> Result<(Compiled, Option<String>), AnyError> {
    match (arquivo, target.project) {
        (_, Some(dir)) => {
            let info = project::open(&pipeline.config, &absolute(&dir)?).await?;
            let bin = target
                .bin
                .or(info.default_bin)
                .ok_or("o projeto não tem binários")?;
            let compiled = pipeline
                .compile_project(Path::new(&info.root), &bin)
                .await?;
            Ok((compiled, Some(bin)))
        }
        (Some(arquivo), None) => {
            let code = tokio::fs::read_to_string(&arquivo).await?;
            Ok((pipeline.compile(&code).await?, None))
        }
        (None, None) => Err("informe um arquivo ou --project".into()),
    }
}

fn absolute(path: &Path) -> Result<PathBuf, AnyError> {
    Ok(std::fs::canonicalize(path).map_err(|e| format!("{}: {e}", path.display()))?)
}

async fn trace(
    pipeline: &Pipeline,
    arquivo: Option<PathBuf>,
    target: ProjectArgs,
    stdin: Option<&PathBuf>,
) -> Result<ExitCode, AnyError> {
    let input = read_stdin(stdin).await?;
    let value = match compile(pipeline, arquivo, target).await? {
        (Compiled::Failed(errors), bin) => pipeline.compile_error_trace(&errors, bin.as_deref()),
        (Compiled::Ok(job), _) => pipeline.trace(&job, &input).await?,
    };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(ExitCode::SUCCESS)
}

async fn run(
    pipeline: &Pipeline,
    arquivo: Option<PathBuf>,
    target: ProjectArgs,
    stdin: Option<&PathBuf>,
) -> Result<ExitCode, AnyError> {
    let input = read_stdin(stdin).await?;
    match compile(pipeline, arquivo, target).await?.0 {
        Compiled::Failed(errors) => {
            for e in errors {
                eprintln!("{}", e.rendered.unwrap_or(e.message));
            }
            Ok(ExitCode::FAILURE)
        }
        Compiled::Ok(job) => {
            let out = pipeline.run(&job, &input).await?;
            print!("{}", out.stdout);
            eprint!("{}", out.stderr);
            if out.timed_out {
                eprintln!("(passou do tempo limite)");
            }
            Ok(ExitCode::from(
                out.exit_code.unwrap_or(1).clamp(0, 255) as u8
            ))
        }
    }
}
