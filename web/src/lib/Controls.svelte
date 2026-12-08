<script lang="ts">
  // Botões de navegação, velocidade e linha do tempo.
  interface Props {
    index: number;
    total: number;
    playing: boolean;
    speed: number;
    /** Índices de passos com breakpoint, para marcar na linha do tempo. */
    marks: number[];
    /** Índice do passo de panic ou sinal, se houver. */
    failure: number | null;
    onseek: (i: number) => void;
    onfirst: () => void;
    onback: () => void;
    oninto: () => void;
    onover: () => void;
    onout: () => void;
    oncontinue: () => void;
    onplay: () => void;
    onspeed: (s: number) => void;
  }
  let { index, total, playing, speed, marks, failure, onseek, onfirst, onback, oninto, onover, onout, oncontinue, onplay, onspeed }: Props = $props();

  const speeds = [0.5, 1, 2, 4];
  const atStart = $derived(index <= 0);
  const atEnd = $derived(index >= total - 1);
  const pct = (i: number) => (total > 1 ? (i / (total - 1)) * 100 : 0);
</script>

<div class="controls" role="toolbar" aria-label="Navegação pelos passos">
  <div class="buttons">
    <button class="btn icon-btn" onclick={onfirst} disabled={atStart} title="Primeiro passo (Home)" aria-label="Primeiro passo">
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M3 3v10M13 3 6 8l7 5z" fill="currentColor" stroke="currentColor" stroke-width="1.5" /></svg>
    </button>
    <button class="btn icon-btn" onclick={onback} disabled={atStart} title="Voltar um passo (←)" aria-label="Voltar um passo">
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M11 3 4 8l7 5z" fill="currentColor" /></svg>
    </button>
    <button class="btn icon-btn" onclick={onplay} disabled={atEnd && !playing} title="Reproduzir ou pausar (espaço)" aria-label={playing ? 'Pausar' : 'Reproduzir'}>
      {#if playing}
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M4 3h3v10H4zM9 3h3v10H9z" fill="currentColor" /></svg>
      {:else}
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M5 3l8 5-8 5z" fill="currentColor" /></svg>
      {/if}
    </button>
    <span class="sep" aria-hidden="true"></span>
    <button class="btn" onclick={oninto} disabled={atEnd} title="Entra nas funções (F11 ou →)">Próximo</button>
    <button class="btn" onclick={onover} disabled={atEnd} title="Pula o corpo das chamadas (F10)">Pular chamada</button>
    <button class="btn" onclick={onout} disabled={atEnd} title="Termina a função atual (Shift+F11)">Sair da função</button>
    <button class="btn" onclick={oncontinue} disabled={atEnd} title="Vai até o próximo breakpoint (F8)">Até o breakpoint</button>
    <span class="sep" aria-hidden="true"></span>
    <label class="speed">
      <span>Velocidade</span>
      <select value={speed} onchange={(e) => onspeed(Number((e.currentTarget as HTMLSelectElement).value))}>
        {#each speeds as s (s)}
          <option value={s}>{s}×</option>
        {/each}
      </select>
    </label>
    <span class="counter mono" aria-live="polite">Passo {index + 1} de {total}</span>
  </div>

  <div class="timeline">
    <input
      type="range"
      min="0"
      max={Math.max(total - 1, 0)}
      value={index}
      oninput={(e) => onseek(Number((e.currentTarget as HTMLInputElement).value))}
      aria-label="Linha do tempo"
    />
    <div class="ticks" aria-hidden="true">
      {#each marks as m (m)}
        <span class="tick bp" style:left="{pct(m)}%"></span>
      {/each}
      {#if failure !== null}
        <span class="tick fail" style:left="{pct(failure)}%"></span>
      {/if}
    </div>
  </div>
</div>

<style>
  .controls {
    display: grid;
    gap: 0.5rem;
  }
  .buttons {
    display: flex;
    align-items: center;
    gap: 0.35rem;
    flex-wrap: wrap;
  }
  .sep {
    width: 1px;
    height: 1.4rem;
    background: var(--rule-soft);
    margin: 0 0.3rem;
  }
  .speed {
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .speed select {
    height: 2rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    padding: 0 0.3rem;
  }
  .counter {
    margin-left: auto;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .timeline {
    position: relative;
  }
  .timeline input {
    width: 100%;
    accent-color: var(--oxide);
    margin: 0;
  }
  .ticks {
    position: absolute;
    left: 8px;
    right: 8px;
    top: -3px;
    height: 6px;
    pointer-events: none;
  }
  .tick {
    position: absolute;
    width: 2px;
    height: 6px;
    transform: translateX(-1px);
  }
  .tick.bp {
    background: var(--danger);
    opacity: 0.6;
  }
  .tick.fail {
    background: var(--danger);
    width: 4px;
  }
</style>
