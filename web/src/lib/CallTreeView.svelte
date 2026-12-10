<script lang="ts">
  // Aba Chamadas: a árvore de chamadas até o passo atual. Cada nó é uma chamada,
  // com os argumentos e, quando ela termina, o valor que devolveu. As chamadas na
  // stack formam o caminho em destaque até a que está executando.
  import { callLabel, callState, layoutCalls, type CallNode, type CallTree } from './calls';
  import type { Step } from './types';

  interface Props {
    tree: CallTree;
    steps: Step[];
    index: number;
    onseek: (i: number) => void;
  }
  let { tree, steps, index, onseek }: Props = $props();

  const CHAR_W = 7.8;
  const NODE_H = 44;
  const LEVEL_H = 78;
  const PAD = 16;

  let showFuture = $state(false);
  let box: HTMLDivElement | undefined = $state();
  /** Escala da árvore (1 = tamanho normal). */
  let zoom = $state(1);
  const ZOOM_MIN = 0.4;
  const ZOOM_MAX = 1.6;

  function setZoom(z: number) {
    zoom = Math.round(Math.min(ZOOM_MAX, Math.max(ZOOM_MIN, z)) * 100) / 100;
  }

  /** A árvore inteira na largura da área (sem passar do tamanho normal). */
  function fit() {
    if (!box) return;
    setZoom(Math.min(1, (box.clientWidth - 8) / width));
  }

  /** Rola até a chamada atual (ou um nó qualquer), no meio da área. */
  function center(id: number | null = current) {
    if (!box || id === null) return;
    const p = layout.placed.get(id);
    if (!p) return;
    box.scrollLeft = Math.max(0, (p.x + PAD + p.width / 2) * zoom - box.clientWidth / 2);
    box.scrollTop = Math.max(0, (p.y + PAD + NODE_H / 2) * zoom - box.clientHeight / 2);
  }

  function nodeWidth(n: CallNode): number {
    const label = callLabel(n).length;
    const ret = n.ret === undefined ? 0 : retText(n).length;
    // "executando" é o texto mais longo da segunda linha
    return Math.max(64, Math.ceil(Math.max(label, ret, 10) * CHAR_W) + 22);
  }

  /** O valor devolvido; nada para `()` (o nó diz só "terminou"). */
  function retText(n: CallNode): string {
    if (n.ret === undefined || n.ret === null) return '';
    const value = n.ret.length > 24 ? n.ret.slice(0, 23) + '…' : n.ret;
    return `→ ${value}`;
  }

  const layout = $derived(layoutCalls(tree, nodeWidth, 14, LEVEL_H));
  const stack = $derived(new Set(steps[index].frames.map((f) => f.call).filter((c): c is number => c !== undefined)));
  const current = $derived(steps[index].frames[0]?.call ?? null);
  const nodes = $derived([...tree.nodes.values()]);
  const states = $derived(new Map(nodes.map((n) => [n.id, callState(n, index, stack, current)])));
  const started = $derived(nodes.filter((n) => n.first <= index));
  const deepest = $derived(started.reduce((m, n) => Math.max(m, n.depth), 0));
  const width = $derived(layout.width + PAD * 2);
  const height = $derived(layout.height - LEVEL_H + NODE_H + PAD * 2);

  function visible(n: CallNode): boolean {
    return showFuture || states.get(n.id) !== 'future';
  }

  function title(n: CallNode): string {
    const args = n.args.map((a) => `${a.name} = ${a.value}`).join(', ');
    const ret = n.ret === undefined ? '' : `\ndevolveu ${n.ret === null ? '()' : n.ret}`;
    return `${n.name}(${args})${ret}\npassos ${n.first + 1} a ${n.last + 1}: clique para ir ao início`;
  }

  // mantém a chamada atual à vista, sem rolar a página
  $effect(() => {
    if (!box || current === null) return;
    const p = layout.placed.get(current);
    if (!p) return;
    const left = (p.x + PAD) * zoom;
    const top = (p.y + PAD) * zoom;
    const outX = left < box.scrollLeft || left + p.width * zoom > box.scrollLeft + box.clientWidth;
    const outY = top < box.scrollTop || top + NODE_H * zoom > box.scrollTop + box.clientHeight;
    if (outX || outY) center(current);
  });

  // Ctrl + roda do mouse: zoom (a roda sozinha continua rolando)
  function onWheel(e: WheelEvent) {
    if (!e.ctrlKey) return;
    e.preventDefault();
    setZoom(zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1));
  }
</script>

