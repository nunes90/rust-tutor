<script lang="ts">
  // Aba "Tipos": o layout de cada struct e enum do programa, com os valores do
  // passo atual por cima, e a comparação com #[repr(C)] quando pedida.
  import { fetchReprC } from './api';
  import TypeCard from './TypeCard.svelte';
  import { instancesInStep, sourceOrder } from './typeLayout';
  import type { Trace, TypeLayout } from './types';

  interface Props {
    trace: Trace;
    index: number;
    /** O código (para a ordem dos tipos); num projeto, o de todos os arquivos juntos. */
    code: string;
    /** De onde compilar a versão com #[repr(C)]. */
    reprSource: { code: string } | { path: string; bin: string } | null;
  }
  let { trace, index, code, reprSource }: Props = $props();

  const types = $derived(sourceOrder(trace.types ?? [], code));
  const step = $derived(trace.steps[index]);

  // A comparação com #[repr(C)] compila de novo: só quando pedida, uma vez por código.
  let repr = $state<{ key: string; types: TypeLayout[] | null; reason: string | null } | null>(null);
  let loading = $state(false);
  const key = $derived(JSON.stringify(reprSource));
  const current = $derived(repr && repr.key === key ? repr : null);

  async function compare() {
    if (!reprSource) return;
    const k = key;
    loading = true;
    try {
      const r = await fetchReprC(reprSource);
      repr = r.ok ? { key: k, types: r.types, reason: null } : { key: k, types: null, reason: r.reason };
    } catch (e) {
      repr = { key: k, types: null, reason: (e as Error).message };
    } finally {
      loading = false;
    }
  }

  function reprOf(t: TypeLayout): TypeLayout | null | undefined {
    if (!current) return undefined;
    if (!current.types) return null;
    return current.types.find((x) => x.name === t.name) ?? null;
  }
</script>

<div class="types-view">
  <div class="intro">
    <p>
      O layout de cada struct e enum do programa, lido das informações de depuração: o tamanho, o alinhamento, onde fica cada
      campo e, nos enums, como a variante é marcada. Embaixo de cada tipo, os valores dele que existem neste passo.
    </p>
    {#if reprSource}
      <button class="btn" onclick={compare} disabled={loading || !!current}>
        {loading ? 'Compilando com #[repr(C)]…' : current ? 'Comparando com #[repr(C)]' : 'Comparar com #[repr(C)]'}
      </button>
    {/if}
  </div>
  {#if current?.reason}<p class="failure">{current.reason}</p>{/if}
  {#each types as t (t.name)}
    <TypeCard type={t} instances={instancesInStep(step, trace.crate, t)} reprC={reprOf(t)} reprNote={current?.reason} />
  {/each}
  <p class="foot">
    Só aparecem os tipos que o programa usa: um tipo que nunca vira valor nem aparece numa assinatura não chega ao binário.
  </p>
</div>

<style>
  .types-view {
    display: grid;
  }
  .intro {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 1rem;
    padding: 0.9rem 1rem;
  }
  .intro p {
    margin: 0;
    max-width: 70ch;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .intro .btn {
    flex: none;
  }
  .failure {
    margin: 0 1rem 0.75rem;
    padding: 0.4rem 0.7rem;
    border-left: 3px solid var(--danger);
    background: var(--danger-soft);
    font-size: var(--fs-0);
  }
  .foot {
    margin: 0;
    padding: 0.75rem 1rem 1rem;
    border-top: 1px solid var(--rule-soft);
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
</style>
