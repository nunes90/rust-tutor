# Planejamento do rust-tutor

Um visualizador passo a passo para Rust, na linha do Python Tutor: você escreve um programa pequeno, avança linha por linha e vê a stack, o heap e os **bytes reais** de cada variável.

Última atualização: 7 de dezembro de 2026.

## 1. Objetivo

Entender o que um programa Rust faz na memória, com dados medidos e não desenhados à mão:

- quais variáveis existem em cada linha e em qual frame;
- o layout de cada valor: campos, offsets, padding, tag ou nicho do enum;
- o que mora no heap e quem aponta para quê;
- quando um valor é movido, emprestado e liberado.

O primeiro usuário é quem está estudando Rust pelo livro. Os exemplos de cada capítulo viram casos de teste.

### Fora do escopo, por enquanto

- Servidor público que executa código de terceiros (exige sandbox; ver fase 5).
- `async`, threads e `unsafe` avançado.
- Programas que leem da entrada padrão.
- macOS e Windows. O alvo é Linux x86-64.
- Programas grandes: o foco são exemplos de até umas 100 linhas.

## 2. Por que não copiar o codevisualizer.app

Ao rodar o exemplo de C++ do codevisualizer.app, a chamada `/api/execute` devolveu só a saída do programa, sem estado de memória. O painel de heap terminou com 0 objetos num exemplo cheio de smart pointers. Ou seja, lá a visualização é reconstruída a partir do código, não medida.

Para o que interessa aqui (nicho, drop, move, layout), isso não serve. Por isso a base é um depurador de verdade.

## 3. Arquitetura

```
programa.rs
   │  rustc -g -C opt-level=0
   ▼
binário com DWARF
   │  GDB + tracer/trace.py   (passo a passo, lê memória)
   ▼
trace.json                    ← o contrato entre as partes
   │
   ▼
visualizador (viewer/)        HTML + JS + SVG, sem etapa de build
```

Mais tarde, uma CLI em Rust (`rust-tutor run arquivo.rs`) junta tudo: compila, chama o GDB, sobe um servidor local e abre o navegador.

### Decisões

| # | Decisão | Motivo | Alternativas descartadas |
|---|---|---|---|
| D1 | Executar de verdade com GDB | Bytes reais, layout real do compilador | Interpretar o código por conta própria: nunca vai bater com o compilador |
| D2 | Traçador em Python dentro do GDB | A API de scripts do GDB é Python; iteração rápida | Rust falando com o GDB via MI: mais código antes do primeiro resultado. Pode vir depois |
| D3 | `trace.json` como contrato | Visualizador e traçador evoluem separados; dá para testar cada um sozinho | Visualizador falando direto com o GDB |
| D4 | Gravar o trace inteiro antes de mostrar | "Voltar um passo" fica de graça | Depuração ao vivo: voltar no tempo seria difícil |
| D5 | Visualizador sem build (HTML/JS puro) | Abre direto no navegador, nada para instalar | React/Vite: complexidade que não paga no começo |
| D6 | Ownership (fase 4) a partir da MIR do compilador | Move e drop não aparecem nos bytes; a MIR diz exatamente onde acontecem | Heurística lendo o código-fonte: erra em casos simples |
| D7 | Rodar só localmente | Nada de executar código alheio num servidor | Site público: fica para a fase 5, se fizer sentido |

## 4. O que a fase 0 já mostrou

A prova de conceito (`tracer/trace.py` + `scripts/run.sh`) roda os três exemplos. Observações que guiam as próximas fases:

1. **Os bytes batem com o que medimos à mão.** `_home` aparece como `ff ff ff ff ff ff ff ff 7f 00 00 01 …`.
2. **O GDB já sabe do nicho.** No valor de `_loopback`, o campo `cap` vem com o tipo `core::num::niche_types::UsizeNoHighBit`. Dá para usar isso para rotular o nicho na fase 1.
3. **Move é invisível nos bytes.** No `03_heap.rs`, depois de `let t = s;` a variável `s` continua listada com os mesmos bytes. Confirma que a fase 4 precisa de outra fonte de informação.
4. **Escopos do DWARF são imperfeitos.** Em `quadrado`, a variável `r` nunca aparece; em `03_heap`, `t` some uma linha antes de `s`. O DWARF descreve escopos léxicos de forma aproximada em modo debug.
5. **O fim do escopo aparece em passos.** No `01_ipaddr.rs`, a linha do `}` aparece duas vezes: primeiro sem `_loopback`, depois sem nada. Isso coincide com a ordem dos drops, mas vem dos intervalos de escopo e não é garantido.
6. **Sair da biblioteca padrão deixa o programa no meio da linha.** Já tratado: o traçador só registra passos no início de uma linha.

## 5. Fases

Estimativas em semanas de estudo em horas vagas (umas 6 a 8 horas por semana). São chutes; revise ao fim de cada fase.

### Fase 0: prova de conceito (feita)

- [x] Compilar com `-g` e parar em `<crate>::main`
- [x] Avançar linha a linha, entrando em funções do usuário e saindo das da biblioteca padrão
- [x] Ler variáveis de todos os frames do usuário, com endereço, tamanho e bytes
- [x] Gravar `trace.json` e separar a saída do programa num arquivo
- [x] Três exemplos rodando

### Fase 1: trace confiável (2 semanas)

Objetivo: um trace em que dá para confiar, com layout por campo.

- [ ] Fixar a versão do compilador com `rust-toolchain.toml` (o layout da biblioteca padrão muda entre versões)
- [ ] **Layout por campo:** para structs, tuplas e enums, listar cada campo com offset e tamanho, usando `gdb.Type.fields()` (`bitpos`, `type.sizeof`). Marcar os bytes de padding
- [ ] **Enums:** dizer qual variante está ativa e onde está a informação dela: tag separada (offset e tamanho) ou nicho (qual campo)
- [ ] **Saída do programa por passo:** guardar o tamanho do arquivo de stdout em cada passo; o visualizador mostra só o que já foi impresso até ali
- [ ] **Diferenças entre passos:** marcar variáveis novas e bytes que mudaram
- [ ] Limites: número de passos, tempo total e laços longos (`RT_MAX_STEPS` já existe)
- [ ] Investigar o sumiço de `r` em `quadrado` (escopo léxico do DWARF); decidir se compensa usar `info locals` como plano B
- [ ] **Testes:** comparar o trace de cada exemplo com um arquivo esperado, trocando endereços por rótulos estáveis (`stack+0x10`, `heap#1`)

Pronto quando: os três exemplos geram traces estáveis, os testes passam e `IpAddr` mostra "variante V4, marcada pelo nicho em `cap`".

### Fase 2: heap e ponteiros (2 a 3 semanas)

Objetivo: seguir ponteiros e desenhar o heap.

- [ ] Reconhecer pelo tipo: `Box<T>`, `String`, `Vec<T>`, `&T`, `&mut T`, `&str`, `&[T]`
- [ ] Ler o bloco apontado (para `String` e `Vec`, `len` elementos a partir de `ptr`) e criar objetos de heap com id
- [ ] Validar endereços antes de ler, usando `info proc mappings` (o ponteiro de uma variável ainda não inicializada pode apontar para qualquer lugar)
- [ ] Representar no trace: valores apontam para objetos por id, não por endereço cru
- [ ] Referências para a stack (`&x`) apontam para a variável, não para o heap
- [ ] Depois, se der tempo: `Rc<T>` (mostrar a contagem) e `RefCell<T>`

Pronto quando: `03_heap.rs` mostra `"oi"`, `[10, 20, 30]` e `42` no heap, cada um ligado à sua variável.

### Fase 3: visualizador e CLI (2 semanas)

