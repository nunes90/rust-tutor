# server

Servidor local em Rust (axum): recebe o código, compila, executa ou traça e devolve JSON.

```sh
cargo run -- serve --open
cargo test
```

| Módulo | Papel |
|---|---|
| `config.rs` | caminhos (traçador, exemplos, frontend) e limites |
| `pipeline.rs` | compilar, executar e traçar numa pasta temporária, com `setrlimit` |
| `diagnostics.rs` | erros do `rustc --error-format=json` e do `cargo build --message-format=json` |
| `project.rs` | projetos Cargo: metadados, arquivos, pasta de build no cache |
| `cache.rs` | últimos resultados em memória |
| `app.rs` | rotas HTTP |
| `main.rs` | linha de comando (`serve`, `trace`, `run`; `--project` para projetos Cargo) |

A API está em [docs/api.md](../docs/api.md).
