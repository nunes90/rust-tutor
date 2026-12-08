# API do servidor local

O servidor (`server/`) escuta em `http://127.0.0.1:4000` por padrão. Todas as respostas são JSON.

```sh
cd server
cargo run -- serve --open          # sobe e abre o navegador
cargo run -- trace ../examples/01_ipaddr.rs > ipaddr.json
cargo run -- run ../examples/06_entrada.rs --stdin ../examples/06_entrada.stdin
```

Por padrão o servidor só aceita conexões da própria máquina. Com `--host 0.0.0.0`, qualquer um que alcance a máquina pode executar código nela.

## `GET /api/health`

```json
{ "rustc": "rustc 1.99.1 (...)", "gdb": "GNU gdb ...", "edition": "2024", "trace_version": 3 }
```

## `GET /api/examples`

Os arquivos de `examples/`, em ordem de nome. `title` é a primeira linha de comentário; `stdin` vem do `.stdin` de mesmo nome, se existir.

```json
[ { "name": "01_ipaddr", "title": "Caso de teste da fase 0: ...", "code": "...", "stdin": "" } ]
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

## Erros

Status diferente de 200, com `{ "error": "mensagem" }`:

| Status | Quando |
|---|---|
| 413 | código ou entrada maiores que 64 KB |
| 504 | a compilação ou o traçador passaram do tempo limite |
| 500 | falha do servidor (por exemplo, o GDB não gravou o trace) |

## Limites

| Limite | Valor |
|---|---|
| Código / entrada | 64 KB cada |
| Compilação | 30 s |
| Execução (`/api/run`) | 5 s |
| Traçador | 20 s e 500 passos |
| Saída devolvida | 256 KB |
| Memória do programa | 2 GB de memória virtual; no trace, só o programa é limitado (o GDB não) |
| Execuções simultâneas | 2 (as outras esperam) |

O cabeçalho `x-cache: hit` indica uma resposta repetida do cache (os últimos 64 resultados).
