// Árvore de chamadas: cada chamada (o `call` de cada frame, versão 5 do trace)
// vira um nó, filho de quem a chamou, com os argumentos lidos no primeiro passo
// e o valor devolvido (`returns`). A posição de cada nó é calculada com a árvore
// inteira, para que nada mude de lugar enquanto a execução avança.

import { decodePrimitive, describe, elementValues, frameName, heapById, parseBytes } from './format';
import type { HeapObject, Step, Variable } from './types';

export interface CallArg {
  name: string;
  value: string;
  /** Igual em todas as chamadas da função (fica de fora do rótulo). */
  constant?: boolean;
}

export interface CallNode {
  id: number;
  /** Nome curto da função ("fib", "Pilha::push", "main::{closure#0}"). */
  name: string;
  args: CallArg[];
  parent: number | null;
  children: number[];
  /** Primeiro e último passo em que a chamada está na stack. */
  first: number;
  last: number;
  depth: number;
  /** Valor devolvido; `undefined` se não terminou ou não foi capturado, `null` para `()`. */
  ret: string | null | undefined;
}

export interface CallTree {
  nodes: Map<number, CallNode>;
  root: number | null;
  /** Profundidade máxima da recursão (o main é 0). */
  maxDepth: number;
}

const MAX_ARG_CHARS = 28;

export function buildCallTree(steps: Step[], returns: Record<string, string | null> | undefined): CallTree {
  const nodes = new Map<number, CallNode>();
  let root: number | null = null;
  steps.forEach((step, i) => {
    const frames = step.frames;
    frames.forEach((frame, j) => {
      const id = frame.call;
      if (id === undefined || id === null) return;
      const known = nodes.get(id);
      if (known) {
        known.last = i;
        return;
      }
      const parentId = frames[j + 1]?.call ?? null;
      const heap = heapById(step.heap ?? []);
      const args = frame.locals
        .filter((v) => v.is_arg)
        .map((v) => ({ name: v.name, value: v.error ? '?' : argValue(v, heap, step) }));
      const parent = parentId !== null ? nodes.get(parentId) : undefined;
      const node: CallNode = {
        id,
        name: frameName(frame),
        args,
        parent: parent ? parent.id : null,
        children: [],
        first: i,
        last: i,
        depth: parent ? parent.depth + 1 : 0,
        ret: returns && Object.prototype.hasOwnProperty.call(returns, String(id)) ? returns[String(id)] : undefined,
      };
      nodes.set(id, node);
      if (parent) parent.children.push(id);
      else if (root === null) root = id;
    });
  });
  let maxDepth = 0;
  for (const n of nodes.values()) maxDepth = Math.max(maxDepth, n.depth);
  markConstantArgs([...nodes.values()]);
  return { nodes, root, maxDepth };
}

/**
 * Valor de um argumento. Uma fatia (`&v[..meio]`) pode apontar para o começo do
 * buffer do Vec inteiro: aí só os primeiros `length` elementos são dela.
 */
