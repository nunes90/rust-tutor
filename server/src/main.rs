//! `rust-tutor`: linha de comando do servidor local.
//!
//! ```text
//! rust-tutor serve [--port 4000] [--open]     sobe o servidor
//! rust-tutor trace arquivo.rs [--stdin f]     imprime o trace JSON
//! rust-tutor run arquivo.rs [--stdin f]       executa e mostra a saída
//! ```

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use rust_tutor::app::{AppState, router};
use rust_tutor::config::Config;
use rust_tutor::pipeline::{Compiled, Pipeline};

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
    },
    /// Compila e traça um arquivo; imprime o trace JSON.
    Trace {
        arquivo: PathBuf,
        #[arg(long)]
        stdin: Option<PathBuf>,
    },
    /// Compila e executa um arquivo, sem trace.
    Run {
        arquivo: PathBuf,
        #[arg(long)]
        stdin: Option<PathBuf>,
    },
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
        Cmd::Serve { port, host, open } => serve(pipeline, &host, port, open).await,
        Cmd::Trace { arquivo, stdin } => trace(&pipeline, &arquivo, stdin.as_ref()).await,
        Cmd::Run { arquivo, stdin } => run(&pipeline, &arquivo, stdin.as_ref()).await,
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
) -> Result<ExitCode, AnyError> {
    if host != "127.0.0.1" && host != "localhost" {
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
    println!("rust-tutor em {url}");
    if open {
        // Se não houver navegador, segue sem ele.
        let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    }
    axum::serve(listener, router(AppState::new(pipeline))).await?;
    Ok(ExitCode::SUCCESS)
}

async fn read_inputs(
    arquivo: &PathBuf,
    stdin: Option<&PathBuf>,
) -> Result<(String, String), AnyError> {
    let code = tokio::fs::read_to_string(arquivo).await?;
    let input = match stdin {
        Some(p) => tokio::fs::read_to_string(p).await?,
        None => String::new(),
    };
    Ok((code, input))
}

async fn trace(
    pipeline: &Pipeline,
    arquivo: &PathBuf,
    stdin: Option<&PathBuf>,
) -> Result<ExitCode, AnyError> {
    let (code, input) = read_inputs(arquivo, stdin).await?;
    let value = match pipeline.compile(&code).await? {
        Compiled::Failed(errors) => pipeline.compile_error_trace(&errors),
        Compiled::Ok(job) => pipeline.trace(&job, &input).await?,
    };
    println!("{}", serde_json::to_string_pretty(&value)?);
    Ok(ExitCode::SUCCESS)
}

async fn run(
    pipeline: &Pipeline,
    arquivo: &PathBuf,
    stdin: Option<&PathBuf>,
) -> Result<ExitCode, AnyError> {
    let (code, input) = read_inputs(arquivo, stdin).await?;
    match pipeline.compile(&code).await? {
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
