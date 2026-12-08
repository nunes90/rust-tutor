# rust-tutor

As funcionalidades do [codevisualizer.app](https://www.codevisualizer.app/) para Rust: playground com execução passo a passo, debugger, modo compilador, algoritmos, estruturas de dados e ferramentas. A diferença é que a memória mostrada é a real: stack, heap e os bytes de cada variável, lidos do programa rodando.

**Status:** fase 6. O playground no navegador mostra a execução passo a passo, a memória (stack, heap, setas e os bytes de cada valor) e o ownership (variáveis movidas e liberadas); há também o modo "Só executar". O plano está em [docs/PLANEJAMENTO.md](docs/PLANEJAMENTO.md).

## Requisitos

- Linux x86-64
- Rust (`rustc` e `cargo`; a versão fica em `rust-toolchain.toml`)
- GDB com suporte a Python (`gdb -batch -ex 'python print(1)'` deve imprimir `1`)
- Python 3
- Node.js 20 ou mais novo (só para construir o frontend)

## Uso

Primeira vez (constrói o frontend em `web/dist/`):

```sh
cd web && npm install && npm run build && cd ..
```

Depois:

```sh
cd server
cargo run -- serve --open                       # abre http://127.0.0.1:4000
```

Desenvolvendo o frontend, com recarga automática (o servidor precisa estar rodando):

```sh
cd web && npm run dev                           # http://localhost:5173
npm test                                        # testes da lógica do frontend
```

Linha de comando e testes do servidor ([API](docs/api.md)):

```sh
cd server
cargo run -- trace ../examples/01_ipaddr.rs     # imprime o trace JSON
cargo run -- run ../examples/06_entrada.rs --stdin ../examples/06_entrada.stdin
cargo test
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
web/        o app no navegador (Svelte + TypeScript)
```

## Licença

MIT. Veja [LICENSE](LICENSE).
