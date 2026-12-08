<script lang="ts">
  // Mapa de bytes no estilo dos mapas de registradores de datasheets: cada linha tem
  // 8 bytes; acima, faixas com o nome de cada campo; a cor diz o papel do byte.
  import { decodePrimitive, parseBytes, shortType, shortenPath } from './format';
  import type { Block, Segment, Variable } from './types';

  interface Props {
    title: string;
    block: Block;
  }
  let { title, block }: Props = $props();

  const WIDTH = 8;
  const MAX_BYTES = 256;

  const bytes = $derived(parseBytes(block.bytes).slice(0, MAX_BYTES));
  const owner = $derived((block as Variable).ownership);
  const loans = $derived((block as Variable).borrowed ?? []);
  const activeMut = $derived(loans.find((b) => b.mut && !b.reserved));
  const shared = $derived(loans.filter((b) => !b.mut));
  const reserved = $derived(loans.find((b) => b.reserved));
  const reference = $derived((block as Variable).reference);
  const captured = $derived((block as Variable).captured);
  const segments = $derived((block.layout?.segments ?? []).filter((s) => s.size > 0));
  const enums = $derived(block.layout?.enums ?? []);
  // Campos onde mora o nicho de algum enum (quando essa variante está ativa, o campo é dado de verdade).
  const nicheHolders = $derived(new Set(enums.filter((e) => e.kind === 'niche' && e.niche_in).map((e) => e.niche_in!)));

  function roleOf(seg: Segment | undefined): string {
    if (!seg) return 'padding';
    if (seg.role === 'data' && seg.pointer) return 'pointer';
    return seg.role;
  }

  // Para cada byte, o segmento mais interno (menor) que o cobre.
  const byteSeg = $derived(
    bytes.map((_, i) => {
      let best: Segment | undefined;
      for (const s of segments) {
        if (i >= s.offset && i < s.offset + s.size && (!best || s.size < best.size)) best = s;
      }
      return best;
    }),
  );

  const ROLE_NAMES: Record<string, string> = {
    data: 'dado',
    pointer: 'ponteiro',
    tag: 'tag',
    niche: 'nicho',
    padding: 'padding',
    unused: 'sem uso',
  };

  function label(seg: Segment): string {
    if (seg.role === 'padding') return 'padding';
    if (seg.role === 'unused') return 'sem uso';
    if (seg.role === 'tag') return seg.path.endsWith('<tag>') ? 'tag' : shortenPath(seg.path) || 'tag';
    if (seg.role === 'niche') return 'nicho';
    const name = shortenPath(seg.path);
    const value = seg.pointer ? null : decodePrimitive(seg.type, bytes.slice(seg.offset, seg.offset + seg.size));
    const holder = nicheHolders.has(seg.path) ? ', guarda o nicho' : '';
    if (name && value !== null) return `${name} = ${value}${holder}`;
    return (name || shortType(seg.type) || (value ?? '')) + holder;
  }

  function shortLabel(seg: Segment): string {
    if (seg.role !== 'data') return '';
    const name = shortenPath(seg.path).split('.').pop() ?? '';
    return name.length <= 5 ? name : '';
  }

  interface Band {
    start: number;
    span: number;
    text: string;
    /** Versão que cabe em 1 byte: o último nome do caminho, ou o valor. */
    short: string;
    role: string;
    title: string;
  }

  // Faixas de nome por linha: um segmento que atravessa linhas vira uma faixa em cada.
  const rows = $derived.by(() => {
    const out: { offset: number; cells: number[]; bands: Band[] }[] = [];
    const ordered = [...segments].sort((a, b) => a.offset - b.offset || b.size - a.size);
    const leaves = ordered.filter((s) => !ordered.some((o) => o !== s && o.offset >= s.offset && o.offset + o.size <= s.offset + s.size && o.size < s.size));
    for (let r = 0; r * WIDTH < bytes.length; r++) {
      const from = r * WIDTH;
      const to = Math.min(from + WIDTH, bytes.length);
      const bands: Band[] = [];
      for (const s of leaves) {
        const a = Math.max(s.offset, from);
        const b = Math.min(s.offset + s.size, to);
        if (a >= b) continue;
        bands.push({
          start: a - from,
          span: b - a,
          text: label(s),
          short: shortLabel(s),
          role: roleOf(s),
          title: `${s.path || '(valor inteiro)'}: ${s.type ?? ''}, offset ${s.offset}, ${s.size} bytes`,
        });
      }
      out.push({ offset: from, cells: Array.from({ length: to - from }, (_, k) => from + k), bands });
    }
    return out;
  });

  const usedRoles = $derived([...new Set(byteSeg.map((s) => roleOf(s)))]);

  function hex(b: number | null) {
    return b === null ? '??' : b.toString(16).padStart(2, '0');
  }
