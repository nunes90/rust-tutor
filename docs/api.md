# API do servidor local

O servidor (`server/`) escuta em `http://127.0.0.1:4000` por padrão. Todas as respostas são JSON.

```sh
cd server
cargo run -- serve --open          # sobe e abre o navegador
cargo run -- trace ../examples/01_ipaddr.rs > ipaddr.json
cargo run -- run ../examples/06_entrada.rs --stdin ../examples/06_entrada.stdin
cargo run -- serve --project ~/Projects/meu-projeto          # a interface abre o projeto
cargo run -- trace --project ../examples/projetos/banco --bin banco
```

Por padrão o servidor só aceita conexões da própria máquina. Com `--host 0.0.0.0`, qualquer um que alcance a máquina pode executar código nela.

## `GET /api/health`

```json
{ "rustc": "rustc 1.99.1 (...)", "gdb": "GNU gdb ...", "edition": "2024", "trace_version": 4, "project": null }
```

`project` é a pasta passada em `serve --project`, ou `null`.

## `GET /api/examples`

Os arquivos de `examples/`, na ordem de `examples/galeria.json` (capítulos do livro); os que não estão lá vêm no fim, em "Outros". `title` é a primeira linha de comentário; `stdin` vem do `.stdin` de mesmo nome, se existir; `label` é o nome curto da galeria.

```json
[ { "name": "10_ownership", "title": "...", "code": "...", "stdin": "",
    "label": "Move e drop", "chapter": 4, "section": "Ownership" } ]
```

## `POST /api/trace`

Pedido: `{ "code": "fn main() { ... }", "stdin": "opcional" }`

Resposta: o trace descrito em [formato-do-trace.md](formato-do-trace.md), com estes campos a mais:

| Campo | Conteúdo |
|---|---|
| `stdout`, `stderr` | saída completa do programa; o console de cada passo é `stdout[0..stdout_len]` |
| `output_truncated` | a saída passou do limite (256 KB) e foi cortada |
| `warnings` | avisos do compilador, no mesmo formato de `compile_errors` |

Se o código não compila, a resposta ainda é `200`, com `"stop_reason": "compile_error"`, `compile_errors` preenchido e `steps` vazio.

## `POST /api/run`

Executa sem traçar (o modo compilador). Mesmo pedido.

```json
{
  "compiled": true,
  "compile_errors": [],
  "warnings": [],
  "run": {
    "stdout": "...", "stderr": "...",
    "exit_code": 0,          // null se morreu por sinal
    "signal": null,
    "timed_out": false,
    "truncated": false,
    "duration_ms": 3
  }
}
```

Se não compila: `{ "compiled": false, "compile_errors": [...], "run": null }`.

## `POST /api/project/open`

Pedido: `{ "path": "~/Projects/banco" }`. Aceita a pasta do projeto, uma pasta dentro dele ou o `Cargo.toml`; `~` vira a pasta do usuário; caminhos relativos são recusados.

```json
{
  "root": "/home/lucas/Projects/banco",       // raiz do workspace
  "name": "banco",
  "bins": ["banco"],
  "default_bin": "banco",                     // default-run, o binário com o nome do pacote, ou o primeiro
  "files": [ { "path": "src/main.rs", "size": 412, "content": "..." } ],
  "truncated": false
}
```

`files` traz os `.rs` e `Cargo.toml` fora de `target/` e de pastas ocultas (até 400 arquivos e 4 MB de conteúdo; acima disso, `content` vem `null` e `truncated` vem `true`). Pasta que não é projeto: `400`.

## `POST /api/project/trace` e `POST /api/project/run`

Pedido: `{ "path": "<root devolvido por open>", "bin": "banco", "stdin": "opcional" }`

As respostas têm o mesmo formato de `/api/trace` e `/api/run`. O trace tem `project` e o arquivo de cada passo (versão 4). O projeto compila com `cargo build` num diretório próprio em `~/.cache/rust-tutor/projects/` (ou `$XDG_CACHE_HOME`), com `opt-level = 0` e depuração completa; o programa roda com a raiz do projeto como pasta atual, como no `cargo run`. A primeira compilação baixa e compila as dependências e pode levar minutos. Projetos não passam pelo cache de respostas.

Compilar roda o `build.rs` e as macros procedurais do projeto, como um `cargo build`. O único arquivo que pode aparecer na pasta do projeto é o `Cargo.lock`, se ele faltar.

## Erros

Status diferente de 200, com `{ "error": "mensagem" }`:

| Status | Quando |
|---|---|
| 400 | pasta que não é um projeto Cargo, caminho relativo, binário inválido |
| 413 | código ou entrada maiores que 64 KB |
| 504 | a compilação ou o traçador passaram do tempo limite |
| 500 | falha do servidor (por exemplo, o GDB não gravou o trace) |

## Limites

| Limite | Valor |
|---|---|
| Código / entrada | 64 KB cada |
| Compilação | 30 s (projeto Cargo: 10 min, por causa das dependências) |
| Execução (`/api/run`) | 5 s |
| Traçador | 20 s e 500 passos |
| Saída devolvida | 256 KB |
| Memória do programa | 2 GB de memória virtual; no trace, só o programa é limitado (o GDB não) |
| Execuções simultâneas | 2 (as outras esperam) |

O cabeçalho `x-cache: hit` indica uma resposta repetida do cache (os últimos 64 resultados).
