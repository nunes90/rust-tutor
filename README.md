# rust-tutor

As funcionalidades do [codevisualizer.app](https://www.codevisualizer.app/) para Rust: playground com execução passo a passo, debugger, modo compilador, algoritmos, estruturas de dados e ferramentas. A diferença é que a memória mostrada é a real: stack, heap e os bytes de cada variável, lidos do programa rodando.

**Status:** fase 3 (servidor local). O servidor compila, executa e traça programas e devolve stack, heap, bytes e layout de cada valor; a interface no navegador é a fase 4. O plano está em [docs/PLANEJAMENTO.md](docs/PLANEJAMENTO.md).

## Requisitos

- Linux x86-64
- Rust (`rustc` e `cargo`; a versão fica em `rust-toolchain.toml`)
- GDB com suporte a Python (`gdb -batch -ex 'python print(1)'` deve imprimir `1`)
- Python 3

## Uso

Servidor local ([API](docs/api.md)):

```sh
cd server
cargo run -- serve --open                       # http://127.0.0.1:4000
cargo run -- trace ../examples/01_ipaddr.rs     # imprime o trace JSON
cargo run -- run ../examples/06_entrada.rs --stdin ../examples/06_entrada.stdin
cargo test                                      # testes do servidor
```

Traçador direto, sem o servidor:

```sh
scripts/run.sh examples/01_ipaddr.rs            # gera build/01_ipaddr.trace.json
python3 tests/run_tests.py                      # testes do traçador
python3 tests/run_tests.py --update             # regrava os traces esperados
```

O formato do trace está em [docs/formato-do-trace.md](docs/formato-do-trace.md).

## Estrutura

```
tracer/     traçador (Python, roda dentro do GDB), layout e heap
scripts/    run.sh: compila e gera o trace
examples/   programas de teste (.stdin = entrada padrão)
tests/      testes e traces esperados
docs/       planejamento e formato do trace
server/     servidor local em Rust (axum)
web/        o app no navegador (fase 4)
```

## Licença

MIT. Veja [LICENSE](LICENSE).
