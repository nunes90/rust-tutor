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
| D8 | Versão do Rust fixa (`1.99.1`) | O layout de `String`, `Vec` e afins muda entre versões |

### Decisão em aberto: tecnologia do frontend

O app original usa Next.js com o editor Monaco. Com páginas de playground, compilador, algoritmos, estruturas e ferramentas, HTML e JS puros deixam de compensar.

| Opção | A favor | Contra |
|---|---|---|
| **TypeScript + Vite + Svelte + CodeMirror 6** (recomendada) | Rápido de construir; CodeMirror é leve e tem modo Rust | Mais uma linguagem no projeto |
| Leptos (Rust no navegador via WebAssembly) | Tudo em Rust; mais prática para o livro | Mais lento para construir; integrar o editor dá trabalho |
| TypeScript + React + Monaco | Igual ao app original | Monaco é pesado |

Decidir antes de começar a fase 4.

## 4. O que a fase 0 já mostrou

1. Os bytes batem com o que medimos à mão, aqui e na sua máquina (`rustc 1.99.1`).
2. O GDB identifica o nicho: o campo `cap` de `String` vem com o tipo `core::num::niche_types::UsizeNoHighBit`.
3. Move é invisível nos bytes: depois de `let t = s;`, `s` continua listado e idêntico.
4. Os escopos do DWARF são imprecisos: em `quadrado`, `r` nunca aparece.
5. O fim de escopo aparece em passos que coincidem com a ordem dos drops, mas isso não é garantido.
6. Resolvido: ao voltar da biblioteca padrão, o traçador só registra passos no início de uma linha.
7. O layout dá para obter de forma genérica (teste de 7/12): o mesmo código identificou nicho em `IpAddr` e `Comando` e tag em `Forma`, e mostrou que o compilador reordena os campos de `Ponto` (`b` no offset 0, `c` no 4, `a` no 6). `ptype /o` não funciona com enums de Rust; por isso o caminho é `lookup_type` por variante.

## 5. Fases

Estimativas para 6 a 8 horas por semana. São chutes; revise ao fim de cada fase. Total até a fase 8: uns 6 a 8 meses.

### Fase 0: prova de conceito (feita)

- [x] Compilar com `-g` e parar em `<crate>::main`
- [x] Avançar linha a linha, entrando em funções do usuário e saindo das da biblioteca padrão
- [x] Ler variáveis de todos os frames do usuário, com endereço, tamanho e bytes
- [x] Gravar `trace.json` com a saída do programa num arquivo separado

### Fase 1: traçador completo (2 a 3 semanas)

- [ ] `rust-toolchain.toml` com `1.99.1`
- [ ] **Layout genérico por campo:** para qualquer struct ou tupla, offset e tamanho de cada campo via `gdb.Type.fields()` (`bitpos`), descendo recursivamente; os bytes que nenhum campo cobre são padding. Nada específico de nenhum tipo
- [ ] **Enums, também genérico:**
  - o campo artificial do tipo é o discriminante (offset e tamanho);
  - os nomes das variantes vêm de `ptype <Enum>`, e o layout de cada uma de `gdb.lookup_type("<Enum>::<Variante>")`;
  - se o discriminante cai dentro de um campo de alguma variante, é **nicho** naquele campo; se não, é **tag separada**;
  - a variante ativa vem do próprio valor (o GDB resolve sozinho)
- [ ] Limitação a investigar: o DWARF declara o discriminante com o tamanho do espaço reservado (8 bytes em `Forma`), não necessariamente com o tamanho que o compilador usa de fato
- [ ] Casos de teste do layout: `IpAddr` (nicho), `Comando` do capítulo 6 (nicho em outra variante), `Forma` com `f64` (tag), `Option<&i32>` (nicho no ponteiro), `Ponto { a: u8, b: u32, c: u16 }` (campos reordenados e padding), tupla `(u8, u64)` (7 bytes de padding)
- [ ] **Console:** `stdout_len` por passo, para mostrar só o que já foi impresso
- [ ] **stdin:** entrada vinda de arquivo (`run < entrada.txt`)
- [ ] **Profundidade da stack** por passo, para step over e step into no frontend
- [ ] **Panic:** detectar `rust_panic`, registrar a mensagem e a linha
- [ ] Diferenças entre passos: variáveis novas e bytes que mudaram
- [ ] Limites de passos e de tempo; laço infinito termina com `stop_reason`
- [ ] Testes: trace de cada exemplo comparado com o esperado, com endereços normalizados

