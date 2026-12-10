<script lang="ts">
  // Aba Tabela: um Vec<Vec<T>> (ou [[T; N]; M]) como grade, com os índices de
  // linha e coluna, a célula escrita no passo e as células que a linha atual lê.
  import { changedCells, findMatrices, integerVars, matrixPointers, referencedCells, type Matrix } from './matrix';
  import type { Step } from './types';

  interface Props {
    steps: Step[];
    index: number;
    lineText: (file: string | null | undefined, line: number) => string;
  }
  let { steps, index, lineText }: Props = $props();

  let chosen = $state<string | null>(null);

  const step = $derived(steps[index]);
  const matrices = $derived(findMatrices(step));
  const current = $derived.by((): Matrix | undefined => {
    const picked = matrices.find((m) => m.key === chosen);
    // a do frame mais recente; entre elas, a de números (a tabela, não a grade de entrada)
    return picked ?? [...matrices].sort((a, b) => b.frameFromBottom - a.frameFromBottom || Number(b.numeric) - Number(a.numeric))[0];
  });
  const before = $derived(current && index > 0 ? findMatrices(steps[index - 1]).find((m) => m.key === current.key) : undefined);
  const changed = $derived(current ? changedCells(before, current) : new Set<string>());
  const pointers = $derived(current ? matrixPointers(step, current) : { rows: [], cols: [] });
  const line = $derived(step?.line ? lineText(step.file, step.line) : '');
  const read = $derived(current ? referencedCells(line, current.names, integerVars(step, current)) : new Set<string>());
  const rowNames = $derived.by(() => {
    const m = new Map<number, string[]>();
    for (const p of pointers.rows) m.set(p.value, [...(m.get(p.value) ?? []), p.name]);
    return m;
  });
  const colNames = $derived.by(() => {
    const m = new Map<number, string[]>();
    for (const p of pointers.cols) m.set(p.value, [...(m.get(p.value) ?? []), p.name]);
    return m;
  });
  const cursor = $derived(pointers.rows.length && pointers.cols.length ? `${pointers.rows[0].value},${pointers.cols[0].value}` : null);
</script>

<div class="matrix-view" data-export>
  {#if !current}
    <p class="empty">Nenhuma tabela neste passo. Um <span class="mono">Vec&lt;Vec&lt;T&gt;&gt;</span> ou um array <span class="mono">[[T; N]; M]</span> aparece aqui como grade.</p>
  {:else}
    <div class="head">
      {#if matrices.length > 1}
        <select value={current.key} onchange={(e) => (chosen = (e.currentTarget as HTMLSelectElement).value)} aria-label="Tabela">
          {#each matrices as m (m.key)}<option value={m.key}>{m.names.join(' / ')}</option>{/each}
        </select>
      {:else}
        <h2 class="mono">{current.names.join(' / ')}</h2>
      {/if}
      <span class="dims">{current.rows.length} × {current.cols}</span>
    </div>

    <div class="scroll" data-export-scroll>
      <table>
        <thead>
          <tr>
            <th class="corner" scope="col"><span class="visually-hidden">linha</span></th>
            {#each { length: current.cols } as _, c (c)}
              <th scope="col" class:on={colNames.has(c)}>
                <span class="idx">{c}</span>
                {#if colNames.has(c)}<span class="names">{colNames.get(c)!.join(', ')}</span>{/if}
              </th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each current.rows as row, r (r)}
            <tr>
              <th scope="row" class:on={rowNames.has(r)}>
                {#if rowNames.has(r)}<span class="names">{rowNames.get(r)!.join(', ')}</span>{/if}
                <span class="idx">{r}</span>
              </th>
              {#each { length: current.cols } as _, c (c)}
                {@const key = `${r},${c}`}
                <td class:changed={changed.has(key)} class:read={read.has(key) && !changed.has(key)} class:cursor={cursor === key} class:missing={row[c] === undefined}>
                  {row[c] ?? ''}
                </td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>

    <ul class="legend">
      <li><span class="swatch changed"></span>escrita neste passo</li>
      <li><span class="swatch read"></span>lida pela linha atual</li>
      <li><span class="swatch cursor"></span>posição dos índices de linha e coluna</li>
    </ul>
  {/if}
</div>

<style>
  .matrix-view {
    padding: 0.75rem 1rem 1rem;
    display: grid;
    gap: 0.75rem;
    align-content: start;
  }
  .empty {
    color: var(--ink-soft);
  }
  .mono {
    font-family: var(--font-code);
  }
  .head {
    display: flex;
    gap: 0.8rem;
    align-items: baseline;
  }
  h2 {
    margin: 0;
    font-size: 1.05rem;
  }
  .dims {
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .scroll {
    overflow: auto;
  }
  table {
    border-collapse: separate;
    border-spacing: 3px;
    font-family: var(--font-code);
  }
  th {
    font-weight: 400;
    color: var(--ink-soft);
    font-size: var(--fs-0);
    padding: 0 0.3rem;
    white-space: nowrap;
  }
  thead th {
    vertical-align: bottom;
    text-align: center;
  }
  thead th .names {
    display: block;
  }
  tbody th {
    text-align: right;
  }
  tbody th .names {
    margin-right: 0.35rem;
  }
  th.on {
    color: var(--ink);
  }
  th.on .names {
    font-weight: 700;
    color: var(--oxide);
  }
  td {
    min-width: 2.4rem;
    height: 2.1rem;
    text-align: center;
    border: 1px solid var(--rule-soft);
    border-radius: 4px;
    background: var(--surface);
    padding: 0 0.35rem;
  }
  td.missing {
    border-style: dashed;
    background: transparent;
  }
  td.changed {
    background: var(--oxide-soft);
    border-color: var(--oxide);
    font-weight: 700;
  }
  td.read {
    border: 2px dashed var(--oxide);
  }
  td.cursor {
    outline: 2px solid var(--ink);
    outline-offset: 1px;
  }
  .legend {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 1.2rem;
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .legend li {
    display: flex;
    align-items: center;
    gap: 0.4rem;
  }
  .swatch {
    width: 0.9rem;
    height: 0.9rem;
    border-radius: 3px;
    border: 1px solid var(--rule-soft);
    box-sizing: border-box;
  }
  .swatch.changed {
    background: var(--oxide-soft);
    border-color: var(--oxide);
  }
  .swatch.read {
    border: 2px dashed var(--oxide);
  }
  .swatch.cursor {
    outline: 2px solid var(--ink);
    outline-offset: 1px;
  }
</style>
