<script lang="ts">
  import { onMount } from 'svelte';
  import Editor from './lib/Editor.svelte';
  import Controls from './lib/Controls.svelte';
  import MemoryView from './lib/MemoryView.svelte';
  import DebuggerView from './lib/DebuggerView.svelte';
  import RegisterMap from './lib/RegisterMap.svelte';
  import RunView from './lib/RunView.svelte';
  import ArrayView from './lib/ArrayView.svelte';
  import { findArrays } from './lib/arrays';
  import StructureView from './lib/StructureView.svelte';
  import CallTreeView from './lib/CallTreeView.svelte';
  import MatrixView from './lib/MatrixView.svelte';
  import CollectionsView from './lib/CollectionsView.svelte';
  import FolderPicker from './lib/FolderPicker.svelte';
  import TypesView from './lib/TypesView.svelte';
  import { findCollections } from './lib/collections';
  import OperationsBar from './lib/OperationsBar.svelte';
  import { applyOperation, parseOperations } from './lib/operations';
  import { LONG_LINK, decodeShare, encodeShare } from './lib/share';
  import { exportImage, imageFileName, type ImageFormat } from './lib/exportImage';
  import { findMatrices } from './lib/matrix';
  import { buildCallTree, hasCallTree } from './lib/calls';
  import ToolsView, { type Tool } from './lib/tools/ToolsView.svelte';
  import { learnSchema } from './lib/structures';
  import {
    fetchExamples, fetchHealth, fetchProjectRun, fetchProjectTrace, fetchRun, fetchTrace, openProject,
  } from './lib/api';
  import {
    breakpointKey, continueTo, stats, stdoutUntil, stepBack, stepInto, stepKey, stepOut, stepOver,
  } from './lib/navigation';
  import type { Block, Example, ProjectInfo, RunResponse, Trace } from './lib/types';

  const FALLBACK_CODE = 'fn main() {\n    let x = 5;\n    println!("{x}");\n}\n';
  /** Mesmo limite do servidor para o código enviado. */
  const MAX_FILE_BYTES = 64 * 1024;

  let examples = $state<Example[]>([]);
  let exampleName = $state('');
  let code = $state(FALLBACK_CODE);
  let stdin = $state('');
  let trace = $state<Trace | null>(null);
  let index = $state(0);
  /** Chaves "arquivo:linha"; num programa de um arquivo, o arquivo fica vazio. */
  let breakpoints = $state(new Set<string>());
  let playing = $state(false);
  let speed = $state(1);
  let tab = $state<'memoria' | 'debugger' | 'array' | 'tabela' | 'colecoes' | 'estruturas' | 'chamadas' | 'tipos'>('memoria');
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

  /** Área do app: o código (passo a passo e execução) ou as ferramentas. */
  let area = $state<'codigo' | 'ferramentas'>('codigo');
  let tool = $state<Tool>('bits');
  const TOOLS: { id: Tool; label: string }[] = [
    { id: 'bits', label: 'Bits' },
    { id: 'regex', label: 'Regex' },
    { id: 'bigo', label: 'Big-O' },
    { id: 'complexidade', label: 'Complexidade' },
    { id: 'layout', label: 'Layout' },
  ];

  /** De onde vem o código: um arquivo no editor ou um projeto Cargo no disco. */
  let source = $state<'file' | 'project'>('file');
  /** Nome usado ao baixar o arquivo do editor. */
  let fileName = $state('main.rs');
  let fileInput = $state<HTMLInputElement>();
  let dragging = $state(false);
  let projectPath = $state('');
  let pickingFolder = $state(false);
  let project = $state<ProjectInfo | null>(null);
  let bin = $state('');
  /** Aba aberta no editor, num projeto. */
  let activeFile = $state('');
  let opening = $state(false);

  const inProject = $derived(source === 'project');
  const steps = $derived(trace?.steps ?? []);
  const step = $derived(steps[index]);
  const hasSteps = $derived(steps.length > 0);
  /** Arquivo da aba aberta, para breakpoints e erros (nulo fora de projetos). */
  const editorFile = $derived(inProject ? activeFile : null);
  const activeEntry = $derived(project?.files.find((f) => f.path === activeFile));
  const editorCode = $derived(
    !inProject
      ? code
      : !project
        ? ''
        : activeEntry?.content ?? `// ${activeFile}: arquivo grande demais para mostrar aqui`,
  );
  const showPosition = $derived(mode === 'trace' && hasSteps && !stale);
  const currentLine = $derived(
    showPosition && step && (!inProject || step.file === activeFile) ? step.line : null,
  );
  const previousStep = $derived(index > 0 ? steps[index - 1] : undefined);
  const previousLine = $derived(
    showPosition && previousStep && (!inProject || previousStep.file === activeFile) ? previousStep.line : null,
  );
  const editorBreakpoints = $derived(
    new Set(
      [...breakpoints]
        .filter((k) => k.slice(0, k.lastIndexOf(':')) === (editorFile ?? ''))
        .map((k) => Number(k.slice(k.lastIndexOf(':') + 1))),
    ),
  );
  const st = $derived(stats(step));
  const consoleText = $derived(trace ? stdoutUntil(trace.stdout, step?.stdout_len ?? trace.stdout.length) : '');
  const compileErrors = $derived(trace?.compile_errors ?? []);
  const errorsAndWarnings = $derived(
    mode === 'run'
      ? [...(runResult?.compile_errors ?? []), ...(runResult?.warnings ?? [])]
      : [...compileErrors, ...(trace?.warnings ?? [])],
  );
  const editorErrors = $derived(
    stale ? [] : inProject ? errorsAndWarnings.filter((e) => e.file === activeFile) : errorsAndWarnings,
  );
  /** Quantos erros (não avisos) cada arquivo do projeto tem. */
  const errorsByFile = $derived(
    errorsAndWarnings.reduce<Record<string, number>>((acc, e) => {
      if (e.level === 'error' && e.file) acc[e.file] = (acc[e.file] ?? 0) + 1;
      return acc;
    }, {}),
  );
  /** Algum passo tem um array: só então a aba Array aparece. */
  const hasArrays = $derived(steps.some((s) => findArrays(s).length > 0));
  /** Exemplos agrupados por seção da galeria, na ordem do servidor (capítulos do livro). */
  const gallery = $derived.by(() => {
    const groups: { title: string; examples: Example[] }[] = [];
    for (const ex of examples) {
      const title = ex.chapter ? `Capítulo ${ex.chapter}: ${ex.section}` : ex.section;
      const last = groups[groups.length - 1];
      if (last?.title === title) last.examples.push(ex);
      else groups.push({ title, examples: [ex] });
    }
    return groups;
  });

  /** Tipos de nó e campos de aresta, aprendidos no trace inteiro (aba Estruturas). */
  const schema = $derived(learnSchema(steps));
  const hasStructures = $derived(
    schema.edges.size > 0 && steps.some((s) => s.heap.some((o) => schema.edges.has(o.type ?? ''))),
  );

  /** Árvore de chamadas (aba Chamadas), do trace inteiro. */
  const callTree = $derived(buildCallTree(steps, trace?.returns));
  const hasCalls = $derived(hasCallTree(callTree));
  /** Algum passo tem um Vec<Vec<T>> ou [[T; N]; M]: aba Tabela. */
  const hasMatrix = $derived(steps.some((s) => findMatrices(s).length > 0));
  /** Algum passo tem um HashMap, HashSet ou BinaryHeap: aba Coleções. */
  const hasCollections = $derived(steps.some((s) => findCollections(s).length > 0));
  /** O programa tem structs ou enums: aba Tipos. */
  const hasTypes = $derived((trace?.types?.length ?? 0) > 0);
  /** O código de onde os tipos vêm (para a ordem deles) e de onde compilar com #[repr(C)]. */
  const typesCode = $derived(inProject ? (project?.files ?? []).map((f) => f.content ?? '').join('\n') : code);
  const reprSource = $derived(inProject ? (project ? { path: project.root, bin } : null) : { code });

  // Um trace novo sem arrays (ou sem estruturas): a aba some, então volta para Memória.
  $effect(() => {
    if ((tab === 'array' && !hasArrays) || (tab === 'estruturas' && !hasStructures) || (tab === 'chamadas' && !hasCalls) || (tab === 'tabela' && !hasMatrix) || (tab === 'colecoes' && !hasCollections) || (tab === 'tipos' && !hasTypes)) {
      tab = 'memoria';
    }
  });

  /** Código de uma linha (a visão de array procura comparações entre elementos). */
  function lineText(file: string | null | undefined, line: number): string {
    const text = inProject ? project?.files.find((f) => f.path === file)?.content ?? '' : code;
    return text.split('\n')[line - 1] ?? '';
  }

  const isBreak = (i: number) => {
    const key = stepKey(steps[i], inProject);
    return key !== null && breakpoints.has(key);
  };
  const breakpointSteps = $derived(steps.flatMap((_, i) => (isBreak(i) ? [i] : [])));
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

  // ---------------------------------------------------------- compartilhar

  /** Link gerado pelo Compartilhar (aparece num quadro com o endereço). */
  let shareUrl = $state<string | null>(null);
  let shareCopied = $state(false);
  /** Passo e aba de um link aberto, aplicados quando o passo a passo chegar. */
  let pendingShare = $state<{ step?: number; tab?: string } | null>(null);

  async function share() {
    const withStep = mode === 'trace' && trace !== null && !stale && steps.length > 0;
    const hash = await encodeShare({
      code,
      stdin,
      name: fileName,
      step: withStep ? index : undefined,
      tab: withStep ? tab : undefined,
    });
    shareUrl = `${location.origin}${location.pathname}${hash}`;
    shareCopied = false;
    try {
      await navigator.clipboard.writeText(shareUrl);
      shareCopied = true;
    } catch {
      /* sem acesso à área de transferência: o endereço fica no quadro para copiar */
    }
  }

  /** Abre um link de compartilhamento (#c=...), se a URL tiver um. */
  async function openShared(): Promise<boolean> {
    const state = await decodeShare(location.hash);
    if (!state) return false;
    history.replaceState(null, '', location.pathname + location.search);
    source = 'file';
    exampleName = '';
    fileName = state.name ?? 'compartilhado.rs';
    code = state.code;
    stdin = state.stdin;
    opHistory = [];
    clearResults();
    mode = 'trace';
    pendingShare = { step: state.step, tab: state.tab };
    await visualize();
    return true;
  }

  // Depois do passo a passo de um link aberto: o mesmo passo e a mesma aba.
  $effect(() => {
    if (!pendingShare || !trace || loading) return;
    const { step: at, tab: wanted } = pendingShare;
    pendingShare = null;
    if (at !== undefined) go(at);
    const available: Record<string, boolean> = {
      memoria: true,
      debugger: true,
      array: hasArrays,
      tabela: hasMatrix,
      colecoes: hasCollections,
      estruturas: hasStructures,
      chamadas: hasCalls,
      tipos: hasTypes,
    };
    if (wanted && available[wanted]) tab = wanted as typeof tab;
  });

  // ---------------------------------------------------------- imagem

  let panelEl: HTMLDivElement | undefined = $state();
  let exporting = $state(false);

  async function saveImage(format: ImageFormat) {
    if (!panelEl || exporting) return;
    exporting = true;
    error = null;
    try {
      await exportImage(panelEl, format, imageFileName(fileName, trace ? index : null, tab, format));
    } catch (e) {
      error = `Não foi possível exportar a imagem: ${(e as Error).message ?? e}`;
    } finally {
      exporting = false;
    }
  }

  onMount(() => {
    const shared = location.hash.startsWith('#c=');
    const onHash = () => {
      if (location.hash.startsWith('#c=')) openShared();
    };
    window.addEventListener('hashchange', onHash);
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
        if (shared) return;
        // Começa pelo primeiro exemplo que não pede entrada (o do cap. 2 lê do teclado).
        const first = list.find((e) => !e.stdin) ?? list[0];
        if (first) pickExample(first.name);
      })
      .catch((e: Error) => (error = e.message));
    // Projeto de `serve --project`, ou o último aberto, se a origem era projeto.
    let saved: string | null = null;
    let savedSource: string | null = null;
    try {
      saved = localStorage.getItem('rust-tutor-project');
      savedSource = localStorage.getItem('rust-tutor-source');
    } catch {
      /* sem armazenamento */
    }
    if (saved) projectPath = saved;
    if (shared) openShared();
    fetchHealth()
      .then((h) => {
        const initial = shared ? null : (h.project ?? (savedSource === 'project' ? saved : null));
        if (initial) {
          source = 'project';
          loadProject(initial);
        }
      })
      .catch(() => {
        /* o erro de conexão já aparece pela lista de exemplos */
      });
    return () => window.removeEventListener('hashchange', onHash);
  });

  // A aba do editor acompanha o arquivo do passo atual.
  $effect(() => {
    const file = step?.file;
    if (inProject && mode === 'trace' && file && project?.files.some((f) => f.path === file)) {
      activeFile = file;
    }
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
    fileName = `${name}.rs`;
    code = ex.code;
    stdin = ex.stdin;
    opHistory = [];
    clearResults();
  }

  function clearResults() {
    trace = null;
    runResult = null;
    stale = false;
    error = null;
    playing = false;
    breakpoints = new Set();
  }

  function setSource(next: 'file' | 'project') {
    if (source === next) return;
    source = next;
    clearResults();
    try {
      localStorage.setItem('rust-tutor-source', next);
    } catch {
      /* sem armazenamento */
    }
    if (next === 'project' && !project && projectPath.trim()) loadProject(projectPath);
  }

  // ---- arquivo: abrir, arrastar e baixar

  async function readFile(file: File) {
    if (file.size > MAX_FILE_BYTES) {
      error = `${file.name} tem ${Math.round(file.size / 1024)} KB; o limite é ${MAX_FILE_BYTES / 1024} KB.`;
      return;
    }
    const text = await file.text();
    source = 'file';
    code = text;
    fileName = file.name;
    exampleName = '';
    clearResults();
  }

  function onFilePicked(e: Event) {
    const input = e.currentTarget as HTMLInputElement;
    const file = input.files?.[0];
    if (file) readFile(file);
    input.value = ''; // permite abrir o mesmo arquivo de novo
  }

  function hasFiles(e: DragEvent) {
    return [...(e.dataTransfer?.types ?? [])].includes('Files');
  }

  function onDragOver(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dragging = true;
  }

  function onDragLeave(e: DragEvent) {
    const to = e.relatedTarget as Node | null;
    if (!to || !(e.currentTarget as HTMLElement).contains(to)) dragging = false;
  }

  function onDrop(e: DragEvent) {
    if (!hasFiles(e)) return;
    e.preventDefault();
    dragging = false;
    const files = [...(e.dataTransfer?.files ?? [])];
    const file = files.find((f) => f.name.endsWith('.rs')) ?? files[0];
    if (file) readFile(file);
  }

  function download() {
    const url = URL.createObjectURL(new Blob([code], { type: 'text/x-rust' }));
    const a = document.createElement('a');
    a.href = url;
    a.download = fileName.endsWith('.rs') ? fileName : `${fileName}.rs`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  }

  // ---- projeto Cargo

  /** Abre (ou relê) o projeto. Relendo o mesmo projeto, mantém aba, binário e breakpoints. */
  async function loadProject(path: string): Promise<boolean> {
    opening = true;
    error = null;
    try {
      const info = await openProject(path);
      const same = project?.root === info.root;
      if (same && project) {
        const before = new Map(project.files.map((f) => [f.path, f.content]));
        const changed =
          info.files.length !== project.files.length || info.files.some((f) => before.get(f.path) !== f.content);
        if (changed && (trace || runResult)) stale = true;
      } else {
        clearResults();
        activeFile = '';
      }
      if (!info.files.some((f) => f.path === activeFile)) activeFile = info.files[0]?.path ?? '';
      if (!info.bins.includes(bin)) bin = info.default_bin ?? '';
      project = info;
      projectPath = info.root;
      try {
        localStorage.setItem('rust-tutor-project', info.root);
      } catch {
        /* sem armazenamento */
      }
      return true;
    } catch (e) {
      error = (e as Error).message;
      return false;
    } finally {
      opening = false;
    }
  }

  /** Antes de compilar, relê os arquivos: o editor mostra o que vai ser executado. */
  async function refreshProject(): Promise<boolean> {
    if (!project) {
      error = 'Abra um projeto primeiro: digite a pasta e clique em Abrir.';
      return false;
    }
    if (!bin) {
      error = 'Este projeto não tem binário para executar (só biblioteca).';
      return false;
    }
    return loadProject(project.root);
  }

  async function execute() {
    if (inProject && !(await refreshProject())) return;
    loading = true;
    error = null;
    try {
      runResult = inProject && project ? await fetchProjectRun(project.root, bin, stdin) : await fetchRun(code, stdin);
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
    playing = false;
    if (inProject && !(await refreshProject())) return;
    loading = true;
    error = null;
    try {
      trace = inProject && project ? await fetchProjectTrace(project.root, bin, stdin) : await fetchTrace(code, stdin);
      index = 0;
      selectedFrame = 0;
      selected = null;
      stale = false;
      // Erro de compilação num projeto: abre o arquivo do primeiro erro.
      const first = trace.compile_errors.find((e) => e.level === 'error' && e.file);
      if (inProject && first?.file && project?.files.some((f) => f.path === first.file)) activeFile = first.file;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      loading = false;
    }
  }

  /** Operações declaradas no código (// rust-tutor: operacao ...), fora de projetos. */
  const opSpec = $derived(inProject ? null : parseOperations(code));
  /** Código antes de cada operação aplicada, para o Desfazer. */
  let opHistory = $state<string[]>([]);

  async function runOperation(opIndex: number, value: string) {
    if (!opSpec || loading) return;
    const op = opSpec.operations[opIndex];
    const applied = applyOperation(code, opSpec, op, value);
    opHistory = [...opHistory, code];
    code = applied.code;
    await visualize();
    // vai ao primeiro passo da chamada acrescentada
    const k = steps.findIndex((s) => s.frames[s.frames.length - 1]?.line === applied.line);
    if (k >= 0) go(k);
  }

  async function undoOperation() {
    if (!opHistory.length || loading) return;
    code = opHistory[opHistory.length - 1];
    opHistory = opHistory.slice(0, -1);
    await visualize();
    go(steps.length - 1);
  }

  function go(i: number) {
    index = Math.max(0, Math.min(i, steps.length - 1));
    selectedFrame = 0;
  }

  function toggleKey(key: string) {
    const next = new Set(breakpoints);
    if (next.has(key)) next.delete(key);
    else next.add(key);
    breakpoints = next;
  }

  function toggleBreakpoint(line: number) {
    toggleKey(breakpointKey(editorFile, line));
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
      if (isBreak(index)) playing = false;
    }, 700 / speed);
    return () => clearInterval(timer);
  });

  function onkeydown(e: KeyboardEvent) {
    if (area === 'ferramentas') return; // os atalhos são do passo a passo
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
      F8: () => go(continueTo(index, steps, breakpoints, inProject)),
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
        return `O programa entrou em pânico na linha ${t.panic?.line}${t.project && t.panic?.file ? ` de ${t.panic.file}` : ''}: ${t.panic?.message}`;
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
  {#if shareUrl}
    <div class="share-box" role="dialog" aria-label="Link de compartilhamento">
      <p>
        {shareCopied ? 'Link copiado.' : 'Copie o link abaixo.'}
        Quem abrir roda o mesmo código{trace && !stale ? ' e chega ao mesmo passo e à mesma aba' : ''}. O link aponta para
        este endereço, então a pessoa precisa do rust-tutor rodando nele.
        {#if shareUrl.length > LONG_LINK}<strong>O link é longo ({shareUrl.length} caracteres): alguns apps de mensagem cortam links assim; prefira mandar o arquivo .rs.</strong>{/if}
      </p>
      <input class="mono" readonly value={shareUrl} aria-label="Link" onfocus={(e) => (e.currentTarget as HTMLInputElement).select()} />
      <button
        class="btn"
        onclick={async () => {
          try {
            await navigator.clipboard.writeText(shareUrl ?? '');
            shareCopied = true;
          } catch {
            shareCopied = false;
          }
        }}>Copiar</button
      >
      <button class="btn" onclick={() => (shareUrl = null)}>Fechar</button>
    </div>
  {/if}

  <header class="top">
    <div class="brand">
      <span class="mark" aria-hidden="true"><i></i><i></i><i></i><i></i></span>
      <span class="name">rust-tutor</span>
    </div>
    <div class="modes area" role="radiogroup" aria-label="Área">
      <button role="radio" aria-checked={area === 'codigo'} class:on={area === 'codigo'} onclick={() => (area = 'codigo')}>Código</button>
      <button role="radio" aria-checked={area === 'ferramentas'} class:on={area === 'ferramentas'} onclick={() => (area = 'ferramentas')}>Ferramentas</button>
    </div>
    {#if area === 'ferramentas'}
      <div class="tool-tabs" role="tablist" aria-label="Ferramenta">
        {#each TOOLS as t (t.id)}
          <button role="tab" aria-selected={tool === t.id} class:active={tool === t.id} onclick={() => (tool = t.id)}>{t.label}</button>
        {/each}
      </div>
    {:else}
    <div class="modes" role="radiogroup" aria-label="Origem do código">
      <button role="radio" aria-checked={!inProject} class:on={!inProject} onclick={() => setSource('file')}>Arquivo</button>
      <button role="radio" aria-checked={inProject} class:on={inProject} onclick={() => setSource('project')}>Projeto Cargo</button>
    </div>
    {#if !inProject}
      <label class="field">
        <span class="visually-hidden">Exemplo</span>
        <select value={exampleName} onchange={(e) => pickExample((e.currentTarget as HTMLSelectElement).value)} disabled={!examples.length}>
          {#if !exampleName}<option value="">{fileName}</option>{/if}
          {#each gallery as group (group.title)}
            <optgroup label={group.title}>
              {#each group.examples as ex (ex.name)}
                <option value={ex.name} title={ex.title}>{ex.label}</option>
              {/each}
            </optgroup>
          {/each}
        </select>
      </label>
      <button class="btn" onclick={() => fileInput?.click()} title="Ou arraste um arquivo .rs para o editor">Abrir .rs</button>
      <button class="btn" onclick={download} title="Salvar o código do editor como {fileName}">Baixar</button>
      <button class="btn" onclick={share} title="Copiar um link com o código, a entrada, o passo e a aba">Compartilhar</button>
      <input type="file" accept=".rs,text/x-rust,text/plain" hidden bind:this={fileInput} onchange={onFilePicked} />
    {:else}
      <form
        class="project-form"
        onsubmit={(e) => {
          e.preventDefault();
          loadProject(projectPath);
        }}
      >
        <input
          class="path mono"
          bind:value={projectPath}
          placeholder="~/Projects/meu-projeto"
          aria-label="Pasta do projeto Cargo"
          title={projectPath}
          spellcheck="false"
          autocomplete="off"
        />
        <button class="btn" type="button" onclick={() => (pickingFolder = true)} disabled={opening} title="Navegar pelas pastas e escolher o projeto">Escolher…</button>
        <button class="btn" type="submit" disabled={opening || !projectPath.trim()}>{opening ? 'Abrindo…' : 'Abrir'}</button>
      </form>
      {#if pickingFolder}
        <FolderPicker
          start={projectPath}
          onpick={(p) => {
            projectPath = p;
            loadProject(p);
          }}
          onclose={() => (pickingFolder = false)}
        />
      {/if}
      {#if project}
        {#if project.bins.length > 1}
          <label class="field bin">
            <span class="visually-hidden">Binário</span>
            <select bind:value={bin}>
              {#each project.bins as b (b)}<option value={b}>{b}</option>{/each}
            </select>
          </label>
        {/if}
        <button class="btn" onclick={() => project && loadProject(project.root)} disabled={opening} title="Ler de novo os arquivos do disco">Recarregar</button>
      {/if}
    {/if}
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
    {/if}
    <div class="font" role="group" aria-label="Tamanho da fonte do editor">
      <button class="btn icon-btn" onclick={() => (fontSize = Math.max(11, fontSize - 1))} aria-label="Diminuir fonte">A−</button>
      <button class="btn icon-btn" onclick={() => (fontSize = Math.min(22, fontSize + 1))} aria-label="Aumentar fonte">A+</button>
    </div>
    <button
      class="btn"
      onclick={() => (theme = theme === 'dark' ? 'light' : 'dark')}
      aria-label={theme === 'dark' ? 'Usar tema claro' : 'Usar tema escuro'}
      title={theme === 'dark' ? 'Usar tema claro' : 'Usar tema escuro'}
    >
      {theme === 'dark' ? 'Claro' : 'Escuro'}
    </button>
  </header>

  {#if area === 'ferramentas'}
    <ToolsView
      {tool}
      code={editorCode}
      {fontSize}
      readonly={inProject}
      onchange={(c) => {
        if (inProject) return;
        code = c;
        if (trace || runResult) stale = true;
      }}
      {examples}
      onopenexample={(name) => {
        source = 'file';
        pickExample(name);
      }}
    />
  {:else}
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
        oncontinue={() => go(continueTo(index, steps, breakpoints, inProject))}
        onplay={() => (playing = !playing)}
        onspeed={(s) => (speed = s)}
      />
    </div>
  {/if}

  <main class="work">
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="left"
      ondragover={inProject ? undefined : onDragOver}
      ondragleave={inProject ? undefined : onDragLeave}
      ondrop={inProject ? undefined : onDrop}
    >
      {#if inProject && project}
        <div class="files">
          <div class="file-tabs" role="tablist" aria-label="Arquivos de {project.name}">
            {#each project.files as f (f.path)}
              <button
                role="tab"
                aria-selected={f.path === activeFile}
                class:active={f.path === activeFile}
                title={f.path}
                onclick={() => (activeFile = f.path)}
              >
                {#if showPosition && step?.file === f.path}<span class="here" aria-label="passo atual"></span>{/if}
                <span class="mono">{f.path.replace(/^src\//, '')}</span>
                {#if errorsByFile[f.path]}<span class="errs" aria-label="{errorsByFile[f.path]} erros">{errorsByFile[f.path]}</span>{/if}
              </button>
            {/each}
          </div>
          <p class="ro">Somente leitura: edite no seu editor e clique em Recarregar.</p>
        </div>
      {/if}
      <div class="editor-wrap">
        {#if inProject && !project}
          <div class="intro project-intro">
            <h1>Abra um projeto Cargo</h1>
            <p>Clique em "Escolher…" e navegue até a pasta do projeto (a que tem o <code>Cargo.toml</code>), ou digite o caminho acima e clique em Abrir. Os arquivos aparecem aqui em abas, e o passo a passo atravessa todos eles.</p>
            <p>O build fica num diretório próprio do rust-tutor, sem tocar no <code>target/</code> do projeto. Compilar roda o <code>build.rs</code> dele, se houver, como um <code>cargo build</code>.</p>
          </div>
        {:else}
          <Editor
            code={editorCode}
            {fontSize}
            readonly={inProject}
            current={currentLine}
            previous={previousLine}
            breakpoints={editorBreakpoints}
            errors={editorErrors}
            onchange={(c) => {
              if (inProject) return;
              code = c;
              if (trace || runResult) stale = true;
            }}
            ontogglebreakpoint={toggleBreakpoint}
            onsubmit={primary}
          />
        {/if}
      </div>
      {#if dragging}
        <div class="drop" aria-hidden="true">Solte o arquivo .rs para abrir</div>
      {/if}
      {#if stale}
        <p class="notice">
          {inProject ? 'Os arquivos mudaram no disco.' : 'O código mudou.'}
          {mode === 'run' ? 'Execute' : 'Visualize'} de novo para atualizar (Ctrl+Enter).
        </p>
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
          {#if inProject}
            <p>Clique em Visualizar: o projeto compila com o cargo e roda de verdade, e o passo a passo segue a execução de um arquivo para o outro. Os valores, endereços e bytes que aparecem aqui são os da execução.</p>
          {:else}
            <p>Escolha um exemplo, escreva um programa ou arraste um arquivo .rs para o editor, e clique em Visualizar. O programa roda de verdade: os valores, endereços e bytes que aparecem aqui são os da execução.</p>
          {/if}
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
        {:else if trace.ownership?.borrows === false}
          <div class="message" role="status">Os empréstimos não estão disponíveis neste trace ({trace.ownership.borrows_reason ?? 'o borrow checker não respondeu'}).</div>
        {/if}

        <div class="summary" aria-label="Resumo do passo">
          <span><strong>{st.frames}</strong> {st.frames === 1 ? 'frame' : 'frames'}</span>
          <span><strong>{st.variables}</strong> {st.variables === 1 ? 'variável' : 'variáveis'}</span>
          <span><strong>{st.stackBytes}</strong> bytes na stack</span>
          <span><strong>{st.heapObjects}</strong> {st.heapObjects === 1 ? 'objeto' : 'objetos'} no heap, <strong>{st.heapBytes}</strong> bytes</span>
        </div>

        {#if opSpec}
          <OperationsBar spec={opSpec} busy={loading} canUndo={opHistory.length > 0} onapply={runOperation} onundo={undoOperation} />
        {/if}

        <div class="tabs-row">
        <div class="tabs" role="tablist">
          <button role="tab" aria-selected={tab === 'memoria'} class:active={tab === 'memoria'} onclick={() => (tab = 'memoria')}>Memória</button>
          <button role="tab" aria-selected={tab === 'debugger'} class:active={tab === 'debugger'} onclick={() => (tab = 'debugger')}>Debugger</button>
          {#if hasArrays}
            <button role="tab" aria-selected={tab === 'array'} class:active={tab === 'array'} onclick={() => (tab = 'array')}>Array</button>
          {/if}
          {#if hasMatrix}
            <button role="tab" aria-selected={tab === 'tabela'} class:active={tab === 'tabela'} onclick={() => (tab = 'tabela')}>Tabela</button>
          {/if}
          {#if hasCollections}
            <button role="tab" aria-selected={tab === 'colecoes'} class:active={tab === 'colecoes'} onclick={() => (tab = 'colecoes')}>Coleções</button>
          {/if}
          {#if hasStructures}
            <button role="tab" aria-selected={tab === 'estruturas'} class:active={tab === 'estruturas'} onclick={() => (tab = 'estruturas')}>Estruturas</button>
          {/if}
          {#if hasCalls}
            <button role="tab" aria-selected={tab === 'chamadas'} class:active={tab === 'chamadas'} onclick={() => (tab = 'chamadas')}>Chamadas</button>
          {/if}
          {#if hasTypes}
            <button role="tab" aria-selected={tab === 'tipos'} class:active={tab === 'tipos'} onclick={() => (tab = 'tipos')}>Tipos</button>
          {/if}
        </div>
          <div class="export" role="group" aria-label="Exportar a aba como imagem">
            <span>{exporting ? 'Exportando…' : 'Imagem'}</span>
            <button class="btn small" onclick={() => saveImage('png')} disabled={exporting} title="Baixar a aba aberta como PNG, para slides e mensagens">PNG</button>
            <button class="btn small" onclick={() => saveImage('svg')} disabled={exporting} title="Baixar a aba aberta como SVG, vetorial, para editar">SVG</button>
          </div>
        </div>

        <div class="panel" bind:this={panelEl}>
          {#if tab === 'memoria'}
            <MemoryView {step} {selected} showFiles={inProject} onselect={(k) => (selected = selected === k ? null : k)} />
          {:else if tab === 'array' && hasArrays}
            <ArrayView {steps} {index} {lineText} />
          {:else if tab === 'estruturas' && hasStructures}
            <StructureView {steps} {index} {schema} />
          {:else if tab === 'tabela' && hasMatrix}
            <MatrixView {steps} {index} {lineText} />
          {:else if tab === 'colecoes' && hasCollections}
            <CollectionsView {steps} {index} />
          {:else if tab === 'chamadas' && hasCalls}
            <CallTreeView tree={callTree} {steps} {index} onseek={go} />
          {:else if tab === 'tipos' && hasTypes && trace}
            <TypesView {trace} {index} code={typesCode} {reprSource} />
          {:else}
            <DebuggerView
              {step}
              {selectedFrame}
              {breakpoints}
              showFiles={inProject}
              onselectframe={(i) => (selectedFrame = i)}
              onremovebreakpoint={toggleKey}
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
  {/if}
</div>

<style>
  .app {
    height: 100%;
    display: flex;
    flex-direction: column;
  }
  .tool-tabs {
    display: flex;
    gap: 0.15rem;
  }
  .tool-tabs button {
    height: 2rem;
    padding: 0 0.85rem;
    border: none;
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--ink-soft);
    font-weight: 600;
  }
  .tool-tabs button.active {
    color: var(--ink);
    border-bottom-color: var(--ink);
  }
  .top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.6rem 0.75rem;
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
  @media (max-width: 1500px) {
    .version {
      display: none;
    }
  }
  .field.bin select {
    min-width: 0;
    max-width: 10rem;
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
    position: relative;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    border-right: 1px solid var(--rule);
  }
  .left > :global(*) {
    flex: none;
  }
  .left > .editor-wrap {
    flex: 1 1 auto;
    min-height: 0;
    min-width: 0;
    overflow: hidden;
  }
  .files {
    border-bottom: 1px solid var(--rule);
    background: var(--surface);
  }
  .file-tabs {
    display: flex;
    overflow-x: auto;
    scrollbar-width: thin;
  }
  .file-tabs button {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 0.4rem;
    padding: 0.45rem 0.8rem;
    border: none;
    border-right: 1px solid var(--rule-soft);
    border-bottom: 2px solid transparent;
    background: none;
    color: var(--ink-soft);
    font-size: var(--fs-0);
  }
  .file-tabs button.active {
    color: var(--ink);
    border-bottom-color: var(--ink);
    background: var(--paper);
  }
  .here {
    width: 7px;
    height: 7px;
    background: var(--ink);
    transform: rotate(45deg);
  }
  .errs {
    min-width: 1.1rem;
    padding: 0 0.3rem;
    border-radius: 0.6rem;
    background: var(--danger);
    color: var(--paper);
    font-size: 0.7rem;
    font-weight: 700;
    text-align: center;
  }
  .ro {
    margin: 0;
    padding: 0.25rem 0.8rem 0.35rem;
    border-top: 1px solid var(--rule-soft);
    color: var(--ink-soft);
    font-size: 0.75rem;
  }
  .project-intro code {
    font-family: var(--font-code);
    font-size: 0.9em;
  }
  .drop {
    position: absolute;
    inset: 0.75rem;
    display: grid;
    place-items: center;
    border: 2px dashed var(--ink);
    background: color-mix(in srgb, var(--paper) 88%, transparent);
    font-weight: 700;
    pointer-events: none;
  }
  .project-form {
    display: inline-flex;
    gap: 0.4rem;
  }
  .path {
    height: 2rem;
    width: 14rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--surface);
    color: var(--ink);
    padding: 0 0.5rem;
    font-size: 0.85rem;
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
  .tabs-row {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: 0.5rem;
    border-bottom: 1px solid var(--rule);
  }
  .tabs-row .tabs {
    border-bottom: none;
  }
  .export {
    display: flex;
    align-items: center;
    gap: 0.3rem;
    padding: 0 0.75rem 0.35rem 0;
    font-size: var(--fs-0);
    color: var(--ink-soft);
  }
  .btn.small {
    height: 1.75rem;
    padding: 0 0.55rem;
    font-size: var(--fs-0);
  }
  .share-box {
    display: grid;
    grid-template-columns: 1fr auto auto;
    gap: 0.4rem 0.6rem;
    align-items: center;
    padding: 0.6rem 1rem;
    background: var(--oxide-soft);
    border-bottom: 1px solid var(--oxide);
  }
  .share-box p {
    grid-column: 1 / -1;
    margin: 0;
    font-size: var(--fs-1);
  }
  .share-box input {
    min-width: 0;
    height: 2rem;
    padding: 0 0.5rem;
    border: 1px solid var(--rule);
    border-radius: var(--radius-control);
    background: var(--paper);
    color: var(--ink);
    font-size: var(--fs-0);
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
