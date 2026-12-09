<script lang="ts">
  // Botões de operação: o programa declara as operações em comentários
  // (ver operations.ts); aplicar uma acrescenta a chamada e roda de novo.
  import { validValue, type OperationSpec } from './operations';

  interface Props {
    spec: OperationSpec;
    busy: boolean;
    canUndo: boolean;
    onapply: (opIndex: number, value: string) => void;
    onundo: () => void;
  }
  let { spec, busy, canUndo, onapply, onundo }: Props = $props();

  let chosen = $state(0);
  let value = $state('');
  const op = $derived(spec.operations[Math.min(chosen, spec.operations.length - 1)]);
  const ok = $derived(!op.needsValue || validValue(value));
  const preview = $derived(op.template.replaceAll('{valor}', value.trim() || '…'));

  function apply(e: SubmitEvent) {
    e.preventDefault();
    if (!ok || busy) return;
    onapply(Math.min(chosen, spec.operations.length - 1), value);
  }
</script>

<form class="ops" aria-label="Operações do programa" onsubmit={apply}>
  <span class="title">Operação</span>
  <select bind:value={chosen} aria-label="Operação">
    {#each spec.operations as o, i (i)}<option value={i}>{o.label}</option>{/each}
  </select>
  {#if op.needsValue}
    <input bind:value aria-label="Valor" placeholder="valor" size="7" aria-invalid={value !== '' && !ok} />
  {/if}
  <button class="btn primary" type="submit" disabled={busy || !ok}>Aplicar e rodar</button>
  {#if canUndo}<button class="btn" type="button" disabled={busy} onclick={onundo}>Desfazer</button>{/if}
  <span class="preview">acrescenta <code>{preview}</code> na linha {spec.markerLine}</span>
</form>

<style>
  .ops {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.4rem 0.6rem;
    padding: 0.5rem 1rem;
    border-bottom: 1px solid var(--rule-soft);
    background: var(--surface);
  }
  .title {
    font-weight: 700;
    font-size: var(--fs-1);
  }
  select,
  input {
    height: 2rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--paper);
    color: var(--ink);
    padding: 0 0.4rem;
    font-family: var(--font-code);
  }
  select {
    font-family: var(--font-ui);
  }
  input[aria-invalid='true'] {
    border-color: var(--danger);
  }
  .preview {
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  code {
    font-family: var(--font-code);
    color: var(--ink);
  }
</style>
