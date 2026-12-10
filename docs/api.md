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
{ "rustc": "rustc 1.99.1 (...)", "gdb": "GNU gdb ...", "edition": "2024", "trace_version": 5, "project": null }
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

## `POST /api/layout/repr-c`

O layout dos tipos com `#[repr(C)]` em cada struct e enum, para comparar com o do Rust. Pedido: `{ "code": "..." }` (um arquivo) ou `{ "path": "<root>", "bin": "banco" }` (um projeto). O código ganha `#[repr(C)]` na mesma linha de cada `struct` e `enum` (`tracer/instrument.py --repr-c`; ficam de fora os que já têm um `repr` e os enums sem variantes), compila e o GDB lê os tipos do binário, sem executar.

```jsonc
{ "ok": true, "types": [ ... ] }               // mesmo formato do campo types do trace
{ "ok": false, "reason": "com #[repr(C)] o código não compila: ..." }
```

Num projeto, o espelho com `repr(C)` fica em `~/.cache/rust-tutor/projects/<projeto>/repr-c/`, com um diretório de build próprio: a primeira vez compila as dependências de novo.

## `POST /api/fs/dirs`

As subpastas de uma pasta, para o botão "Escolher…" da interface. Pedido: `{ "path": "~/Projects" }`; vazio, a pasta do usuário.

```json
{
  "path": "/home/lucas/Projects",              // canônico
  "parent": "/home/lucas",                     // null na raiz
  "home": "/home/lucas",
  "cargo": false,                              // a própria pasta tem Cargo.toml
  "entries": [ { "name": "banco", "cargo": true }, { "name": "notas", "cargo": false } ],
  "truncated": false                           // mais de 1000 subpastas
}
```

Só pastas (links para pastas também), em ordem alfabética sem distinguir maiúsculas; ficam de fora as ocultas, `target` e `node_modules`. Pasta que não existe: `400`.

## `POST /api/project/trace` e `POST /api/project/run`

Pedido: `{ "path": "<root devolvido por open>", "bin": "banco", "stdin": "opcional" }`

As respostas têm o mesmo formato de `/api/trace` e `/api/run`. O trace tem `project` e o arquivo de cada passo (versão 4). O projeto compila com `cargo build` num diretório próprio em `~/.cache/rust-tutor/projects/` (ou `$XDG_CACHE_HOME`), com `opt-level = 0` e depuração completa; o programa roda com a raiz do projeto como pasta atual, como no `cargo run`. A primeira compilação baixa e compila as dependências e pode levar minutos. Projetos não passam pelo cache de respostas.

Compilar roda o `build.rs` e as macros procedurais do projeto, como um `cargo build`. O build usa um espelho do projeto no cache, com os `.rs` preparados para o traçador (as variáveis de cada bloco ficam visíveis até o `}`; ver `tracer/instrument.py`), com os mesmos caminhos e as mesmas linhas; `target/`, `.git` e pastas ocultas não entram. Se o espelho não compilar (uma dependência por caminho fora da pasta, por exemplo) ou o projeto passar de 5.000 arquivos ou 64 MB, vale o projeto original, compilado no lugar: só nesse caso o `Cargo.lock` pode aparecer na pasta do projeto, se ele faltar.

## `POST /api/regex`

Pedido:

```json
{
  "pattern": "(?P<ano>\\d{4})-(?P<mes>\\d{2})",
  "text": "2026-12",
  "flags": { "case_insensitive": false, "multi_line": false, "dot_matches_new_line": false, "ignore_whitespace": false, "swap_greed": false },
  "replacement": "$mes/$ano"
}
```

`flags` e `replacement` são opcionais. O padrão roda com o crate `regex` (a mesma sintaxe e o mesmo comportamento de um programa Rust). Todas as posições estão em unidades UTF-16, as do JavaScript.

Resposta com `"status": "ok"`: `groups` (índice e nome de cada grupo), `matches` (até 1000, cada um com `start`, `end`, `text` e `captures`, um por grupo, `null` se o grupo não participou), `truncated`, `replaced` (o texto com `replace_all`, se veio `replacement`) e `explanation` (a estrutura do padrão, uma linha por nó com `depth`, `text` e o trecho `start`/`end`).

