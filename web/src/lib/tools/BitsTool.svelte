<script lang="ts">
  // Calculadora de bits com as regras do Rust (ver bits.ts).
  import BitGrid from './BitGrid.svelte';
  import {
    BINARY_OPS, INT_TYPES, OP_SYMBOL, binary, cast, fromBits, parseLiteral, rotate, toBits, toHex, typeInfo, unary,
    type BinaryOp, type IntType, type Outcome,
  } from './bits';

  let typeName = $state<IntType>('u8');
  let textA = $state('200');
  let textB = $state('100');
  let op = $state<BinaryOp>('add');
  let rotateBy = $state(3);

  const t = $derived(typeInfo(typeName));
  /** Em <<, >> e pow, o operando da direita é um u32 no Rust. */
  const rhsIsU32 = $derived(op === 'shl' || op === 'shr' || op === 'pow');
  const tB = $derived(rhsIsU32 ? typeInfo('u32') : t);
  const parsedA = $derived(parseLiteral(textA, t));
  const parsedB = $derived(parseLiteral(textB, tB));
  const a = $derived(parsedA.ok ? parsedA.value : null);
  const b = $derived(parsedB.ok ? parsedB.value : null);
  const variants = $derived(a !== null && b !== null ? binary(op, a, b, t) : null);
  const un = $derived(a !== null ? unary(a, t) : null);

  /** O resultado que a conta armada mostra: o do operador, ou o de wrapping se ele entra em pânico. */
  const shown = $derived.by(() => {
    if (!variants) return null;
    const v = variants.plain.kind === 'value' ? variants.plain : variants.wrapping;
    return v.kind === 'value' ? v.value : null;
  });
  const bitsA = $derived(a !== null ? toBits(a, t) : '');
  const bitsB = $derived(b !== null && !rhsIsU32 ? toBits(b, t) : '');
  const bitsR = $derived(shown !== null ? toBits(shown, t) : '');
  const changedR = $derived(new Set([...bitsR].flatMap((c, i) => (c !== bitsA[i] ? [i] : []))));

  // troca de tipo: mantém os valores se ainda couberem
  function setType(next: IntType) {
    typeName = next;
  }

  function toggle(which: 'a' | 'b', position: number) {
    const tt = which === 'a' ? t : tB;
    const current = which === 'a' ? a : b;
    if (current === null) return;
    const bits = [...toBits(current, tt)];
    bits[position] = bits[position] === '1' ? '0' : '1';
    const value = fromBits(bits.join(''), tt);
    if (which === 'a') textA = String(value);
    else textB = String(value);
  }

  function show(o: Outcome): { text: string; kind: string } {
    switch (o.kind) {
      case 'value':
        return { text: String(o.value), kind: 'value' };
      case 'none':
        return { text: 'None', kind: 'none' };
      case 'pair':
        return { text: `(${o.value}, ${o.overflow})`, kind: o.overflow ? 'warn' : 'value' };
      case 'panic':
        return { text: `pânico: ${o.message}`, kind: 'panic' };
      case 'missing':
        return { text: 'não existe', kind: 'missing' };
    }
  }

  const METHOD: Record<BinaryOp, string> = {
    add: 'add', sub: 'sub', mul: 'mul', div: 'div', rem: 'rem', pow: 'pow', shl: 'shl', shr: 'shr', and: '', or: '', xor: '',
  };
  /** Código Rust de cada variante, com os valores: "a.checked_add(b)" → "200u8.checked_add(100)". */
  function code(kind: 'plain' | 'wrapping' | 'checked' | 'saturating' | 'overflowing'): string {
    const lhs = `${textA.trim()}${/[a-z]\d+$|size$/.test(textA.trim()) ? '' : typeName}`.replace(/^(-.*)$/, '($1)');
    const rhs = textB.trim();
    if (kind === 'plain') return op === 'pow' ? `${lhs}.pow(${rhs})` : `${lhs} ${OP_SYMBOL[op]} ${rhs}`;
    return `${lhs}.${kind}_${METHOD[op]}(${rhs})`;
  }

  const KINDS = ['plain', 'wrapping', 'checked', 'saturating', 'overflowing'] as const;
  const KIND_NOTE: Record<(typeof KINDS)[number], string> = {
    plain: 'o operador; em debug, overflow é pânico (em release, dá a volta)',
    wrapping: 'dá a volta, como o hardware',
    checked: 'None se não couber',
    saturating: 'para no limite do tipo',
    overflowing: 'o valor que deu a volta e se houve overflow',
  };
  const OP_LABEL: Record<BinaryOp, string> = {
    add: '+', sub: '−', mul: '×', div: '÷', rem: '%', pow: 'pow', shl: '<<', shr: '>>', and: '&', or: '|', xor: '^',
  };
  const bitwise = $derived(op === 'and' || op === 'or' || op === 'xor');
  const otherTypes = $derived(INT_TYPES.filter((n) => n !== typeName));
