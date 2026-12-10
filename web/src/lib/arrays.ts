// Visão de array: acha os arrays de um passo, os índices que apontam para eles e
// conta trocas, escritas e comparações ao longo do trace. Tudo sai do trace que já
// existe; o traçador não sabe nada sobre essa visão.

import { elementValues, heapById, parseBytes, decodePrimitive } from './format';
import type { Frame, HeapObject, Step, Variable } from './types';

export interface ArrayCandidate {
  /** Identidade estável entre passos: o id do objeto do heap ou a variável da stack. */
  key: string;
  /** Nomes das variáveis que levam a ele ("numeros", "v"), da mais recente para a mais antiga. */
  names: string[];
  values: string[];
  /** Todos os valores são números: dá para desenhar barras. */
  numeric: boolean;
  /** Frame (contado de baixo, main = 0) mais recente que enxerga o array: dele vêm os índices. */
  frameFromBottom: number;
}

export interface IndexPointer {
  name: string;
  value: number;
}

/** Nomes comuns de índices: inteiros com sinal só entram com um desses nomes (usize entra sempre). */
const INDEX_NAMES = new Set([
  'i', 'j', 'k', 'l', 'r', 'lo', 'hi', 'mid', 'meio', 'left', 'right', 'esq', 'dir', 'start', 'end',
  'inicio', 'fim', 'idx', 'index', 'indice', 'pos', 'p', 'q', 'a', 'b', 'low', 'high', 'top', 'base',
]);
const MAX_ELEMENTS = 64;

function isNumber(text: string): boolean {
  return text.trim() !== '' && Number.isFinite(Number(text));
}

/** Arrays visíveis no passo: buffers de Vec, fatias, VecDeque e arrays `[T; N]` na stack. */
export function findArrays(step: Step | undefined): ArrayCandidate[] {
  if (!step) return [];
  const heap = heapById(step.heap);
  const total = step.frames.length;
  const found = new Map<string, ArrayCandidate>();

  const add = (key: string, name: string, values: string[], fromBottom: number) => {
    // Um vetor só de ponteiros (o Vec externo de um Vec<Vec<T>>, com os
    // cabeçalhos das linhas) não diz nada como fileira de caixas: a aba Tabela
    // mostra esse caso.
    if (values.length > 0 && values.every((x) => x.startsWith('→'))) return;
    const existing = found.get(key);
    if (existing) {
      if (!existing.names.includes(name)) existing.names.push(name);
      existing.frameFromBottom = Math.max(existing.frameFromBottom, fromBottom);
      return;
    }
    found.set(key, {
      key,
      names: [name],
      values,
      numeric: values.length > 0 && values.every(isNumber),
      frameFromBottom: fromBottom,
    });
  };

  // frames[0] é o mais recente: percorrendo nessa ordem, os nomes saem do mais recente
  step.frames.forEach((frame, fi) => {
    const fromBottom = total - 1 - fi;
    for (const v of frame.locals) {
      for (const seg of v.layout?.segments ?? []) {
        const t = seg.points_to;
        if (!t || (t.kind !== 'heap' && t.kind !== 'static')) continue;
        if (t.size !== undefined && t.size < (heap.get(t.id)?.size ?? 0)) continue; // aponta só um elemento
        const obj = heap.get(t.id);
        const values = obj ? bufferValues(obj) : null;
        if (values) add(`o:${obj!.id}`, v.name, values, fromBottom);
      }
      const inline = stackArrayValues(v);
      if (inline) add(`s:${fromBottom}:${v.name}`, v.name, inline, fromBottom);
    }
  });
  return [...found.values()];
}

function bufferValues(obj: HeapObject): string[] | null {
  if (!['Vec', 'slice', 'VecDeque'].includes(obj.collection ?? '') || obj.text !== undefined) return null;
  if ((obj.len ?? 0) === 0 || (obj.len ?? 0) > MAX_ELEMENTS) return null;
  return elementValues(obj);
}

/** Array `[T; N]` guardado na própria variável: um valor por segmento "[i]". */
function stackArrayValues(v: Variable): string[] | null {
  if (!v.type?.startsWith('[') || !v.layout) return null;
  const bytes = parseBytes(v.bytes);
  const items = v.layout.segments.filter((s) => /^\[\d+\]$/.test(s.path) && s.role === 'data' && !s.pointer);
  if (items.length === 0 || items.length > MAX_ELEMENTS) return null;
  const values = items.map((s) => decodePrimitive(s.type, bytes.slice(s.offset, s.offset + s.size)));
  return values.every((x) => x !== null) ? (values as string[]) : null;
}

/**
 * Linhas da função que contém `line`: sobe até a linha do `fn` e desce até a
 * próxima. Aproximação pelo texto, que basta para achar os acessos `v[i]`.
 */