Padrão inválido: `"status": "error"`, com `message` e, quando o parser sabe, o trecho `start`/`end` do erro. Padrão acima de 4 KB ou texto acima de 64 KB: `413`.

## `POST /api/complexity`

Pedido: `{ "code": "fn main() { ... }" }`

O código é lido com o `syn` e não é executado nem compilado; basta a sintaxe estar correta. Resposta:

```json
{
  "ok": true,
  "error": null,
  "functions": [
    {
      "name": "bolha",                    // métodos: "Tipo::metodo"
      "line": 2, "end_line": 11,
      "time": "O(n²)", "time_class": "n2",
      "space": "O(1)", "space_class": "1",
      "n_meaning": "n = tamanho de `v`",  // null quando é tudo O(1); com duas variáveis,
                                          // "n = tamanho de `a`, m = tamanho de `b`" (nomes entre crases)
      "reasons": [
        {
          "line": 5,
          "code": "for j in 0..n - 1 - i",
          "text": "laço sobre `0..n - 1 - i`: n voltas, dentro de outro laço: O(n²) no total",
          "kind": "time",                 // "time" ou "space"
          "cost": "O(n²)",                // o que esta linha soma ao total, com os laços de fora
          "dominant": true                // esta linha decide o resultado
        }
      ]
    }
  ]
}
```

Uma função pode ter até três variáveis de tamanho (n, m, k), uma por parâmetro: o `self`, as coleções (uma matriz como `&[Vec<T>]` dá duas, linhas e colunas), as estruturas do código e os números. Só as que aparecem em algum custo ganham letra; um número chamado `n`, `m` ou `k` fica com o próprio nome. Os custos podem ser produtos e somas: `O(n·m)`, `O(n + m)`, `O(n log m)`.

`time_class` e `space_class` são as classes da ferramenta Big-O (`1`, `log`, `n`, `nlogn`, `n2`, `n3`, `2n`, `fact`). Sintaxe inválida: `"ok": false` e `error` com `message`, `line` e `column`.

As regras, resumidas (o detalhe está no começo de `server/src/complexity.rs`):

- `for` sobre uma faixa ou coleção: n voltas; faixa de constantes (`0..10`, `0..TAM`): O(1). `while`/`loop` que divide ou dobra uma variável (`n /= 2`, `lo = meio + 1` com `meio = (lo + hi) / 2`): log n; os outros: n. Laços aninhados multiplicam.
- Biblioteca padrão pelo tipo da coleção, que vem das declarações, dos parâmetros e dos campos de structs: `sort` n log n, `binary_search` log n, `contains` n numa `Vec` e 1 num `HashSet`, `insert` num `BTreeMap` log n, `Vec::insert` n, etc.
- Cadeias de iterador (`v.iter().map(..).sum()`): n passos, vezes o custo das closures.
- Funções do próprio código: o custo de quem é chamado entra no de quem chama.
- Recursão: chamadas a si mesma num caminho (`if`/`match` pegam o maior ramo) e como o argumento encolhe. Uma com `n - 1`: n; duas ou mais: 2ⁿ; com `n / 2`: teorema mestre (busca binária log n, merge sort n log n); com as partes de um corte num pivô (`&mut v[..p]`, `&mut v[p + 1..]`): pior caso n níveis (quick sort n²), com a média no texto; com `n - 1` dentro de um laço: n!; descer por um filho da árvore: n no pior caso; visitar todos os filhos: n.
- Espaço extra: `vec![0; n]`, `collect`, cópias (`clone`, `to_vec`), `push` dentro de laços e a pilha da recursão. Não conta a entrada.

## Erros

Status diferente de 200, com `{ "error": "mensagem" }`:

| Status | Quando |
|---|---|
| 400 | pasta que não é um projeto Cargo, caminho relativo, binário inválido |
| 413 | código ou entrada maiores que 64 KB (no regex, padrão maior que 4 KB) |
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
