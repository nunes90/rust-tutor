<script lang="ts">
  // Gráfico Big-O: as classes de complexidade lado a lado, em escala linear ou
  // logarítmica, com uma tabela de operações e tempo para um n escolhido.
  import { CLASSES, formatOps, formatTime, log10GammaPlusOne, powerOfTen } from './bigo';

  let visible = $state(new Set(CLASSES.map((c) => c.id)));
  let scale = $state<'linear' | 'log'>('linear');
  let maxN = $state(24);
  let tableN = $state(1000);
  let hoverN = $state<number | null>(null);

  const W = 760;
  const H = 360;
  const M = { left: 64, right: 16, top: 14, bottom: 38 };
  const plotW = W - M.left - M.right;
  const plotH = H - M.top - M.bottom;

  const shown = $derived(CLASSES.filter((c) => visible.has(c.id)));
  /** Topo do eixo y. Linear: o suficiente para O(n log n) chegar perto do topo no fim. */
  const yTopLog = $derived(Math.max(1, ...shown.map((c) => c.log10(maxN))));
  const yTopLinear = $derived(Math.max(4, maxN * Math.log2(maxN) * 1.15));

  const x = (n: number) => M.left + ((n - 1) / (maxN - 1)) * plotW;
  function y(lg: number): number {
    if (scale === 'log') return M.top + plotH - (Math.max(lg, -0.5) / yTopLog) * plotH;
    const v = lg === -Infinity ? 0 : 10 ** lg;
    return M.top + plotH - (Math.min(v, yTopLinear * 4) / yTopLinear) * plotH;
  }

  /** Pontos de cada curva: passo fino para as curvas suaves (log n) ficarem suaves. */
  const samples = $derived.by(() => {
    const out: number[] = [];
    const step = Math.max((maxN - 1) / 240, 0.05);
    for (let n = 1; n <= maxN + 1e-9; n += step) out.push(n);
    return out;
  });
  function path(log10: (n: number) => number): string {
    return samples
      .map((n, i) => {
        const lg = log10(n);
        return `${i === 0 ? 'M' : 'L'}${x(n).toFixed(1)},${y(lg).toFixed(1)}`;
      })
      .join('');
  }
  const factorialLike = (id: string) => id === 'fact';
  function curve(c: (typeof CLASSES)[number]) {
    // n! só existe nos inteiros: entre eles, a curva segue a função gama (sem degraus)
    return factorialLike(c.id) ? path(log10GammaPlusOne) : path(c.log10);
  }

  /** Marcas do eixo y. */
  const yTicks = $derived.by(() => {
    if (scale === 'log') {
      const top = Math.ceil(yTopLog);
      const every = top > 12 ? Math.ceil(top / 6) : top > 6 ? 2 : 1;
      const ticks: { v: number; label: string }[] = [];
      for (let e = 0; e <= top; e += every) ticks.push({ v: e, label: e <= 6 ? (10 ** e).toLocaleString('pt-BR') : powerOfTen(e) });
      return ticks.filter((t) => t.v <= yTopLog);
    }
    const raw = yTopLinear / 5;
    const mag = 10 ** Math.floor(Math.log10(raw));
    const step = [1, 2, 5, 10].map((k) => k * mag).find((s) => s >= raw)!;
    const ticks: { v: number; label: string }[] = [];
    for (let v = 0; v <= yTopLinear; v += step) ticks.push({ v: v === 0 ? -Infinity : Math.log10(v), label: v.toLocaleString('pt-BR') });
    return ticks;
  });
  const xTicks = $derived.by(() => {
    const step = maxN <= 12 ? 1 : maxN <= 30 ? 5 : maxN <= 60 ? 10 : 20;
    const ticks = [1];
    for (let n = step; n <= maxN; n += step) if (n > 1) ticks.push(n);
    return ticks;
  });

  function onmove(e: PointerEvent) {
    const svg = e.currentTarget as SVGSVGElement;
    const box = svg.getBoundingClientRect();
    const px = ((e.clientX - box.left) / box.width) * W;
    const n = Math.round(1 + ((px - M.left) / plotW) * (maxN - 1));
    hoverN = n >= 1 && n <= maxN ? n : null;
  }

  function toggle(id: string) {
    const next = new Set(visible);
    if (next.has(id)) next.delete(id);
    else next.add(id);
    visible = next;
  }

  /** Linhas do tooltip, da maior para a menor. */
  const hoverRows = $derived(
    hoverN === null ? [] : [...shown].map((c) => ({ c, lg: c.log10(hoverN!) })).sort((a, b) => b.lg - a.lg),
  );
  const tooltipLeft = $derived(hoverN === null ? 0 : (x(hoverN) / W) * 100);
