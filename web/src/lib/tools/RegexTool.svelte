<script lang="ts">
  // Testador de regex: o padrão roda no servidor com o crate `regex` (a mesma
  // sintaxe e o mesmo comportamento de um programa Rust).
  import { fetchRegex, type RegexFlags, type RegexResult } from '../api';
  import { pieces, rustCode } from './regex';

  const PRESETS = [
    { label: 'Datas (AAAA-MM-DD)', pattern: '(?P<ano>\\d{4})-(?P<mes>\\d{2})-(?P<dia>\\d{2})', text: 'Lançamento em 2026-12-09, revisão em 2027-01-15.', replacement: '$dia/$mes/$ano' },
    { label: 'E-mails (simples)', pattern: '([\\w.+-]+)@([\\w-]+\\.[\\w.]+)', text: 'ana@exemplo.com, bob.silva@empresa.com.br e contato@site.org', replacement: '$1 em $2' },
    { label: 'Números com sinal', pattern: '[+-]?\\d+(\\.\\d+)?', text: 'Temperaturas: -3.5, 12, +7 e 0.25', replacement: '' },
    { label: 'Palavras com maiúscula', pattern: '\\b\\p{Lu}\\p{L}*', text: 'Ana e Bruno moram em São Paulo; Érica, em Óbidos.', replacement: '' },
  ];

  let pattern = $state(PRESETS[0].pattern);
  let text = $state(PRESETS[0].text);
  let replacement = $state(PRESETS[0].replacement);
  let useReplacement = $state(true);
  let flags = $state<RegexFlags>({
    case_insensitive: false,
    multi_line: false,
    dot_matches_new_line: false,
    ignore_whitespace: false,
    swap_greed: false,
  });
  let result = $state<RegexResult | null>(null);
  let failure = $state<string | null>(null);
  let selected = $state<number | null>(null);
  /** Trecho do padrão em destaque (passar o mouse na explicação). */
  let hover = $state<{ start: number; end: number } | null>(null);

  const FLAG_INFO: { key: keyof RegexFlags; letter: string; text: string }[] = [
    { key: 'case_insensitive', letter: 'i', text: 'ignora maiúsculas' },
    { key: 'multi_line', letter: 'm', text: '^ e $ por linha' },
    { key: 'dot_matches_new_line', letter: 's', text: '. casa com \\n' },
    { key: 'ignore_whitespace', letter: 'x', text: 'ignora espaços no padrão' },
    { key: 'swap_greed', letter: 'U', text: 'inverte guloso e preguiçoso' },
  ];

  // Roda a cada mudança, com um pequeno atraso; um pedido antigo é cancelado.
  $effect(() => {
    const body = { pattern, text, flags: { ...flags }, replacement: useReplacement ? replacement : null };
    const controller = new AbortController();
    const timer = setTimeout(() => {
      fetchRegex(body, controller.signal)
        .then((r) => {
          result = r;
          failure = null;
          selected = null;
          hover = null;
        })
        .catch((e: Error) => {
          if (!controller.signal.aborted) failure = e.message;
        });
    }, 120);
    return () => {
      clearTimeout(timer);
      controller.abort();
    };
  });

  function usePreset(i: number) {
    const p = PRESETS[i];
    pattern = p.pattern;
    text = p.text;
    replacement = p.replacement;
    useReplacement = p.replacement !== '';
  }

  const ok = $derived(result?.status === 'ok' ? result : null);
  const err = $derived(result?.status === 'error' ? result : null);
  const parts = $derived(ok ? pieces(text, ok.matches) : [{ text, match: null }]);
  /** O padrão em três partes, para sublinhar o erro ou o trecho da explicação. */
  const marked = $derived.by(() => {
    // o erro tem prioridade sobre o trecho da explicação
    const errorSpan = err && err.start !== null ? { start: err.start, end: Math.max(err.end ?? err.start, err.start + 1) } : null;
    const span = errorSpan ?? (err ? null : hover);
    if (!span) return null;
    return { before: pattern.slice(0, span.start), mid: pattern.slice(span.start, span.end) || ' ', after: pattern.slice(span.end), error: errorSpan !== null };
  });
</script>

