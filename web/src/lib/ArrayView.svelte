<script lang="ts">
  // Aba Array: o array como barras (ou caixas, se não for de números), os índices
  // (i, j, meio...) como marcadores embaixo, e contadores de comparações, trocas e
  // escritas até o passo atual.
  import { arrayStats, changedPositions, findArrays, findPointers, functionLines, indexNames, type ArrayCandidate } from './arrays';
  import type { Step } from './types';

  interface Props {
    steps: Step[];
    index: number;
    lineText: (file: string | null | undefined, line: number) => string;
  }
  let { steps, index, lineText }: Props = $props();

  let chosen = $state<string | null>(null);

  const step = $derived(steps[index]);
  const arrays = $derived(findArrays(step));

  /** Índices de um array: os inteiros que aparecem dentro de `nome[...]` na função que o enxerga. */
  function pointersOf(a: ArrayCandidate) {
    const frame = step?.frames[step.frames.length - 1 - a.frameFromBottom];
    const uses = frame ? indexNames(functionLines((l) => lineText(frame.file, l), frame.line), a.names) : null;
    return findPointers(step, a, uses);
  }

  // Padrão: o array do frame mais recente; entre eles, o que tem mais índices
  // apontando para ele e, depois, o de números.
  const current = $derived.by((): ArrayCandidate | undefined => {
    const picked = arrays.find((a) => a.key === chosen);
    if (picked) return picked;
    const score = new Map(arrays.map((a) => [a.key, pointersOf(a).length]));
    return [...arrays].sort(
      (a, b) =>
        b.frameFromBottom - a.frameFromBottom ||
        (score.get(b.key) ?? 0) - (score.get(a.key) ?? 0) ||
        Number(b.numeric) - Number(a.numeric),
    )[0];
  });
  const previous = $derived(current && index > 0 ? findArrays(steps[index - 1]).find((a) => a.key === current.key) : undefined);
  const changed = $derived(new Set(current ? changedPositions(previous?.values, current.values) : []));
  const pointers = $derived(current ? pointersOf(current) : []);
  const stats = $derived(current ? arrayStats(steps, index, current.key, lineText) : null);

  // ---- geometria
  const SLOT = 46;
  const BAR = 34;
  const HEIGHT = 150;
  const TOP = 22; // espaço para o valor em cima da barra
  const numbers = $derived(current?.numeric ? current.values.map(Number) : []);
  const low = $derived(Math.min(0, ...numbers));
  const high = $derived(Math.max(0, ...numbers, 1));
  const zeroY = $derived(TOP + (high / (high - low)) * HEIGHT);
  const slots = $derived((current?.values.length ?? 0) + (pointers.some((p) => p.value === current?.values.length) ? 1 : 0));
  const width = $derived(Math.max(slots, 1) * SLOT);

  function barY(v: number) {
    return v >= 0 ? zeroY - (v / (high - low)) * HEIGHT : zeroY;
  }
  function barH(v: number) {
    return Math.max((Math.abs(v) / (high - low)) * HEIGHT, 1.5);
  }

  /** Índices agrupados por posição, para empilhar nomes no mesmo lugar ("i, j"). */
  const pointerGroups = $derived.by(() => {
    const groups = new Map<number, string[]>();
    for (const p of pointers) groups.set(p.value, [...(groups.get(p.value) ?? []), p.name]);
    return [...groups.entries()];
  });
  const pointed = $derived(new Set(pointers.map((p) => p.value)));
  const label = (a: ArrayCandidate) => a.names.join(' / ');
</script>

