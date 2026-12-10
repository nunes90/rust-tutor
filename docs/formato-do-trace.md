# Formato do trace

O `trace.json` é o contrato entre o traçador e o frontend. Qualquer mudança incompatível sobe o campo `version`. A versão atual é a 5: a 4 mais o número de cada chamada e os valores de retorno (campos novos, sem mudar os antigos).

## Versão 1 (fase 1): stack e layout

```jsonc
{
  "version": 1,
  "source": "01_ipaddr.rs",
  "crate": "ex_01_ipaddr",
  "rustc": "rustc 1.99.1 (...)",
  "stdin": null,                       // texto usado como entrada padrão, ou null
  "stop_reason": "exited",             // ver tabela abaixo
  "exit_code": 0,                      // null se o processo não terminou
  "panic": null,                       // ou { "message", "line", "column", "file" }
  "signal": null,                      // ou o nome do sinal que matou o programa ("SIGABRT")
  "compile_errors": [],                // ver abaixo; se houver erro, steps vem vazio
  "steps": [ /* passos */ ]
}
```

| `stop_reason` | Significado |
|---|---|
| `exited` | o programa terminou normalmente |
| `panic` | o programa entrou em pânico; o último passo tem `"panic": true` |
| `signal` | o programa recebeu um sinal (ex.: `SIGABRT` ao passar do limite de memória); o último passo tem `"signal": "SIGABRT"` |
| `compile_error` | não compilou; veja `compile_errors` |
| `max_steps` | atingiu `RT_MAX_STEPS` (laço longo ou infinito) |
| `timeout` | atingiu `RT_TIMEOUT` segundos |
| `left_user_code` | a execução saiu do arquivo do usuário sem terminar |
| `gdb_error: ...` | erro do GDB |

### Passo

```jsonc
{
  "line": 12,            // próxima linha a executar, como no Python Tutor
  "depth": 1,            // quantos frames do usuário existem (para step over/into/out)
  "stdout_len": 0,       // bytes que o programa já tinha escrito na saída padrão
  "panic": true,         // só no último passo, quando houve pânico
  "signal": "SIGABRT",   // só no último passo, quando o programa recebeu um sinal
  "frames": [            // do mais recente para o mais antigo; só frames do usuário
    {
      "function": "ex_01_ipaddr::main",
      "line": 12,
      "locals": [ /* variáveis */ ]
    }
  ]
}
```

Para mostrar o console até o passo atual, o frontend pega os primeiros `stdout_len` bytes da saída do programa (o servidor manda os dois juntos a partir da fase 3).

### Variável

```jsonc
{
  "name": "_home",
  "is_arg": false,
  "decl_line": 11,
  "type": "ex_01_ipaddr::IpAddr",
  "size": 24,
  "addr": "0x7fffffff9e38",
  "bytes": "ff ff ff ff ff ff ff ff 7f 00 00 01 ...",   // ordem da memória (little-endian)
  "value": "ex_01_ipaddr::IpAddr::V4(127, 0, 0, 1)",    // texto do GDB; não depender do formato
  "changed": true,        // nova neste passo ou com bytes diferentes do passo anterior
  "layout": { "segments": [...], "enums": [...] }
}
```

Se a leitura falhar, vem `error` no lugar de `type`/`bytes`/`value`. Se só o layout falhar, vem `layout_error`.

### Layout

`segments` cobre todos os bytes do valor, em ordem de offset:

```jsonc
{ "path": "V4.__0", "offset": 8, "size": 1, "role": "data", "type": "u8" }
{ "path": "V6.__0.vec.buf.inner.ptr.pointer.pointer", "offset": 8, "size": 8,
  "role": "data", "type": "*const u8", "pointer": true }
```

| `role` | Significado |
|---|---|
| `data` | dado de um campo (da variante ativa, num enum) |
| `tag` | tag separada de um enum, ou o valor inteiro de um enum sem dados |
| `niche` | bytes onde mora a marca do enum, vistos de uma variante que não os usa |
| `padding` | bytes de alinhamento entre campos de uma struct ou tupla |
| `unused` | bytes de um enum que a variante ativa não usa |

