<script lang="ts">
  // Um tipo (struct ou enum) desenhado sobre os bytes dele: uma linha por
  // variante, com os campos, a tag ou o nicho; embaixo, os bytes de algumas
  // instâncias; e, se houver, o mesmo tipo com #[repr(C)] para comparar.
  import { parseBytes } from './format';
  import {
    activeVariant,
    cEnumBands,
    clip,
    fieldOrders,
    instanceRoles,
    paddingBytes,
    rowStarts,
    structBands,
    variantBands,
    variantMark,
    type Band,
    type ByteRole,
    type Instance,
  } from './typeLayout';
  import type { TypeLayout } from './types';

  interface Props {
    type: TypeLayout;
    instances: Instance[];
    /** O mesmo tipo com #[repr(C)]: undefined se não foi pedido, null se não veio. */
    reprC?: TypeLayout | null;
    /** Por que a comparação com #[repr(C)] não veio. */
    reprNote?: string | null;
    /** Texto quando não há instâncias. */
    emptyNote?: string;
  }
  let { type: t, instances, reprC, reprNote = null, emptyNote = 'Nenhum valor deste tipo neste passo.' }: Props = $props();

  const MAX_WIDTH = 16;

  interface Row {
    label: string;
    mark: string;
    bands: Band[];
  }

  function rowsOf(ty: TypeLayout): Row[] {
    if (ty.kind === 'struct') return [{ label: 'campos', mark: '', bands: structBands(ty) }];
    if (ty.kind === 'c_enum') return [{ label: 'valor', mark: '', bands: cEnumBands(ty) }];
    return (ty.variants ?? []).map((v) => ({ label: v.name, mark: variantMark(ty, v), bands: variantBands(ty, v) }));
  }

  const rows = $derived(rowsOf(t));
  const width = $derived(Math.max(1, Math.min(MAX_WIDTH, t.size)));
  const starts = $derived(rowStarts(t.size, width));
  const orders = $derived(t.kind === 'struct' ? fieldOrders(t) : null);
  const reordered = $derived(orders !== null && orders.declared.join() !== orders.memory.join());
  const padding = $derived(t.kind === 'struct' ? paddingBytes(t) : 0);
  const d = $derived(t.discriminant);

  const reprRows = $derived(reprC ? rowsOf(reprC) : []);
  const reprWidth = $derived(reprC ? Math.max(1, Math.min(MAX_WIDTH, reprC.size)) : 1);
  const reprStarts = $derived(reprC ? rowStarts(reprC.size, reprWidth) : []);
  const sameAsRepr = $derived(
    !!reprC && reprC.size === t.size && JSON.stringify(rowsOf(reprC).map((r) => r.bands)) === JSON.stringify(rows.map((r) => r.bands)),
  );

  const ROLE_NAMES: Record<ByteRole, string> = {
    data: 'campo',
    pointer: 'ponteiro',
    tag: 'tag',
    niche: 'nicho',
    padding: 'padding',
    unused: 'sem uso nesta variante',
  };
  const usedRoles = $derived.by(() => {
    const set = new Set<ByteRole>();
    for (const r of rows) for (const b of r.bands) set.add(b.role);
    if (rows.some((r) => r.bands.some((b) => b.niche))) set.add('niche');
    return [...set];
  });

  function bytes(n: number): string {
    return `${n} ${n === 1 ? 'byte' : 'bytes'}`;
  }

  /** `V6.0.vec.buf.inner.cap.0` → `V6.0`, no `cap`. */
  function nichePlace(path: string | undefined): { field: string; inner: string | null } {
    const parts = (path ?? '').split('.');
    const field = parts.slice(0, 2).join('.');
    const named = parts.slice(2).filter((p) => !/^\d+$/.test(p));
    return { field, inner: named.length ? named[named.length - 1] : null };
  }

  function hex(b: number | null) {
    return b === null ? '??' : b.toString(16).padStart(2, '0');
  }

  /** O valor sem os caminhos dos módulos (`programa::Forma::Circulo(1.5)` → `Forma::Circulo(1.5)`). */
  function shortValue(v: string | undefined): string {
    if (!v) return '';
    const s = v.replace(/\b[a-z_][a-z0-9_]*::/g, '');
    return s.length > 60 ? s.slice(0, 59) + '…' : s;
  }
