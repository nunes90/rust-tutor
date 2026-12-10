<script lang="ts">
  // Aba Memória: a stack (frames de main para baixo) à esquerda, o heap à direita, e
  // setas de cada ponteiro até o destino. Clicar num valor mostra os bytes dele.
  import { tick } from 'svelte';
  import { borrowKind, borrowNote, captureNote, describe, frameName, heapById, isExpired, isGone, isInvalidated, referenceNote, objectRows, ownershipNote, pointedPart, shortType, shortenPath } from './format';
  import type { HeapObject, PointsTo, Segment, Step, Variable } from './types';

  interface Props {
    step: Step | undefined;
    selected: string | null;
    onselect: (key: string) => void;
    /** Projeto: mostra o arquivo de cada frame. */
    showFiles?: boolean;
  }
  let { step, selected, onselect, showFiles = false }: Props = $props();

  let container: HTMLDivElement;
  let arrows = $state<{ d: string; key: string; target: string; dashed: boolean; faded: boolean }[]>([]);
  let size = $state({ w: 0, h: 0 });

  const heap = $derived(heapById(step?.heap ?? []));
  // main primeiro: a stack cresce para baixo, como na tela do app original.
  const frames = $derived([...(step?.frames ?? [])].reverse());

  function varKeyOf(fromBottom: number, name: string) {
    return `v:${fromBottom}:${name}`;
  }

  function targetKey(t: PointsTo | undefined): string | null {
    if (!t || !step) return null;
    if (t.kind === 'heap' || t.kind === 'static') {
      // Ponteiro para um elemento ou campo: a seta vai até a linha dele.
      const obj = heap.get(t.id);
      const part = obj ? pointedPart(t, obj) : null;
      return part && part !== 'end' ? `o:${t.id}/${part.split('.')[0]}` : `o:${t.id}`;
    }
    if (t.kind === 'stack' && t.var !== undefined && t.frame !== undefined) {
      return varKeyOf(step.frames.length - 1 - t.frame, t.var);
    }
    return null;
  }

  function pointerSegments(v: Variable | HeapObject): Segment[] {
    return (v.layout?.segments ?? []).filter((s) => targetKey(s.points_to) !== null);
  }

  function emptyNote(v: Variable): string | null {
    const empty = (v.layout?.segments ?? []).find((s) => s.points_to?.kind === 'empty');
    return empty ? 'sem alocação' : null;
  }

  function objTitle(o: HeapObject): string {
    if (o.collection === 'String' || o.collection === 'str') return o.kind === 'static' ? 'texto no binário' : 'bytes da String';
    if (o.collection === 'Vec') return `buffer do Vec`;
    if (o.collection === 'VecDeque') return `buffer circular`;
    if (o.collection === 'HashMap') return `tabela do HashMap`;
    if (o.collection === 'slice') return `fatia`;
    return shortType(o.type);
  }

  function objMeta(o: HeapObject): string {
    const parts = [`${o.size} bytes`];
    if (o.len !== undefined) parts.push(`len ${o.len}`);
    if (o.capacity !== undefined) parts.push(`capacidade ${o.capacity}`);
    if (o.buckets !== undefined) parts.push(`${o.buckets} posições`);
    if (o.head !== undefined) parts.push(`início em ${o.head}`);
    return parts.join(', ');
  }

  // ---- setas
  async function draw() {
    await tick();
    if (!container) return;
    const box = container.getBoundingClientRect();
    const pos = (el: Element) => {
      const r = el.getBoundingClientRect();
      return { x: r.left - box.left + container.scrollLeft, y: r.top - box.top + container.scrollTop, w: r.width, h: r.height };
    };
    const out: typeof arrows = [];
    for (const a of container.querySelectorAll<HTMLElement>('[data-to]')) {
      const to = a.dataset.to!;
      // Sem a linha (elemento fora das 64 mostradas), a seta vai até o objeto.
      const target =
        container.querySelector(`[data-key="${CSS.escape(to)}"]`) ??
        container.querySelector(`[data-key="${CSS.escape(to.split('/')[0])}"]`);
      if (!target) continue;
      const p = pos(a);
      const t = pos(target);
      const x1 = p.x + p.w / 2;
      const y1 = p.y + p.h / 2;
      let x2: number;
      let y2 = t.y + Math.min(14, t.h / 2);
      let d: string;
      if (t.x > x1 + 20) {
        x2 = t.x - 2;
        const mid = (x1 + x2) / 2;
        d = `M${x1},${y1} C${mid},${y1} ${mid},${y2} ${x2},${y2}`;
      } else {
        // destino à esquerda ou na mesma coluna: contorna por fora, pela direita
        x2 = t.x + t.w + 2;
        y2 = t.y + Math.min(14, t.h / 2);
        const bend = Math.max(x1, x2) + 36;
        d = `M${x1},${y1} C${bend},${y1} ${bend},${y2} ${x2},${y2}`;
      }
      out.push({ d, key: a.dataset.from!, target: a.dataset.to!, dashed: a.dataset.kind === 'stack', faded: a.dataset.faded === '1' });
    }
    arrows = out;
    size = { w: container.scrollWidth, h: container.scrollHeight };
  }

  $effect(() => {
    void step;
    void selected;
    draw();
  });

  $effect(() => {
    if (!container) return;
    const ro = new ResizeObserver(() => draw());
    ro.observe(container);
    return () => ro.disconnect();
  });
