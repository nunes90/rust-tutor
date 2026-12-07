# rust-tutor

Visualizador passo a passo para Rust, na linha do Python Tutor: roda um programa pequeno linha por linha e mostra a stack, o heap e os bytes reais de cada variável.

**Status:** fase 0 (prova de conceito). Gera um `trace.json`; ainda não há visualizador. O plano completo está em [docs/PLANEJAMENTO.md](docs/PLANEJAMENTO.md).

## Requisitos

- Linux x86-64
- Rust (`rustc`)
- GDB com suporte a Python (`gdb -batch -ex 'python print(1)'` deve imprimir `1`)
- Python 3

## Uso

```sh
scripts/run.sh examples/01_ipaddr.rs
```

Gera `build/01_ipaddr.trace.json` e `build/01_ipaddr.stdout`. O formato está em [docs/formato-do-trace.md](docs/formato-do-trace.md).

## Estrutura

```
tracer/     traçador (Python, roda dentro do GDB)
scripts/    run.sh: compila e gera o trace
examples/   programas de teste
docs/       planejamento e formato do trace
viewer/     visualizador (fase 3)
cli/        CLI em Rust (fase 3)
```
