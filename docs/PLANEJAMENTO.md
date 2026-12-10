# Planejamento do rust-tutor

**Objetivo:** reproduzir as funcionalidades do [codevisualizer.app](https://www.codevisualizer.app/), ou ir além delas, executando código **Rust**. Onde o app desenha uma memória aproximada, aqui mostramos a memória real do programa.

Última atualização: 7 de dezembro de 2026.

## 1. O que o codevisualizer.app oferece

Levantamento feito usando o app em 7/12/2026.

| Área | Funcionalidades |
|---|---|
| **Playground** | Seletor de linguagem e de exemplo; editor; Visualizar execução; Pausar, Passo (F10), Parar, Reiniciar; velocidade 0,5x a 4x; modo passo a passo; linha do tempo arrastável com contador ("Step 13/13"); cartões com frames, variáveis, blocos de stack e objetos de heap |
| **Debugger** (aba) | Call stack, variáveis, breakpoints clicando na margem, console |
| **Engine Internals** (aba) | Visão específica da linguagem: event loop no JS, frames no Python, JVM no Java, stack e heap com endereços no C/C++ |
| **Compilador** | Executar sem visualizar; Ctrl+Enter; entrada padrão (stdin); exemplos; autocompletar liga/desliga; tamanho da fonte; terminal de saída; botão que leva o código para o visualizador |
| **Algoritmos** | 10 categorias animadas (ordenação, busca, janela deslizante, dois ponteiros, caminhos, recursão, programação dinâmica, guloso, busca em strings, backtracking); tamanho e velocidade ajustáveis; contadores; tabela de complexidade |
| **Estruturas de dados** | Array, lista ligada, pilha e fila, árvore de busca binária, grafo, hash map, heap binário; operações interativas com animação |
| **Exemplos** | Galeria de programas prontos que abrem no playground |
| **Ferramentas** | Gráfico Big-O, playground de regex, manipulação de bits, analisador de complexidade |
| **Compartilhar** | Compartilhar visualização, copiar link, tweet |
| **Geral** | Tema claro e escuro, sem instalação, open source (MIT) |
| Fora do nosso foco | Playground de SQL, blog |

### Onde o app é fraco

Ao rodar o exemplo de C++:

- A chamada `/api/execute` (via Judge0) devolveu só a saída do programa, sem nenhum estado de memória.
- Na aba Engine Internals, os smart pointers apareceram com endereços inventados (`0x1000`, `0x1004`, `0x1008`, 4 bytes cada) e o heap vazio, num exemplo que aloca dois objetos.

Ou seja, a visualização é reconstruída a partir do código. É aí que o rust-tutor vai além: tudo vem do programa rodando de verdade.

## 2. Matriz de paridade

Legenda: **=** igual ao app; **+** além do app; **–** fora do escopo.

| Funcionalidade do app | No rust-tutor | Fase |
|---|---|---|
| Editor com exemplos | = editor com destaque de Rust e exemplos | 4 |
| — | + abrir, arrastar e baixar arquivos `.rs` | 6b |
| — | + projetos Cargo: vários arquivos, módulos e dependências do crates.io | 6b |
| Visualizar execução, Passo, Parar, Reiniciar | = | 4 |
| Velocidade 0,5x a 4x e reprodução automática | = | 4 |
| Linha do tempo arrastável | = | 4 |
| Voltar um passo | + o trace é gravado inteiro, então voltar é de graça | 4 |
| Step over e step into | = calculados pela profundidade da stack no trace | 4 |
| Breakpoints na margem | = pular até o próximo passo naquela linha | 4 |
| Call stack e variáveis | = com tipo e valor | 4 |
| Console | = saída até o passo atual | 1, 4 |
| Cartões de resumo | = frames, variáveis, bytes de stack, objetos no heap | 4 |
| Engine Internals: stack e heap | + endereços e bytes reais, setas até o heap | 2, 4 |
| — | + layout de cada valor: campos, offsets, padding | 1, 4 |
| — | + enum: tag ou nicho, variante ativa | 1, 4 |
| — | + ownership: move, empréstimo e drop | 6 |
| Erros de compilação | + mensagens do `rustc` com a linha marcada no editor | 3, 4 |
| Panic | + mostrar onde o programa entrou em pânico | 1, 4 |
| Compilador com stdin e Ctrl+Enter | = | 5 |
| Autocompletar | + via rust-analyzer (opcional) | 5 |
| Levar código do compilador ao visualizador | = | 5 |
| Galeria de exemplos | = + exemplos por capítulo do Rust Book | 7 |
| Algoritmos animados | + animação dirigida pelo trace de um programa Rust real | 7 |
| Estruturas de dados | + `Vec`, `VecDeque`, `Option<Box<Node>>`, `HashMap`, `BinaryHeap` com a memória real | 7 |
| Bits | + tipos do Rust (`u8` a `i128`), overflow e operações `wrapping_*`/`checked_*` | 8 |
| Big-O | = | 8 |
| Regex | = com a sintaxe do crate `regex` | 8 |
| Analisador de complexidade | = estimativa por heurística (opcional) | 8 |
| Compartilhar e copiar link | = | 9 |
| Tema claro e escuro | = | 4 |
| Sem instalação, no navegador | Primeiro local; site público com sandbox na fase 9 | 3, 9 |
| SQL, blog, outras linguagens, tweet | – | – |

## 3. Arquitetura

```
navegador                                 servidor local (Rust, axum)
┌──────────────────────────┐   POST     ┌──────────────────────────────┐
│ editor + visualizador    │ ─────────► │ /api/trace  código + stdin   │
│ algoritmos, estruturas,  │            │   rustc -g  →  GDB + trace.py│
│ ferramentas, exemplos    │ ◄───────── │   → trace.json ou erros      │
└──────────────────────────┘   JSON     │ /api/run    só executa       │
                                        └──────────────────────────────┘
```

- **Traçador** (`tracer/`): Python dentro do GDB. Produz o `trace.json`.
- **Servidor** (`server/`): em Rust. Recebe o código, compila, roda o traçador com limites de tempo e memória e devolve o trace ou os erros.
- **Frontend** (`web/`): o app no navegador. Tudo depois de receber o trace (passos, breakpoints, velocidade, voltar) roda no navegador, sem falar de novo com o servidor.
- **`trace.json`**: o contrato entre as partes ([formato](formato-do-trace.md)).

Algoritmos, estruturas de dados e ferramentas usam o mesmo motor: são programas Rust de exemplo cujo trace alimenta uma visão especializada (barras, árvore, grafo).

### Decisões

| # | Decisão | Motivo |
|---|---|---|
| D1 | Executar de verdade com GDB | Bytes e layout reais do compilador. É o que diferencia do app original |
| D2 | Traçador em Python no GDB | A API de scripts do GDB é Python |
| D3 | `trace.json` como contrato | Traçador e frontend evoluem e são testados separadamente |
| D4 | Gravar o trace inteiro antes de mostrar | Voltar, linha do tempo e breakpoints viram operações sobre uma lista |
| D5 | Servidor em Rust (axum) | Prática de Rust; processos, limites e JSON são tarefas boas para o livro |
| D6 | Ownership pela MIR do compilador | Move e drop não aparecem nos bytes (confirmado na fase 0) |
| D7 | Local primeiro, público depois | Executar código de estranhos exige sandbox; fica para a fase 9 |
| D8 | Versão do Rust fixa (`1.99.1`) | O layout de `String`, `Vec` e afins muda entre versões; o 1.99.1 já se mostrou diferente do 1.97 no `RangeInclusive` |
| D9 | Frontend em TypeScript + Vite + Svelte + CodeMirror 6 | Mais rápido de construir; ver a comparação abaixo |
| D10 | Edição 2024 do Rust | A do livro; o `rustc` sozinho usaria a 2015 |
| D11 | Projetos compilam no lugar, com o build em `~/.cache/rust-tutor` | Sem cópia do projeto e sem mexer no `target/` do usuário; o build da MIR fica num diretório separado, porque as opções `-Z` invalidariam o build normal |
| D12 | Arquivos de projeto somente leitura na interface | O usuário edita no editor dele; o rust-tutor nunca sobrescreve os arquivos |

### Tecnologia do frontend (decidida em 7/12)

O app original usa Next.js com o editor Monaco. Com páginas de playground, compilador, algoritmos, estruturas e ferramentas, HTML e JS puros deixam de compensar.

| Opção | A favor | Contra |
|---|---|---|
| **TypeScript + Vite + Svelte + CodeMirror 6** (escolhida) | Rápido de construir; CodeMirror é leve e tem modo Rust | Mais uma linguagem no projeto |
| Leptos (Rust no navegador via WebAssembly) | Tudo em Rust; mais prática para o livro | Mais lento para construir; integrar o editor dá trabalho |
| TypeScript + React + Monaco | Igual ao app original | Monaco é pesado |

Escolhida a primeira opção (D9).

## 4. O que a fase 0 já mostrou

1. Os bytes batem com o que medimos à mão, aqui e na sua máquina (`rustc 1.99.1`).
2. O GDB identifica o nicho: o campo `cap` de `String` vem com o tipo `core::num::niche_types::UsizeNoHighBit`.
3. Move é invisível nos bytes: depois de `let t = s;`, `s` continua listado e idêntico.
4. Os escopos do DWARF são imprecisos: em `quadrado`, `r` nunca aparece.
5. O fim de escopo aparece em passos que coincidem com a ordem dos drops, mas isso não é garantido.
6. Resolvido: ao voltar da biblioteca padrão, o traçador só registra passos no início de uma linha.
7. O layout dá para obter de forma genérica: o mesmo código identificou nicho em `IpAddr`, `Comando` e `Option<&i32>` e tag em `Forma`, e mostrou que o compilador reordena os campos de `Ponto` (`b` no offset 0, `c` no 4, `a` no 6). `ptype /o` não funciona com enums de Rust, e buscar o tipo da variante pelo nome falha com genéricos (`Option<&i32>`); o que funciona é o tipo declarado do símbolo, que traz todas as variantes.
8. A marca no nicho codifica a variante. Em `Comando::Mover`, os 8 bytes da capacidade valem `0x8000000000000001`: um valor impossível para a capacidade (bit mais alto ligado) somado ao número da variante.

## 5. Fases

Estimativas para 6 a 8 horas por semana. São chutes; revise ao fim de cada fase. Total até a fase 8: uns 6 a 8 meses.

### Fase 0: prova de conceito (feita)

- [x] Compilar com `-g` e parar em `<crate>::main`
- [x] Avançar linha a linha, entrando em funções do usuário e saindo das da biblioteca padrão
- [x] Ler variáveis de todos os frames do usuário, com endereço, tamanho e bytes
- [x] Gravar `trace.json` com a saída do programa num arquivo separado

### Fase 1: traçador completo (feita em 7/12)

- [x] `rust-toolchain.toml` com `1.99.1`
- [x] **Layout genérico por campo** (`tracer/layout.py`): para qualquer struct, tupla ou array, offset e tamanho de cada campo via `gdb.Type.fields()` (`bitpos`), descendo recursivamente; os bytes que nenhum campo cobre são padding. Nada específico de nenhum tipo
- [x] **Enums, também genérico:**
  - o tipo **declarado** da variável (o do símbolo, antes de o GDB resolver) traz todas as variantes como campos, com offsets, e um campo artificial que é o discriminante;
  - o valor lido já vem resolvido para a variante ativa;
  - se o discriminante cai dentro de um campo de alguma variante, é **nicho** naquele campo; se não, é **tag separada**;
  - enums sem dados (`enum Direcao { Norte, Sul }`) são o caso `TYPE_CODE_ENUM`: o valor inteiro é a tag
- [x] Casos de teste do layout (`examples/04_layout.rs`): `Ponto` (campos reordenados e padding), `(u8, u64)` (7 bytes de padding), `Forma` (tag), `Comando` (nicho na `String` de `Escrever`), `Option<&i32>` (nicho no ponteiro), `Direcao` (sem dados), `[u16; 3]`
- [x] **Console:** `stdout_len` por passo
- [x] **stdin:** `examples/<nome>.stdin` ou segundo argumento do `run.sh`
- [x] **Profundidade da stack** (`depth`) por passo
- [x] **Panic:** ponto de parada em `__rustc::rust_begin_unwind`; o último passo mostra a stack no momento do pânico; mensagem e linha em `panic`
- [x] **Erros de compilação:** diagnósticos do `rustc` em JSON, com linha, coluna e código (`compile_errors`)
- [x] Diferenças entre passos: `changed` em cada variável
- [x] Limites de passos e de tempo; laço infinito termina com `max_steps`
- [x] Cada linha aparece uma vez por execução (uma linha pode ter vários pontos de início no código gerado); voltas de laço continuam visíveis
- [x] Testes: `python3 tests/run_tests.py`, com endereços, ponteiros e bytes sem uso normalizados
- [x] **Validado no 1.99.1.** Primeira diferença real entre versões: no fim de `for i in 1..=n`, o `RangeInclusive` termina como `start: 3, exhausted: true` no 1.97 e como `start: 4, exhausted: false` no 1.99.1. Os traces esperados seguem o 1.99.1
- [ ] Investigar: o DWARF declara o discriminante com o tamanho do espaço reservado (8 bytes em `Forma`), não necessariamente com o que o compilador usa de fato
- [ ] Investigar: escopos do DWARF (em `quadrado`, `r` não aparece; no fim de `main` várias variáveis somem antes do `}`)

Pronto: os testes passam no 1.99.1 e `IpAddr` mostra "variante V4, marcada pelo nicho em `cap`" (o trace já traz `"kind": "niche"` e `"niche_in": "V6.__0.vec.buf.inner.cap.__0"`).

### Fase 2: heap e coleções (feita em 7/12)

- [x] **Regra geral** (`tracer/heap.py`): todo ponteiro encontrado no valor é seguido, para qualquer tipo. Cobre `Box<T>`, `&T`, `&mut T`, `Rc<T>` (o bloco com os contadores `strong` e `weak`) e estruturas recursivas como `Option<Box<No>>`
- [x] Regras próprias só para coleções cujo comprimento mora fora do ponteiro: `Vec`, `String`, `VecDeque` (buffer circular, com `head`), fatias (`&[T]`, `&str`) e a tabela do `HashMap`/`HashSet`, cujo ponteiro aponta para o meio do bloco. `BinaryHeap` funciona sozinho: por dentro é um `Vec`
- [x] Objetos com id estável ao longo do trace (endereço + tipo); os segmentos de ponteiro ganham `points_to`
- [x] Endereços classificados por `info proc mappings`: heap, stack, estático (literais no binário), nulo ou inválido
- [x] Referências para a stack apontam para a variável (`frame`, `var`, `offset`)
- [x] Em buffers com posições vazias (`VecDeque`, `HashMap`), só as ocupadas são seguidas
- [x] Correção encontrada no caminho: o compilador pode adiantar código de linhas posteriores (um literal guardado antes da primeira linha). Agora o traçador pula até a primeira linha do corpo ao entrar numa função, e uma variável só aparece depois que o frame executou alguma linha
- [x] Exemplos: `08_colecoes.rs` (`Vec<String>`, `Box`, `Rc`, `&n`, literal, fatia, lista ligada, `VecDeque`) e `09_arvore.rs` (árvore de busca, `RefCell`, `HashMap`)
- [ ] `RefCell`: mostrar o estado do empréstimo de forma legível (hoje o contador aparece só como campo)
- [ ] Fatia que começa no meio de um `Vec` (`&v[1..]`) vira um objeto separado, sobreposto ao buffer do `Vec`; o frontend precisa desenhar como parte dele
- [ ] O trace repete o heap inteiro em cada passo (`09_arvore` tem 34 passos e 250 KB). Mandar só o que mudou, se ficar lento no navegador

Pronto: `03_heap.rs` mostra `"oi"`, `[10, 20, 30]` e `42` no heap, ligados às variáveis.

### Fase 3: servidor local (feita em 7/12)

- [x] Projeto Rust `server/` com axum: módulos `config`, `diagnostics`, `pipeline`, `cache` e `app`
- [x] `POST /api/trace` com `{ code, stdin }` → trace com a saída do programa; se não compilar, um trace sem passos com `compile_errors` (linha, coluna, código do erro)
- [x] `POST /api/run` → saída, código de saída, sinal, tempo, `timed_out` e `truncated`
- [x] `GET /api/examples` (código, título e entrada de cada exemplo) e `GET /api/health` (versões)
- [x] Cada execução numa pasta temporária própria, apagada no fim
- [x] Limites: tempo de compilação, de execução e do traçador; memória, CPU e tamanho de arquivo (`setrlimit`); tamanho do código, da entrada e da saída; até 2 execuções ao mesmo tempo
- [x] Cache dos últimos 64 resultados (cabeçalho `x-cache: hit|miss`); execuções que estouraram o tempo não entram
- [x] `rust-tutor serve [--port 4000] [--open]`, e também `rust-tutor trace` e `rust-tutor run` na linha de comando
- [x] Edição 2024 (D10), também no `scripts/run.sh`
- [x] 17 testes (`cargo test`): rotas, erro de compilação, panic, laço infinito, saída grande, limite de memória, cache
- [x] Correção encontrada no GDB 18: com limite de memória virtual, o GDB nem inicia. No trace, o limite agora vale só para o programa (`set exec-wrapper` com `ulimit -v`), e um programa morto por sinal (`SIGABRT` de memória esgotada) vira `stop_reason: "signal"`, com a stack do momento
- [ ] Servir o frontend de `web/dist/` (a rota já existe; falta o frontend)

Pronto: `curl` com o exemplo do `IpAddr` devolve o trace; com um erro de compilação, devolve a mensagem e a linha.

### Fase 4: playground e debugger (feita em 7/12)

Paridade com a página principal do app. Código em `web/` (Svelte 5 + TypeScript + CodeMirror 6).

- [x] Projeto `web/` com Vite, Svelte e TypeScript; `npm run dev` com proxy de `/api` para o servidor local; `npm run build` gera `web/dist/`, que o servidor serve
- [x] Editor com destaque de Rust (cores próprias, que funcionam nos dois temas), seletor de exemplos, erros e avisos do `rustc` marcados na linha
- [x] Reproduzir e pausar, primeiro passo, voltar, próximo; velocidade 0,5x, 1x, 2x, 4x; a reprodução para num breakpoint
- [x] Linha do tempo arrastável com contador, marcas dos breakpoints e do panic
- [x] Step over ("Pular chamada"), step into ("Próximo"), step out ("Sair da função"), até o breakpoint; atalhos ← → F8 F10 F11 Shift+F11 Home End e espaço
- [x] Breakpoints clicando na margem
- [x] Resumo do passo em linha: frames, variáveis, bytes de stack, objetos e bytes no heap
- [x] Aba Debugger: call stack (clicável), variáveis do frame com tipo e tamanho, breakpoints
- [x] Aba Memória: frames de `main` para baixo, objetos do heap e estáticos, setas SVG de cada ponteiro até o destino (inclusive entre objetos do heap e para outras variáveis da stack)
- [x] Mapa de bytes do valor clicado, no estilo dos mapas de registradores: faixas com o nome e o valor de cada campo, cores por papel (dado, ponteiro, tag, nicho; padding hachurado, sem uso pontilhado) e a explicação do enum
- [x] Leitura dos valores a partir do layout, para qualquer tipo: `V4(127, 0, 0, 1)`, `["a", "bc"]`, `Some({ esq: None, ... })`; na aba Memória, objetos com estrutura própria aparecem como referência (`→ h3`) e a seta faz o resto
- [x] Variáveis que mudaram no passo marcadas; linha atual e anterior destacadas no editor
- [x] Console até o passo atual; entrada padrão editável
- [x] Avisos para panic, sinal, limite de passos e código alterado depois do trace
- [x] Tema claro e escuro (segue o sistema na primeira vez); layout empilhado em telas estreitas
- [x] 13 testes da lógica (`npm test`), com os traces de `tests/expected/` como dados
- [ ] Animar a transição entre passos (hoje a troca é instantânea)
- [ ] Fatia que começa no meio de um `Vec` aparece como objeto separado (herdado da fase 2)

Pronto: o desenho do `IpAddr` que fizemos à mão no chat aparece sozinho no navegador, com os 8 bytes do nicho em destaque.

### Fase 5: modo compilador (feita em 7/12)

- [x] Modo "Só executar" ao lado do "Passo a passo": editor, entrada padrão, saída, saída de erro, código de saída e tempo
- [x] Ctrl+Enter executa ou visualiza, conforme o modo (dentro e fora do editor)
- [x] Tamanho da fonte do editor (A− e A+), lembrado entre visitas; exemplos no mesmo seletor
- [x] Botão "Visualizar passo a passo" que leva o mesmo código para o playground
- [ ] Opcional: autocompletar com rust-analyzer via servidor de linguagem

### Fase 6: ownership (feita em 7/12: move e drop; empréstimos ficam para depois)

- [x] **Pesquisa.** A MIR com a linha de cada comando sai no Rust estável com `RUSTC_BOOTSTRAP=1` (libera as opções `-Z` do nightly): `-Zdump-mir=ElaborateDrops -Zmir-include-spans=on --emit=mir`. A fase ElaborateDrops vem depois do borrow checker e antes das otimizações, que trocariam alguns `move` por `copy`
- [x] `tracer/ownership.py`: liga cada variável ao seu local da MIR por `debug s => _1` e pela linha da declaração (funciona com sombreamento) e extrai os eventos com a linha: `move` (e para onde: outra variável ou uma função, seguindo temporários), move parcial de um campo, atribuição e `drop`. Drops de blocos `cleanup` (caminho de panic) são ignorados
- [x] Estado por variável em cada passo, a partir das linhas já executadas no frame, em ordem: viva, movida, parcialmente movida, liberada. Uma reatribuição num laço volta a deixar a variável viva; o drop de um valor já movido não conta (o compilador o desliga com uma flag)
- [x] Linhas que não viram passo (`let t = s;` quase não gera código) contam como executadas quando a execução avança no mesmo frame
- [x] Variável movida ou liberada: os ponteiros dela não são seguidos. Antes, o traçador mostrava como valor válido o lixo de uma `String` já destruída por `consome()`; agora o buffer some do heap no passo em que é liberado
- [x] Interface: variável movida aparece riscada e sem seta, com "movida para t na linha 10"; o mapa de bytes explica que os bytes continuam na stack, mas o valor tem outro dono
- [x] Se a análise falhar (rustc sem suporte, por exemplo), o trace segue sem ownership e a interface avisa; `RT_OWNERSHIP=0` desliga
- [x] Exemplo `10_ownership.rs` e testes no traçador, no servidor e no frontend
- [x] Closures (8/12):
  - a MIR de cada closure entra na análise, com a chave "main::{closure#0}" (o traçador calcula a mesma a partir do nome do frame, tirando os genéricos: `aplicar<main::{closure_env#0}>` tem `::` dentro dos `<...>`)
  - capturas vêm da declaração de depuração da closure: `(*((*_1).0: &i32))` é por `&`, `&mut` é por `&mut`, `((*_1).0: String)` é por valor; dentro da closure, a variável capturada aparece desde o começo e diz como foi capturada
  - na função de fora, a closure segura o empréstimo da variável capturada (`contador` emprestada com `&mut` para `incrementar`); chamar a closure empresta a própria closure
  - as linhas do corpo da closure não contam como linhas executadas da função de fora (o traçador as marca ao saltar por cima)
- [x] Código do usuário chamado pela biblioteca padrão: breakpoints em todas as funções do crate (pelo endereço depois do prólogo; `rbreak` não acha os nomes do Rust). Assim aparecem a closure do `.map()`, um `impl Display` chamado pelo `println!` e um `impl Drop`
- [x] Funções geradas por `#[derive]` (clone, eq, fmt de Debug) ficam de fora, como a biblioteca padrão; frames de impl de trait aparecem com o tipo do `self` ("Nome::drop" em vez de "{impl#1}::drop")
- [x] Empréstimos `&` e `&mut` (8/12), em `tracer/borrows.py`:
  - a MIR da etapa `nll` com `-Zverbose-internals` traz cada empréstimo com a sua região (`| bw0: issued at bb0[4] in '?2`), os pontos de cada região e o ponto de cada comando; juntando, sai a faixa de linhas em que o empréstimo vale, pelo NLL de verdade. Fica numa compilação separada da de move e drop, porque a opção muda a impressão das chamadas
  - quem segura: a variável que recebe a referência, seguindo temporários e resultados que são referências (`&v[0]` passa por `Index::index`); se ela vai direto para uma chamada, a função (`dobrar()`)
  - ativo num passo se a linha do empréstimo rodou e, desde a última vez, a execução não saiu da região (num laço, o da volta anterior já acabou)
  - `&mut` para uma chamada que ainda não começou aparece como reservado (empréstimo em duas fases)
  - a referência também é marcada: ativa até a linha N, encerrada (último uso passou) ou invalidada (o dono mudou depois: `&mut`, atribuição, move ou drop). Invalidada não tem seta: depois de `numeros.push`, `ultimo` apontaria para o buffer antigo, já liberado
  - interface: dona com `&` em verde, com `&mut` hachurada e bloqueada; referência encerrada com seta esmaecida; o mapa de bytes explica cada caso. Exemplo `12_emprestimos.rs`
- [ ] Empréstimos dentro de closures e de laços com várias referências ao mesmo tempo (`iter_mut` com índices): conferir mais casos

### Fase 6b: arquivos e projetos Cargo (feita em 8/12)

- [x] Modo arquivo: abrir um `.rs` pelo botão ou arrastando para o editor, e baixar o código do editor (com o nome do arquivo aberto ou do exemplo)
- [x] Traçador com vários arquivos (`RT_SOURCE_ROOT`): é código do usuário todo `.rs` dentro da raiz do projeto e fora de `target/`; cada passo e cada frame dizem o arquivo (caminho relativo à raiz). Caminhos relativos sem pasta de compilação (a glibc traz `./stdlib/exit.c`) não contam
- [x] Ownership do crate inteiro: `cargo rustc --bin X -- -Zdump-mir=...` num diretório de build próprio. O cargo não recompila por causa dos argumentos extras, então `cargo clean -p <pacote>` antes força o rustc a rodar (as dependências ficam no cache). Variáveis e eventos casam por arquivo, função, nome e linha
- [x] Servidor: `POST /api/project/open` (metadados via `cargo metadata`, binários, arquivos `.rs` e `Cargo.toml`, com limite de tamanho), `/api/project/trace` e `/api/project/run`. `cargo build --message-format=json` dá os erros com o arquivo e o caminho do executável; erros do próprio cargo (Cargo.toml inválido, binário que não existe) viram um erro de compilação com o texto do cargo
- [x] Perfil forçado só no build do rust-tutor: `opt-level = 0` e depuração completa, mesmo que o `Cargo.toml` peça otimização
- [x] Linha de comando: `serve --project`, `trace --project [--bin]`, `run --project [--bin]`
- [x] Interface: origem "Arquivo" ou "Projeto Cargo"; abas por arquivo, com o arquivo do passo marcado e a contagem de erros; a aba acompanha o passo; breakpoints por arquivo e linha; "Recarregar" relê do disco (e Visualizar relê antes de compilar)
- [x] Exemplo `examples/projetos/banco` e testes no traçador, no servidor e no frontend
- [x] Referências para dentro de um objeto (`&v[1]`, `&caixa.campo`, o `self` de `v[0].metodo()`): apontam para o objeto que as contém, com offset e tamanho do trecho, em vez de criar uma cópia solta; a seta vai até a linha do elemento. O `end` de um iterador vira "fim de h1" em vez de ler os bytes depois do buffer. Exemplo `11_referencias.rs`
- [ ] Workspaces com vários pacotes: funcionam, mas sem teste próprio
- [ ] Testes (`cargo test`) e exemplos (`examples/`) como alvo, além de binários

### Fase 7: exemplos, algoritmos e estruturas de dados (4 a 6 semanas)

A diferença para o app: cada animação é dirigida pelo trace de um programa Rust de verdade, que a pessoa pode editar.

- [x] Galeria de exemplos por capítulo do livro (8/12): `examples/galeria.json` liga cada capítulo (edição Rust 2024: 2, 3, 4, 5, 6, 8, 9, 10, 13, 15, 18, 19, mais "Algoritmos") aos exemplos, com nome curto; o seletor agrupa por capítulo. Exemplos novos: variáveis (3), fatias (4), structs (5), enums (6), Result e `?` (9), lifetimes (10), Rc e RefCell (15), trait objects (18), padrões (19)
- [x] Trait objects (`Box<dyn T>`, `&dyn T`): o tipo concreto sai da vtable ([drop, tamanho, alinhamento, métodos...]; o primeiro parâmetro de um método é o `self` com o tipo concreto, conferido pelo tamanho). O ponteiro de dados é seguido como um ponteiro comum, e o da vtable aparece como "vtable de Quadrado"
- [ ] Capítulos 16 (threads) e 17 (async): o traçador segue uma thread só
- [x] **Visão de array** (8/12), aba "Array", só no frontend (`web/src/lib/arrays.ts`), a partir do trace que já existe:
  - arrays: buffers de `Vec`, fatias, `VecDeque` e arrays `[T; N]` na stack, até 64 elementos; números viram barras (com valores negativos abaixo do eixo), o resto vira caixas. Uma fatia `&mut [T]` e o `Vec` dono são o mesmo objeto, então aparecem juntos ("v / numeros")
  - índices: o Rust obriga índices a serem `usize`, então toda variável `usize` do frame que enxerga o array, com valor entre 0 e len, vira um marcador ("fim" para len); inteiros de outros tipos só com nomes de índice (lo, hi, esq, dir...)
  - contadores até o passo: trocas (duas posições que trocaram de valor), escritas (posições que mudaram) e comparações (passos numa linha que compara um elemento indexado). Na bolha de `[5, 2, 8, 1, 9, 3]`: 7 trocas, 14 escritas, 15 comparações
  - posições que mudaram no passo em destaque. Exemplo `15_ordenacao.rs` (bolha e busca binária)
- [x] **Árvore de chamadas** (9/12), aba "Chamadas" (`web/src/lib/calls.ts`): o traçador numera cada chamada (`call` em cada frame, trace versão 5) e guarda o valor devolvido (`returns`, com um `FinishBreakpoint`; `tracer/values.py` escreve o valor como o `{:?}` do Rust). Duas chamadas no mesmo lugar da stack (`fib(n - 1)` e depois `fib(n - 2)`) se distinguem por um breakpoint no primeiro endereço de cada função, que só uma instrução `call` alcança. Na árvore: argumentos (uma fatia mostra só os elementos dela; argumentos iguais em todas as chamadas saem do rótulo), valor devolvido, a stack atual em destaque, as chamadas futuras opcionais, clique vai ao passo
- [x] **Visão de tabela** (9/12), aba "Tabela" (`web/src/lib/matrix.ts`): `Vec<Vec<T>>` e `[[T; N]; M]` como grade, com os índices de linha e coluna (i, j...), a célula escrita no passo e as células que a linha atual lê (`dp[i - 1][j - 1]` avaliado com os valores de agora)
- [x] Algoritmos da galeria (9/12): recursão (fatorial e Fibonacci), bolha e busca binária, seleção e inserção, merge sort, quick sort, dois ponteiros e janela deslizante, programação dinâmica (LCS), backtracking (subconjuntos)
- [x] **Aba Coleções** (10/12, `web/src/lib/collections.ts`): `HashMap` e `HashSet` como a tabela de hash de verdade (todas as posições, ocupadas ou vazias, com o par de cada uma; o passo em que a tabela dobra e redistribui tudo é anunciado) e `BinaryHeap` como árvore, com o Vec por baixo. O traçador marca o Vec do heap com `owner`. Exemplo `37_hashmap_heap.rs` (contagem de palavras, letras de uma frase, heap de números)
- [x] Mais algoritmos (9/12): guloso (troco com moedas, com o caso em que ele erra), busca em strings (ingênua e KMP, com a tabela de falha) e caminhos em grade (contagem por programação dinâmica e distâncias por BFS com `VecDeque`). Na aba Array, cada índice fica só no array que ele indexa na função (`texto[i] != padrao[j]`: i no texto, j no padrão), pelos usos em `nome[...]` e `nome.swap(...)`
- [x] Tabela de complexidade por algoritmo (9/12), na ferramenta Complexidade: melhor, médio e pior caso e espaço de cada algoritmo da galeria, ao lado da estimativa do analisador para a mesma função. O analisador ganhou o caso do pivô (`&mut v[..p]` e `&mut v[p + 1..]`): pior caso n níveis, média log n
- [x] **Estruturas** (8/12), aba "Estruturas", só no frontend (`web/src/lib/structures.ts`):
  - nó: objeto do heap que aponta para outro do mesmo tipo (`Option<Box<No>>`, `Rc<RefCell<No>>`), aprendido no trace inteiro (uma lista de um nó só, com `prox: None`, continua sendo lista); campos de aresta pelo nome sem os invólucros da biblioteca padrão (`value.value.prox.Some.__0` → `prox`); esquerda antes da direita pelo nome (esq/left antes de dir/right), porque o Rust pode reordenar os campos na memória
  - forma decidida pela estrutura: até uma aresta por nó, lista na horizontal; sem nó com dois pais, árvore (posição em ordem: numa árvore de busca, as chaves saem ordenadas da esquerda para a direita); o resto, grafo em camadas. `None` aparece como ∅
  - raízes: as variáveis que apontam para um nó; numa recursão, só a ocorrência mais recente de cada nome. Uma variável que aponta para um campo `None` (o `no` de `inserir(&mut n.esq)`) fica em cima do ∅: é ali que o próximo nó vai entrar
  - nós novos no passo e campos que mudaram ficam em destaque. Exemplo `16_estruturas.rs` (lista e árvore de busca)
- [x] Pilha e fila (10/12): exemplo `38_pilha_fila.rs` com `Vec` como pilha e `VecDeque` como fila (na aba Memória, o anel do `VecDeque` mostra onde a fila começa), com botões de operação para empilhar, desempilhar, entrar e sair da fila. `HashMap` e `BinaryHeap` estão na aba Coleções
- [x] **Botões de operação** (9/12): o programa declara as operações em comentários (`// rust-tutor: operacao Inserir = inserir(&mut raiz, {valor});`) e onde elas entram (`// rust-tutor: operacoes`). Acima das abas aparecem a operação, o valor e "Aplicar e rodar": o app acrescenta a chamada antes do marcador, roda de novo e vai ao passo dela; "Desfazer" volta o código. Genérico: vale para qualquer programa com os comentários (`web/src/lib/operations.ts`). Exemplo `36_operacoes.rs` (árvore de busca com inserir, buscar e remover o menor); desde 10/12 também no `16_estruturas.rs` (empilhar e desempilhar da lista, inserir na árvore) e no `38_pilha_fila.rs`
- [x] **Zoom na árvore de chamadas** (10/12): botões − e +, Ctrl+roda do mouse, "Ajustar" (a árvore inteira na largura da aba) e "Ir para a atual" (centraliza a chamada do passo). A imagem exportada sai sempre no tamanho real, sem o zoom
- [x] **As variáveis de um bloco até o `}`** (9/12): o código dos drops, no `}`, fica fora do escopo das variáveis, então no último passo a variável mais recente já tinha sumido; e um `let` logo antes do `}` nem existia nas informações de depuração (o LLVM descarta o escopo vazio junto com a variável: `let _loopback = ...; }`). `tracer/instrument.py` põe `::core::hint::black_box(());` antes do `}` dos blocos que declaram variáveis e terminam numa instrução com `;` ou num laço, na mesma linha; se a cópia não compilar, vale o original. Nos projetos Cargo (10/12), o projeto é espelhado no cache com os `.rs` preparados (`instrument.py --tree`, que só regrava o que mudou), e o build e o traçador usam o espelho; os arquivos do usuário não mudam
- [x] Valores de retorno de pares de escalares (`Option<i32>`, uma struct com dois `u32`): o ABI do Rust devolve um pedaço em RAX e outro em RDX, e o GDB lia os dois de RAX (`Some(20)` aparecia como `Some(0)`). `values.fix_scalar_pair` remonta o valor

### Fase 8: ferramentas (feita em 9/12)

A área "Ferramentas" fica ao lado de "Código", no cabeçalho.

- [x] Bits: escolher o tipo (`u8` a `i128`), ver a representação em binário, AND, OR, XOR, NOT, deslocamentos, overflow e as variantes `wrapping_*`, `checked_*`, `saturating_*`. Conferido contra 12.870 casos gerados por um programa Rust (`tests/tools/gen_bits.rs`)
- [x] Gráfico Big-O: as oito classes, escala linear ou logarítmica, valores no ponto do mouse, tabela com o tempo estimado para um n escolhido e exemplos em Rust. n! entre os inteiros segue a função gama (sem degraus)
- [x] Regex com a sintaxe do crate `regex`, via servidor (`POST /api/regex`): correspondências, grupos nomeados, substituição, explicação do padrão a partir da árvore do `regex-syntax` e o erro marcado no padrão
- [x] Analisador de complexidade (`POST /api/complexity`), com o `syn`: tempo e espaço extra de cada função, por laços, recursão (teorema mestre, 2ⁿ, n!) e o custo da biblioteca padrão pelo tipo da coleção. Cada parte aponta a linha; passar o mouse destaca a linha no editor
- [x] **Duas variáveis** (10/12): cada parâmetro (o `self`, as coleções, as estruturas e os números) é uma variável de tamanho, e o custo é uma soma de produtos: dois laços aninhados sobre `a` e `b` dão O(n·m), um depois do outro O(n + m), uma busca binária em `b` para cada item de `a` O(n log m). O que vem de um parâmetro mede a variável dele (`let (n, m) = (a.len(), b.len())`, `0..m + 1`, `vec![vec![0; m]; n]`); uma matriz tem linhas e colunas (`grade.len()` e `grade[0].len()`); a chamada a uma função do código troca as variáveis dela pelas dos argumentos. O `while` que compara dois índices (`i < a.len() && j < b.len()`) dá n + m voltas, e o `while` que só faz voltar uma variável que o laço de fora avança um passo por volta (o KMP) conta como O(1) por volta (análise amortizada). Com isso, LCS, caminhos em grade, busca ingênua, KMP e a intercalação do merge sort batem com a tabela

- [x] **Layout dos tipos** (10/12): aba "Tipos" no passo a passo e ferramenta "Layout". Para cada struct e enum do programa, um mapa dos bytes: o tamanho, o alinhamento, os campos na ordem da memória (com a ordem declarada quando o Rust reordena), o padding e, nos enums, todas as variantes sobre os mesmos bytes, com a tag ou o nicho e o valor que marca cada uma. Embaixo, os bytes de instâncias de verdade: na aba, as do passo atual; na ferramenta, valores diferentes do programa inteiro. "Comparar com #[repr(C)]" compila de novo com `#[repr(C)]` em cada tipo e mostra o mesmo mapa na ordem declarada. O traçador lê os tipos do binário (`tracer/type_layout.py`, campo `types` do trace); o valor da tag de cada variante sai montando valores a partir de bytes e vendo qual variante o GDB resolve. Funciona em arquivos e em projetos Cargo (só o crate do binário)

### Fase 9: compartilhar e publicar (2 a 3 semanas)

- [x] **Link de compartilhamento** (10/12), botão "Compartilhar" (`web/src/lib/share.ts`): o código, a entrada, o nome do arquivo, o passo e a aba vão comprimidos (deflate) depois do `#` da URL (`#c=...`). Nada fica no servidor, e o navegador nem envia o que vem depois do `#`. Quem abre o link roda o programa de novo e chega ao mesmo passo e à mesma aba. O trace não vai junto: ele tem centenas de KB, e rodar de novo dá o mesmo resultado. Projetos Cargo não têm link (os arquivos estão no disco de quem roda)
- [x] **Exportar a aba como imagem** (10/12), botões PNG e SVG ao lado das abas (`web/src/lib/exportImage.ts`, com o `html-to-image`): a área inteira da aba, não só a parte visível na rolagem (cada aba marca o que exportar com `data-export`), no tema atual; o PNG em resolução dupla. Os estilos dos elementos SVG são copiados para eles antes, porque o `fill: none` das classes se perdia e as setas saíam pretas
- [x] **Imagem Docker para uso pessoal** (10/12): `Dockerfile` em três etapas (o frontend com o Node, o servidor com o Rust, e a imagem final a partir da do Rust, com o GDB e o Python) e `compose.yaml`: `docker compose up --build` e http://localhost:4000. A porta é publicada só em 127.0.0.1; o servidor roda como usuário comum (uid 1000); `~/Projects` entra somente leitura no mesmo caminho absoluto de fora, com o mesmo `HOME` (os caminhos digitados valem igual), e os builds e as dependências ficam num volume. No contêiner o GDB não desliga a aleatorização de endereços (o seccomp do Docker bloqueia), então o traçador a deixa ligada (`RT_KEEP_ASLR`)
- [ ] Versão pública: cada execução num contêiner sem rede, com limite de CPU, memória, tempo e processos; fila de execuções

## 6. Riscos

| Risco | Impacto | O que fazer |
|---|---|---|
| Layout da biblioteca padrão muda entre versões | Leitura de `String`/`Vec` quebra | Versão fixa; ler campos pelo nome via GDB |
| Variável lida antes do `let` terminar | Lixo na tela | Filtro por linha de declaração (feito); validar ponteiros |
| Escopos imprecisos no DWARF | Variáveis somem ou sobram | Documentar; a fase 6 traz o estado real |
| Programas com muitos passos | Trace enorme, navegador lento | Limite de passos; mandar só o que mudou entre passos |
| GDB é lento por passo | Espera de vários segundos | Medir na fase 1; cache no servidor; se preciso, passos em lote |
| `HashMap` sorteia a semente do hash | Posições mudam a cada execução | Normal; nos testes, hasher com semente fixa |
| A fase 6 usa opções instáveis do rustc (`RUSTC_BOOTSTRAP=1`, `-Z`) | O formato da MIR pode mudar entre versões | Versão fixa; se a análise falhar, o trace segue sem ownership |
| Versões diferentes do GDB | O que funciona na 15 pode falhar na 18 | Testar nas duas; não limitar a memória do próprio GDB |
| Executar código de terceiros | Segurança | Só local até a fase 9 |
| Abrir um projeto Cargo roda o `build.rs` e as macros procedurais dele | Código do projeto roda já na compilação | O mesmo de um `cargo build`; só abrir projetos em que se confia |
| Primeira compilação de um projeto com muitas dependências | Espera longa | Limite de 10 minutos; o build fica no cache e as próximas são rápidas |

## 7. Testes

- **Traçador:** trace esperado por exemplo em `tests/expected/`, com endereços normalizados.
- **Servidor:** `cargo test` para limites, erros de compilação e limpeza das pastas temporárias.
- **Frontend:** testes das funções de navegação (step over, breakpoints) sobre traces de exemplo; o resto conferido na mão.

## 8. Próximos passos

1. Threads e async, quando o estudo chegar aos capítulos 16 e 17 do livro (hoje o traçador segue uma thread só).
2. Versão pública (fase 9), se o projeto for publicado.
