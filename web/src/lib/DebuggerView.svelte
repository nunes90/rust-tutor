<script lang="ts">
  // Aba Debugger: call stack, variáveis do frame escolhido e breakpoints.
  import { borrowNote, captureNote, describe, frameName, heapById, isGone, isInvalidated, referenceNote, ownershipNote, shortType } from './format';
  import type { Step } from './types';

  interface Props {
    step: Step | undefined;
    selectedFrame: number;
    /** Chaves "arquivo:linha" (arquivo vazio num programa de um arquivo). */
    breakpoints: Set<string>;
    /** Projeto: mostra o arquivo de cada frame e de cada breakpoint. */
    showFiles?: boolean;
    onselectframe: (i: number) => void;
    onremovebreakpoint: (key: string) => void;
  }
  let { step, selectedFrame, breakpoints, showFiles = false, onselectframe, onremovebreakpoint }: Props = $props();

  const frames = $derived(step?.frames ?? []);
  const frame = $derived(frames[Math.min(selectedFrame, frames.length - 1)]);
  const heap = $derived(heapById(step?.heap ?? []));
  const sortedBreakpoints = $derived(
    [...breakpoints]
      .map((key) => {
        const at = key.lastIndexOf(':');
        return { key, file: key.slice(0, at), line: Number(key.slice(at + 1)) };
      })
      .sort((a, b) => a.file.localeCompare(b.file) || a.line - b.line),
  );


</script>

<div class="debugger" data-export>
  <section aria-labelledby="h-stack">
    <h2 id="h-stack">Call stack</h2>
    {#if frames.length === 0}
      <p class="empty">Nenhum frame neste passo.</p>
    {:else}
      <ol class="frames">
        {#each frames as f, i (i)}
          <li>
            <button class:selected={i === selectedFrame} onclick={() => onselectframe(i)}>
              <span class="mono">{frameName(f)}</span>
              <span class="line">{showFiles && f.file ? `${f.file}:${f.line}` : `linha ${f.line}`}</span>
            </button>
          </li>
        {/each}
      </ol>
    {/if}
  </section>

  <section aria-labelledby="h-vars">
    <h2 id="h-vars">Variáveis {#if frame}<span class="sub">em {frameName(frame)}</span>{/if}</h2>
    {#if !frame || frame.locals.length === 0}
      <p class="empty">Nenhuma variável viva neste ponto.</p>
    {:else}
      <table>
        <thead>
          <tr><th scope="col">Nome</th><th scope="col">Valor</th><th scope="col">Tipo</th><th scope="col" class="num">Bytes</th></tr>
        </thead>
        <tbody>
          {#each [...frame.locals].reverse() as v (v.name + v.decl_line)}
            <tr class:changed={v.changed} class:gone={isGone(v)}>
              <td class="mono">{v.name}</td>
              <td class="mono value">
                {v.error ? v.error : isGone(v) || isInvalidated(v) ? '—' : describe(v, heap)}
                {#if ownershipNote(v)}<span class="owner">{ownershipNote(v)}</span>
                {:else if borrowNote(v)}<span class="owner">{borrowNote(v)}</span>
                {:else if referenceNote(v)}<span class="owner">{referenceNote(v)}</span>
                {:else if captureNote(v)}<span class="owner">{captureNote(v)}</span>{/if}
              </td>
              <td class="mono type">{shortType(v.type)}</td>
              <td class="mono num">{v.size ?? ''}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  </section>

  <section aria-labelledby="h-bp">
    <h2 id="h-bp">Breakpoints</h2>
    {#if sortedBreakpoints.length === 0}
      <p class="empty">Clique na margem do editor, à esquerda dos números, para marcar uma linha.</p>
    {:else}
      <ul class="bps">
        {#each sortedBreakpoints as bp (bp.key)}
          {@const where = bp.file ? `${bp.file}, linha ${bp.line}` : `Linha ${bp.line}`}
          <li>
            <span class="dot" aria-hidden="true"></span>
            <span>{where}</span>
            <button class="remove" onclick={() => onremovebreakpoint(bp.key)} aria-label="Remover breakpoint: {where}">Remover</button>
          </li>
        {/each}
      </ul>
    {/if}
  </section>
</div>

<style>
  .debugger {
    display: grid;
    gap: 1.25rem;
    padding: 1rem;
  }
  h2 {
    font-size: var(--fs-1);
    margin: 0 0 0.5rem;
  }
  .sub {
    font-weight: 400;
    color: var(--ink-soft);
  }
  .empty {
    margin: 0;
    color: var(--ink-soft);
  }
  .frames {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 2px;
  }
  .frames button {
    width: 100%;
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.35rem 0.6rem;
    border: 1px solid transparent;
    border-left: 3px solid var(--rule-soft);
    background: transparent;
    text-align: left;
  }
  .frames button.selected {
    border-left-color: var(--oxide);
    background: var(--surface);
  }
  .line {
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--fs-0);
  }
  th {
    text-align: left;
    font-weight: 700;
    color: var(--ink-soft);
    border-bottom: 1px solid var(--rule);
    padding: 0.3rem 0.5rem;
  }
  td {
    padding: 0.3rem 0.5rem;
    border-bottom: 1px solid var(--rule-soft);
    vertical-align: top;
  }
  td.value {
    word-break: break-word;
  }
  td.type {
    color: var(--ink-soft);
  }
  .num {
    text-align: right;
  }
  tr.changed td:first-child {
    box-shadow: inset 3px 0 0 var(--oxide);
  }
  tr.changed td.value {
    background: var(--oxide-soft);
  }
  tr.gone td:first-child {
    text-decoration: line-through;
    color: var(--ink-soft);
  }
  .owner {
    display: block;
    font-family: var(--font-ui);
    font-style: italic;
    color: var(--ink);
  }
  .bps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 0.3rem;
  }
  .bps li {
    display: flex;
    align-items: center;
    gap: 0.5rem;
  }
  .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--danger);
  }
  .remove {
    margin-left: auto;
    border: none;
    background: none;
    color: var(--ink-soft);
    text-decoration: underline;
  }
</style>
