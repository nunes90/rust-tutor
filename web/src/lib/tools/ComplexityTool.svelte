<script lang="ts">
  // Analisador de complexidade: o servidor lê o código com o `syn` e estima o
  // tempo e o espaço de cada função, com as linhas que justificam cada parte.
  import Editor from '../Editor.svelte';
  import type { CompileError, Example } from '../types';
  import { ALGORITHMS, sameEstimate } from './algorithms';
  import { fetchComplexity, type ComplexityFunction, type ComplexityResult } from '../api';
  import { CLASSES } from './bigo';
  import { inlineCode } from './complexity';

  interface Props {
    code: string;
    fontSize: number;
    /** Arquivo de projeto: o código vem do disco, não dá para editar aqui. */
    readonly: boolean;
    onchange: (code: string) => void;
    /** Exemplos da galeria, para a tabela de algoritmos. */
    examples: Example[];
    /** Abre um exemplo da galeria no editor. */
    onopenexample: (name: string) => void;
  }
  let { code, fontSize, readonly, onchange, examples, onopenexample }: Props = $props();

  /** O que o analisador estima para cada função da tabela ("exemplo:função"). */
  let estimates = $state<Map<string, { time: string; space: string }>>(new Map());
  $effect(() => {
    const wanted = [...new Set(ALGORITHMS.map((a) => a.example))];
    const controller = new AbortController();
    Promise.all(
      wanted.map(async (name) => {
        const ex = examples.find((e) => e.name === name);
        if (!ex) return [];
        const r = await fetchComplexity(ex.code, controller.signal);
        return r.functions.map((f) => [`${name}:${f.name}`, { time: f.time, space: f.space }] as const);
      }),
    )
      .then((lists) => (estimates = new Map(lists.flat())))
      .catch(() => {});
    return () => controller.abort();
  });

  let result = $state<ComplexityResult | null>(null);
  let failure = $state<string | null>(null);
  /** Linha em destaque no editor (ao passar o mouse ou clicar numa razão). */
  let focusLine = $state<number | null>(null);
  let pinned = $state<number | null>(null);

  $effect(() => {
    const source = code;
    const controller = new AbortController();
    const timer = setTimeout(() => {
      fetchComplexity(source, controller.signal)
        .then((r) => {
          result = r;
          failure = null;
        })
        .catch((e: Error) => {
          if (!controller.signal.aborted) failure = e.message;
        });
    }, 250);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  });

  const errors = $derived<CompileError[]>(
    result?.error
      ? [
          {
            level: 'error',
            code: null,
            message: result.error.message,
            line: result.error.line,
            column: result.error.column,
            end_line: result.error.line,
            end_column: result.error.column + 1,
            label: null,
            rendered: null,
          },
        ]
      : [],
  );

  const shown = $derived(focusLine ?? pinned);
  const noBreakpoints = new Set<number>();

  function series(id: string): string {
    const i = CLASSES.findIndex((c) => c.id === id);
    return `var(--series-${i + 1})`;
  }

  function pin(line: number) {
    pinned = pinned === line ? null : line;
  }

  /** O nome sem o tipo, para o título; o tipo vai à parte. */
  function split(f: ComplexityFunction): { owner: string | null; name: string } {
    const at = f.name.lastIndexOf('::');
    return at < 0 ? { owner: null, name: f.name } : { owner: f.name.slice(0, at), name: f.name.slice(at + 2) };
  }
</script>