</script>

<section class="regmap" aria-label="Bytes de {title}">
  <header>
    <h3><span class="mono">{title}</span></h3>
    <p class="meta mono">{shortType(block.type)}, {block.size} bytes{#if block.addr}, em {block.addr}{/if}</p>
  </header>

  {#if owner?.state === 'moved'}
    <p class="owner-note">
      Estes bytes continuam na stack, mas o valor foi movido{owner.to ? ` para ${owner.to}` : ''} na linha {owner.line}.
      Agora quem é dono dele é {owner.to ?? 'outro'}, e <span class="mono">{title}</span> não pode mais ser usada.
    </p>
  {:else if owner?.state === 'partially_moved'}
    <p class="owner-note">O campo {owner.field} foi movido na linha {owner.line}. Os outros campos ainda podem ser usados; o valor inteiro, não.</p>
  {:else if owner?.state === 'dropped'}
    <p class="owner-note">O valor foi liberado na linha {owner.line}. Os bytes são o que sobrou na memória.</p>
  {/if}

  {#if activeMut}
    <p class="owner-note">
      <span class="mono">{title}</span> está emprestada com <span class="mono">&amp;mut</span> para <span class="mono">{activeMut.holder}</span>
      {#if activeMut.field}(só o campo {activeMut.field.join('.')}){/if}.
      Enquanto o empréstimo vale{#if !activeMut.holder.endsWith('()')}{' '}(até a linha {activeMut.until}, o último uso de <span class="mono">{activeMut.holder}</span>){/if},
      só {activeMut.holder} pode ler ou mudar estes bytes: <span class="mono">{title}</span> não pode ser lida, modificada nem movida.
    </p>
  {:else if shared.length}
    <p class="owner-note">
      <span class="mono">{title}</span> está emprestada com <span class="mono">&amp;</span> para {shared.map((b) => b.holder).join(', ')}.
      Várias referências compartilhadas podem existir ao mesmo tempo; enquanto valem, ninguém pode modificar nem mover o valor, só ler.
    </p>
  {:else if reserved}
    <p class="owner-note">
      <span class="mono">{reserved.holder}</span> já reservou um <span class="mono">&amp;mut</span> de <span class="mono">{title}</span>, mas a chamada ainda não começou:
      os argumentos estão sendo calculados. É o empréstimo em duas fases do Rust; até a chamada, o valor ainda pode ser lido.
    </p>
  {:else if reference && !reference.active}
    <p class="owner-note">
      O empréstimo de <span class="mono">{reference.of}</span> acabou na linha {reference.until}, o último uso de <span class="mono">{title}</span>:
      o borrow checker encerra um empréstimo no último uso, não no fim do bloco. A variável ainda existe e os bytes guardam o endereço,
      mas o compilador não deixa mais usá-la.
      {#if reference.invalidated}
        Na linha {reference.changed_at}, <span class="mono">{reference.of}</span> mudou (um <span class="mono">&amp;mut</span>, uma
        atribuição, um move ou um drop), então o endereço pode nem valer mais: um <span class="mono">push</span>, por exemplo, pode
        realocar o buffer. Por isso a seta some.
      {/if}
    </p>
  {:else if captured}
    <p class="owner-note">
      {#if captured.mode === 'move'}
        A closure foi criada com <span class="mono">move</span> (ou precisou do valor): <span class="mono">{title}</span>, declarada na linha {captured.decl_line},
        agora mora dentro da closure. Estes bytes são a cópia que está na closure; a variável de fora aparece como movida.
      {:else if captured.mode === 'mut'}
        <span class="mono">{title}</span> é a variável da linha {captured.decl_line}, capturada com <span class="mono">&amp;mut</span>: a closure guarda
        só um endereço e muda o valor lá fora. Enquanto a closure pode ser chamada, a variável fica emprestada para ela.
      {:else}
        <span class="mono">{title}</span> é a variável da linha {captured.decl_line}, capturada com <span class="mono">&amp;</span>: a closure guarda
        só um endereço e lê o valor lá fora, sem copiar.
      {/if}
    </p>
  {/if}

  {#each enums as e (e.path)}
    <p class="enum-note">
      {#if e.path}<span class="mono">{shortenPath(e.path)}</span>: {/if}variante ativa <strong class="mono">{e.active}</strong>.
      {#if e.kind === 'niche'}
        Sem tag separada: a variante é marcada por um valor impossível em <span class="mono">{shortenPath(e.niche_in ?? '')}</span> (o nicho).
      {:else if e.kind === 'tag'}
        A variante fica numa tag de {e.discriminant.size} {e.discriminant.size === 1 ? 'byte' : 'bytes'} no offset {e.discriminant.offset}.
      {/if}
    </p>
  {/each}

  <div class="grid" role="table">
    {#each rows as row (row.offset)}
      <div class="row" role="row">
        <span class="offset mono" role="rowheader">+{row.offset}</span>
        <div class="lane">
          <div class="bands">
            {#each row.bands as b, k (k)}
              <span class="band role-{b.role}" style:grid-column="{b.start + 1} / span {b.span}" title={b.title}>{b.span >= 2 ? b.text : b.short}</span>
            {/each}
          </div>
          <div class="cells">
            {#each row.cells as i (i)}
              <span class="cell mono role-{roleOf(byteSeg[i])}" role="cell" title="byte {i}">{hex(bytes[i])}</span>
            {/each}
          </div>
        </div>
      </div>
    {/each}
  </div>
  {#if parseBytes(block.bytes).length > MAX_BYTES}
    <p class="meta">Mostrando os primeiros {MAX_BYTES} bytes.</p>
  {/if}

  <ul class="legend">
    {#each usedRoles as r (r)}
      <li><span class="swatch role-{r}" aria-hidden="true"></span>{ROLE_NAMES[r]}</li>
    {/each}
  </ul>
</section>

<style>
  .regmap {
    padding: 0.9rem 1rem 1rem;
    background: var(--surface);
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
  .meta {
    margin: 0;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .enum-note {
    margin: 0.5rem 0 0;
    max-width: 70ch;
  }
  .owner-note {
    margin: 0.5rem 0 0;
    max-width: 70ch;
    padding: 0.4rem 0.7rem;
    border-left: 3px solid var(--ink);
    background: var(--paper);
  }
  .grid {
    margin-top: 0.75rem;
    display: grid;
    gap: 0.35rem;
  }
  .row {
    display: grid;
    grid-template-columns: 3rem auto;
    align-items: end;
    gap: 0.5rem;
  }
  .offset {
    color: var(--ink-soft);
    font-size: var(--fs-0);
    text-align: right;
    padding-bottom: 0.35rem;
  }
  .lane {
    display: grid;
    gap: 2px;
  }
  .bands,
  .cells {
    display: grid;
    grid-template-columns: repeat(8, 2.6rem);
    gap: 2px;
  }
  .band {
    font-size: 0.72rem;
    line-height: 1.5;
    padding: 0 0.3rem;
    border-top: 2px solid currentColor;
    white-space: nowrap;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--ink-soft);
  }
  .band.role-data {
    color: var(--role-data-ink);
  }
  .band.role-tag {
    color: var(--role-tag-ink);
  }
  .band.role-niche {
    color: var(--role-niche-ink);
  }
  .band.role-pointer {
    color: var(--oxide);
  }
  .cell {
    height: 2rem;
    display: grid;
    place-items: center;
    font-size: 0.85rem;
    border: 1px solid var(--rule-soft);
  }
  .role-data.cell,
  .swatch.role-data {
    background: var(--role-data);
    color: var(--role-data-ink);
  }
  .role-pointer.cell,
  .swatch.role-pointer {
    background: var(--role-pointer);
  }
  .role-tag.cell,
  .swatch.role-tag {
    background: var(--role-tag);
    color: var(--role-tag-ink);
    font-weight: 600;
  }
  .role-niche.cell,
  .swatch.role-niche {
    background: var(--role-niche);
    color: var(--role-niche-ink);
    font-weight: 600;
  }
  .role-padding.cell,
  .swatch.role-padding {
    background: repeating-linear-gradient(135deg, transparent 0 4px, var(--hatch) 4px 5px);
    color: var(--ink-soft);
  }
  .role-unused.cell,
  .swatch.role-unused {
    background: radial-gradient(var(--hatch) 1px, transparent 1.5px) 0 0 / 6px 6px;
    color: var(--ink-soft);
  }
  .legend {
    list-style: none;
    display: flex;
    flex-wrap: wrap;
    gap: 1rem;
    margin: 0.75rem 0 0;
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
</style>