`path` segue os nomes do DWARF: campos de tupla e variantes tuple-like se chamam `__0`, `__1`…; elementos de array, `[0]`, `[1]`…. Os caminhos dentro da biblioteca padrão são longos (`vec.buf.inner.cap.__0`); encurtar é papel do frontend.

`enums` tem um item para cada enum encontrado no valor, inclusive dentro de campos:

```jsonc
{
  "path": "",                          // "" = o próprio valor
  "type": "ex_01_ipaddr::IpAddr",
  "active": "V4",
  "variants": { "V4": [["__0", 8, 1], ...], "V6": [["__0.vec.buf.inner.cap.__0", 0, 8], ...] },
  "kind": "niche",                     // niche | tag | unknown
  "discriminant": { "offset": 0, "size": 8 },
  "niche_in": "V6.__0.vec.buf.inner.cap.__0"   // só quando kind == "niche"
}
```

Em `variants`, cada variante lista seus campos achatados como `[caminho, offset, tamanho]`, relativos ao início do enum.

### Erro de compilação

```jsonc
{
  "level": "error",                    // error | warning
  "code": "E0382",
  "message": "borrow of moved value: `s`",
  "line": 6, "column": 16, "end_line": 6, "end_column": 19,
  "label": "value borrowed here after move",
  "rendered": "error[E0382]: ..."      // texto completo, como no terminal
}
```

## Versão 2 (fase 2): heap e ponteiros

Cada passo ganha `heap`, e os segmentos de ponteiro ganham `points_to`.

### Objeto

```jsonc
{
  "id": "h1",                         // estável no trace inteiro (endereço + tipo)
  "kind": "heap",                     // heap | static (literal dentro do binário)
  "addr": "0x5555555acd60",
  "type": "[u8; 3]",
  "size": 3,
  "bytes": "3a 3a 31",
  "layout": { "segments": [...], "enums": [...] },   // mesmo formato das variáveis
  // só em coleções:
  "collection": "String",             // Vec | String | VecDeque | HashMap | slice | str
  "len": 3,
  "capacity": 3,                      // Vec, String, VecDeque
  "text": "::1",                      // String e str
  "head": 7,                          // VecDeque: onde a fila começa no buffer circular
  "buckets": 4, "occupied": [1],      // HashMap: posições do bloco e quais estão ocupadas
  "truncated": true                   // objeto maior que 4096 bytes, cortado
}
```

Um objeto aparece num passo só se for alcançável a partir das variáveis daquele passo. Quando um `Vec` é liberado, o objeto some no passo seguinte.

### Destino de um ponteiro (`points_to`)

```jsonc
{ "kind": "heap", "id": "h1" }                         // ou "static"
{ "kind": "heap", "id": "h7", "offset": 96 }           // aponta para dentro do objeto (HashMap)
{ "kind": "heap", "id": "h3", "offset": 32, "size": 32 }  // &v[1]: um trecho do objeto
{ "kind": "heap", "id": "h3", "offset": 64, "size": 0 }   // fim do buffer (o `end` de um iterador)
{ "kind": "stack", "addr": "0x7fff...", "frame": 0, "var": "n", "offset": 0 }
{ "kind": "empty", "capacity": 0 }                     // Vec, String ou HashMap vazio
{ "kind": "null", "addr": "0x0" }
{ "kind": "invalid", "addr": "0x..." }                 // fora de memória legível (lixo)
{ "kind": "unsized", "addr": "0x..." }                 // dyn Trait sem tipo concreto achado
{ "kind": "vtable", "addr": "0x...", "type": "programa::Quadrado" }  // vtable de um trait object
```

Em `stack`, `frame` conta a partir do frame mais recente (0), como em `frames`.

Ponteiros comuns (`&T`, `&mut T`, `Box<T>`) trazem `size`, o tamanho do tipo apontado. Se o ponteiro aponta para dentro de um objeto maior (um elemento de um `Vec`, um campo de um `Box`, o `self` de um método chamado em `v[0]`), o destino é esse objeto, com `offset` e `size` do trecho, e não um objeto à parte. O frontend acha o caminho do trecho pelos segmentos do layout (`[1]`, `[1].y`) e leva a seta até a linha dele. `size` 0 é um ponteiro para logo depois do fim do bloco: um limite, sem valor para ler.