Objetivo: usar sem olhar JSON.

Visualizador (`viewer/`, HTML/JS/SVG):

- [ ] Abrir um `trace.json` (arquivo ou URL)
- [ ] Código com a linha atual destacada
- [ ] Botões anterior e próximo, barra de tempo e atalhos de teclado
- [ ] Painel da stack: frames e variáveis, com o valor legível
- [ ] **Grade de bytes** por variável, colorida por papel: dado, tag, nicho, padding, sem uso
- [ ] Painel do heap com setas SVG da variável até o objeto
- [ ] Destaque do que mudou desde o passo anterior
- [ ] Saída do programa até o passo atual

CLI em Rust (`cli/`, bom exercício para o livro):

- [ ] `rust-tutor run arquivo.rs`: compila, roda o traçador, salva o trace
- [ ] `--open`: sobe um servidor local e abre o navegador
- [ ] Mensagens claras quando faltar `gdb` ou o código não compilar (mostrar o erro do `rustc`)

Pronto quando: `rust-tutor run examples/01_ipaddr.rs --open` mostra o desenho que fizemos à mão no chat.

### Fase 4: ownership (3 semanas ou mais, começa com pesquisa)

Objetivo: mostrar move, borrow e drop.

- [ ] **Pesquisa (1 semana):** gerar a MIR com `rustc +nightly -Zunpretty=mir` e ver como aparecem `move _1`, `drop(_1)`, `StorageDead` e as linhas `debug s => _1` que ligam variáveis a locais da MIR
- [ ] Ler como o Aquascope resolve o mesmo problema
- [ ] Mapear cada move e drop para uma linha do código
- [ ] No trace: estado por variável (`viva`, `movida`, `liberada`); a variável movida aparece apagada no visualizador
- [ ] Drop: marcar o objeto de heap como liberado no passo certo
- [ ] Borrows: mostrar `&` e `&mut` ativos (o mais difícil; pode ficar para depois)

Risco: depender do nightly. Isolar essa parte para que o resto continue no compilador estável.

### Fase 5: extras (quando e se quiser)

- [ ] Breakpoints clicando na margem
- [ ] Biblioteca de exemplos organizada por capítulo do livro
- [ ] Compartilhar um trace como arquivo ou link
- [ ] Versão web: só com sandbox (contêiner sem rede, limite de CPU, memória e tempo)

## 6. Riscos

| Risco | Impacto | O que fazer |
|---|---|---|
| Layout da biblioteca padrão muda entre versões do Rust | Leitura de `String`/`Vec` quebra | Fixar a toolchain; ler campos pelo nome via GDB, não por offset fixo |
| Variável lida antes do `let` terminar | Lixo na tela | Já filtramos por linha de declaração; na fase 2, validar ponteiros |
| Escopos imprecisos no DWARF | Variáveis somem ou sobram | Documentar; tentar `info locals`; a fase 4 traz o estado real pela MIR |
| Macros (`println!`, `vec!`) geram muitos passos | Trace confuso | Só registrar passos no arquivo do usuário (já feito) |
| Laço infinito | GDB não termina | Limite de passos e de tempo |
| Fase 4 depende do nightly | Instalação mais chata | Fase opcional, isolada atrás de uma opção |

## 7. Testes

- **Traçador:** cada arquivo em `examples/` tem um trace esperado em `tests/expected/`, comparado depois de normalizar endereços.
- **Visualizador:** abrir os traces de exemplo e conferir na mão; nada automatizado até a fase 3 estabilizar.
- **CLI:** `cargo test` para a montagem dos comandos e o tratamento de erros.

## 8. Próximos passos

1. Criar `rust-toolchain.toml` com a versão que você usa (`rustc --version`).
2. Rodar `scripts/run.sh examples/01_ipaddr.rs` aí e conferir se os bytes batem.
3. Começar o layout por campo da fase 1, usando `IpAddr` como caso de teste.
