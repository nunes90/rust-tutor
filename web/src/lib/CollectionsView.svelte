<script lang="ts">
  // Aba Coleções: HashMap e HashSet como a tabela de hash (as posições, com o par
  // de cada uma ou vazias) e BinaryHeap como árvore, com o vetor por baixo.
  import {
    changedKeys,
    changedPositions,
    findCollections,
    grew,
    heapLayout,
    previousOf,
    type HashTable,
    type HeapTree,
  } from './collections';
  import type { Step } from './types';

  interface Props {
    steps: Step[];
    index: number;
  }
  let { steps, index }: Props = $props();

  const now = $derived(findCollections(steps[index]));
  const before = $derived(index > 0 ? findCollections(steps[index - 1]) : []);

  const NODE_R = 19;
  const LEVEL_H = 64;

  function slots(t: HashTable) {
    const byBucket = new Map(t.entries.map((e) => [e.bucket, e]));
    return Array.from({ length: t.buckets }, (_, b) => ({ bucket: b, entry: byBucket.get(b) }));
  }

  function treeWidth(h: HeapTree): number {
    const levels = Math.max(1, Math.ceil(Math.log2(h.values.length + 1)));
    return Math.max(160, 2 ** (levels - 1) * (NODE_R * 2 + 18));
  }

  function percent(t: HashTable): number {
    return t.buckets ? Math.round((t.entries.length / t.buckets) * 100) : 0;
  }
</script>

