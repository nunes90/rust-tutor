<script lang="ts">
  // Modo "Só executar": a saída do programa, sem trace (o modo compilador do app original).
  import type { RunResponse } from './types';

  interface Props {
    result: RunResponse;
    onvisualize: () => void;
  }
  let { result, onvisualize }: Props = $props();

  const run = $derived(result.run);
  const status = $derived.by(() => {
    if (!run) return '';
    if (run.timed_out) return 'Parou no limite de tempo.';
    if (run.signal !== null) return `Encerrado pelo sinal ${run.signal}.`;
    if (run.exit_code === 0) return `Terminou normalmente em ${run.duration_ms} ms.`;
    if (run.exit_code === 101) return `Entrou em pânico (código 101) em ${run.duration_ms} ms.`;
    return `Terminou com código ${run.exit_code} em ${run.duration_ms} ms.`;
  });
  const failed = $derived(!!run && (run.timed_out || run.signal !== null || run.exit_code !== 0));
</script>

<div class="run">
  {#if !result.compiled}
    <h2>O programa não compilou</h2>
    {#each result.compile_errors.filter((e) => e.level === 'error') as e, i (i)}
      <pre class="mono rendered">{e.rendered ?? e.message}</pre>
    {/each}
  {:else if run}
    <div class="status" class:failed>
      <p>{status}</p>
      <button class="btn" onclick={onvisualize}>Visualizar passo a passo</button>
    </div>
    <section aria-labelledby="h-out">
      <h2 id="h-out">Saída</h2>
      <pre class="mono out">{run.stdout || ' '}</pre>
    </section>
    {#if run.stderr}
      <section aria-labelledby="h-err">
        <h2 id="h-err">Saída de erro</h2>
        <pre class="mono out err">{run.stderr}</pre>
      </section>
    {/if}
    {#if run.truncated}
      <p class="note">A saída passou de 256 KB e foi cortada.</p>
    {/if}
  {/if}
</div>

<style>
  .run {
    padding: 1rem;
    overflow: auto;
    display: grid;
    gap: 1rem;
    align-content: start;
  }
  h2 {
    font-size: var(--fs-1);
    margin: 0 0 0.4rem;
  }
  .status {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.6rem 0.8rem;
    border-left: 3px solid var(--oxide);
    background: var(--surface);
  }
  .status.failed {
    border-left-color: var(--danger);
    background: var(--danger-soft);
  }
  .status p {
    margin: 0;
  }
  .out {
    margin: 0;
    padding: 0.75rem;
    background: var(--surface);
    border: 1px solid var(--rule-soft);
    white-space: pre-wrap;
    max-height: 50vh;
    overflow: auto;
    font-size: 0.85rem;
  }
  .out.err {
    color: var(--danger);
  }
  .rendered {
    margin: 0;
    padding: 0.75rem;
    background: var(--surface);
    border-left: 3px solid var(--danger);
    white-space: pre-wrap;
    font-size: 0.8rem;
  }
  .note {
    margin: 0;
    color: var(--ink-soft);
  }
</style>
