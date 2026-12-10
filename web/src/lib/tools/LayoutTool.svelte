<script lang="ts">
  // Layout em memória das structs e dos enums do código do editor: roda o
  // programa uma vez (para ter valores de verdade) e compila de novo com
  // #[repr(C)] para comparar.
  import Editor from '../Editor.svelte';
  import TypeCard from '../TypeCard.svelte';
  import { fetchReprC, fetchTrace } from '../api';
  import { instancesInTrace, sourceOrder } from '../typeLayout';
  import type { CompileError, Trace, TypeLayout } from '../types';

  interface Props {
    code: string;
    fontSize: number;
    /** Arquivo de projeto: aqui só dá para analisar um arquivo solto. */
    readonly: boolean;
    onchange: (code: string) => void;
    onopenexample: (name: string) => void;
  }
  let { code, fontSize, readonly, onchange, onopenexample }: Props = $props();

  let analyzed = $state<{ code: string; trace: Trace; repr: TypeLayout[] | null; reprReason: string | null } | null>(null);
  let running = $state(false);
  let failure = $state<string | null>(null);
  let selected = $state<string | null>(null);

  const types = $derived(analyzed ? sourceOrder(analyzed.trace.types ?? [], analyzed.code) : []);
  const chosen = $derived(types.find((t) => t.name === selected) ?? types[0] ?? null);
  const stale = $derived(!!analyzed && analyzed.code !== code);
  const errors = $derived<CompileError[]>(analyzed && !stale ? analyzed.trace.compile_errors : []);
  const noBreakpoints = new Set<number>();

  async function analyze() {
    const source = code;
    running = true;
    failure = null;
    try {
      const [trace, repr] = await Promise.all([fetchTrace(source, ''), fetchReprC({ code: source }).catch((e: Error) => ({ ok: false as const, reason: e.message }))]);
      analyzed = {
        code: source,
        trace,
        repr: repr.ok ? repr.types : null,
        reprReason: repr.ok ? null : repr.reason,
      };
    } catch (e) {
      failure = (e as Error).message;
    } finally {
      running = false;
    }
  }

  // a primeira análise sai sozinha; as outras, pelo botão (compilar leva um tempo)
  let started = false;
  $effect(() => {
    if (!started && !readonly) {
      started = true;
      analyze();
    }
  });

  function reprOf(t: TypeLayout): TypeLayout | null {
    return analyzed?.repr?.find((x) => x.name === t.name) ?? null;
  }
</script>

<section class="tool">
  <header class="tool-head">
    <h1>Layout em memória</h1>
    <p>
      Como cada struct e cada enum do código fica nos bytes: o tamanho, o alinhamento, a ordem real dos campos, o padding e,
      nos enums, a tag ou o nicho que marca a variante. O programa roda uma vez para mostrar alguns valores de verdade, e
      compila de novo com <code>#[repr(C)]</code> para comparar com a ordem declarada.
    </p>
  </header>

  {#if readonly}
    <p class="note">
      Num projeto Cargo, use a aba <strong>Tipos</strong> do passo a passo: ela mostra os tipos de todos os arquivos do projeto. Aqui
      entra um arquivo solto, do modo Arquivo.
    </p>
  {:else}
    <div class="split">
      <div class="editor-col">
        <div class="editor-box">
          <Editor
            {code}
            {fontSize}
            readonly={false}
            current={null}
            previous={null}
            breakpoints={noBreakpoints}
            {errors}
            {onchange}
            ontogglebreakpoint={() => {}}
            onsubmit={analyze}
          />
        </div>
        <div class="actions">
          <button class="btn primary" onclick={analyze} disabled={running}>{running ? 'Compilando e rodando…' : stale ? 'Analisar de novo' : 'Analisar'}</button>
          {#if stale}<span class="soft small">O código mudou desde a última análise.</span>{/if}
        </div>
      </div>

      <div class="result">
        {#if failure}
          <p class="failure">{failure}</p>
        {:else if analyzed && analyzed.trace.compile_errors.some((e) => e.level === 'error')}
          <div class="failure">
            <strong>Não compilou.</strong>
            <p>{analyzed.trace.compile_errors.find((e) => e.level === 'error')?.message}</p>
          </div>
        {:else if analyzed && !types.length}
          <div class="empty">
            <p>Nenhuma struct ou enum no programa. Declare um tipo e crie um valor dele no <code>main</code>: o compilador só gera o layout dos tipos que o programa usa.</p>
            <button class="btn" onclick={() => onopenexample('04_layout')}>Abrir o exemplo 04_layout</button>
          </div>
        {:else if analyzed && chosen}
          <div class="picker" role="tablist" aria-label="Tipo">
            {#each types as t (t.name)}
              <button role="tab" aria-selected={t === chosen} class:on={t === chosen} onclick={() => (selected = t.name)}>
                <span class="mono">{t.name}</span>
                <span class="size">{t.size} B</span>
              </button>
            {/each}
          </div>
          <TypeCard
            type={chosen}
            instances={instancesInTrace(analyzed.trace.steps, analyzed.trace.crate, chosen)}
            reprC={reprOf(chosen)}
            reprNote={analyzed.reprReason}
            emptyNote="O programa não cria nenhum valor deste tipo (ele aparece porque é usado numa assinatura ou dentro de outro tipo)."
          />
        {:else if running}
          <p class="soft">Compilando e rodando…</p>
        {/if}
      </div>
    </div>
  {/if}
</section>

<style>
  .tool {
    max-width: 110rem;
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
    max-width: 80ch;
  }
  code,
  .mono {
    font-family: var(--font-code);
  }
  code {
    font-size: 0.92em;
  }
  .split {
    display: grid;
    grid-template-columns: minmax(0, 0.75fr) minmax(32rem, 1.25fr);
    gap: 1.25rem;
    align-items: start;
  }
  @media (max-width: 1100px) {
    .split {
      grid-template-columns: 1fr;
    }
  }
  .editor-col {
    position: sticky;
    top: 0.75rem;
    display: grid;
    gap: 0.5rem;
  }
  .editor-box {
    height: min(68vh, 44rem);
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    overflow: hidden;
    display: flex;
  }
  .editor-box > :global(*) {
    flex: 1;
    min-width: 0;
  }
  .actions {
    display: flex;
    align-items: center;
    gap: 0.75rem;
  }
  .result {
    min-width: 0;
    display: grid;
    gap: 0.5rem;
    align-content: start;
  }
  .picker {
    display: flex;
    flex-wrap: wrap;
    gap: 0.35rem;
  }
  .picker button {
    display: inline-flex;
    align-items: baseline;
    gap: 0.4rem;
    padding: 0.3rem 0.6rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--ink);
    font: inherit;
    font-size: var(--fs-0);
    cursor: pointer;
  }
  .picker button.on {
    background: var(--ink);
    color: var(--paper);
    border-color: var(--ink);
  }
  .picker .size {
    opacity: 0.75;
  }
  .soft {
    color: var(--ink-soft);
  }
  .small {
    font-size: var(--fs-0);
  }
  .note,
  .empty {
    margin: 0;
    padding: 0.75rem 1rem;
    background: var(--surface);
    border-left: 3px solid var(--oxide);
    max-width: 80ch;
  }
  .empty p {
    margin: 0 0 0.6rem;
  }
  .failure {
    margin: 0;
    border-left: 3px solid var(--danger);
    background: var(--danger-soft);
    padding: 0.6rem 0.8rem;
  }
  .failure p {
    margin: 0.3rem 0 0;
    font-family: var(--font-code);
    font-size: var(--fs-0);
  }
</style>