<div class="collections" data-export>
  {#if now.length === 0}
    <p class="empty">Nenhum HashMap, HashSet ou BinaryHeap neste passo.</p>
  {/if}
  {#each now as c (c.kind + c.names.join('/'))}
    {@const prev = previousOf(c, before)}
    <section class="coll">
      {#if c.kind === 'heap'}
        {@const changed = changedPositions(c, prev as HeapTree | undefined)}
        {@const width = treeWidth(c)}
        {@const nodes = heapLayout(c.values, width, LEVEL_H)}
        {@const height = (nodes.at(-1)?.y ?? 0) + NODE_R * 2 + 8}
        <header>
          <h2 class="mono">{c.names.join(' / ')}</h2>
          <p>
            BinaryHeap com {c.values.length}
            {c.values.length === 1 ? 'item' : 'itens'}: o maior fica no topo, e cada pai é maior ou igual aos filhos. Os
            itens ficam num Vec, e os filhos da posição i estão em 2i + 1 e 2i + 2.
          </p>
        </header>
        {#if c.values.length === 0}
          <p class="empty">Vazio.</p>
        {:else}
          <svg viewBox="-4 -4 {width + 8} {height + 8}" style:max-width="{width + 8}px" role="img" aria-label="Árvore do heap {c.names[0]}">
            {#each nodes as n (n.index)}
              {#if n.parent !== null}
                {@const p = nodes[n.parent]}
                <line class="edge" x1={p.x} y1={p.y + NODE_R} x2={n.x} y2={n.y + NODE_R} />
              {/if}
            {/each}
            {#each nodes as n (n.index)}
              <g class="node" class:changed={changed.has(n.index)}>
                <circle cx={n.x} cy={n.y + NODE_R} r={NODE_R} />
                <text x={n.x} y={n.y + NODE_R} class="value">{n.value}</text>
                <text x={n.x + NODE_R + 3} y={n.y + 6} class="idx">{n.index}</text>
              </g>
            {/each}
          </svg>
          <ol class="strip" aria-label="O Vec por baixo">
            {#each c.values as v, i (i)}
              <li class:changed={changed.has(i)}><span class="v">{v}</span><span class="i">{i}</span></li>
            {/each}
          </ol>
        {/if}
      {:else}
        {@const t = c as HashTable}
        {@const changed = changedKeys(t, prev as HashTable | undefined)}
        <header>
          <h2 class="mono">{t.names.join(' / ')}</h2>
          <p>
            {t.kind === 'map' ? 'HashMap' : 'HashSet'} com {t.entries.length}
            {t.kind === 'map' ? (t.entries.length === 1 ? 'par' : 'pares') : t.entries.length === 1 ? 'chave' : 'chaves'}
            em {t.buckets} posições ({percent(t)}% ocupadas). Cada {t.kind === 'map' ? 'par' : 'chave'} cai na posição que o
            hash da chave escolhe; a tabela dobra de tamanho quando fica cheia demais (perto de 7/8 das posições).
          </p>
          {#if grew(t, prev as HashTable | undefined)}
            <p class="grew">
              A tabela cresceu neste passo: de {(prev as HashTable).buckets} para {t.buckets} posições, e tudo foi
              redistribuído.
            </p>
          {/if}
        </header>
        <ol class="buckets">
          {#each slots(t) as s (s.bucket)}
            <li class:filled={!!s.entry} class:changed={!!s.entry && changed.has(s.entry.key)}>
              <span class="b">{s.bucket}</span>
              {#if s.entry}
                <span class="k mono">{s.entry.key}</span>
                {#if s.entry.value !== undefined}<span class="arrow" aria-hidden="true">→</span><span class="val mono">{s.entry.value}</span>{/if}
              {:else}
                <span class="vazio">vazia</span>
              {/if}
            </li>
          {/each}
        </ol>
      {/if}
    </section>
  {/each}
  {#if now.length}
    <ul class="legend">
      <li><span class="swatch changed"></span>mudou neste passo</li>
      <li><span class="swatch vazio"></span>posição vazia</li>
    </ul>
  {/if}
</div>

<style>
  .collections {
    padding: 0.75rem 1rem 1rem;
    display: grid;
    gap: 1.25rem;
    align-content: start;
  }
  .empty {
    color: var(--ink-soft);
    margin: 0;
  }
  .mono {
    font-family: var(--font-code);
  }
  header h2 {
    margin: 0;
    font-size: 1.05rem;
  }
  header p {
    margin: 0.2rem 0 0;
    color: var(--ink-soft);
    font-size: var(--fs-1);
    max-width: 75ch;
  }
  header p.grew {
    color: var(--ink);
    font-weight: 700;
  }
  .coll {
    display: grid;
    gap: 0.6rem;
  }
  .buckets {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(9.5rem, 1fr));
    gap: 4px;
  }
  .buckets li {
    display: flex;
    align-items: baseline;
    gap: 0.35rem;
    min-height: 2.1rem;
    padding: 0.3rem 0.5rem;
    border: 1px dashed var(--rule);
    border-radius: 4px;
    font-size: var(--fs-1);
    overflow: hidden;
  }
  .buckets li.filled {
    border-style: solid;
    background: var(--surface);
  }
  .buckets li.changed {
    background: var(--oxide-soft);
    border-color: var(--oxide);
  }
  .b {
    font-family: var(--font-code);
    font-size: 0.75rem;
    color: var(--ink-soft);
    min-width: 1.4rem;
  }
  .k,
  .val {
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .k {
    font-weight: 700;
  }
  .arrow {
    color: var(--ink-soft);
  }
  .vazio {
    color: var(--ink-soft);
    font-size: 0.75rem;
  }
  svg {
    display: block;
    width: 100%;
    overflow: visible;
  }
  .edge {
    stroke: var(--rule);
    stroke-width: 1.5;
  }
  .node circle {
    fill: var(--surface);
    stroke: var(--ink-soft);
    stroke-width: 1.5;
  }
  .node.changed circle {
    fill: var(--oxide-soft);
    stroke: var(--oxide);
    stroke-width: 2;
  }
  .node .value {
    font-family: var(--font-code);
    font-size: 13px;
    font-weight: 700;
    fill: var(--ink);
    text-anchor: middle;
    dominant-baseline: central;
  }
  .node .idx {
    font-family: var(--font-code);
    font-size: 10px;
    fill: var(--ink-soft);
  }
  .strip {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 3px;
  }
  .strip li {
    display: grid;
    justify-items: center;
    min-width: 2.4rem;
    border: 1px solid var(--rule);
    border-radius: 4px;
    background: var(--surface);
    padding: 0.2rem 0.3rem;
  }
  .strip li.changed {
    background: var(--oxide-soft);
    border-color: var(--oxide);
  }
  .strip .v {
    font-family: var(--font-code);
    font-weight: 700;
  }
  .strip .i {
    font-family: var(--font-code);
    font-size: 0.7rem;
    color: var(--ink-soft);
  }
  .legend {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    gap: 1.2rem;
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
    box-sizing: border-box;
  }
  .swatch.changed {
    background: var(--oxide-soft);
    border: 1px solid var(--oxide);
  }
  .swatch.vazio {
    border: 1px dashed var(--rule);
  }
</style>
