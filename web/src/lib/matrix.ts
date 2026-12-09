// Visão de tabela: um Vec<Vec<T>> (ou um array [[T; N]; M]) desenhado como grade,
// como a tabela de uma programação dinâmica. Os índices de linha e de coluna saem
// das variáveis do frame que enxerga a tabela (i, j, linha, coluna...).

import { decodePrimitive, elementValues, heapById, parseBytes } from './format';
import type { HeapObject, Step, Variable } from './types';

export interface Matrix {
  /** Identidade estável entre passos: o id do objeto externo ou a variável da stack. */
  key: string;
  names: string[];
  rows: string[][];
  cols: number;
  /** Todas as células são números (uma tabela de DP, não uma grade de caracteres). */
  numeric: boolean;
  /** Frame (contado de baixo) mais recente que enxerga a tabela. */
  frameFromBottom: number;
}

export interface MatrixPointers {
  rows: { name: string; value: number }[];
  cols: { name: string; value: number }[];
}

const MAX_ROWS = 40;
const MAX_COLS = 40;
const ROW_NAMES = new Set(['i', 'linha', 'lin', 'l', 'r', 'row', 'y']);
const COL_NAMES = new Set(['j', 'coluna', 'col', 'c', 'x', 'w', 'k', 'cap', 'peso']);

/** Linhas de um Vec<Vec<T>>: o objeto externo aponta para um buffer por elemento. */
function heapRows(outer: HeapObject, heap: Map<string, HeapObject>): string[][] | null {
  if (outer.collection !== 'Vec' && outer.collection !== 'slice') return null;
  const n = outer.len ?? 0;
  if (n === 0 || n > MAX_ROWS) return null;
  const rows: string[][] = [];
  for (let k = 0; k < n; k++) {
    const seg = outer.layout?.segments.find((s) => s.path.startsWith(`[${k}].`) && s.points_to);
    const t = seg?.points_to;
    if (!t) return null;
    if (t.kind === 'empty') {
      rows.push([]);
      continue;
    }
    if (t.kind !== 'heap') return null;
    const inner = heap.get(t.id);
    if (!inner || !['Vec', 'slice'].includes(inner.collection ?? '') || (inner.len ?? 0) > MAX_COLS) return null;
    const values = elementValues(inner);
    if (!values) return null;
    rows.push(values);
  }
  return rows;
}

/** Linhas de um array [[T; N]; M] guardado na variável (segmentos "[i].[j]"). */
function stackRows(v: Variable): string[][] | null {
  if (!v.type?.startsWith('[[') || !v.layout) return null;
  const bytes = parseBytes(v.bytes);
  const rows: string[][] = [];
  for (const s of v.layout.segments) {
    const m = /^\[(\d+)\]\.\[(\d+)\]$/.exec(s.path);
    if (!m || s.role !== 'data' || s.pointer) continue;
    const [r, c] = [Number(m[1]), Number(m[2])];
    const value = decodePrimitive(s.type, bytes.slice(s.offset, s.offset + s.size));
    if (value === null) return null;
    (rows[r] ??= [])[c] = value;
  }
  if (rows.length === 0 || rows.length > MAX_ROWS) return null;
  return rows;
}

export function findMatrices(step: Step | undefined): Matrix[] {
  if (!step) return [];
  const heap = heapById(step.heap);
  const total = step.frames.length;
  const found = new Map<string, Matrix>();
  const add = (key: string, name: string, rows: string[][], fromBottom: number) => {
    const known = found.get(key);
    if (known) {
      if (!known.names.includes(name)) known.names.push(name);
      known.frameFromBottom = Math.max(known.frameFromBottom, fromBottom);
      return;
    }
    const numeric = rows.every((r) => r.every((v) => v.trim() !== '' && Number.isFinite(Number(v))));
    found.set(key, { key, names: [name], rows, cols: Math.max(0, ...rows.map((r) => r.length)), numeric, frameFromBottom: fromBottom });
  };
  step.frames.forEach((frame, fi) => {
    const fromBottom = total - 1 - fi;
    for (const v of frame.locals) {
      for (const seg of v.layout?.segments ?? []) {
        const t = seg.points_to;
        if (!t || t.kind !== 'heap') continue;
        const outer = heap.get(t.id);
        const rows = outer ? heapRows(outer, heap) : null;
        if (rows) add(`o:${outer!.id}`, v.name, rows, fromBottom);
      }
      const inline = stackRows(v);
      if (inline) add(`s:${fromBottom}:${v.name}`, v.name, inline, fromBottom);
    }
  });
  return [...found.values()];
}