## Versão 4 (fase 6b): vários arquivos

Cada passo e cada frame ganham `file`. Num programa de um arquivo, é o nome dele (`"main.rs"`); num projeto Cargo, o caminho relativo à raiz do workspace, com `/`:

```jsonc
{ "file": "src/conta.rs", "line": 13, "depth": 2, "frames": [
  { "function": "banco::conta::Conta::depositar", "file": "src/conta.rs", "line": 13, "locals": [] },
  { "function": "banco::main", "file": "src/main.rs", "line": 10, "locals": [] }
] }
```

No topo, um trace de projeto tem `project` (e `source` é o arquivo do primeiro passo; nulo se não compilou):

```jsonc
"project": { "bin": "banco", "root": "/home/lucas/Projects/banco" }   // root: posto pelo servidor
```

Erros de compilação ganham `file` (mesma regra), e `panic.file` passa a ser o caminho relativo num projeto. Breakpoints, no frontend, são guardados como `arquivo:linha`.

## Versão 3 (fase 6): ownership

No topo do trace:

```jsonc
"ownership": { "available": true }                  // ou { "available": false, "reason": "..." }
```

Em cada variável, quando a análise da MIR funcionou:

```jsonc
"ownership": { "state": "live" }
"ownership": { "state": "moved", "line": 10, "to": "t" }          // to: variável ou "consome()"
"ownership": { "state": "partially_moved", "line": 22, "field": 0 }
"ownership": { "state": "dropped", "line": 20 }
```

O estado vale para o passo: `line` é onde aconteceu o evento. Uma variável movida ou liberada não tem `points_to` nos ponteiros, porque eles podem apontar para memória já liberada.

### Empréstimos (`&` e `&mut`)

Vêm do borrow checker (`tracer/borrows.py`, MIR da etapa `nll`): a região de cada empréstimo é o conjunto de linhas em que ele vale, pelo NLL, terminando no último uso da referência. No topo, `ownership.borrows` diz se a análise funcionou (`borrows_reason` explica quando não).

Na variável dona, os empréstimos ativos no passo:

```jsonc
"borrowed": [
  { "holder": "r1", "mut": false, "line": 20, "until": 22, "field": null },
  { "holder": "push()", "mut": true, "line": 27, "until": 27, "field": null, "reserved": true }
]
```

`holder` é a variável que recebeu a referência ou, se ela foi direto para uma chamada, a função (`"dobrar()"`), seguindo conversões como `Index::index` e `Deref`. `field` são os índices do campo emprestado. `reserved`: um `&mut` para uma chamada que ainda não começou (o empréstimo em duas fases do Rust, como em `v.push(f())` durante `f`).

Na variável que segura a referência:

```jsonc
"reference": { "of": "numeros", "mut": false, "field": null, "line": 20, "until": 22,
               "active": false, "invalidated": true, "changed_at": 24 }
```

Numa closure, as variáveis capturadas trazem `captured` (`mode`: `ref`, `mut` ou `move`; `decl_line`: a linha da declaração lá fora):

```jsonc
"captured": { "mode": "mut", "decl_line": 13 }
```

Frames de métodos de impl de trait trazem `label` com o tipo do `self` (`"Nome::drop"`), porque `function` vem como `"crate::{impl#1}::drop"`.

`active` false: o último uso já passou; a variável existe, mas não pode mais ser usada. `invalidated`: depois disso, o dono foi emprestado com `&mut`, reatribuído, movido ou liberado (na linha `changed_at`), então o endereço pode não valer mais (um `push` pode ter realocado o buffer). Uma referência invalidada não tem `points_to`; uma só encerrada, sim.

## Versão 5 (fase 7): chamadas e retornos