<div class="array-view" data-export>
  {#if !current}
    <p class="empty">
      Nenhum array neste passo. Aparecem aqui um <span class="mono">Vec</span>, uma fatia ou um array
      <span class="mono">[T; N]</span>, com os índices <span class="mono">usize</span> do mesmo frame como marcadores.
    </p>
  {:else}
    <div class="head">
      {#if arrays.length > 1}
        <label class="pick">
          <span class="visually-hidden">Array</span>
          <select value={current.key} onchange={(e) => (chosen = (e.currentTarget as HTMLSelectElement).value)}>
            {#each arrays as a (a.key)}<option value={a.key}>{label(a)}</option>{/each}
          </select>
        </label>
      {:else}
        <h2 class="mono">{label(current)}</h2>
      {/if}
      <span class="len">{current.values.length} {current.values.length === 1 ? 'elemento' : 'elementos'}</span>
      {#if stats}
        <dl class="stats" aria-label="Contadores até este passo">
          <div><dt>comparações</dt><dd>{stats.comparisons}</dd></div>
          <div><dt>trocas</dt><dd>{stats.swaps}</dd></div>
          <div><dt>escritas</dt><dd>{stats.writes}</dd></div>
        </dl>
      {/if}
    </div>

    <div class="canvas" data-export-scroll style:--slots={Math.max(slots, 1)}>
      <svg
        viewBox="0 0 {width} {TOP + HEIGHT + 78}"
        style:max-width="{Math.max(slots, 1) * 72}px"
        role="img"
        aria-label="Valores de {label(current)}"
      >
        {#if current.numeric}
          <line class="axis" x1="0" x2={width} y1={zeroY} y2={zeroY} />
        {/if}
        {#each current.values as value, i (i)}
          {@const x = i * SLOT + (SLOT - BAR) / 2}
          <g class="item" class:changed={changed.has(i)} class:pointed={pointed.has(i)}>
            {#if current.numeric}
              {@const v = Number(value)}
              <rect class="bar" x={x} y={barY(v)} width={BAR} height={barH(v)} />
              <text class="value" x={x + BAR / 2} y={(v >= 0 ? barY(v) : barY(v) + barH(v) + 14) - 5}>{value}</text>
            {:else}
              <rect class="box" x={x} y={TOP + HEIGHT - 40} width={BAR} height={40} />
              <text class="value inside" x={x + BAR / 2} y={TOP + HEIGHT - 15}>{value.length > 5 ? value.slice(0, 4) + '…' : value}</text>
            {/if}
            <text class="index" x={x + BAR / 2} y={TOP + HEIGHT + 18}>{i}</text>
          </g>
        {/each}
        {#each pointerGroups as [at, names] (at)}
          {@const cx = at * SLOT + SLOT / 2}
          <g class="pointer">
            <path d="M{cx},{TOP + HEIGHT + 26} l-6,9 h12 z" />
            {#each names as name, k (name)}
              <text x={cx} y={TOP + HEIGHT + 50 + k * 15}>{name}</text>
            {/each}
            {#if at === current.values.length}
              <text class="end" x={cx} y={TOP + HEIGHT + 18}>fim</text>
            {/if}
          </g>
        {/each}
      </svg>
    </div>

    <p class="legend">
      <span class="swatch changed" aria-hidden="true"></span> mudou neste passo
      <span class="swatch pointed" aria-hidden="true"></span> apontado por um índice
      {#if pointers.length === 0}<span class="hint">Nenhum índice <span class="mono">usize</span> neste frame aponta para o array.</span>{/if}
    </p>
  {/if}
</div>

<style>
  .array-view {
    padding: 1rem;
  }
  .empty {
    margin: 0;
    color: var(--ink-soft);
    max-width: 60ch;
  }
  .head {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 0.5rem 1rem;
    margin-bottom: 0.75rem;
  }
  h2 {
    margin: 0;
    font-size: var(--fs-1);
  }
  .pick select {
    height: 1.9rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--ink);
    font-family: var(--font-code);
  }
  .len {
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .stats {
    display: flex;
    gap: 1.25rem;
    margin: 0 0 0 auto;
  }
  .stats div {
    display: flex;
    align-items: baseline;
    gap: 0.35rem;
  }
  .stats dt {
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .stats dd {
    margin: 0;
    font-family: var(--font-code);
    font-weight: 700;
    font-size: var(--fs-1);
  }
  .canvas {
    overflow-x: auto;
    padding-bottom: 0.25rem;
  }
  /* cresce até a largura do painel, no máximo 72px por elemento; com muitos
     elementos, fica no tamanho mínimo e rola na horizontal */
  svg {
    display: block;
    width: 100%;
    overflow: visible;
  }
  .canvas svg {
    min-width: calc(var(--slots) * 40px);
  }
  .axis {
    stroke: var(--rule);
  }
  .bar,
  .box {
    fill: var(--rule);
    transition: y 180ms ease, height 180ms ease, fill 180ms ease;
  }
  .box {
    fill: var(--surface);
    stroke: var(--rule);
  }
  .item.pointed .bar {
    fill: var(--ink-soft);
  }
  .item.pointed .box {
    stroke: var(--ink);
    stroke-width: 2;
  }
  .item.changed .bar {
    fill: var(--oxide);
  }
  .item.changed .box {
    fill: var(--oxide-soft);
  }
  text {
    font-family: var(--font-code);
    text-anchor: middle;
    fill: var(--ink);
  }
  /* o SVG escala até ~1,5x: estes tamanhos chegam a uns 15px na tela */
  .value {
    font-size: 10px;
  }
  .index {
    font-size: 9px;
    fill: var(--ink-soft);
  }
  .pointer path {
    fill: var(--ink);
  }
  .pointer text {
    font-size: 10px;
    font-weight: 700;
  }
  .pointer .end {
    font-weight: 400;
    fill: var(--ink-soft);
    font-size: 9px;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem;
    margin: 0.5rem 0 0;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .swatch {
    width: 12px;
    height: 12px;
    display: inline-block;
    margin-left: 0.6rem;
  }
  .swatch:first-child {
    margin-left: 0;
  }
  .swatch.changed {
    background: var(--oxide);
  }
  .swatch.pointed {
    background: var(--ink-soft);
  }
  .hint {
    margin-left: 0.8rem;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar,
    .box {
      transition: none;
    }
  }
</style>