<section class="calls">
  <header>
    <p>
      {started.length}
      {started.length === 1 ? 'chamada' : 'chamadas'} até aqui{#if deepest > 0}, a mais funda no nível {deepest}{/if}.
      Em destaque, a stack atual; clique num nó para ir ao começo da chamada. Argumentos iguais em todas as chamadas
      ficam fora do rótulo (passe o mouse no nó para ver todos).
    </p>
    <label class="toggle"><input type="checkbox" bind:checked={showFuture} /> Mostrar as chamadas que ainda vão acontecer</label>
    <div class="zoom" role="group" aria-label="Zoom da árvore">
      <button class="btn small" onclick={() => setZoom(zoom / 1.25)} disabled={zoom <= ZOOM_MIN} aria-label="Diminuir">−</button>
      <span class="level" aria-live="polite">{Math.round(zoom * 100)}%</span>
      <button class="btn small" onclick={() => setZoom(zoom * 1.25)} disabled={zoom >= ZOOM_MAX} aria-label="Aumentar">+</button>
      <button class="btn small" onclick={fit} title="A árvore inteira na largura da área">Ajustar</button>
      <button class="btn small" onclick={() => center()} disabled={current === null} title="Rolar até a chamada que está executando">Ir para a atual</button>
    </div>
  </header>

  <div class="scroll" bind:this={box} onwheel={onWheel}>
    <div class="sizer" style:width="{width * zoom}px" style:height="{height * zoom}px">
    <div class="canvas" data-export style:width="{width}px" style:height="{height}px" style:transform="scale({zoom})">
      <svg {width} {height} aria-hidden="true">
        {#each nodes as n (n.id)}
          {#if n.parent !== null && visible(n)}
            {@const a = layout.placed.get(n.parent)!}
            {@const b = layout.placed.get(n.id)!}
            {@const x1 = a.x + a.width / 2 + PAD}
            {@const y1 = a.y + NODE_H + PAD}
            {@const x2 = b.x + b.width / 2 + PAD}
            {@const y2 = b.y + PAD}
            <path
              class="edge {states.get(n.id)}"
              d="M {x1} {y1} C {x1} {(y1 + y2) / 2}, {x2} {(y1 + y2) / 2}, {x2} {y2}"
            />
          {/if}
        {/each}
      </svg>
      {#each nodes as n (n.id)}
        {#if visible(n)}
          {@const p = layout.placed.get(n.id)!}
          {@const st = states.get(n.id)}
          <button
            class="node {st}"
            style:left="{p.x + PAD}px"
            style:top="{p.y + PAD}px"
            style:width="{p.width}px"
            style:height="{NODE_H}px"
            title={title(n)}
            aria-current={st === 'current' ? 'step' : undefined}
            onclick={() => onseek(n.first)}
          >
            <span class="label">{callLabel(n)}</span>
            <span class="sub">
              {#if st === 'done' && retText(n)}{retText(n)}{:else if st === 'current'}executando{:else if st === 'active'}esperando{:else if st === 'done'}terminou{:else}&nbsp;{/if}
            </span>
          </button>
        {/if}
      {/each}
    </div>
    </div>
  </div>
</section>

<style>
  .calls {
    padding: 0.75rem 1rem 1rem;
    box-sizing: border-box;
    display: flex;
    flex-direction: column;
    gap: 0.6rem;
    height: 100%;
    min-height: 0;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 1.2rem;
    align-items: baseline;
    justify-content: space-between;
  }
  header p {
    margin: 0;
    color: var(--ink-soft);
    font-size: var(--fs-1);
  }
  .toggle {
    font-size: var(--fs-0);
    color: var(--ink-soft);
    display: flex;
    gap: 0.35rem;
    align-items: center;
  }
  .scroll {
    flex: 1;
    min-height: 12rem;
    overflow: auto;
    border: 1px solid var(--rule-soft);
    border-radius: var(--radius-control);
    background: var(--surface);
  }
  .sizer {
    margin: 0 auto;
  }
  .canvas {
    position: relative;
    transform-origin: 0 0;
  }
  .zoom {
    display: flex;
    align-items: center;
    gap: 0.3rem;
  }
  .zoom .level {
    min-width: 3rem;
    text-align: center;
    font-family: var(--font-code);
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .btn.small {
    height: 1.75rem;
    padding: 0 0.55rem;
    font-size: var(--fs-0);
  }
  svg {
    position: absolute;
    inset: 0;
  }
  .edge {
    fill: none;
    stroke: var(--rule);
    stroke-width: 1.5;
  }
  .edge.active,
  .edge.current {
    stroke: var(--oxide);
    stroke-width: 2;
  }
  .edge.future {
    stroke-dasharray: 3 4;
    opacity: 0.5;
  }
  .node {
    position: absolute;
    box-sizing: border-box;
    display: grid;
    align-content: center;
    justify-items: center;
    gap: 0.1rem;
    padding: 0 0.4rem;
    border: 1px solid var(--rule);
    border-radius: 6px;
    background: var(--surface);
    color: var(--ink);
    font-family: var(--font-code);
    cursor: pointer;
    white-space: nowrap;
  }
  .node:focus-visible {
    outline: 2px solid var(--oxide);
    outline-offset: 2px;
  }
  .label {
    font-size: 0.8125rem;
    font-weight: 700;
  }
  .sub {
    font-size: 0.75rem;
    color: var(--ink-soft);
  }
  .node.active {
    border-color: var(--oxide);
    border-width: 2px;
  }
  .node.current {
    border-color: var(--oxide);
    border-width: 2px;
    background: var(--oxide-soft);
  }
  .node.current .sub {
    color: var(--ink);
  }
  .node.done {
    border-color: var(--rule-soft);
  }
  .node.done .label {
    font-weight: 400;
    color: var(--ink-soft);
  }
  .node.done .sub {
    color: var(--ink);
    font-weight: 700;
  }
  .node.future {
    border-style: dashed;
    opacity: 0.45;
  }
  .node.future .sub {
    visibility: hidden;
  }
</style>