</script>

<article class="type-card" data-export>
  <header>
    <h3><span class="mono">{t.name}</span></h3>
    <p class="meta">
      {t.kind === 'struct' ? 'struct' : 'enum'}, {bytes(t.size)}{#if t.align}, alinhamento {t.align}{/if}
    </p>
  </header>

  <div class="notes">
    {#if t.kind === 'struct'}
      {#if reordered && orders}
        <p>
          Declarados na ordem <span class="mono">{orders.declared.join(', ')}</span>; na memória ficam
          <span class="mono">{orders.memory.join(', ')}</span>. O Rust escolhe a ordem dos campos para sobrar menos padding.
        </p>
      {/if}
      {#if padding > 0}
        <p>
          {bytes(padding)} de padding: cada campo começa num múltiplo do próprio alinhamento, e o tamanho do tipo é
          múltiplo do alinhamento dele{#if t.align}{' '}({t.align}){/if}.
        </p>
      {:else if (t.fields ?? []).length > 1}
        <p>Sem padding: os campos se encaixam sem sobrar byte.</p>
      {/if}
    {:else if t.kind === 'c_enum'}
      <p>
        Um enum sem dados é só um número:
        {#each t.variants ?? [] as v, i (v.name)}<span class="mono">{v.name} = {v.value}</span>{i < (t.variants?.length ?? 0) - 1 ? ', ' : '.'}{/each}
      </p>
    {:else if d?.kind === 'tag'}
      <p>
        Cada variante é marcada por uma tag de {bytes(d.size)} no offset {d.offset}. O tipo tem o tamanho da maior variante mais a
        tag; nas menores, o resto fica sem uso.
      </p>
    {:else if d?.kind === 'niche'}
      {@const place = nichePlace(d.niche_in)}
      <p>
        Sem tag separada. As outras variantes são marcadas por um valor que o campo
        <span class="mono">{place.field}</span>{#if place.inner}{' '}(no <span class="mono">{place.inner}</span>){/if} de
        <span class="mono">{d.dataful}</span> nunca tem: o nicho. Por isso o enum cabe no tamanho de <span class="mono">{d.dataful}</span>.
      </p>
    {/if}
  </div>

  <div class="scroll" data-export-scroll>
    <div class="map" role="table" aria-label="Bytes de {t.name}" style:--cols={width}>
      {#each starts as from (from)}
        <div class="line ruler" role="row" aria-hidden="true">
          <span class="who"></span>
          {#each Array.from({ length: Math.min(width, t.size - from) }, (_, k) => from + k) as i (i)}
            <span class="tick mono">{i}</span>
          {/each}
        </div>
        {#each rows as r (r.label)}
          <div class="line" role="row">
            <span class="who" role="rowheader">
              <span class="mono name">{r.label}</span>
              {#if r.mark}<span class="mark mono" title={r.mark}>{r.mark}</span>{/if}
            </span>
            {#each r.bands as b, k (k)}
              {@const c = clip(b, from, width)}
              {#if c}
                <span
                  class="band role-{b.role}"
                  class:niche={b.niche}
                  style:grid-column="{c.start + 2} / span {c.span}"
                  title={b.title}
                  role="cell"
                >
                  {#if b.role === 'data' || b.role === 'pointer'}
                    <span class="mono fname">{b.label}</span>
                    {#if c.span >= 3 && b.type}<span class="mono ftype">{b.type}</span>{/if}
                  {:else if c.span >= 2 || b.role === 'tag' || b.role === 'niche'}
                    <span class="gap-label">{b.role === 'tag' || b.role === 'niche' ? b.label : c.span >= 3 ? b.label : ''}</span>
                  {/if}
                </span>
              {/if}
            {/each}
          </div>
        {/each}
        {#each instances as inst, n (n)}
          {@const raw = parseBytes(inst.block.bytes)}
          {@const roles = instanceRoles(inst.block, t.size)}
          {@const active = activeVariant(inst.block)}
          <div class="line inst" role="row">
            <span class="who" role="rowheader" title={inst.value ?? ''}>
              <span class="mono name">{inst.label}</span>
              <span class="mark">{#if active}<span class="mono">{active}</span>{inst.where ? ', ' : ''}{/if}{inst.where ?? ''}</span>
            </span>
            {#each Array.from({ length: Math.min(width, t.size - from) }, (_, k) => from + k) as i (i)}
              <span class="cell mono role-{roles[i]}" role="cell" title="byte {i}">{hex(raw[i] ?? null)}</span>
            {/each}
          </div>
          {#if from === starts[starts.length - 1] && inst.value}
            <p class="value mono" style:grid-column="2 / -1">{shortValue(inst.value)}</p>
          {/if}
        {/each}
      {/each}
    </div>
  </div>
  {#if !instances.length}<p class="soft small">{emptyNote}</p>{/if}

  <ul class="legend">
    {#each usedRoles as r (r)}
      <li><span class="swatch role-{r}" aria-hidden="true"></span>{ROLE_NAMES[r]}</li>
    {/each}
  </ul>

  {#if reprC !== undefined}
    <section class="repr" aria-label="{t.name} com #[repr(C)]">
      {#if reprC === null}
        <p class="soft small">{reprNote ?? 'O tipo não apareceu na compilação com #[repr(C)].'}</p>
      {:else if sameAsRepr}
        <p class="small">Com <span class="mono">#[repr(C)]</span>, o layout é o mesmo: a ordem declarada já não deixa sobrar nada.</p>
      {:else}
        {@const diff = reprC.size - t.size}
        <h4>
          Com <span class="mono">#[repr(C)]</span>: {bytes(reprC.size)}{#if diff > 0}, {bytes(diff)} a mais{:else if diff < 0}, {bytes(-diff)} a menos{/if}
        </h4>
        <p class="small soft">
          {#if reprC.kind === 'struct'}
            Os campos ficam na ordem declarada, como em C, e o padding aparece onde o alinhamento pede.
          {:else if reprC.kind === 'c_enum'}
            Como em C, o enum vira um <span class="mono">int</span>: {bytes(reprC.size)}, mesmo com poucas variantes.
          {:else}
            Como em C: uma tag de {bytes(reprC.discriminant?.size ?? 4)} e, depois dela, a união das variantes. Sem nichos.
          {/if}
        </p>
        <div class="scroll">
          <div class="map" role="table" aria-label="Bytes de {t.name} com repr(C)" style:--cols={reprWidth}>
            {#each reprStarts as from (from)}
              <div class="line ruler" role="row" aria-hidden="true">
                <span class="who"></span>
                {#each Array.from({ length: Math.min(reprWidth, reprC.size - from) }, (_, k) => from + k) as i (i)}
                  <span class="tick mono">{i}</span>
                {/each}
              </div>
              {#each reprRows as r (r.label)}
                <div class="line" role="row">
                  <span class="who" role="rowheader">
                    <span class="mono name">{r.label}</span>
                    {#if r.mark}<span class="mark mono" title={r.mark}>{r.mark}</span>{/if}
                  </span>
                  {#each r.bands as b, k (k)}
                    {@const c = clip(b, from, reprWidth)}
                    {#if c}
                      <span class="band role-{b.role}" style:grid-column="{c.start + 2} / span {c.span}" title={b.title} role="cell">
                        {#if b.role === 'data' || b.role === 'pointer'}
                          <span class="mono fname">{b.label}</span>
                          {#if c.span >= 3 && b.type}<span class="mono ftype">{b.type}</span>{/if}
                        {:else if b.role === 'tag' || c.span >= 3}
                          <span class="gap-label">{b.label}</span>
                        {/if}
                      </span>
                    {/if}
                  {/each}
                </div>
              {/each}
            {/each}
          </div>
        </div>
      {/if}
    </section>
  {/if}
</article>

<style>
  .type-card {
    padding: 0.9rem 1rem 1rem;
    background: var(--surface);
    border-top: 1px solid var(--rule-soft);
    display: grid;
    gap: 0.55rem;
  }
  header {
    display: flex;
    align-items: baseline;
    gap: 0.75rem;
    flex-wrap: wrap;
  }
  h3 {
    margin: 0;
    font-size: var(--fs-2);
  }
  h4 {
    margin: 0;
    font-size: var(--fs-1);
  }
  .meta,
  .small {
    margin: 0;
    font-size: var(--fs-0);
  }
  .meta,
  .soft {
    color: var(--ink-soft);
  }
  .notes {
    display: grid;
    gap: 0.3rem;
  }
  .notes p {
    margin: 0;
    max-width: 72ch;
  }
  .mono {
    font-family: var(--font-code);
  }
  .scroll {
    overflow-x: auto;
    padding-bottom: 0.25rem;
  }
  .map {
    display: grid;
    gap: 3px;
    width: max-content;
  }
  .line {
    display: grid;
    grid-template-columns: 9.5rem repeat(var(--cols), 2.5rem);
    gap: 2px;
    align-items: stretch;
  }
  .ruler {
    margin-top: 0.35rem;
  }
  .tick {
    font-size: 0.68rem;
    color: var(--ink-soft);
    text-align: center;
  }
  .who {
    grid-column: 1;
    display: grid;
    align-content: center;
    padding-right: 0.5rem;
    min-width: 0;
  }
  .who .name {
    font-weight: 700;
    font-size: 0.85rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .who .mark {
    font-size: 0.7rem;
    color: var(--ink-soft);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .band {
    min-height: 2.4rem;
    padding: 0.15rem 0.35rem;
    display: grid;
    align-content: center;
    overflow: hidden;
    border: 1px solid var(--rule-soft);
    border-radius: 2px;
  }
  .fname {
    font-size: 0.8rem;
    font-weight: 700;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .ftype {
    font-size: 0.68rem;
    opacity: 0.85;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .gap-label {
    font-size: 0.7rem;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .band.niche {
    box-shadow: inset 0 3px 0 var(--role-niche-ink);
  }
  .cell {
    height: 1.9rem;
    display: grid;
    place-items: center;
    font-size: 0.8rem;
    border: 1px solid var(--rule-soft);
  }
  .inst .who .name {
    font-weight: 600;
  }
  .value {
    grid-column: 2 / -1;
    margin: -1px 0 0.25rem calc(9.5rem + 2px);
    font-size: 0.72rem;
    color: var(--ink-soft);
    white-space: nowrap;
  }
  .role-data {
    background: var(--role-data);
    color: var(--role-data-ink);
  }
  .role-pointer {
    background: var(--role-pointer);
  }
  .role-tag {
    background: var(--role-tag);
    color: var(--role-tag-ink);
    font-weight: 600;
  }
  .role-niche {
    background: var(--role-niche);
    color: var(--role-niche-ink);
    font-weight: 600;
  }
  .role-padding {
    background: repeating-linear-gradient(135deg, transparent 0 4px, var(--hatch) 4px 5px);
    color: var(--ink-soft);
  }
  .role-unused {
    background: radial-gradient(var(--hatch) 1px, transparent 1.5px) 0 0 / 6px 6px;
    color: var(--ink-soft);
  }
  .legend {
    list-style: none;
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    margin: 0;
    padding: 0;
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .legend li {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
  }
  .swatch {
    width: 14px;
    height: 14px;
    border: 1px solid var(--rule);
  }
  .repr {
    display: grid;
    gap: 0.35rem;
    padding-top: 0.6rem;
    border-top: 1px dashed var(--rule-soft);
  }
</style>