export function functionLines(lineText: (line: number) => string, line: number, max = 400): string[] {
  const isFn = (text: string) => /^\s*(pub(\([^)]*\))?\s+)?(const\s+|async\s+|unsafe\s+)*fn\s/.test(text);
  let start = line;
  while (start > 1 && line - start < max && !isFn(lineText(start))) start--;
  const lines = [lineText(start)];
  for (let k = start + 1; k - start < max; k++) {
    const text = lineText(k);
    if (text === undefined || isFn(text)) break;
    lines.push(text);
    if (text === '' && lineText(k + 1) === '' && lineText(k + 2) === '') break;
  }
  return lines;
}

/**
 * Nomes usados como posição de algum dos nomes do array: dentro de `nome[...]`
 * (`texto[i + j]` → i, j) e nos argumentos de `nome.swap(a, b)`. Comentários
 * não contam.
 */
export function indexNames(lines: string[], arrayNames: string[]): Set<string> | null {
  const out = new Set<string>();
  let indexed = false;
  const code = lines.map((t) => t.replace(/\/\/.*$/, ''));
  for (const name of arrayNames) {
    const id = name.replace(/\W/g, '');
    const re = new RegExp(`\\b${id}\\s*\\[([^\\]]*)\\]|\\b${id}\\.swap\\(([^)]*)\\)`, 'g');
    for (const text of code) {
      for (const m of text.matchAll(re)) {
        indexed = true;
        for (const word of (m[1] ?? m[2]).matchAll(/[A-Za-z_]\w*/g)) out.add(word[0]);
      }
    }
  }
  return indexed ? out : null;
}

/**
 * Índices que apontam para o array: inteiros do frame que o enxerga, dentro de
 * [0, len]. Com `uses` (os nomes que aparecem dentro de `v[...]` na função),
 * só esses: em `texto[i] != padrao[j]`, o i é do texto e o j, do padrão.
 */
export function findPointers(step: Step | undefined, array: ArrayCandidate, uses: Set<string> | null = null): IndexPointer[] {
  if (!step) return [];
  const frame: Frame | undefined = step.frames[step.frames.length - 1 - array.frameFromBottom];
  if (!frame) return [];
  const pointers: IndexPointer[] = [];
  for (const v of frame.locals) {
    const type = v.type ?? '';
    const integer = /^(u|i)(8|16|32|64|128|size)$/.test(type);
    if (!integer || (type !== 'usize' && !INDEX_NAMES.has(v.name))) continue;
    if (array.names.includes(v.name)) continue;
    if (uses && !uses.has(v.name)) continue;
    const text = decodePrimitive(type, parseBytes(v.bytes));
    const value = text === null ? NaN : Number(text);
    if (Number.isInteger(value) && value >= 0 && value <= array.values.length) {
      pointers.push({ name: v.name, value });
    }
  }
  return pointers.sort((a, b) => a.value - b.value || a.name.localeCompare(b.name));
}

/** Posições que mudaram em relação ao passo anterior (as novas, num push, também contam). */
export function changedPositions(before: string[] | undefined, after: string[]): number[] {
  if (!before) return [];
  return after.flatMap((value, i) => (before[i] !== value ? [i] : []));
}

export interface ArrayStats {
  comparisons: number;
  swaps: number;
  writes: number;
}

// `v[j] > v[j + 1]`, `alvo < v[meio]`: uma comparação com um elemento indexado
const COMPARISON = /\]\s*(<=|>=|==|!=|<(?![<=-])|>(?![>=]))|(<=|>=|==|!=|[^<\-=]<|[^>\-=]>)\s*[A-Za-z_][\w.]*\s*\[/;

/**
 * Contadores do começo do trace até o passo `upTo`, para o array `key`.
 * `lineText(file, line)` devolve o código de uma linha (para achar comparações).
 */
export function arrayStats(
  steps: Step[],
  upTo: number,
  key: string,
  lineText: (file: string | null | undefined, line: number) => string,
): ArrayStats {
  const stats: ArrayStats = { comparisons: 0, swaps: 0, writes: 0 };
  let previous: string[] | undefined;
  for (let i = 0; i <= upTo && i < steps.length; i++) {
    const step = steps[i];
    const current = findArrays(step).find((a) => a.key === key);
    if (current && previous) {
      const changed = changedPositions(previous, current.values).filter((p) => p < previous!.length);
      stats.writes += changed.length;
      if (changed.length === 2) {
        const [a, b] = changed;
        if (current.values[a] === previous[b] && current.values[b] === previous[a]) stats.swaps += 1;
      }
    }
    // a linha do passo anterior acabou de rodar: se ela compara elementos, conta uma
    if (i > 0 && current) {
      const ran = steps[i - 1];
      if (ran.line !== null && COMPARISON.test(lineText(ran.file, ran.line))) stats.comparisons += 1;
    }
    if (current) previous = current.values;
  }
  return stats;
}
