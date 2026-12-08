# rust-tutor

As funcionalidades do [codevisualizer.app](https://www.codevisualizer.app/) para Rust: playground com execução passo a passo, debugger, modo compilador, algoritmos, estruturas de dados e ferramentas. A diferença é que a memória mostrada é a real: stack, heap e os bytes de cada variável, lidos do programa rodando.

**Status:** fase 2 (heap e ponteiros). Gera um `trace.json` com stack, heap, bytes e layout de cada valor; ainda não há interface. O plano está em [docs/PLANEJAMENTO.md](docs/PLANEJAMENTO.md).

## Requisitos

- Linux x86-64
- Rust (`rustc`)
- GDB com suporte a Python (`gdb -batch -ex 'python print(1)'` deve imprimir `1`)
- Python 3

## Uso

```sh
scripts/run.sh examples/01_ipaddr.rs            # gera build/01_ipaddr.trace.json
scripts/run.sh meu.rs entrada.txt               # com entrada padrão
python3 tests/run_tests.py                      # testes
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
server/     servidor local em Rust (fase 3)
web/        o app no navegador (fase 4)
```

## Licença

MIT. Veja [LICENSE](LICENSE).