function argValue(v: Variable, heap: Map<string, HeapObject>, step: Step): string {
  const segs = v.layout?.segments ?? [];
  // &mut atual: o valor da variável de outro frame, não "→ atual"
  const ref = segs.length === 1 ? segs[0].points_to : undefined;
  if (ref?.kind === 'stack' && ref.var && ref.frame !== undefined && !ref.offset) {
    const target = step.frames[ref.frame]?.locals.find((x) => x.name === ref.var);
    if (target && !target.error) return emptyAsList(describe(target, heap), target.type);
  }
  const data = segs.find((s) => s.path === 'data_ptr');
  const length = segs.find((s) => s.path === 'length');
  if (/^&(mut )?\[/.test(v.type ?? '') && data && length) {
    if (data.points_to?.kind === 'empty') return '[]';
    const t = data.points_to;
    const target = t && (t.kind === 'heap' || t.kind === 'static') ? t : null;
    const obj = target ? heap.get(target.id) : undefined;
    const bytes = parseBytes(v.bytes);
    const n = Number(decodePrimitive('usize', bytes.slice(length.offset, length.offset + length.size)));
    const items = obj ? elementValues(obj, heap) : null;
    if (items && Number.isFinite(n) && (target?.offset ?? 0) === 0) return `[${items.slice(0, n).join(', ')}]`;
  }
  return emptyAsList(describe(v, heap), v.type);
}

/** Um Vec vazio aparece como "(vazio)" na memória; numa chamada, `[]` lê melhor. */
function emptyAsList(text: string, type: string | undefined): string {
  return text === '(vazio)' && /Vec|\[/.test(type ?? '') ? '[]' : text;
}

/**
 * Um argumento que tem o mesmo valor em todas as chamadas de uma função chamada
 * mais de uma vez (o vetor `itens` de um backtracking) só ocupa espaço no rótulo.
 */
function markConstantArgs(nodes: CallNode[]) {
  const byName = new Map<string, CallNode[]>();
  for (const n of nodes) byName.set(n.name, [...(byName.get(n.name) ?? []), n]);
  for (const calls of byName.values()) {
    if (calls.length < 2) continue;
    calls[0].args.forEach((arg, k) => {
      if (calls.every((c) => c.args[k]?.name === arg.name && c.args[k]?.value === arg.value)) {
        for (const c of calls) c.args[k].constant = true;
      }
    });
  }
}

/** `fib(4)`, `merge_sort([38, 27])`: valores na ordem dos parâmetros, cortados. */
export function callLabel(node: CallNode): string {
  const args = node.args
    .filter((a) => a.name !== 'self' && !a.constant)
    .map((a) => (a.value.length > MAX_ARG_CHARS ? a.value.slice(0, MAX_ARG_CHARS - 1) + '…' : a.value));
  return `${node.name}(${args.join(', ')})`;
}

/** Mais de uma chamada além do main: vale mostrar a árvore. */
export function hasCallTree(tree: CallTree): boolean {
  return tree.nodes.size >= 3 || [...tree.nodes.values()].some((n) => n.depth >= 2);
}

export type CallState = 'current' | 'active' | 'done' | 'future';

/** Estado de uma chamada no passo `index`. */
export function callState(node: CallNode, index: number, stack: Set<number>, current: number | null): CallState {
  if (node.first > index) return 'future';
  if (node.id === current) return 'current';
  if (stack.has(node.id)) return 'active';
  return 'done';
}

export interface Placed {
  id: number;
  x: number;
  y: number;
  width: number;
}

/**
 * Posições de uma árvore em níveis: cada subárvore ocupa a largura dos filhos
 * lado a lado (ou a do próprio nó, se for maior) e o pai fica no meio entre o
 * primeiro e o último filho.
 */
export function layoutCalls(
  tree: CallTree,
  widthOf: (n: CallNode) => number,
  gap = 14,
  levelHeight = 78,
): { placed: Map<number, Placed>; width: number; height: number } {
  const placed = new Map<number, Placed>();
  if (tree.root === null) return { placed, width: 0, height: 0 };
  const span = new Map<number, number>();
  const measure = (id: number): number => {
    const n = tree.nodes.get(id)!;
    const own = widthOf(n);
    const kids = n.children.reduce((sum, c) => sum + measure(c), 0) + gap * Math.max(0, n.children.length - 1);
    const s = Math.max(own, kids);
    span.set(id, s);
    return s;
  };
  const total = measure(tree.root);
  const place = (id: number, left: number) => {
    const n = tree.nodes.get(id)!;
    const s = span.get(id)!;
    const own = widthOf(n);
    const kids = n.children.reduce((sum, c) => sum + span.get(c)!, 0) + gap * Math.max(0, n.children.length - 1);
    let x = left + (s - kids) / 2;
    for (const c of n.children) {
      place(c, x);
      x += span.get(c)! + gap;
    }
    // o pai fica no meio entre o centro do primeiro e o do último filho
    let center = left + s / 2;
    if (n.children.length) {
      const a = placed.get(n.children[0])!;
      const b = placed.get(n.children[n.children.length - 1])!;
      center = (a.x + a.width / 2 + b.x + b.width / 2) / 2;
    }
    const at = Math.min(Math.max(center - own / 2, left), left + s - own);
    placed.set(id, { id, x: at, y: n.depth * levelHeight, width: own });
  };
  place(tree.root, 0);
  return { placed, width: total, height: (tree.maxDepth + 1) * levelHeight };
}