</script>

<section class="tool" aria-labelledby="bigo-title">
  <header class="tool-head">
    <h1 id="bigo-title">Big-O</h1>
    <p>Quantas operações cada classe de complexidade faz conforme a entrada cresce. Passe o mouse no gráfico para ler os valores num n.</p>
  </header>

  <div class="filters">
    <div class="chips" role="group" aria-label="Classes no gráfico">
      {#each CLASSES as c, i (c.id)}
        <button
          type="button"
          class="chip"
          class:off={!visible.has(c.id)}
          aria-pressed={visible.has(c.id)}
          style:--series="var(--series-{i + 1})"
          onclick={() => toggle(c.id)}
        >
          <span class="swatch" aria-hidden="true"></span>{c.label}
        </button>
      {/each}
    </div>
    <div class="scale" role="radiogroup" aria-label="Escala do eixo vertical">
      <button role="radio" aria-checked={scale === 'linear'} class:on={scale === 'linear'} onclick={() => (scale = 'linear')}>Linear</button>
      <button role="radio" aria-checked={scale === 'log'} class:on={scale === 'log'} onclick={() => (scale = 'log')}>Logarítmica</button>
    </div>
    <label class="range">
      n até <span class="mono">{maxN}</span>
      <input type="range" min="5" max="100" bind:value={maxN} />
    </label>
  </div>

  <figure class="chart">
    <figcaption>Operações (eixo vertical{scale === 'log' ? ', em escala logarítmica' : ''}) para cada tamanho de entrada n</figcaption>
    <div class="plot">
      <svg
        viewBox="0 0 {W} {H}"
        role="img"
        aria-label="Curvas de complexidade de n = 1 a {maxN}"
        onpointermove={onmove}
        onpointerleave={() => (hoverN = null)}
      >
        <defs>
          <clipPath id="bigo-plot"><rect x={M.left} y={M.top - 2} width={plotW} height={plotH + 4} /></clipPath>
        </defs>
        {#each yTicks as t (t.label)}
          <line class="grid" x1={M.left} x2={W - M.right} y1={y(t.v)} y2={y(t.v)} />
          <text class="tick" x={M.left - 8} y={y(t.v) + 4} text-anchor="end">{t.label}</text>
        {/each}
        {#each xTicks as n (n)}
          <text class="tick" x={x(n)} y={H - M.bottom + 18} text-anchor="middle">{n}</text>
        {/each}
        <text class="axis-title" x={M.left + plotW / 2} y={H - 4} text-anchor="middle">n (tamanho da entrada)</text>
        <line class="axis" x1={M.left} x2={W - M.right} y1={M.top + plotH} y2={M.top + plotH} />

        <g clip-path="url(#bigo-plot)">
          {#each CLASSES as c, i (c.id)}
            {#if visible.has(c.id)}
              <path class="curve" d={curve(c)} style:stroke="var(--series-{i + 1})" />
            {/if}
          {/each}
        </g>

        {#if hoverN !== null}
          <line class="crosshair" x1={x(hoverN)} x2={x(hoverN)} y1={M.top} y2={M.top + plotH} />
          {#each CLASSES as c, i (c.id)}
            {#if visible.has(c.id)}
              {@const py = y(c.log10(hoverN))}
              {#if py >= M.top && py <= M.top + plotH}
                <circle class="dot" cx={x(hoverN)} cy={py} r="4.5" style:fill="var(--series-{i + 1})" />
              {/if}
            {/if}
          {/each}
        {/if}
      </svg>
      {#if hoverN !== null && hoverRows.length}
        <div class="tooltip" style:left="{tooltipLeft}%" class:flip={tooltipLeft > 60} role="status">
          <p class="tip-head mono">n = {hoverN}</p>
          {#each hoverRows as r (r.c.id)}
            <p class="tip-row">
              <span class="swatch" style:--series="var(--series-{CLASSES.indexOf(r.c) + 1})" aria-hidden="true"></span>
              <span class="mono">{r.c.label}</span>
              <span class="mono value">{formatOps(r.lg)}</span>
            </p>
          {/each}
        </div>
      {/if}
    </div>
  </figure>

  <section class="table-part">
    <h2>
      Para n =
      <input class="mono" type="number" min="1" max="1000000000" bind:value={tableN} aria-label="n da tabela" />
    </h2>
    <p class="note">Tempo estimado a 10⁹ operações simples por segundo, uma ordem de grandeza comum para código Rust compilado em release.</p>
    <table>
      <thead>
        <tr><th scope="col">Classe</th><th scope="col">Operações</th><th scope="col">Tempo</th><th scope="col">Onde aparece em Rust</th></tr>
      </thead>
      <tbody>
        {#each CLASSES as c, i (c.id)}
          {@const lg = c.log10(Math.max(1, Math.floor(tableN || 1)))}
          <tr>
            <td class="mono"><span class="swatch" style:--series="var(--series-{i + 1})" aria-hidden="true"></span>{c.label}</td>
            <td class="mono">{formatOps(lg)}</td>
            <td>{formatTime(lg)}</td>
            <td class="examples">{c.examples}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </section>
</section>

<style>
  /* As cores das classes (--series-N) vêm de app.css, as mesmas do analisador. */
  .tool {
    max-width: 72rem;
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
  }
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.75rem 1.5rem;
  }
  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    height: 1.9rem;
    padding: 0 0.6rem;
    border: 1px solid var(--rule);
    border-radius: 999px;
    background: var(--surface);
    color: var(--ink);
    font-family: var(--font-code);
    font-size: 0.82rem;
  }
  .chip.off {
    color: var(--ink-soft);
    background: none;
  }
  .chip.off .swatch {
    background: none;
    border: 1.5px solid var(--series);
  }
  .swatch {
    display: inline-block;
    width: 14px;
    height: 3px;
    border-radius: 2px;
    background: var(--series);
    flex: none;
  }
  td .swatch {
    margin-right: 0.5rem;
    vertical-align: middle;
  }
  .scale {
    display: inline-flex;
  }
  .scale button {
    height: 1.9rem;
    padding: 0 0.75rem;
    border: 1px solid var(--rule);
    background: var(--surface);
    color: var(--ink);
  }
  .scale button + button {
    border-left: none;
  }
  .scale button.on {
    background: var(--ink);
    color: var(--paper);
    border-color: var(--ink);
  }
  .range {
    display: inline-flex;
    align-items: center;
    gap: 0.5rem;
    color: var(--ink-soft);
  }
  .chart {
    margin: 0;
    padding: 0.75rem 0.75rem 0.25rem;
    border: 1px solid var(--rule-soft);
    background: var(--surface);
  }
  figcaption {
    font-weight: 700;
    margin-bottom: 0.25rem;
  }
  .plot {
    position: relative;
  }
  svg {
    display: block;
    width: 100%;
    touch-action: none;
  }
  .grid {
    stroke: var(--rule-soft);
  }
  .axis {
    stroke: var(--rule);
  }
  .tick {
    font-family: var(--font-code);
    font-size: 11px;
    fill: var(--ink-soft);
  }
  .axis-title {
    font-size: 12px;
    fill: var(--ink-soft);
  }
  .curve {
    fill: none;
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .crosshair {
    stroke: var(--ink-soft);
    stroke-width: 1;
  }
  .dot {
    stroke: var(--surface);
    stroke-width: 2;
  }
  .tooltip {
    position: absolute;
    top: 0.5rem;
    transform: translateX(12px);
    min-width: 13rem;
    padding: 0.5rem 0.65rem;
    border: 1px solid var(--rule);
    background: var(--paper);
    box-shadow: 0 2px 8px color-mix(in srgb, var(--ink) 12%, transparent);
    pointer-events: none;
    font-size: 0.82rem;
  }
  .tooltip.flip {
    transform: translateX(calc(-100% - 12px));
  }
  .tip-head {
    margin: 0 0 0.3rem;
    font-weight: 700;
  }
  .tip-row {
    display: flex;
    align-items: center;
    gap: 0.45rem;
    margin: 0.1rem 0;
  }
  .tip-row .value {
    margin-left: auto;
  }
  .table-part h2 {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin: 0;
    font-size: var(--fs-1);
  }
  .table-part input {
    width: 9rem;
    height: 1.9rem;
    padding: 0 0.5rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--ink);
  }
  .note {
    margin: 0.35rem 0 0.6rem;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  table {
    border-collapse: collapse;
    width: 100%;
  }
  th,
  td {
    text-align: left;
    padding: 0.45rem 0.7rem;
    border-bottom: 1px solid var(--rule-soft);
  }
  th {
    font-size: var(--fs-0);
    color: var(--ink-soft);
    font-weight: 400;
  }
  .examples {
    color: var(--ink-soft);
  }
</style>
