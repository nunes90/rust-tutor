<script lang="ts">
  import { onMount } from 'svelte';
  import Editor from './lib/Editor.svelte';
  import Controls from './lib/Controls.svelte';
  import MemoryView from './lib/MemoryView.svelte';
  import DebuggerView from './lib/DebuggerView.svelte';
  import RegisterMap from './lib/RegisterMap.svelte';
  import RunView from './lib/RunView.svelte';
  import { fetchExamples, fetchRun, fetchTrace } from './lib/api';
  import {
    continueTo, previousLine, stats, stdoutUntil, stepBack, stepInto, stepOut, stepOver,
  } from './lib/navigation';
  import type { Block, Example, RunResponse, Trace } from './lib/types';

  const FALLBACK_CODE = 'fn main() {\n    let x = 5;\n    println!("{x}");\n}\n';

  let examples = $state<Example[]>([]);
  let exampleName = $state('');
  let code = $state(FALLBACK_CODE);
  let stdin = $state('');
  let trace = $state<Trace | null>(null);
  let index = $state(0);
  let breakpoints = $state(new Set<number>());
  let playing = $state(false);
  let speed = $state(1);
  let tab = $state<'memoria' | 'debugger'>('memoria');
  let selectedFrame = $state(0);
  let selected = $state<string | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  let stale = $state(false);
  let theme = $state<'light' | 'dark'>('light');
  /** Passo a passo (trace) ou só executar (o modo compilador). */
  let mode = $state<'trace' | 'run'>('trace');
  let runResult = $state<RunResponse | null>(null);
  let fontSize = $state(14);

  const steps = $derived(trace?.steps ?? []);
  const step = $derived(steps[index]);
  const hasSteps = $derived(steps.length > 0);
  const st = $derived(stats(step));
  const consoleText = $derived(trace ? stdoutUntil(trace.stdout, step?.stdout_len ?? trace.stdout.length) : '');
  const compileErrors = $derived(trace?.compile_errors ?? []);
  const errorsAndWarnings = $derived(
    mode === 'run'
      ? [...(runResult?.compile_errors ?? []), ...(runResult?.warnings ?? [])]
      : [...compileErrors, ...(trace?.warnings ?? [])],
  );
  const breakpointSteps = $derived(steps.flatMap((s, i) => (s.line !== null && breakpoints.has(s.line) ? [i] : [])));
  const failureIndex = $derived(trace && (trace.stop_reason === 'panic' || trace.stop_reason === 'signal') ? steps.length - 1 : null);

  const selectedBlock = $derived.by((): { title: string; block: Block } | null => {
    if (!selected || !step) return null;
    if (selected.startsWith('o:')) {
      const obj = step.heap.find((o) => `o:${o.id}` === selected);
      return obj ? { title: obj.id, block: obj } : null;
    }
    const [, fromBottom, name] = selected.split(':');
    const frame = step.frames[step.frames.length - 1 - Number(fromBottom)];
    const v = frame?.locals.find((l) => l.name === name);
    return v ? { title: v.name, block: v } : null;
  });

  onMount(() => {
    try {
      const size = Number(localStorage.getItem('rust-tutor-font-size'));
      if (size >= 11 && size <= 22) fontSize = size;
      const saved = localStorage.getItem('rust-tutor-theme');
      theme = saved === 'dark' || saved === 'light' ? saved : matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    } catch {
      theme = matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    }
    fetchExamples()
      .then((list) => {
        examples = list;
        if (list.length) pickExample(list[0].name);
      })
      .catch((e: Error) => (error = e.message));
  });

  $effect(() => {
    document.documentElement.dataset.theme = theme;
    try {
      localStorage.setItem('rust-tutor-theme', theme);
      localStorage.setItem('rust-tutor-font-size', String(fontSize));
    } catch {
      /* armazenamento indisponível: o tema vale só nesta aba */
    }
  });

  function pickExample(name: string) {
    const ex = examples.find((e) => e.name === name);
    if (!ex) return;
    exampleName = name;
    code = ex.code;
    stdin = ex.stdin;
    trace = null;
    runResult = null;
    stale = false;
    error = null;
    breakpoints = new Set();
  }

  async function execute() {
    loading = true;
    error = null;
    try {
      runResult = await fetchRun(code, stdin);
      stale = false;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      loading = false;
    }
  }

  /** A ação principal do modo atual (botão e Ctrl+Enter). */
  function primary() {
    if (loading) return;
    if (mode === 'run') execute();
    else visualize();
  }

  function setMode(next: 'trace' | 'run') {
    mode = next;
    playing = false;
  }

  async function visualize() {
    loading = true;
    error = null;
    playing = false;
    try {
      trace = await fetchTrace(code, stdin);
      index = 0;
      selectedFrame = 0;
      selected = null;
      stale = false;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      loading = false;
    }
  }

  function go(i: number) {
    index = Math.max(0, Math.min(i, steps.length - 1));
    selectedFrame = 0;
  }

  function toggleBreakpoint(line: number) {
    const next = new Set(breakpoints);
    if (next.has(line)) next.delete(line);
    else next.add(line);
    breakpoints = next;
  }

  // Reprodução automática: para no fim ou ao chegar num breakpoint.
  $effect(() => {
    if (!playing) return;
    const timer = setInterval(() => {
      if (index >= steps.length - 1) {
        playing = false;
        return;
      }
      index += 1;
      const line = steps[index].line;
      if (line !== null && breakpoints.has(line)) playing = false;
    }, 700 / speed);
    return () => clearInterval(timer);
  });

  function onkeydown(e: KeyboardEvent) {
    const target = e.target as HTMLElement;
    // Ctrl+Enter fora do editor (dentro dele, o próprio editor trata).
    if ((e.ctrlKey || e.metaKey) && e.key === 'Enter' && !target.closest('.cm-editor')) {
      e.preventDefault();
      primary();
      return;
    }
    if (!hasSteps || mode !== 'trace') return;
    if (target.closest('.cm-editor, input, textarea, select')) return;
    const keys: Record<string, () => void> = {
      ArrowRight: () => go(stepInto(index, steps)),
      ArrowLeft: () => go(stepBack(index, steps)),
      F11: () => go(e.shiftKey ? stepOut(index, steps) : stepInto(index, steps)),
      F10: () => go(stepOver(index, steps)),
      F8: () => go(continueTo(index, steps, breakpoints)),
      Home: () => go(0),
      End: () => go(steps.length - 1),
      ' ': () => (playing = !playing),
    };
    const action = keys[e.key];
    if (action) {
      e.preventDefault();
      action();
    }
  }

  function stopMessage(t: Trace): string | null {
    switch (t.stop_reason) {
      case 'panic':
        return `O programa entrou em pânico na linha ${t.panic?.line}: ${t.panic?.message}`;
      case 'signal':
        return `O programa foi encerrado pelo sinal ${t.signal}. ${t.stderr.trim().split('\n')[0] ?? ''}`;
      case 'max_steps':
        return `O trace parou no limite de ${t.steps.length} passos. Laços longos ficam cortados.`;
      case 'timeout':
        return 'O trace parou no limite de tempo.';
      case 'left_user_code':
        return 'A execução saiu do seu código antes de terminar.';
      default:
        return null;
    }
  }