Pronto quando: os testes passam e `IpAddr` mostra "variante V4, marcada pelo nicho em `cap`".

### Fase 2: heap e coleções (3 semanas)

- [ ] Seguir `Box<T>`, `String`, `Vec<T>`, `&T`, `&mut T`, `&str`, `&[T]`
- [ ] Objetos de heap com id; valores apontam por id
- [ ] Validar endereços com `info proc mappings` antes de ler
- [ ] Referências para a stack apontam para a variável
- [ ] `Rc<T>` com contagem; `RefCell<T>` com estado do empréstimo
- [ ] Coleções para a fase 7: `VecDeque`, `HashMap` (só os pares, sem a tabela interna no começo), `BinaryHeap`
- [ ] Estruturas recursivas: `Option<Box<Node>>` (lista ligada e árvore)

Pronto quando: `03_heap.rs` mostra `"oi"`, `[10, 20, 30]` e `42` no heap, ligados às variáveis.

### Fase 3: servidor local (2 semanas)

- [ ] Projeto Rust `server/` com axum
- [ ] `POST /api/trace` com `{ code, stdin }` → trace ou `{ errors }` com os diagnósticos do `rustc` em JSON (`--error-format=json`)
- [ ] `POST /api/run` → saída, código de saída, tempo
- [ ] Cada execução numa pasta temporária própria, apagada no fim
- [ ] Limites: tempo de compilação, tempo de execução, memória (`setrlimit`), tamanho da saída
- [ ] Cache por hash do código e da entrada
- [ ] `rust-tutor serve` abre o navegador na página do playground

Pronto quando: `curl` com o exemplo do `IpAddr` devolve o trace; com um erro de sintaxe, devolve a mensagem e a linha.

### Fase 4: playground e debugger (4 a 5 semanas)

Paridade com a página principal do app.

- [ ] Escolher a tecnologia do frontend (decisão em aberto, seção 3)
- [ ] Editor com destaque de Rust, seletor de exemplos, erros marcados na linha
- [ ] Visualizar, Pausar, Passo, Parar, Reiniciar; velocidade 0,5x, 1x, 2x, 4x
- [ ] Linha do tempo arrastável com contador; voltar um passo
- [ ] Step over, step into, step out; atalhos (F10, F11)
- [ ] Breakpoints na margem
- [ ] Cartões: frames, variáveis, bytes de stack, objetos de heap
- [ ] Aba Debugger: call stack, variáveis, breakpoints, console
- [ ] Aba **Memória** (equivalente ao Engine Internals): stack e heap com endereços e setas; ao clicar numa variável, a grade de bytes colorida por papel (dado, tag, nicho, padding, sem uso)
- [ ] Destaque do que mudou no passo
- [ ] Tema claro e escuro

Pronto quando: o desenho do `IpAddr` que fizemos à mão no chat aparece sozinho no navegador.

### Fase 5: modo compilador (1 a 2 semanas)

- [ ] Página só de execução: editor, stdin, saída, Ctrl+Enter, exemplos, tamanho da fonte
- [ ] Botão "Visualizar" que leva o código para o playground
- [ ] Opcional: autocompletar com rust-analyzer via servidor de linguagem

### Fase 6: ownership (3 a 4 semanas, começa com pesquisa)

