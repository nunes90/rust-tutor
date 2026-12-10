<script lang="ts">
  // Aba Estruturas: listas, árvores e grafos desenhados como nós e setas, a partir
  // dos objetos do heap (ver structures.ts). Nós novos no passo ficam em destaque.
  import { findStructures, type Schema, type Structure, type StructNode } from './structures';
  import type { Step } from './types';

  interface Props {
    steps: Step[];
    index: number;
    schema: Schema;
  }
  let { steps, index, schema }: Props = $props();

  const structures = $derived(findStructures(steps[index], schema));
  const before = $derived(index > 0 ? findStructures(steps[index - 1], schema) : []);
  const previousNodes = $derived(new Map(before.flatMap((s) => s.nodes.map((n) => [n.id, n] as const))));

  const NODE_W = 104;
  const FIELD_H = 19;
  const HEAD_H = 22;
  const PAD = 16;
  const ROOT_H = 30;

  const KIND: Record<Structure['kind'], string> = { list: 'Lista', tree: 'Árvore', graph: 'Grafo' };

  function geometry(s: Structure) {
    const maxFields = Math.max(1, ...s.nodes.map((n) => n.fields.length));
    const nodeH = HEAD_H + maxFields * FIELD_H + 6;
    const colW = s.kind === 'list' ? NODE_W + 54 : NODE_W + 22;
    const rowH = nodeH + 56;
    const pos = (col: number, row: number) => ({ x: PAD + col * colW, y: ROOT_H + PAD + row * rowH });
    const width = PAD * 2 + (s.cols - 1) * colW + NODE_W;
    const height = ROOT_H + PAD * 2 + (s.rows - 1) * rowH + nodeH;
    return { nodeH, colW, rowH, pos, width, height };
  }

  function nodeOf(s: Structure, id: string): StructNode | undefined {
    return s.nodes.find((n) => n.id === id);
  }

  /** Raízes agrupadas por nó: "raiz, no → esq". As que apontam para um None ficam no ∅. */
  function rootLabels(s: Structure) {
    const by = new Map<string, string[]>();
    for (const r of s.roots) {
      if (r.atNull) continue;
      by.set(r.target, [...(by.get(r.target) ?? []), r.label]);
    }
    return [...by.entries()];
  }

  function nullLabel(s: Structure, from: string, field: string): string | null {
    const names = s.roots.filter((r) => r.atNull && r.target === from && r.field === field).map((r) => r.label.split(' → ')[0]);
    return names.length ? names.join(', ') : null;
  }

  function changedField(n: StructNode, name: string, value: string) {
    const old = previousNodes.get(n.id);
    return old !== undefined && old.fields.find((f) => f.name === name)?.value !== value;
  }
</script>