<section class="tool" aria-labelledby="regex-title">
  <header class="tool-head">
    <h1 id="regex-title">Regex</h1>
    <p>Com o crate <span class="mono">regex</span> de verdade: a mesma sintaxe e o mesmo resultado de um programa Rust. Não há referências para trás (<span class="mono">\1</span>) nem lookaround: o crate garante tempo linear.</p>
  </header>

  <div class="row">
    <label class="presets">
      <span class="visually-hidden">Exemplo</span>
      <select onchange={(e) => usePreset(Number((e.currentTarget as HTMLSelectElement).value))}>
        {#each PRESETS as p, i (p.label)}<option value={i}>{p.label}</option>{/each}
      </select>
    </label>
  </div>

  <div class="pattern">
    <label for="regex-pattern">Padrão</label>
    <div class="pattern-box mono">
      <input id="regex-pattern" class="mono" bind:value={pattern} spellcheck="false" autocomplete="off" aria-invalid={!!err} />
      {#if marked}
        <div class="underlay" aria-hidden="true">{marked.before}<span class:error={marked.error} class="mark">{marked.mid}</span>{marked.after}</div>
      {/if}
    </div>
    <div class="flags" role="group" aria-label="Flags">
      {#each FLAG_INFO as f (f.key)}
        <label class="flag" title={f.text}>
          <input type="checkbox" bind:checked={flags[f.key]} />
          <span class="mono">{f.letter}</span>
          <span class="flag-text">{f.text}</span>
        </label>
      {/each}
    </div>
  </div>

  {#if err}
    <pre class="error mono" role="alert">{err.message}</pre>
  {:else if failure}
    <p class="error" role="alert">{failure}</p>
  {/if}

  <div class="texts">
    <label class="text-in">
      <span>Texto</span>
      <textarea class="mono" bind:value={text} spellcheck="false" rows="7"></textarea>
    </label>
    <div class="text-out">
      <span class="caption">
        {#if ok}{ok.matches.length}{ok.truncated ? '+' : ''} {ok.matches.length === 1 ? 'correspondência' : 'correspondências'}{:else}&nbsp;{/if}
      </span>
      <div class="preview mono" aria-label="Texto com as correspondências destacadas">
        {#each parts as part, i (i)}
          {#if part.match === null}{part.text}{:else}<button
              type="button"
              class="hit"
              class:empty={part.text === ''}
              class:on={selected === part.match}
              onclick={() => (selected = selected === part.match ? null : part.match)}
              title="correspondência {part.match! + 1}">{part.text}</button
            >{/if}
        {/each}
      </div>
    </div>
  </div>

  {#if ok && ok.matches.length > 0}
    <div class="table-wrap">
      <table class="matches">
        <thead>
          <tr>
            <th scope="col">#</th>
            <th scope="col">Posição</th>
            {#each ok.groups as g (g.index)}
              <th scope="col" class="mono">{g.index === 0 ? '0 (tudo)' : g.name ? `${g.index} ${g.name}` : g.index}</th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each ok.matches.slice(0, 200) as m, i (i)}
            <tr class:on={selected === i} onclick={() => (selected = i)}>
              <td>{i + 1}</td>
              <td class="mono">{m.start}..{m.end}</td>
              {#each m.captures as c, ci (ci)}
                <td class="mono" class:none={c === null}>{c === null ? 'None' : JSON.stringify(c.text)}</td>
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}

  <div class="replace">
    <label class="flag">
      <input type="checkbox" bind:checked={useReplacement} />
      <span>Substituir com <span class="mono">replace_all</span></span>
    </label>
    {#if useReplacement}
      <input class="mono" bind:value={replacement} placeholder="$1, $nome ou $&#123;nome&#125;" spellcheck="false" />
      {#if ok?.replaced !== null && ok?.replaced !== undefined}
        <pre class="replaced mono">{ok.replaced}</pre>
      {/if}
    {/if}
  </div>

  <div class="lower">
    {#if ok && ok.explanation.length}
      <section>
        <h2>O que o padrão diz</h2>
        <ol class="explain" onmouseleave={() => (hover = null)}>
          {#each ok.explanation as e, i (i)}
            <li style:padding-left="{e.depth * 1.1}rem" onmouseenter={() => (hover = { start: e.start, end: e.end })}>
              <span class="piece mono">{pattern.slice(e.start, e.end)}</span>
              <span>{e.text}</span>
            </li>
          {/each}
        </ol>
      </section>
    {/if}
    <section>
      <h2>Em Rust</h2>
      <pre class="code mono">{rustCode(pattern, { ...flags }, useReplacement ? replacement : null)}</pre>
      <p class="note">Com <span class="mono">regex = "1"</span> no <span class="mono">Cargo.toml</span>.</p>
    </section>
  </div>
</section>

<style>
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
    max-width: 75ch;
  }
  select,
  input:not([type='checkbox']),
  textarea {
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--ink);
  }
  select {
    height: 2rem;
  }
  .pattern {
    display: grid;
    gap: 0.5rem;
  }
  .pattern > label {
    font-weight: 700;
  }
  .pattern-box {
    position: relative;
  }
  .pattern-box input {
    width: 100%;
    height: 2.4rem;
    padding: 0 0.6rem;
    font-size: 1.05rem;
    background: transparent;
    position: relative;
    z-index: 1;
  }
  .pattern-box input[aria-invalid='true'] {
    border-color: var(--danger);
  }
  /* mesma fonte e posição do texto do input: o destaque fica atrás dos caracteres */
  .underlay {
    position: absolute;
    inset: 0;
    padding: 0 calc(0.6rem + 1px);
    display: flex;
    align-items: center;
    font-size: 1.05rem;
    color: transparent;
    white-space: pre;
    overflow: hidden;
    background: var(--surface);
    border-radius: var(--radius-control);
  }
  .underlay .mark {
    background: var(--oxide-soft);
  }
  .underlay .mark.error {
    background: none;
    text-decoration: underline wavy var(--danger);
    text-decoration-color: var(--danger);
    color: transparent;
    box-shadow: inset 0 -2px 0 var(--danger);
  }
  .flags {
    display: flex;
    flex-wrap: wrap;
    gap: 0.5rem 1.1rem;
  }
  .flag {
    display: inline-flex;
    align-items: center;
    gap: 0.35rem;
    cursor: pointer;
  }
  .flag .mono {
    font-weight: 700;
  }
  .flag-text {
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .error {
    margin: 0;
    color: var(--danger);
    white-space: pre-wrap;
    font-size: 0.85rem;
  }
  .texts {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1rem;
  }
  @media (max-width: 900px) {
    .texts {
      grid-template-columns: 1fr;
    }
  }
  .text-in {
    display: grid;
    gap: 0.4rem;
    font-weight: 700;
  }
  .text-in textarea {
    font-weight: 400;
    padding: 0.5rem 0.6rem;
    font-size: 0.95rem;
    resize: vertical;
    line-height: 1.55;
  }
  .text-out {
    display: grid;
    gap: 0.4rem;
    align-content: start;
  }
  .caption {
    font-weight: 700;
  }
  .preview {
    min-height: 10.6rem;
    padding: 0.5rem 0.6rem;
    border: 1px solid var(--rule-soft);
    background: var(--paper);
    white-space: pre-wrap;
    word-break: break-word;
    line-height: 1.55;
    font-size: 0.95rem;
  }
  .hit {
    padding: 0;
    border: none;
    font: inherit;
    color: inherit;
    background: var(--oxide-soft);
    box-shadow: inset 0 -2px 0 var(--oxide);
    cursor: pointer;
    white-space: pre-wrap;
  }
  .hit.on {
    background: var(--oxide);
    color: var(--paper);
  }
  .hit.empty {
    display: inline-block;
    width: 2px;
    height: 1.1em;
    vertical-align: text-bottom;
    background: var(--oxide);
  }
  .table-wrap {
    overflow-x: auto;
    max-height: 18rem;
    overflow-y: auto;
  }
  .matches {
    border-collapse: collapse;
    width: 100%;
  }
  .matches th,
  .matches td {
    text-align: left;
    padding: 0.35rem 0.7rem;
    border-bottom: 1px solid var(--rule-soft);
    white-space: nowrap;
  }
  .matches th {
    font-size: var(--fs-0);
    color: var(--ink-soft);
    font-weight: 400;
    position: sticky;
    top: 0;
    background: var(--paper);
  }
  .matches tr {
    cursor: pointer;
  }
  .matches tr.on td {
    background: var(--oxide-soft);
  }
  .matches td.none {
    color: var(--ink-soft);
  }
  .replace {
    display: grid;
    gap: 0.5rem;
  }
  .replace input {
    height: 2rem;
    padding: 0 0.6rem;
    max-width: 30rem;
  }
  .replaced,
  .code {
    margin: 0;
    padding: 0.6rem 0.75rem;
    border: 1px solid var(--rule-soft);
    background: var(--surface);
    white-space: pre-wrap;
    font-size: 0.9rem;
  }
  .lower {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 1.5rem;
  }
  @media (max-width: 900px) {
    .lower {
      grid-template-columns: 1fr;
    }
  }
  .lower h2 {
    margin: 0 0 0.5rem;
    font-size: var(--fs-1);
  }
  .explain {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .explain li {
    display: flex;
    gap: 0.75rem;
    align-items: baseline;
    padding-top: 0.3rem;
    padding-bottom: 0.3rem;
    border-bottom: 1px solid var(--rule-soft);
  }
  .explain li:hover {
    background: var(--oxide-soft);
  }
  .piece {
    min-width: 5rem;
    font-weight: 700;
    white-space: pre;
  }
  .note {
    margin: 0.4rem 0 0;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
</style>