- [ ] Pesquisa: `rustc +nightly -Zunpretty=mir` e como aparecem `move _1`, `drop(_1)`, `StorageDead` e `debug s => _1`
- [ ] Ver como o Aquascope resolve o mesmo problema
- [ ] Estado por variável: viva, movida, liberada; a movida aparece apagada
- [ ] Drop: objeto do heap marcado como liberado no passo certo
- [ ] Empréstimos `&` e `&mut` ativos (o mais difícil)

Fica atrás de uma opção, para o resto continuar no Rust estável.

### Fase 7: exemplos, algoritmos e estruturas de dados (4 a 6 semanas)

A diferença para o app: cada animação é dirigida pelo trace de um programa Rust de verdade, que a pessoa pode editar.

- [ ] Galeria de exemplos, com uma seção por capítulo do Rust Book
- [ ] **Visão de array:** um `Vec` ou array vira barras; variáveis de índice (`i`, `j`, `mid`) viram ponteiros sobre as barras; contadores de comparações e trocas
- [ ] Algoritmos, em ordem: ordenação (bolha, seleção, inserção, merge, quick), busca binária, dois ponteiros, janela deslizante, recursão (árvore de chamadas a partir da stack), programação dinâmica (tabela), guloso, busca em strings, caminhos em grade, backtracking
- [ ] Tabela de complexidade por algoritmo
- [ ] **Estruturas:** `Vec`, lista ligada com `Option<Box<Node>>`, pilha e fila com `Vec` e `VecDeque`, árvore de busca binária, grafo com lista de adjacência, `HashMap`, `BinaryHeap`
- [ ] Botões de operação (inserir, remover, buscar) que editam o programa e rodam de novo

### Fase 8: ferramentas (2 semanas)

- [ ] Bits: escolher o tipo (`u8` a `i128`), ver a representação em binário, AND, OR, XOR, NOT, deslocamentos, overflow e as variantes `wrapping_*`, `checked_*`, `saturating_*`
- [ ] Gráfico Big-O
- [ ] Regex com a sintaxe do crate `regex` (compilado para WebAssembly ou via servidor)
- [ ] Analisador de complexidade por heurística (laços aninhados, recursão); opcional

### Fase 9: compartilhar e publicar (2 a 3 semanas)

- [ ] Link de compartilhamento com o código (e opcionalmente o trace)
- [ ] Exportar a visualização como imagem
- [ ] Versão pública: cada execução num contêiner sem rede, com limite de CPU, memória, tempo e processos; fila de execuções

## 6. Riscos

| Risco | Impacto | O que fazer |
|---|---|---|
| Layout da biblioteca padrão muda entre versões | Leitura de `String`/`Vec` quebra | Versão fixa; ler campos pelo nome via GDB |
| Variável lida antes do `let` terminar | Lixo na tela | Filtro por linha de declaração (feito); validar ponteiros |
| Escopos imprecisos no DWARF | Variáveis somem ou sobram | Documentar; a fase 6 traz o estado real |
| Programas com muitos passos | Trace enorme, navegador lento | Limite de passos; mandar só o que mudou entre passos |
| GDB é lento por passo | Espera de vários segundos | Medir na fase 1; cache no servidor; se preciso, passos em lote |
| `HashMap` interno é complexo | Visão confusa | Mostrar só os pares no começo |
| Fase 6 depende do nightly | Instalação mais chata | Opção separada |
| Executar código de terceiros | Segurança | Só local até a fase 9 |

## 7. Testes

- **Traçador:** trace esperado por exemplo em `tests/expected/`, com endereços normalizados.
- **Servidor:** `cargo test` para limites, erros de compilação e limpeza das pastas temporárias.
- **Frontend:** testes das funções de navegação (step over, breakpoints) sobre traces de exemplo; o resto conferido na mão.

## 8. Próximos passos

1. `rust-toolchain.toml` com `channel = "1.99.1"`.
2. Fase 1, começando pelo layout por campo com o `IpAddr`.
3. Decidir a tecnologia do frontend antes da fase 4.