</script>

<svelte:window {onkeydown} />

<div class="app">
  <header class="top">
    <div class="brand">
      <span class="mark" aria-hidden="true"><i></i><i></i><i></i><i></i></span>
      <span class="name">rust-tutor</span>
    </div>
    <label class="field">
      <span class="visually-hidden">Exemplo</span>
      <select value={exampleName} onchange={(e) => pickExample((e.currentTarget as HTMLSelectElement).value)} disabled={!examples.length}>
        {#if !exampleName}<option value="">Escolha um exemplo</option>{/if}
        {#each examples as ex (ex.name)}
          <option value={ex.name}>{ex.name.replace(/^\d+_/, '').replace(/_/g, ' ')}</option>
        {/each}
      </select>
    </label>
    <div class="modes" role="radiogroup" aria-label="Modo">
      <button role="radio" aria-checked={mode === 'trace'} class:on={mode === 'trace'} onclick={() => setMode('trace')}>Passo a passo</button>
      <button role="radio" aria-checked={mode === 'run'} class:on={mode === 'run'} onclick={() => setMode('run')}>Só executar</button>
    </div>
    <button class="btn primary" onclick={primary} disabled={loading} title="Ctrl+Enter">
      {#if loading}Compilando e executando…{:else if mode === 'run'}Executar{:else}{trace && !stale ? 'Visualizar de novo' : 'Visualizar'}{/if}
    </button>
    {#if trace && mode === 'trace'}
      <p class="version mono">{trace.rustc.split(' (')[0]}</p>
    {/if}
    <div class="font" role="group" aria-label="Tamanho da fonte do editor">
      <button class="btn icon-btn" onclick={() => (fontSize = Math.max(11, fontSize - 1))} aria-label="Diminuir fonte">A−</button>
      <button class="btn icon-btn" onclick={() => (fontSize = Math.min(22, fontSize + 1))} aria-label="Aumentar fonte">A+</button>
    </div>
    <button class="btn" onclick={() => (theme = theme === 'dark' ? 'light' : 'dark')} aria-label="Alternar tema">
      {theme === 'dark' ? 'Tema claro' : 'Tema escuro'}
    </button>
  </header>

  {#if hasSteps && mode === 'trace'}
    <div class="bar">
      <Controls
        {index}
        total={steps.length}
        {playing}
        {speed}
        marks={breakpointSteps}
        failure={failureIndex}
        onseek={go}
        onfirst={() => go(0)}
        onback={() => go(stepBack(index, steps))}
        oninto={() => go(stepInto(index, steps))}
        onover={() => go(stepOver(index, steps))}
        onout={() => go(stepOut(index, steps))}
        oncontinue={() => go(continueTo(index, steps, breakpoints))}
        onplay={() => (playing = !playing)}
        onspeed={(s) => (speed = s)}
      />
    </div>
  {/if}

  <main class="work">
    <div class="left">
      <div class="editor-wrap">
        <Editor
          {code}
          {fontSize}
          current={mode === 'trace' && hasSteps && !stale ? step?.line ?? null : null}
          previous={mode === 'trace' && hasSteps && !stale ? previousLine(index, steps) : null}
          {breakpoints}
          errors={stale ? [] : errorsAndWarnings}
          onchange={(c) => {
            code = c;
            if (trace || runResult) stale = true;
          }}
          ontogglebreakpoint={toggleBreakpoint}
          onsubmit={primary}
        />
      </div>
      {#if stale}
        <p class="notice">O código mudou. {mode === 'run' ? 'Execute' : 'Visualize'} de novo para atualizar (Ctrl+Enter).</p>
      {/if}
      <div class="io" class:single={mode === 'run'}>
        <label class="stdin">
          <span>Entrada padrão</span>
          <textarea bind:value={stdin} rows="2" spellcheck="false" placeholder="Texto que o programa lê com stdin"></textarea>
        </label>
        {#if mode === 'trace'}
          <div class="console" aria-live="polite">
            <span>Saída até este passo</span>
            <pre class="mono">{consoleText || ' '}</pre>
          </div>
        {/if}
      </div>
    </div>

    <div class="right">
      {#if error}
        <div class="message danger" role="alert">{error}</div>
      {/if}

      {#if mode === 'run'}
        {#if runResult}
          <RunView result={runResult} onvisualize={() => { setMode('trace'); visualize(); }} />
        {:else}
          <div class="intro">
            <h1>Execute sem visualizar</h1>
            <p>Compila e roda o programa como no terminal, com a entrada padrão ao lado do editor. Use Ctrl+Enter para executar.</p>
          </div>
        {/if}
      {:else if !trace}
        <div class="intro">
          <h1>Veja a memória do seu programa, linha por linha</h1>
          <p>Escolha um exemplo ou escreva um programa e clique em Visualizar. O programa roda de verdade: os valores, endereços e bytes que aparecem aqui são os da execução.</p>
          <p>Use a margem esquerda do editor para marcar breakpoints, e as setas do teclado para avançar e voltar.</p>
        </div>
      {:else if trace.stop_reason === 'compile_error'}
        <div class="compile">
          <h2>O programa não compilou</h2>
          {#each compileErrors.filter((e) => e.level === 'error') as e, i (i)}
            <pre class="mono rendered">{e.rendered ?? e.message}</pre>
          {/each}
        </div>
      {:else}
        {@const message = stopMessage(trace)}
        {#if message}
          <div class="message" class:danger={trace.stop_reason === 'panic' || trace.stop_reason === 'signal'} role="status">{message}</div>
        {/if}
        {#if trace.ownership && !trace.ownership.available}
          <div class="message" role="status">Move e drop não estão disponíveis neste trace ({trace.ownership.reason ?? 'análise da MIR desligada'}).</div>
        {/if}

        <div class="summary" aria-label="Resumo do passo">
          <span><strong>{st.frames}</strong> {st.frames === 1 ? 'frame' : 'frames'}</span>
          <span><strong>{st.variables}</strong> {st.variables === 1 ? 'variável' : 'variáveis'}</span>
          <span><strong>{st.stackBytes}</strong> bytes na stack</span>
          <span><strong>{st.heapObjects}</strong> {st.heapObjects === 1 ? 'objeto' : 'objetos'} no heap, <strong>{st.heapBytes}</strong> bytes</span>
        </div>

        <div class="tabs" role="tablist">
          <button role="tab" aria-selected={tab === 'memoria'} class:active={tab === 'memoria'} onclick={() => (tab = 'memoria')}>Memória</button>
          <button role="tab" aria-selected={tab === 'debugger'} class:active={tab === 'debugger'} onclick={() => (tab = 'debugger')}>Debugger</button>
        </div>

        <div class="panel">
          {#if tab === 'memoria'}
            <MemoryView {step} {selected} onselect={(k) => (selected = selected === k ? null : k)} />
          {:else}
            <DebuggerView
              {step}
              {selectedFrame}
              {breakpoints}
              onselectframe={(i) => (selectedFrame = i)}
              onremovebreakpoint={toggleBreakpoint}
            />
          {/if}
        </div>

        {#if tab === 'memoria'}
          {#if selectedBlock}
            <div class="regmap-wrap">
              <RegisterMap title={selectedBlock.title} block={selectedBlock.block} />
            </div>
          {:else}
            <p class="pick">Clique numa variável ou num objeto para ver os bytes dele.</p>
          {/if}
        {/if}
      {/if}
    </div>
  </main>
</div>

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .top {
    display: flex;
    align-items: center;
    gap: 0.75rem;
    padding: 0.6rem 1rem;
    border-bottom: 1px solid var(--rule);
    background: var(--surface);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: 0.55rem;
    margin-right: 0.5rem;
  }
  .mark {
    display: inline-grid;
    grid-template-columns: repeat(4, 5px);
    gap: 2px;
    height: 16px;
  }
  .mark i {
    background: var(--ink);
  }
  .mark i:first-child {
    background: var(--oxide);
  }
  .mark i:last-child {
    background: var(--rule);
  }
  .name {
    font-weight: 700;
    font-size: var(--fs-2);
    letter-spacing: -0.01em;
  }
  .field select {
    height: 2rem;
    min-width: 12rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    padding: 0 0.4rem;
  }
  .version {
    margin: 0;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .modes {
    display: inline-flex;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    overflow: hidden;
  }
  .modes button {
    height: 2rem;
    padding: 0 0.75rem;
    border: none;
    background: var(--surface);
    color: var(--ink-soft);
  }
  .modes button + button {
    border-left: 1px solid var(--rule);
  }
  .modes button.on {
    background: var(--ink);
    color: var(--paper);
    font-weight: 700;
  }
  .font {
    display: inline-flex;
    gap: 0.25rem;
    margin-left: auto;
  }
  .bar {
    padding: 0.6rem 1rem 0.7rem;
    border-bottom: 1px solid var(--rule);
    background: var(--surface);
  }
  .work {
    flex: 1;
    min-height: 0;
    display: grid;
    grid-template-columns: minmax(340px, 40%) minmax(0, 1fr);
  }
  .left {
    min-height: 0;
    min-width: 0;
    overflow: hidden;
    display: grid;
    grid-template-rows: 1fr auto auto;
    border-right: 1px solid var(--rule);
  }
  .editor-wrap {
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  .notice {
    margin: 0;
    padding: 0.5rem 1rem;
    background: var(--current);
    font-size: var(--fs-0);
  }
  .io {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    border-top: 1px solid var(--rule);
  }
  .io.single {
    grid-template-columns: 1fr;
  }
  .stdin,
  .console {
    display: grid;
    grid-template-rows: auto 1fr;
    gap: 0.3rem;
    padding: 0.6rem 1rem 0.8rem;
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .console {
    border-left: 1px solid var(--rule-soft);
  }
  .stdin textarea {
    resize: vertical;
    min-height: 3.2rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    padding: 0.35rem 0.5rem;
    font-family: var(--font-code);
    font-size: 0.85rem;
    color: var(--ink);
  }
  .console pre {
    margin: 0;
    min-height: 3.2rem;
    max-height: 9rem;
    overflow: auto;
    color: var(--ink);
    font-size: 0.85rem;
    white-space: pre-wrap;
  }
  /* Coluna em flex: mensagens, resumo e abas têm a altura do conteúdo; o painel fica
     com o resto e rola por dentro. (Uma grade com linhas fixas quebrava quando o
     número de mensagens mudava.) */
  .right {
    min-height: 0;
    min-width: 0;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }
  .right > :global(*) {
    flex: none;
  }
  .right > .panel {
    flex: 1 1 auto;
    min-height: 10rem;
  }
  /* O mapa de bytes de um valor grande não pode empurrar a memória para fora da tela. */
  .regmap-wrap {
    max-height: 45%;
    overflow: auto;
    border-top: 1px solid var(--rule);
  }
  .intro {
    padding: 2.5rem 2rem;
    max-width: 62ch;
  }
  .intro h1 {
    font-size: 1.6rem;
    line-height: 1.2;
    margin: 0 0 1rem;
    letter-spacing: -0.01em;
  }
  .intro p {
    margin: 0 0 0.75rem;
    color: var(--ink-soft);
  }
  .message {
    margin: 0.75rem 1rem 0;
    padding: 0.6rem 0.8rem;
    border-left: 3px solid var(--rule);
    background: var(--surface);
  }
  .message.danger {
    border-left-color: var(--danger);
    background: var(--danger-soft);
  }
  .compile {
    padding: 1rem;
    overflow: auto;
  }
  .compile h2 {
    margin: 0 0 0.75rem;
    font-size: var(--fs-2);
  }
  .rendered {
    margin: 0 0 1rem;
    padding: 0.75rem;
    background: var(--surface);
    border-left: 3px solid var(--danger);
    white-space: pre-wrap;
    font-size: 0.8rem;
  }
  .summary {
    display: flex;
    flex-wrap: wrap;
    gap: 0.4rem 1.5rem;
    padding: 0.7rem 1rem 0.2rem;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .summary strong {
    color: var(--ink);
    font-family: var(--font-code);
  }
  .tabs {
    display: flex;
    gap: 0.25rem;
    padding: 0.4rem 1rem 0;
    border-bottom: 1px solid var(--rule);
  }
  .tabs button {
    border: none;
    background: none;
    padding: 0.45rem 0.8rem;
    border-bottom: 2px solid transparent;
    color: var(--ink-soft);
  }
  .tabs button.active {
    color: var(--ink);
    border-bottom-color: var(--ink);
    font-weight: 700;
  }
  .panel {
    min-height: 0;
    overflow: auto;
  }
  .pick {
    margin: 0;
    padding: 0.6rem 1rem;
    border-top: 1px solid var(--rule-soft);
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  @media (max-width: 900px) {
    /* empilhado: a página inteira rola, em vez de cada painel rolar por dentro */
    .app {
      height: auto;
      min-height: 100%;
    }
    .work {
      flex: none;
      grid-template-columns: 1fr;
      grid-template-rows: 55vh auto;
    }
    .left {
      border-right: none;
      border-bottom: 1px solid var(--rule);
    }
    .io {
      grid-template-columns: 1fr;
    }
    /* empilhado, a coluna da direita cresce com o conteúdo em vez de rolar por dentro */
    .right {
      overflow: visible;
    }
    .right > .panel {
      overflow: visible;
      min-height: 22rem;
    }
    .regmap-wrap {
      max-height: none;
    }
  }
</style>