</script>

<section class="tool" aria-labelledby="bits-title">
  <header class="tool-head">
    <h1 id="bits-title">Bits</h1>
    <p>Os inteiros do Rust bit a bit, com as regras de overflow do compilador. Clique num bit para invertê-lo.</p>
  </header>

  <div class="types" role="radiogroup" aria-label="Tipo">
    {#each INT_TYPES as name (name)}
      <button role="radio" aria-checked={name === typeName} class:on={name === typeName} onclick={() => setType(name)}>{name}</button>
    {/each}
    <span class="range mono">{t.min} a {t.max}</span>
  </div>

  <div class="operands">
    {#each [['a', 'A', textA, parsedA, a, t], ['b', 'B', textB, parsedB, b, tB]] as const as [key, name, text, parsed, value, tt] (key)}
      <div class="operand">
        <label class="lit">
          <span>{name}{key === 'b' && rhsIsU32 ? ' (u32)' : ''}</span>
          <input
            class="mono"
            value={text}
            oninput={(e) => {
              const v = (e.currentTarget as HTMLInputElement).value;
              if (key === 'a') textA = v;
              else textB = v;
            }}
            spellcheck="false"
            autocomplete="off"
            aria-invalid={!parsed.ok}
          />
        </label>
        {#if !parsed.ok}
          <p class="error">{parsed.error}</p>
        {:else if value !== null}
          <BitGrid bits={toBits(value, tt)} signed={tt.signed} label="bits de {name}" ontoggle={(i) => toggle(key, i)} />
          <p class="reads mono">
            <span>{value}</span><span>{toHex(value, tt)}</span>
            {#if tt.signed && value < 0n}<span>como {tt.name.replace('i', 'u')}: {value + (1n << BigInt(tt.bits))}</span>{/if}
          </p>
        {/if}
      </div>
    {/each}
  </div>

  <div class="ops" role="radiogroup" aria-label="Operação">
    {#each BINARY_OPS as o (o)}
      <button role="radio" aria-checked={o === op} class:on={o === op} class="mono" onclick={() => (op = o)}>{OP_LABEL[o]}</button>
    {/each}
  </div>

  {#if variants && a !== null && b !== null}
    <div class="sum" aria-label="Conta bit a bit">
      <div class="line"><span class="who mono">a</span><BitGrid bits={bitsA} signed={t.signed} /></div>
      {#if bitsB}
        <div class="line"><span class="who mono">{OP_SYMBOL[op]} b</span><BitGrid bits={bitsB} signed={t.signed} /></div>
      {:else}
        <div class="line"><span class="who mono">{OP_SYMBOL[op]} {b}</span><span class="note">{op === 'pow' ? 'expoente' : 'deslocamento'} (u32)</span></div>
      {/if}
      <div class="line result"><span class="who mono">=</span>{#if bitsR}<BitGrid bits={bitsR} signed={t.signed} changed={changedR} />{/if}</div>
      {#if variants.plain.kind === 'panic'}
        <p class="note">O operador entra em pânico; a linha acima é o resultado de <span class="mono">wrapping</span>. Os bits em destaque mudaram em relação a <span class="mono">a</span>.</p>
      {:else}
        <p class="note">Os bits em destaque mudaram em relação a <span class="mono">a</span>.</p>
      {/if}
    </div>

    {#if !bitwise}
      <table class="variants">
        <thead><tr><th scope="col">Código</th><th scope="col">Resultado</th><th scope="col">O que faz</th></tr></thead>
        <tbody>
          {#each KINDS as kind (kind)}
            {@const r = show(variants[kind])}
            <tr class={r.kind}>
              <td class="mono">{r.kind === 'missing' ? `${kind}_${METHOD[op]}` : code(kind)}</td>
              <td class="mono">{r.kind === 'value' && kind === 'checked' ? `Some(${r.text})` : r.text}</td>
              <td>{KIND_NOTE[kind]}</td>
            </tr>
          {/each}
        </tbody>
      </table>
    {/if}
  {/if}

  {#if un && a !== null}
    <div class="more">
      <section>
        <h2>Só com A</h2>
        <dl class="facts mono">
          <dt>!a</dt><dd>{un.not}</dd>
          <dt>count_ones()</dt><dd>{un.countOnes}</dd>
          <dt>leading_zeros()</dt><dd>{un.leadingZeros}</dd>
          <dt>trailing_zeros()</dt><dd>{un.trailingZeros}</dd>
          <dt>reverse_bits()</dt><dd>{un.reverseBits}</dd>
          <dt>swap_bytes()</dt><dd>{un.swapBytes}</dd>
          <dt>to_be_bytes()</dt><dd>[{un.beBytes.join(', ')}]</dd>
          {#if un.isPowerOfTwo !== null}<dt>is_power_of_two()</dt><dd>{un.isPowerOfTwo}</dd>{/if}
          {#if un.abs}<dt>abs()</dt><dd class:panic={un.abs.kind === 'panic'}>{show(un.abs).text}</dd>{/if}
          <dt>-a</dt><dd class:panic={un.neg.plain.kind === 'panic'}>{un.neg.plain.kind === 'missing' ? 'não compila em tipo sem sinal' : show(un.neg.plain).text}</dd>
          <dt>wrapping_neg()</dt><dd>{show(un.neg.wrapping).text}</dd>
        </dl>
        <label class="rot">
          rotate_left / rotate_right por
          <input type="number" min="0" max={t.bits * 2} bind:value={rotateBy} />
        </label>
        <dl class="facts mono">
          <dt>rotate_left({rotateBy})</dt><dd>{rotate(a, rotateBy || 0, true, t)}</dd>
          <dt>rotate_right({rotateBy})</dt><dd>{rotate(a, rotateBy || 0, false, t)}</dd>
        </dl>
      </section>
      <section>
        <h2>A com <span class="mono">as</span></h2>
        <p class="note">Para um tipo menor, <span class="mono">as</span> corta os bits de cima; para um maior, estende repetindo o sinal (se a origem tem sinal).</p>
        <dl class="facts mono">
          {#each otherTypes as other (other)}
            <dt>a as {other}</dt><dd>{cast(a, typeInfo(other))}</dd>
          {/each}
        </dl>
      </section>
    </div>
  {/if}
</section>

<style>
  .tool {
    max-width: 72rem;
    margin: 0 auto;
    padding: 1.25rem 1.5rem 3rem;
    display: grid;
    gap: 1.1rem;
  }
  .tool-head h1 {
    margin: 0;
    font-size: 1.35rem;
  }
  .tool-head p {
    margin: 0.25rem 0 0;
    color: var(--ink-soft);
  }
  .types,
  .ops {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.3rem;
  }
  .types button,
  .ops button {
    min-width: 3rem;
    height: 2rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--ink);
    font-family: var(--font-code);
  }
  .types button.on,
  .ops button.on {
    background: var(--ink);
    color: var(--paper);
    border-color: var(--ink);
  }
  .range {
    margin-left: 0.75rem;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .operands {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(22rem, 1fr));
    gap: 1.25rem;
  }
  .operand {
    display: grid;
    gap: 0.5rem;
    align-content: start;
  }
  .lit {
    display: flex;
    align-items: center;
    gap: 0.6rem;
    font-weight: 700;
  }
  .lit input {
    flex: 1;
    max-width: 18rem;
    height: 2rem;
    padding: 0 0.5rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--ink);
    font-size: 0.95rem;
  }
  .lit input[aria-invalid='true'] {
    border-color: var(--danger);
  }
  .error {
    margin: 0;
    color: var(--danger);
  }
  .reads {
    display: flex;
    gap: 1rem;
    margin: 0;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .sum {
    display: grid;
    gap: 0.35rem;
    padding: 0.9rem 1rem;
    border: 1px solid var(--rule);
    background: var(--surface);
    overflow-x: auto;
  }
  .line {
    display: flex;
    align-items: flex-start;
    gap: 0.75rem;
  }
  .line.result {
    padding-top: 0.4rem;
    border-top: 2px solid var(--ink);
  }
  .who {
    width: 3.5rem;
    text-align: right;
    padding-top: 0.25rem;
    font-weight: 700;
  }
  .note {
    margin: 0.2rem 0 0;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .variants {
    border-collapse: collapse;
    width: 100%;
  }
  .variants th,
  .variants td {
    text-align: left;
    padding: 0.45rem 0.7rem;
    border-bottom: 1px solid var(--rule-soft);
  }
  .variants th {
    font-size: var(--fs-0);
    color: var(--ink-soft);
    font-weight: 400;
  }
  .variants td:last-child {
    color: var(--ink-soft);
  }
  .variants tr.panic td:nth-child(2) {
    color: var(--danger);
    font-weight: 700;
  }
  .variants tr.none td:nth-child(2),
  .variants tr.warn td:nth-child(2) {
    color: var(--oxide);
    font-weight: 700;
  }
  .variants tr.missing td {
    color: var(--ink-soft);
    text-decoration: line-through;
  }
  .more {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(20rem, 1fr));
    gap: 1.5rem;
  }
  .more h2 {
    margin: 0 0 0.5rem;
    font-size: var(--fs-1);
  }
  .facts {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 0.25rem 1rem;
    margin: 0 0 0.75rem;
  }
  .facts dt {
    color: var(--ink-soft);
  }
  .facts dd {
    margin: 0;
  }
  .facts dd.panic {
    color: var(--danger);
  }
  .rot {
    display: flex;
    align-items: center;
    gap: 0.5rem;
    margin-bottom: 0.4rem;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .rot input {
    width: 4rem;
    height: 1.8rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--ink);
  }
</style>