<div class="structures" data-export>
  {#if structures.length === 0}
    <p class="empty">
      Nenhuma estrutura ligada neste passo. Aparecem aqui nós que apontam para nós do mesmo tipo, como uma lista com
      <span class="mono">Option&lt;Box&lt;No&gt;&gt;</span>, uma árvore ou um grafo com <span class="mono">Rc</span>.
    </p>
  {/if}
  {#each structures as s, si (si)}
    {@const g = geometry(s)}
    <section class="structure">
      <h2>{KIND[s.kind]} de <span class="mono">{s.typeName}</span> <span class="count">{s.nodes.length} {s.nodes.length === 1 ? 'nó' : 'nós'}</span></h2>
      <div class="canvas" data-export-scroll>
        <svg viewBox="0 0 {g.width} {g.height}" style:max-width="{g.width * 1.25}px" style:min-width="{g.width * 0.8}px" role="img" aria-label="{KIND[s.kind]} de {s.typeName}">
          <defs>
            <marker id="seta-{si}" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
              <path d="M0,0 L10,5 L0,10 z" class="head" />
            </marker>
          </defs>

          <!-- arestas -->
          {#each s.nodes as n (n.id)}
            {#each n.children as c (c.field)}
              {#if c.target && nodeOf(s, c.target)}
                {@const child = nodeOf(s, c.target)!}
                {@const a = g.pos(n.col, n.row)}
                {@const b = g.pos(child.col, child.row)}
                {#if s.kind === 'list'}
                  <path class="edge" d="M{a.x + NODE_W},{a.y + g.nodeH / 2} L{b.x - 2},{b.y + g.nodeH / 2}" marker-end="url(#seta-{si})" />
                  <text class="edge-label" x={(a.x + NODE_W + b.x) / 2} y={a.y + g.nodeH / 2 - 6}>{c.field}</text>
                {:else}
                  {@const x1 = a.x + NODE_W / 2}
                  {@const y1 = a.y + g.nodeH}
                  {@const x2 = b.x + NODE_W / 2}
                  {@const y2 = b.y - 2}
                  <path class="edge" d="M{x1},{y1} C{x1},{(y1 + y2) / 2} {x2},{(y1 + y2) / 2} {x2},{y2}" marker-end="url(#seta-{si})" />
                  <text class="edge-label" x={(x1 + x2) / 2 + (x2 < x1 ? -10 : x2 > x1 ? 10 : 12)} y={(y1 + y2) / 2}>{c.field}</text>
                {/if}
              {/if}
            {/each}
          {/each}

          <!-- None -->
          {#each s.nulls as z (z.from + z.field)}
            {@const from = nodeOf(s, z.from)!}
            {@const a = g.pos(from.col, from.row)}
            {@const b = g.pos(z.col, z.row)}
            {@const waiting = nullLabel(s, z.from, z.field)}
            {#if s.kind === 'list'}
              <path class="edge none" d="M{a.x + NODE_W},{a.y + g.nodeH / 2} L{b.x + 6},{b.y + g.nodeH / 2}" />
              <text class="nil" x={b.x + 16} y={b.y + g.nodeH / 2 + 5}>∅</text>
              {#if waiting}<text class="root-label" x={b.x + 16} y={b.y + g.nodeH / 2 - 12}>{waiting}</text>{/if}
            {:else}
              {@const x1 = a.x + NODE_W / 2}
              {@const y1 = a.y + g.nodeH}
              {@const x2 = b.x + NODE_W / 2}
              <path class="edge none" d="M{x1},{y1} L{x1 + (x2 - x1) * 0.45},{y1 + 22}" />
              <text class="nil" class:waiting x={x1 + (x2 - x1) * 0.5} y={y1 + 38}>∅</text>
              {#if waiting}<text class="root-label" x={x1 + (x2 - x1) * 0.5} y={y1 + 54}>{waiting}</text>{/if}
            {/if}
          {/each}

          <!-- nós -->
          {#each s.nodes as n (n.id)}
            {@const p = g.pos(n.col, n.row)}
            <g class="node" class:new={!previousNodes.has(n.id) && index > 0}>
              <rect x={p.x} y={p.y} width={NODE_W} height={g.nodeH} rx="3" />
              <text class="node-id" x={p.x + NODE_W - 6} y={p.y + 15}>{n.id}</text>
              {#each n.fields as f, fi (f.name)}
                <text class="field-name" x={p.x + 8} y={p.y + HEAD_H + fi * FIELD_H + 12}>{f.name}</text>
                <text class="field-value" class:changed={changedField(n, f.name, f.value)} x={p.x + NODE_W - 8} y={p.y + HEAD_H + fi * FIELD_H + 12}>
                  {f.value.length > 9 ? f.value.slice(0, 8) + '…' : f.value}
                </text>
              {/each}
            </g>
          {/each}

          <!-- raízes: variáveis da stack que apontam para um nó -->
          {#each rootLabels(s) as [target, labels] (target)}
            {@const n = nodeOf(s, target)!}
            {@const p = g.pos(n.col, n.row)}
            <g class="root">
              <text x={p.x + NODE_W / 2} y={p.y - 14}>{labels.join(', ')}</text>
              <path d="M{p.x + NODE_W / 2},{p.y - 10} l-4,-0 l4,8 l4,-8 z" />
            </g>
          {/each}
        </svg>
      </div>
    </section>
  {/each}
</div>

<style>
  .structures {
    padding: 1rem;
    display: grid;
    gap: 1.5rem;
  }
  .empty {
    margin: 0;
    color: var(--ink-soft);
    max-width: 62ch;
  }
  h2 {
    margin: 0 0 0.5rem;
    font-size: var(--fs-1);
    font-weight: 700;
  }
  .count {
    font-weight: 400;
    color: var(--ink-soft);
    font-size: var(--fs-0);
    margin-left: 0.4rem;
  }
  .canvas {
    overflow-x: auto;
  }
  svg {
    display: block;
    width: 100%;
    overflow: visible;
  }
  text {
    font-family: var(--font-code);
    fill: var(--ink);
  }
  .node rect {
    fill: var(--surface);
    stroke: var(--ink);
    stroke-width: 1.2;
  }
  .node.new rect {
    stroke: var(--oxide);
    stroke-width: 2.5;
  }
  .node-id {
    font-size: 9px;
    fill: var(--ink-soft);
    text-anchor: end;
  }
  .field-name {
    font-size: 10px;
    fill: var(--ink-soft);
  }
  .field-value {
    font-size: 11px;
    font-weight: 700;
    text-anchor: end;
  }
  .field-value.changed {
    fill: var(--oxide);
  }
  .edge {
    fill: none;
    stroke: var(--oxide);
    stroke-width: 1.5;
  }
  .edge.none {
    stroke: var(--rule);
    stroke-dasharray: 3 3;
  }
  .head {
    fill: var(--oxide);
  }
  .edge-label {
    font-size: 9px;
    fill: var(--ink-soft);
    text-anchor: middle;
  }
  .nil {
    font-size: 13px;
    fill: var(--ink-soft);
    text-anchor: middle;
  }
  .root text,
  .root-label {
    font-size: 11px;
    font-weight: 700;
    text-anchor: middle;
  }
  /* None para onde uma variável aponta: é ali que o próximo nó vai entrar */
  .nil.waiting {
    fill: var(--oxide);
    font-weight: 700;
  }
  .root path {
    fill: var(--ink);
  }
</style>