Cada frame traz `call`, o número da chamada (1 é o `main`, e os seguintes seguem a ordem em que as chamadas começam). Ele distingue duas chamadas que ocupam o mesmo lugar da stack, como `fib(n - 1)` e depois `fib(n - 2)`: a segunda passa pelo breakpoint de entrada da função e ganha um número novo.

```jsonc
"frames": [
  { "function": "ex_26_recursao::fib", "line": 13, "call": 10, "locals": [ ... ] },
  { "function": "ex_26_recursao::fib", "line": 16, "call": 9, "locals": [ ... ] }
]
```

No topo, `returns` guarda o valor que cada chamada devolveu, pelo número (capturado com um `FinishBreakpoint` no fim de cada chamada). `null`: a função devolve `()` ou o valor não pôde ser lido. Chamadas que não terminaram (o `main`, um pânico) não aparecem.

```jsonc
"returns": { "2": "24", "7": "Some(4)", "9": "\"oi, Ana\"", "12": "Ok(360)" }
```

O texto segue o `{:?}` do Rust (`tracer/values.py`): `String` entre aspas, `Vec` como `[1, 2, 3]` (até 8 itens), enums como `Some(4)`, structs como `Ponto { x: 1, y: 2 }`, `Box` transparente; até 160 caracteres.

### `owner` (fase 7)

Um objeto do heap com `"collection": "Vec"` pode trazer `"owner": "BinaryHeap"`: é o Vec onde um `BinaryHeap` guarda os itens (os filhos da posição i ficam em 2i + 1 e 2i + 2). O campo é novo e opcional; a versão do trace não muda.

### `types` (layout dos tipos)

No topo, `types` traz o layout de cada struct e enum do crate do programa, lido das informações de depuração do binário, sem precisar de um valor (`tracer/type_layout.py`). Só entram os tipos que chegaram ao binário (os que o programa usa); um genérico aparece uma vez por tipo concreto (`Par<u64>`, `Par<u8>`). O campo é novo e opcional; a versão do trace não muda.

```jsonc
"types": [
  { "name": "Ponto", "kind": "struct", "size": 8, "align": 4,
    // na ordem declarada; a ordem na memória sai dos offsets
    "fields": [ { "name": "a", "offset": 6, "size": 1, "align": 1, "type": "u8" },
                { "name": "b", "offset": 0, "size": 4, "align": 4, "type": "u32" },
                { "name": "c", "offset": 4, "size": 2, "align": 2, "type": "u16" } ] },
  { "name": "IpAddr", "kind": "enum", "size": 24, "align": 8,
    "discriminant": { "offset": 0, "size": 8, "kind": "niche",
                      "niche_in": "V6.0.vec.buf.inner.cap.0", "dataful": "V6" },
    "variants": [ { "name": "V4", "value": "0xffffffffffffffff",
                    "fields": [ { "name": "0", "offset": 8, "size": 1, "align": 1, "type": "u8" }, ... ] },
                  { "name": "V6", "value": null, "fields": [ ... ] } ] },
  { "name": "Cor", "kind": "c_enum", "size": 1, "align": 1,
    "discriminant": { "offset": 0, "size": 1, "kind": "tag" },
    "variants": [ { "name": "Vermelho", "value": "0", "fields": [] }, ... ] }
]
```

- `name`: sem o nome do crate (`conta::Conta` num módulo).
- `kind`: `struct`, `enum` (com dados) ou `c_enum` (sem dados: o valor inteiro é a tag).
- Campos de tuplas e variantes de tupla se chamam `0`, `1`...
- `discriminant.kind`: `tag` (bytes próprios) ou `niche` (o discriminante cai dentro de um campo de `dataful`, num valor que esse campo nunca tem).
- `value`: o valor da tag ou do nicho que marca a variante. A API do GDB não o expõe; o traçador monta valores do tipo a partir de bytes (a tag com cada valor candidato) e vê qual variante o GDB resolve. É `null` na variante que guarda o nicho (ela vale para qualquer outro valor) e quando não deu para descobrir.

Num projeto Cargo, só os tipos do crate do binário entram; os de uma biblioteca do mesmo pacote (`src/lib.rs`) ainda não.
