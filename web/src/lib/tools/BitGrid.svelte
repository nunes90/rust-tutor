<script lang="ts">
  // Os bits de um valor, do mais significativo (esquerda) para o menos, em grupos
  // de 4 e linhas de até 32. Clicar num bit o inverte (se `ontoggle` vier).
  interface Props {
    bits: string;
    signed?: boolean;
    /** Bits que mudaram em relação a outra linha (destaque). */
    changed?: Set<number>;
    label?: string;
    ontoggle?: (position: number) => void;
  }
  let { bits, signed = false, changed, label, ontoggle }: Props = $props();

  const rows = $derived.by(() => {
    const per = bits.length > 32 ? 32 : bits.length;
    const out: { start: number; chars: string[] }[] = [];
    for (let i = 0; i < bits.length; i += per) out.push({ start: i, chars: [...bits.slice(i, i + per)] });
    return out;
  });
</script>

<div class="grid" role="group" aria-label={label ?? 'bits'}>
  {#each rows as row (row.start)}
    <div class="row">
      {#each row.chars as bit, k (k)}
        {@const i = row.start + k}
        {@const weight = bits.length - 1 - i}
        <button
          type="button"
          class="bit"
          class:one={bit === '1'}
          class:sign={signed && i === 0}
          class:changed={changed?.has(i)}
          class:gap={k > 0 && k % 4 === 0}
          class:byte={k > 0 && k % 8 === 0}
          disabled={!ontoggle}
          title="bit {weight}{signed && i === 0 ? ' (sinal)' : ''}"
          aria-label="bit {weight}: {bit}"
          onclick={() => ontoggle?.(i)}>{bit}</button
        >
      {/each}
      <span class="weight mono" aria-hidden="true">{bits.length - 1 - row.start}…{bits.length - row.start - row.chars.length}</span>
    </div>
  {/each}
</div>

<style>
  .grid {
    display: grid;
    gap: 4px;
  }
  .row {
    display: flex;
    align-items: center;
  }
  .bit {
    width: 1.35rem;
    height: 1.7rem;
    padding: 0;
    border: 1px solid var(--rule);
    background: var(--surface);
    color: var(--ink-soft);
    font-family: var(--font-code);
    font-size: 0.85rem;
    margin-right: -1px;
  }
  .bit:not(:disabled) {
    cursor: pointer;
  }
  .bit:not(:disabled):hover {
    border-color: var(--ink);
    position: relative;
  }
  .bit.one {
    background: var(--ink);
    color: var(--paper);
    border-color: var(--ink);
  }
  .bit.sign {
    box-shadow: inset 0 -3px 0 var(--oxide);
  }
  .bit.changed {
    outline: 2px solid var(--oxide);
    outline-offset: -2px;
  }
  .bit.gap {
    margin-left: 5px;
  }
  .bit.byte {
    margin-left: 11px;
  }
  .bit:disabled {
    opacity: 1;
  }
  .weight {
    margin-left: 0.6rem;
    font-size: 0.7rem;
    color: var(--ink-soft);
  }
</style>