</script>

<div class="memory" data-export bind:this={container} onscroll={draw}>
  <svg class="arrows" width={size.w} height={size.h} aria-hidden="true">
    <defs>
      <marker id="head" viewBox="0 0 8 8" refX="7" refY="4" markerWidth="7" markerHeight="7" orient="auto">
        <path d="M0,0 L8,4 L0,8 z" fill="var(--oxide)" />
      </marker>
    </defs>
    {#each arrows as a, i (i)}
      <path d={a.d} class:dashed={a.dashed} class:faded={a.faded} class:hot={selected === a.target.split('/')[0] || selected?.startsWith(a.key.split('#')[0])} marker-end="url(#head)" />
    {/each}
  </svg>

  <div class="columns">
    <section class="col" aria-labelledby="h-stack-mem">
      <h2 id="h-stack-mem">Stack <span class="hint">cresce para baixo</span></h2>
      {#if frames.length === 0}
        <p class="empty">Nenhum frame.</p>
      {/if}
      {#each frames as f, fi (fi + f.function)}
        <div class="frame" class:current={fi === frames.length - 1}>
          <div class="frame-head">
            <span class="mono">{frameName(f)}</span>
            <span class="where">{showFiles && f.file ? `${f.file}:${f.line}` : `linha ${f.line}`}</span>
          </div>
          {#if f.locals.length === 0}
            <p class="empty small">Nenhuma variável viva.</p>
          {/if}
          {#each [...f.locals].reverse() as v (v.name + v.decl_line)}
            {@const key = varKeyOf(fi, v.name)}
            <button
              class="var"
              class:gone={isGone(v)}
              class:expired={isExpired(v)}
              class:lent-mut={borrowKind(v) === 'mut'}
              class:lent={borrowKind(v) === 'shared'}
              class:changed={v.changed}
              class:selected={selected === key}
              data-key={key}
              onclick={() => onselect(key)}
              title="{shortType(v.type)}, {v.size} bytes"
            >
              <span class="name mono">{v.name}</span>
              <span class="value mono">{v.error ? 'erro de leitura' : isGone(v) || isInvalidated(v) ? '—' : describe(v, heap, true)}</span>
              {#if ownershipNote(v)}<span class="note owner">{ownershipNote(v)}</span>
              {:else if borrowNote(v)}<span class="note loan" class:reserved={borrowKind(v) === 'reserved'}>{borrowNote(v)}</span>
              {:else if referenceNote(v)}<span class="note" class:loan={!isExpired(v)}>{referenceNote(v)}</span>
              {:else if captureNote(v)}<span class="note loan">{captureNote(v)}</span>
              {:else if emptyNote(v)}<span class="note">{emptyNote(v)}</span>{/if}
              <span class="anchors">
                {#each isGone(v) ? [] : pointerSegments(v) as s (s.offset)}
                  <span class="anchor" data-from="{key}#{s.offset}" data-to={targetKey(s.points_to)} data-kind={s.points_to?.kind} data-faded={isExpired(v) ? '1' : undefined} title="{shortenPath(s.path) || 'ponteiro'} aponta para cá"></span>
                {/each}
              </span>
            </button>
          {/each}
        </div>
      {/each}
    </section>

    <section class="col" aria-labelledby="h-heap-mem">
      <h2 id="h-heap-mem">Heap e dados estáticos</h2>
      {#if (step?.heap ?? []).length === 0}
        <p class="empty">Nada alocado neste passo.</p>
      {/if}
      {#each step?.heap ?? [] as o (o.id)}
        {@const key = `o:${o.id}`}
        <button class="obj" class:static={o.kind === 'static'} class:selected={selected === key} data-key={key} onclick={() => onselect(key)}>
          <span class="obj-head">
            <span class="obj-title">{objTitle(o)}</span>
            <span class="obj-id mono">{o.id}</span>
          </span>
          <span class="obj-meta">{objMeta(o)}{#if o.kind === 'static'}, só leitura{/if}</span>
          <span class="obj-rows">
            {#each objectRows(o, heap) as r, ri (ri)}
              <span class="obj-row" data-key={r.path ? `${key}/${r.path}` : undefined}>
                {#if r.label}<span class="label mono">{r.label}</span>{/if}
                <span class="value mono">{r.value}</span>
                <span class="anchors">
                  {#each r.pointers as s (s.offset)}
                    <span class="anchor" data-from="{key}#{s.offset}" data-to={targetKey(s.points_to)} data-kind={s.points_to?.kind}></span>
                  {/each}
                </span>
              </span>
            {/each}
          </span>
          {#if o.truncated}<span class="obj-meta">Mostrando o começo; o objeto é maior.</span>{/if}
        </button>
      {/each}
    </section>
  </div>
</div>

<style>
  .memory {
    position: relative;
    overflow: auto;
    height: 100%;
    /* margem à direita para as setas que ligam objetos do heap entre si */
    padding: 1rem 3.5rem 1rem 1rem;
  }
  .arrows {
    position: absolute;
    left: 0;
    top: 0;
    pointer-events: none;
    overflow: visible;
  }
  .arrows path {
    fill: none;
    stroke: var(--oxide);
    stroke-width: 1.5;
    opacity: 0.75;
  }
  .arrows path.dashed {
    stroke-dasharray: 4 3;
  }
  /* referência com o empréstimo encerrado: o endereço ainda está lá, mas não vale mais usar */
  .arrows path.faded {
    opacity: 0.25;
  }
  .arrows path.hot {
    stroke-width: 2.5;
    opacity: 1;
  }
  .columns {
    display: grid;
    grid-template-columns: minmax(220px, 1fr) minmax(220px, 1fr);
    gap: 4.5rem;
    align-items: start;
  }
  h2 {
    font-size: var(--fs-1);
    margin: 0 0 0.6rem;
  }
  .hint {
    font-weight: 400;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .empty {
    color: var(--ink-soft);
    margin: 0;
  }
  .empty.small {
    font-size: var(--fs-0);
    padding: 0.3rem 0.6rem;
  }
  .frame {
    border: 1px solid var(--rule);
    background: var(--surface);
    margin-bottom: 0.75rem;
  }
  .frame.current {
    border-color: var(--ink);
  }
  .frame-head {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.35rem 0.6rem;
    border-bottom: 1px solid var(--rule-soft);
    font-weight: 700;
  }
  .where {
    font-weight: 400;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .var,
  .obj {
    width: 100%;
    display: grid;
    text-align: left;
    border: none;
    background: transparent;
  }
  .var {
    grid-template-columns: minmax(3.5rem, auto) 1fr auto;
    align-items: baseline;
    column-gap: 0.75rem;
    padding: 0.35rem 0.6rem;
    border-bottom: 1px solid var(--rule-soft);
    border-left: 3px solid transparent;
  }
  .var:last-child {
    border-bottom: none;
  }
  .var.changed {
    border-left-color: var(--oxide);
  }
  .var.selected,
  .obj.selected {
    outline: 2px solid var(--ink);
    outline-offset: -2px;
  }
  .var .name {
    font-weight: 600;
  }
  /* movida ou liberada: os bytes continuam na stack, mas o valor não é mais dela */
  .var.gone .name,
  .var.gone .value {
    color: var(--ink-soft);
    text-decoration: line-through;
    text-decoration-color: var(--rule);
  }
  .note.owner {
    color: var(--ink);
    font-style: italic;
  }
  /* referência com o empréstimo encerrado: existe, mas o compilador não deixa usar */
  .var.expired .name,
  .var.expired .value {
    color: var(--ink-soft);
  }
  /* emprestada: & deixa ler (borda simples); &mut bloqueia a dona (borda tracejada) */
  .var.lent {
    box-shadow: inset 3px 0 0 var(--oxide);
  }
  .var.lent-mut {
    box-shadow: inset 3px 0 0 var(--danger);
    background-image: repeating-linear-gradient(135deg, transparent 0 7px, var(--rule-soft) 7px 8px);
  }
  .note.loan {
    color: var(--ink);
  }
  .note.loan.reserved {
    color: var(--ink-soft);
  }
  .value {
    word-break: break-word;
    font-size: 0.85rem;
  }
  .note {
    grid-column: 2;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .anchors {
    display: inline-flex;
    gap: 4px;
    align-self: center;
  }
  .anchor {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--oxide);
  }
  .obj {
    gap: 0.15rem;
    padding: 0.45rem 0.6rem 0.5rem;
    margin-bottom: 0.75rem;
    border: 1px solid var(--rule);
    background: var(--surface);
  }
  .obj.static {
    border-style: dashed;
  }
  .obj-head {
    display: flex;
    justify-content: space-between;
    gap: 1rem;
    font-weight: 700;
  }
  .obj-id {
    color: var(--ink-soft);
    font-weight: 400;
    font-size: var(--fs-0);
  }
  .obj-meta {
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .obj-rows {
    display: grid;
    margin-top: 0.3rem;
    border-top: 1px solid var(--rule-soft);
  }
  .obj-row {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: baseline;
    column-gap: 0.6rem;
    padding: 0.2rem 0;
    border-bottom: 1px solid var(--rule-soft);
  }
  .obj-row:last-child {
    border-bottom: none;
  }
  .obj-row .label {
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  @media (max-width: 900px) {
    .memory {
      height: auto;
      overflow: visible;
    }
    .columns {
      grid-template-columns: 1fr;
      gap: 1.5rem;
    }
  }
</style>
