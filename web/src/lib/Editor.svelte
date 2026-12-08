<script lang="ts">
  // Editor CodeMirror 6 com destaque de Rust, breakpoints na margem, a linha que vai
  // executar (forte) e a que acabou de executar (fraca), e os erros do rustc.
  import { onMount } from 'svelte';
  import { Compartment, EditorState, RangeSet, StateEffect, StateField, Transaction, type Extension } from '@codemirror/state';
  import { Decoration, EditorView, GutterMarker, gutter, keymap, lineNumbers, type DecorationSet } from '@codemirror/view';
  import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
  import { HighlightStyle, bracketMatching, indentOnInput, syntaxHighlighting } from '@codemirror/language';
  import { tags as t } from '@lezer/highlight';
  import { lintGutter, setDiagnostics, type Diagnostic } from '@codemirror/lint';
  import { rust } from '@codemirror/lang-rust';
  import type { CompileError } from './types';

  interface Props {
    code: string;
    current: number | null;
    previous: number | null;
    breakpoints: Set<number>;
    errors: CompileError[];
    fontSize: number;
    /** Arquivos de projeto: só leitura (o usuário edita no editor dele). */
    readonly?: boolean;
    onchange: (code: string) => void;
    ontogglebreakpoint: (line: number) => void;
    /** Ctrl+Enter (Cmd+Enter no Mac). */
    onsubmit: () => void;
  }

  let { code, current, previous, breakpoints, errors, fontSize, readonly = false, onchange, ontogglebreakpoint, onsubmit }: Props = $props();

  const editable = new Compartment();
  const editableConfig = (ro: boolean) => [EditorState.readOnly.of(ro), EditorView.editable.of(!ro)];

  let host: HTMLDivElement;
  let view: EditorView | undefined;

  // ---- linha atual e anterior
  const setLines = StateEffect.define<{ current: number | null; previous: number | null }>();
  const lineField = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update(deco, tr) {
      deco = deco.map(tr.changes);
      for (const e of tr.effects) {
        if (!e.is(setLines)) continue;
        const marks = [];
        const doc = tr.state.doc;
        const { current, previous } = e.value;
        if (previous && previous !== current && previous <= doc.lines) {
          marks.push(Decoration.line({ class: 'cm-line-previous' }).range(doc.line(previous).from));
        }
        if (current && current <= doc.lines) {
          marks.push(Decoration.line({ class: 'cm-line-current' }).range(doc.line(current).from));
        }
        deco = Decoration.set(marks, true);
      }
      return deco;
    },
    provide: (f) => EditorView.decorations.from(f),
  });

  // ---- breakpoints
  class BreakpointMarker extends GutterMarker {
    toDOM() {
      const el = document.createElement('span');
      el.className = 'cm-breakpoint-dot';
      el.setAttribute('aria-label', 'breakpoint');
      return el;
    }
  }
  const breakpointMarker = new BreakpointMarker();
  const setBreakpoints = StateEffect.define<Set<number>>();
  const breakpointField = StateField.define<RangeSet<GutterMarker>>({
    create: () => RangeSet.empty,
    update(set, tr) {
      set = set.map(tr.changes);
      for (const e of tr.effects) {
        if (!e.is(setBreakpoints)) continue;
        const doc = tr.state.doc;
        const lines = [...e.value].filter((l) => l <= doc.lines).sort((a, b) => a - b);
        set = RangeSet.of(lines.map((l) => breakpointMarker.range(doc.line(l).from)));
      }
      return set;
    },
  });

  const breakpointGutter: Extension = [
    breakpointField,
    gutter({
      class: 'cm-breakpoint-gutter',
      markers: (v) => v.state.field(breakpointField),
      initialSpacer: () => breakpointMarker,
      domEventHandlers: {
        mousedown(v, line) {
          ontogglebreakpoint(v.state.doc.lineAt(line.from).number);
          return true;
        },
      },
    }),
  ];

  // Cores de sintaxe por variáveis CSS, para funcionar nos dois temas (app.css).
  const highlight = HighlightStyle.define([
    { tag: [t.keyword, t.controlKeyword, t.definitionKeyword, t.modifier, t.self], color: 'var(--syn-keyword)', fontWeight: '600' },
    { tag: [t.string, t.character, t.special(t.string)], color: 'var(--syn-string)' },
    { tag: [t.number, t.bool, t.atom], color: 'var(--syn-number)' },
    { tag: [t.comment, t.lineComment, t.blockComment], color: 'var(--syn-comment)', fontStyle: 'italic' },
    { tag: [t.typeName, t.className, t.namespace], color: 'var(--syn-type)' },
    { tag: [t.function(t.variableName), t.function(t.propertyName), t.macroName], color: 'var(--syn-function)' },
    { tag: [t.operator, t.punctuation, t.bracket], color: 'var(--ink-soft)' },
    { tag: t.invalid, color: 'var(--danger)' },
  ]);

  const theme = EditorView.theme({
    '&': { height: '100%', fontSize: 'var(--code-size, 14px)', backgroundColor: 'var(--surface)', color: 'var(--ink)' },
    '.cm-scroller': { fontFamily: 'var(--font-code)', lineHeight: '1.6', fontVariantLigatures: 'none' },
    '.cm-content': { caretColor: 'var(--ink)' },
    '.cm-gutters': { backgroundColor: 'var(--surface)', color: 'var(--rule)', border: 'none', borderRight: '1px solid var(--rule-soft)' },
    '.cm-activeLineGutter': { backgroundColor: 'transparent' },
    '.cm-line-current': { backgroundColor: 'var(--current)', boxShadow: 'inset 3px 0 0 var(--ink)' },
    '.cm-line-previous': { backgroundColor: 'var(--previous)' },
    '.cm-breakpoint-gutter': { width: '18px', cursor: 'pointer' },
    '.cm-breakpoint-gutter .cm-gutterElement': { display: 'flex', alignItems: 'center', justifyContent: 'center' },
    '.cm-breakpoint-dot': { display: 'inline-block', width: '9px', height: '9px', borderRadius: '50%', background: 'var(--danger)' },
    '&.cm-focused': { outline: 'none' },
    '.cm-selectionBackground, &.cm-focused .cm-selectionBackground': { backgroundColor: 'var(--oxide-soft) !important' },
  });

  function toDiagnostics(state: EditorState, list: CompileError[]): Diagnostic[] {
    const doc = state.doc;
    return list
      .filter((e) => e.line !== null && e.line <= doc.lines)
      .map((e) => {
        const line = doc.line(e.line!);
        const from = Math.min(line.from + Math.max((e.column ?? 1) - 1, 0), line.to);
        let to = line.to;
        if (e.end_line === e.line && e.end_column) to = Math.min(line.from + e.end_column - 1, line.to);
        return {
          from,
          to: Math.max(to, from),
          severity: e.level === 'warning' ? 'warning' : 'error',
          message: (e.code ? `${e.code}: ` : '') + e.message + (e.label ? `\n${e.label}` : ''),
        } satisfies Diagnostic;
      });
  }

  onMount(() => {
    view = new EditorView({
      parent: host,
      state: EditorState.create({
        doc: code,
        extensions: [
          breakpointGutter,
          lineNumbers(),
          lintGutter(),
          history(),
          indentOnInput(),
          bracketMatching(),
          syntaxHighlighting(highlight),
          rust(),
          keymap.of([{ key: 'Mod-Enter', run: () => (onsubmit(), true) }, ...defaultKeymap, ...historyKeymap, indentWithTab]),
          lineField,
          editable.of(editableConfig(readonly)),
          theme,
          EditorView.contentAttributes.of({ 'aria-label': 'Código Rust' }),
          EditorView.updateListener.of((u) => {
            if (u.docChanged) onchange(u.state.doc.toString());
          }),
        ],
      }),
    });
    return () => view?.destroy();
  });

  // Código trocado por fora (exemplo, arquivo aberto, aba do projeto): substitui o
  // documento, fora do histórico (Ctrl+Z não volta para o arquivo anterior).
  $effect(() => {
    const text = code;
    if (view && view.state.doc.toString() !== text) {
      view.dispatch({
        changes: { from: 0, to: view.state.doc.length, insert: text },
        annotations: Transaction.addToHistory.of(false),
      });
    }
  });

  $effect(() => {
    const ro = readonly;
    view?.dispatch({ effects: editable.reconfigure(editableConfig(ro)) });
  });

  $effect(() => {
    const value = { current, previous };
    view?.dispatch({ effects: setLines.of(value) });
    if (view && current) {
      const line = view.state.doc.line(Math.min(current, view.state.doc.lines));
      view.dispatch({ effects: EditorView.scrollIntoView(line.from, { y: 'nearest', yMargin: 48 }) });
    }
  });

  $effect(() => {
    const set = breakpoints;
    view?.dispatch({ effects: setBreakpoints.of(set) });
  });

  $effect(() => {
    const list = errors;
    if (view) view.dispatch(setDiagnostics(view.state, toDiagnostics(view.state, list)));
  });
</script>

<div class="editor" bind:this={host} style:--code-size="{fontSize}px"></div>

<style>
  .editor {
    height: 100%;
    min-height: 0;
    overflow: hidden;
  }
</style>
