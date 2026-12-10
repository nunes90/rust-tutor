# rust-tutor

As funcionalidades do [codevisualizer.app](https://www.codevisualizer.app/) para Rust: playground com execução passo a passo, debugger, modo compilador, algoritmos, estruturas de dados e ferramentas. A diferença é que a memória mostrada é a real: stack, heap e os bytes de cada variável, lidos do programa rodando.

**Status:** fase 6b. O playground no navegador mostra a execução passo a passo, a memória (stack, heap, setas e os bytes de cada valor) e o ownership (variáveis movidas e liberadas); há também o modo "Só executar". Além do editor, abre arquivos `.rs` e projetos Cargo inteiros, com vários arquivos e dependências. O plano está em [docs/PLANEJAMENTO.md](docs/PLANEJAMENTO.md).

## Requisitos

- Linux x86-64
- Rust (`rustc` e `cargo`; a versão fica em `rust-toolchain.toml`)
- GDB com suporte a Python (`gdb -batch -ex 'python print(1)'` deve imprimir `1`)
- Python 3
- Node.js 20 ou mais novo (só para construir o frontend)

Ou só o Docker (veja abaixo).

## Com Docker

A imagem traz tudo: o servidor, o frontend, o Rust, o GDB e o Python.

```sh
docker compose up --build        # a primeira vez demora; depois, só docker compose up
```

Abra http://localhost:4000. A porta só aceita conexões desta máquina.

- A pasta `~/Projects` entra no contêiner no mesmo caminho de fora, somente leitura, e o `HOME` é o mesmo: em "Projeto Cargo", tanto `~/Projects/meu-projeto` quanto `/home/voce/Projects/meu-projeto` funcionam. Outra pasta, com o caminho absoluto: `RT_PROJETOS=/caminho/da/pasta docker compose up`.
- Os builds dos projetos e as dependências baixadas ficam no volume `cache`, de uma execução para outra.
- Outra versão do Rust: `docker compose build --build-arg RUST_VERSION=1.xx.y`.
- Sem o compose: `docker build -t rust-tutor .` e `docker run --rm --init -p 127.0.0.1:4000:4000 -v rust-tutor-cache:/home/tutor/.cache -e HOME=$HOME -v $HOME/Projects:$HOME/Projects:ro rust-tutor`.

No contêiner, o GDB não consegue desligar a aleatorização de endereços (o Docker bloqueia), então os endereços mudam a cada execução, assim como o lixo da memória que ainda não foi escrita (bytes de preenchimento, uma variável lida antes de receber valor). O resto do passo a passo é o mesmo.

## Uso

Primeira vez (constrói o frontend em `web/dist/`):

```sh
cd web && npm install && npm run build && cd ..
```

Depois:

```sh
cd server
cargo run -- serve --open                       # abre http://127.0.0.1:4000
cargo run -- serve --open --project ~/Projects/meu-projeto   # já abre um projeto Cargo
```

Na interface, "Arquivo" é o editor (com "Abrir .rs", arrastar um arquivo e "Baixar"); "Projeto Cargo" abre uma pasta com `Cargo.toml`: digite o caminho ou use "Escolher…", que navega pelas pastas a partir do `~` e marca as que são projetos. Os arquivos do projeto aparecem em abas, somente leitura: edite no seu editor e clique em Recarregar. O build vai para `~/.cache/rust-tutor/`, sem tocar no `target/` do projeto. Compilar roda o `build.rs` do projeto, como um `cargo build`: abra só projetos em que você confia.

O botão "Compartilhar" copia um link com o código, a entrada, o passo e a aba (tudo dentro da própria URL, depois do `#`); quem abre roda o mesmo programa e chega ao mesmo ponto. Os botões PNG e SVG ao lado das abas baixam a aba aberta como imagem.

Um programa pode declarar botões de operação em comentários: `// rust-tutor: operacao Inserir = inserir(&mut raiz, {valor});` e, na linha onde as chamadas entram, `// rust-tutor: operacoes`. No passo a passo aparecem a operação, o valor e "Aplicar e rodar", que acrescenta a chamada e roda de novo (veja `examples/36_operacoes.rs`).

Em "Ferramentas" ficam uma calculadora de bits, um testador de regex (com o crate `regex` de verdade), o gráfico das classes Big-O, um analisador que estima a complexidade de cada função do código do editor e o "Layout", que mostra como cada struct e enum fica nos bytes (campos reordenados, padding, a tag ou o nicho de cada variante, instâncias de verdade e a comparação com `#[repr(C)]`). No passo a passo, a aba "Tipos" mostra o mesmo para os tipos do programa, com os valores do passo atual.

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
cargo run -- trace --project ../examples/projetos/banco   # projeto Cargo
cargo test
```

Traçador direto, sem o servidor:

```sh
scripts/run.sh examples/01_ipaddr.rs            # gera build/01_ipaddr.trace.json
python3 tests/run_tests.py                      # testes do traçador
python3 tests/test_instrument.py                # testes da preparação do código (último let visível)
python3 tests/run_tests.py --update             # regrava os traces esperados
```

O formato do trace está em [docs/formato-do-trace.md](docs/formato-do-trace.md).

## Estrutura

```
tracer/     traçador (Python, roda dentro do GDB), layout e heap
scripts/    run.sh: compila e gera o trace
examples/   programas de teste (.stdin = entrada padrão); projetos/ tem projetos Cargo
tests/      testes e traces esperados
docs/       planejamento e formato do trace
server/     servidor local em Rust (axum)
web/        o app no navegador (Svelte + TypeScript)
Dockerfile, compose.yaml   a imagem Docker
```

## Licença

MIT. Veja [LICENSE](LICENSE).