<section class="tool">
  <header class="tool-head">
    <h1>Complexidade</h1>
    <p>
      Estimativa do tempo e do espaço de cada função em notação O. O código é lido como árvore sintática (com o crate
      <code>syn</code>) e não é executado: laços, recursão e o custo conhecido da biblioteca padrão viram uma conta, e cada
      parte da conta aponta a linha de onde veio.
    </p>
  </header>

  <div class="split">
    <div class="editor-col">
      {#if readonly}
        <p class="ro">Arquivo do projeto, só leitura: edite no seu editor e clique em Recarregar.</p>
      {/if}
      <div class="editor-box">
        <Editor
          {code}
          {fontSize}
          {readonly}
          current={shown}
          previous={null}
          breakpoints={noBreakpoints}
          {errors}
          onchange={(c) => {
            pinned = null;
            onchange(c);
          }}
          ontogglebreakpoint={() => {}}
          onsubmit={() => {}}
        />
      </div>
    </div>

    <div class="results" aria-live="polite">
      {#if failure}
        <p class="failure">{failure}</p>
      {:else if result?.error}
        <div class="failure">
          <strong>O código não pôde ser lido na linha {result.error.line}.</strong>
          <p>{result.error.message}</p>
          <p class="soft">A análise volta assim que a sintaxe estiver correta (não precisa compilar, só estar bem formado).</p>
        </div>
      {:else if result && result.functions.length === 0}
        <p class="soft">Nenhuma função encontrada. Escreva uma <code>fn</code> no editor para ver a estimativa.</p>
      {:else if result}
        <ul class="fns">
          {#each result.functions as f (f.name + f.line)}
            {@const parts = split(f)}
            <li class="fn">
              <div class="fn-head">
                <button class="fn-name" onclick={() => pin(f.line)} onmouseenter={() => (focusLine = f.line)} onmouseleave={() => (focusLine = null)}>
                  {#if parts.owner}<span class="owner">{parts.owner}::</span>{/if}{parts.name}
                  <span class="lines">linhas {f.line}–{f.end_line}</span>
                </button>
                <dl class="badges">
                  <div class="badge" style:--series={series(f.time_class)}>
                    <dt>tempo</dt>
                    <dd><span class="swatch" aria-hidden="true"></span>{f.time}</dd>
                  </div>
                  <div class="badge" style:--series={series(f.space_class)}>
                    <dt>espaço extra</dt>
                    <dd><span class="swatch" aria-hidden="true"></span>{f.space}</dd>
                  </div>
                </dl>
              </div>
              {#if f.n_meaning}<p class="n">{#each inlineCode(f.n_meaning) as p, j (j)}{#if p.code}<code>{p.text}</code>{:else}{p.text}{/if}{/each}</p>{/if}
              {#if f.reasons.length}
                <ul class="reasons">
                  {#each f.reasons as r, i (i)}
                    <li>
                      <button
                        class="reason"
                        class:dominant={r.dominant}
                        class:space={r.kind === 'space'}
                        class:on={pinned === r.line}
                        style:--series={series(r.kind === 'time' ? f.time_class : f.space_class)}
                        onmouseenter={() => (focusLine = r.line)}
                        onmouseleave={() => (focusLine = null)}
                        onfocus={() => (focusLine = r.line)}
                        onblur={() => (focusLine = null)}
                        onclick={() => pin(r.line)}
                      >
                        <span class="where">{r.line}</span>
                        <span class="body">
                          <code class="snippet">{r.code}</code>
                          <span class="text"
                            >{r.kind === 'space' ? 'Memória: ' : ''}{#each inlineCode(r.text) as p, j (j)}{#if p.code}<code>{p.text}</code>{:else}{p.text}{/if}{/each}</span
                          >
                        </span>
                        <span class="cost">{r.cost}{#if r.dominant}<span class="decides">decide</span>{/if}</span>
                      </button>
                    </li>
                  {/each}
                </ul>
              {:else}
                <p class="soft quiet">Sem laços, recursão nem chamadas caras: custo constante.</p>
              {/if}
            </li>
          {/each}
        </ul>
        <p class="caveat">
          Heurísticas, não prova: um <code>while</code> sem divisão nem limite conhecido conta como n voltas, cada parâmetro é um
          tamanho (n, m, k) e o tipo das coleções vem das declarações. Espaço extra não conta a entrada.
        </p>
      {:else}
        <p class="soft">Analisando…</p>
      {/if}
    </div>
  </div>

  <section class="algos" aria-labelledby="algos-title">
    <h2 id="algos-title">Algoritmos da galeria</h2>
    <p class="soft">
      O custo conhecido de cada algoritmo, no melhor, no médio e no pior caso, ao lado do que o analisador estima lendo o
      código do exemplo. O analisador olha o pior caso.
    </p>
    <div class="table-scroll">
      <table>
        <thead>
          <tr>
            <th scope="col">Algoritmo</th>
            <th scope="col">Melhor</th>
            <th scope="col">Médio</th>
            <th scope="col">Pior</th>
            <th scope="col">Espaço extra</th>
            <th scope="col">Analisador</th>
            <th scope="col"><span class="visually-hidden">Exemplo</span></th>
          </tr>
        </thead>
        <tbody>
          {#each ALGORITHMS as a (a.example + a.fn)}
            {@const est = estimates.get(`${a.example}:${a.fn}`)}
            <tr>
              <th scope="row">
                <span class="algo">{a.name}</span>
                <code class="algo-fn">{a.fn}</code>
                {#if a.note}<span class="note">{a.note}</span>{/if}
              </th>
              <td class="mono">{a.best}</td>
              <td class="mono">{a.average}</td>
              <td class="mono strong">{a.worst}</td>
              <td class="mono">{a.space}</td>
              <td class="mono">
                {#if est}
                  {est.time}
                  {#if sameEstimate(a.worst, est.time)}<span class="agree">confere com o pior caso</span>{:else}<span class="differ">difere (veja a nota)</span>{/if}
                {:else}
                  <span class="soft">—</span>
                {/if}
              </td>
              <td><button class="btn" onclick={() => onopenexample(a.example)} disabled={!examples.some((e) => e.name === a.example)}>Abrir no editor</button></td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  </section>
</section>

<style>
  .tool {
    max-width: 96rem;
    margin: 0 auto;
    padding: 1.25rem 1.5rem 3rem;
    display: grid;
    gap: 1rem;
  }
  .tool-head h1 {
    margin: 0;
    font-size: 1.35rem;
  }
  .tool-head p {
    margin: 0.25rem 0 0;
    color: var(--ink-soft);
    max-width: 80ch;
  }
  code {
    font-family: var(--font-code);
    font-size: 0.92em;
  }
  .split {
    display: grid;
    grid-template-columns: minmax(0, 1.05fr) minmax(24rem, 1fr);
    gap: 1.25rem;
    align-items: start;
  }
  @media (max-width: 960px) {
    .split {
      grid-template-columns: 1fr;
    }
  }
  .editor-col {
    position: sticky;
    top: 0.75rem;
    display: grid;
    gap: 0.4rem;
  }
  .editor-box {
    height: min(72vh, 46rem);
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    overflow: hidden;
    display: flex;
  }
  .editor-box > :global(*) {
    flex: 1;
    min-width: 0;
  }
  .ro {
    margin: 0;
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .soft {
    color: var(--ink-soft);
  }
  .quiet {
    margin: 0.35rem 0 0;
    font-size: var(--fs-0);
  }
  .failure {
    border-left: 3px solid var(--danger);
    background: var(--danger-soft);
    padding: 0.6rem 0.8rem;
    border-radius: var(--radius-control);
  }
  .failure p {
    margin: 0.3rem 0 0;
    font-family: var(--font-code);
    font-size: var(--fs-0);
  }
  .failure p.soft {
    font-family: var(--font-ui);
  }
  .fns {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
  }
  .fn {
    padding: 0.85rem 0 0.95rem;
    border-top: 1px solid var(--rule-soft);
  }
  .fn:first-child {
    border-top: 0;
    padding-top: 0;
  }
  .fn-head {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 0.75rem;
    flex-wrap: wrap;
  }
  .fn-name {
    all: unset;
    cursor: pointer;
    font-family: var(--font-code);
    font-weight: 700;
    font-size: 1.02rem;
    display: grid;
    gap: 0.1rem;
  }
  .fn-name:focus-visible {
    outline: 2px solid var(--oxide);
    outline-offset: 2px;
  }
  .owner {
    color: var(--ink-soft);
    font-weight: 400;
  }
  .lines {
    font-family: var(--font-ui);
    font-weight: 400;
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .badges {
    display: flex;
    gap: 1.1rem;
    margin: 0;
  }
  .badge {
    display: grid;
    gap: 0.05rem;
  }
  .badge dt {
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .badge dd {
    margin: 0;
    font-family: var(--font-code);
    font-weight: 700;
    font-size: 1.05rem;
    display: flex;
    align-items: center;
    gap: 0.4rem;
    white-space: nowrap;
  }
  .swatch {
    width: 0.7rem;
    height: 0.7rem;
    border-radius: 2px;
    background: var(--series);
    flex: none;
  }
  .n {
    margin: 0.3rem 0 0;
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .reasons {
    list-style: none;
    margin: 0.55rem 0 0;
    padding: 0;
    display: grid;
    gap: 2px;
  }
  .reason {
    all: unset;
    box-sizing: border-box;
    width: 100%;
    cursor: pointer;
    display: grid;
    grid-template-columns: 2.4rem minmax(0, 1fr) auto;
    gap: 0.6rem;
    align-items: baseline;
    padding: 0.35rem 0.5rem 0.35rem 0.4rem;
    border-left: 3px solid transparent;
    border-radius: 0 var(--radius-control) var(--radius-control) 0;
  }
  .reason:hover,
  .reason:focus-visible,
  .reason.on {
    background: var(--current);
  }
  .reason:focus-visible {
    outline: 2px solid var(--oxide);
    outline-offset: -2px;
  }
  .reason.dominant {
    border-left-color: var(--series);
  }
  .where {
    font-family: var(--font-code);
    font-size: var(--fs-0);
    color: var(--ink-soft);
    text-align: right;
  }
  .reason:hover .where,
  .reason.on .where,
  .reason:focus-visible .where {
    color: inherit;
  }
  .body {
    display: grid;
    gap: 0.1rem;
    min-width: 0;
  }
  .snippet {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .text {
    font-size: var(--fs-1);
    line-height: 1.4;
  }
  .cost {
    font-family: var(--font-code);
    font-size: var(--fs-0);
    white-space: nowrap;
    display: grid;
    justify-items: end;
  }
  .dominant .cost {
    font-weight: 700;
  }
  .decides {
    font-family: var(--font-ui);
    font-weight: 400;
    font-size: 0.75rem;
    color: var(--ink-soft);
  }
  .reason:hover .decides,
  .reason.on .decides {
    color: inherit;
  }
  .algos {
    margin-top: 1.5rem;
    display: grid;
    gap: 0.5rem;
  }
  .algos h2 {
    margin: 0;
    font-size: 1.15rem;
  }
  .algos > p {
    margin: 0;
    max-width: 80ch;
  }
  .table-scroll {
    overflow-x: auto;
  }
  table {
    border-collapse: collapse;
    width: 100%;
    font-size: var(--fs-1);
  }
  thead th {
    text-align: left;
    font-weight: 400;
    font-size: var(--fs-0);
    color: var(--ink-soft);
    padding: 0.4rem 0.6rem;
    border-bottom: 1px solid var(--rule);
  }
  tbody th,
  tbody td {
    padding: 0.5rem 0.6rem;
    border-bottom: 1px solid var(--rule-soft);
    vertical-align: top;
    text-align: left;
  }
  tbody th {
    font-weight: 400;
  }
  .algo {
    font-weight: 700;
    display: block;
  }
  .algo-fn {
    display: block;
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .note {
    display: block;
    margin-top: 0.15rem;
    font-size: var(--fs-0);
    color: var(--ink-soft);
    max-width: 44ch;
  }
  .mono {
    font-family: var(--font-code);
    white-space: nowrap;
  }
  .strong {
    font-weight: 700;
  }
  .agree,
  .differ {
    display: block;
    font-family: var(--font-ui);
    font-size: 0.75rem;
    color: var(--ink-soft);
  }
  .differ {
    color: var(--ink);
    font-weight: 700;
  }
  .caveat {
    margin: 0.5rem 0 0;
    font-size: var(--fs-0);
    color: var(--ink-soft);
    max-width: 75ch;
  }
</style>