/** Índices de linha e de coluna: inteiros do frame que enxerga a tabela, pelos nomes. */
export function matrixPointers(step: Step | undefined, m: Matrix): MatrixPointers {
  const out: MatrixPointers = { rows: [], cols: [] };
  const frame = step?.frames[step.frames.length - 1 - m.frameFromBottom];
  if (!frame) return out;
  for (const v of frame.locals) {
    if (!/^(u|i)(8|16|32|64|128|size)$/.test(v.type ?? '')) continue;
    const text = decodePrimitive(v.type, parseBytes(v.bytes));
    const value = text === null ? NaN : Number(text);
    if (!Number.isInteger(value) || value < 0) continue;
    if (ROW_NAMES.has(v.name) && value < m.rows.length) out.rows.push({ name: v.name, value });
    else if (COL_NAMES.has(v.name) && value < m.cols) out.cols.push({ name: v.name, value });
  }
  return out;
}

/** Células que mudaram em relação ao passo anterior ("linha,coluna"). */
export function changedCells(before: Matrix | undefined, after: Matrix): Set<string> {
  const out = new Set<string>();
  after.rows.forEach((row, r) =>
    row.forEach((value, c) => {
      if (before && before.rows[r]?.[c] !== value) out.add(`${r},${c}`);
    }),
  );
  return out;
}

/** Inteiros do frame que enxerga a tabela, pelo nome (para avaliar `dp[i - 1][j]`). */
export function integerVars(step: Step | undefined, m: Matrix): Map<string, number> {
  const out = new Map<string, number>();
  const frame = step?.frames[step.frames.length - 1 - m.frameFromBottom];
  for (const v of frame?.locals ?? []) {
    if (!/^(u|i)(8|16|32|64|128|size)$/.test(v.type ?? '')) continue;
    const text = decodePrimitive(v.type, parseBytes(v.bytes));
    if (text !== null && Number.isInteger(Number(text))) out.set(v.name, Number(text));
  }
  return out;
}

/** Valor de um índice simples: nomes, números, + e - (`i - 1`, `j + 1`, `n`). */
function evalIndex(expr: string, vars: Map<string, number>): number | null {
  const tokens = expr.replace(/\s+/g, '').match(/[+-]|[A-Za-z_]\w*|\d+/g);
  if (!tokens || tokens.join('') !== expr.replace(/\s+/g, '')) return null;
  let total = 0;
  let sign = 1;
  let expectTerm = true;
  for (const t of tokens) {
    if (t === '+' || t === '-') {
      if (expectTerm) return null;
      sign = t === '+' ? 1 : -1;
      expectTerm = true;
      continue;
    }
    const value = /^\d+$/.test(t) ? Number(t) : vars.get(t);
    if (value === undefined || !expectTerm) return null;
    total += sign * value;
    expectTerm = false;
  }
  return expectTerm ? null : total;
}

/** Células citadas na linha do código (`dp[i - 1][j - 1]`), com os índices de agora. */
export function referencedCells(line: string, names: string[], vars: Map<string, number>): Set<string> {
  const out = new Set<string>();
  for (const name of names) {
    const re = new RegExp(`\\b${name.replace(/[^\w]/g, '')}\\[([^\\[\\]]+)\\]\\[([^\\[\\]]+)\\]`, 'g');
    for (const m of line.matchAll(re)) {
      const r = evalIndex(m[1], vars);
      const c = evalIndex(m[2], vars);
      if (r !== null && c !== null) out.add(`${r},${c}`);
    }
  }
  return out;
}
