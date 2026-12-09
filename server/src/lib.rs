//! Servidor local do rust-tutor.
//!
//! - [`config`]: caminhos e limites.
//! - [`diagnostics`]: converte os erros do `rustc` (JSON) para o formato do trace.
//! - [`pipeline`]: compila, executa e traça um programa numa pasta temporária.
//! - [`regex_tool`]: testador de regex com o crate `regex`.
//! - [`complexity`]: estimativa de complexidade com o `syn`.
//! - [`project`]: projetos Cargo (abrir, listar arquivos, onde fica o build).
//! - [`cache`]: guarda resultados recentes, para não repetir o mesmo trabalho.
//! - [`app`]: as rotas HTTP.

pub mod app;
pub mod cache;
pub mod complexity;
pub mod config;
pub mod diagnostics;
pub mod pipeline;
pub mod project;
pub mod regex_tool;
