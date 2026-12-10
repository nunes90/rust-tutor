// Aba Coleções: HashMap e HashSet como a tabela de hash de verdade (as posições,
// ocupadas ou não, e o par de cada uma) e BinaryHeap como árvore. O traçador já
// lê a tabela do hashbrown (posições ocupadas em `occupied`) e marca o Vec de um
// BinaryHeap com `owner`.

import { elementValues, heapById, readPath } from './format';
import type { HeapObject, Step } from './types';

export interface HashEntry {
  /** Posição (bucket) na tabela. */
  bucket: number;
  key: string;
  /** Ausente num HashSet. */
  value?: string;
}

export interface HashTable {
  kind: 'map' | 'set';
  id: string;
  names: string[];
  buckets: number;
  entries: HashEntry[];
}

export interface HeapTree {
  kind: 'heap';
  id: string;
  names: string[];
  values: string[];
  capacity: number | null;
}

export type Collection = HashTable | HeapTree;

/** Nomes das variáveis (de qualquer frame, a mais recente primeiro) que apontam para cada objeto. */
function namesByObject(step: Step): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const frame of step.frames) {
    for (const v of frame.locals) {
      for (const seg of v.layout?.segments ?? []) {
        const t = seg.points_to;
        if (t?.kind !== 'heap') continue;
        const list = out.get(t.id) ?? [];
        if (!list.includes(v.name)) list.push(v.name);
        out.set(t.id, list);
      }
    }
  }
  return out;
}

function hashTable(obj: HeapObject, heap: Map<string, HeapObject>, names: string[]): HashTable {
  const segs = obj.layout?.segments ?? [];
  const occupied = obj.occupied ?? [];
  // HashSet<T> é um HashMap<T, ()>: o valor não ocupa bytes, então não tem segmento
  const isMap = occupied.some((i) => segs.some((s) => s.path === `[${i}].__1` || s.path.startsWith(`[${i}].__1.`)));
  const entries = occupied.map((bucket) => {
    const key = readPath(obj, heap, `[${bucket}].__0`, true) ?? '?';
    return isMap ? { bucket, key, value: readPath(obj, heap, `[${bucket}].__1`, true) ?? '?' } : { bucket, key };
  });
  return { kind: isMap ? 'map' : 'set', id: obj.id, names, buckets: obj.buckets ?? occupied.length, entries };
}

export function findCollections(step: Step | undefined): Collection[] {
  if (!step) return [];
  const heap = heapById(step.heap);
  const names = namesByObject(step);
  const out: Collection[] = [];
  for (const obj of step.heap ?? []) {
    const who = names.get(obj.id);
    if (!who) continue; // só o que uma variável alcança direto
    if (obj.collection === 'HashMap') out.push(hashTable(obj, heap, who));
    else if (obj.owner === 'BinaryHeap') {
      const values = elementValues(obj, heap);
      if (values) out.push({ kind: 'heap', id: obj.id, names: who, values, capacity: obj.capacity ?? null });
    }
  }
  return out;
}

/** A mesma coleção no passo anterior (pelo nome da variável: o objeto muda quando a tabela cresce). */
export function previousOf(c: Collection, before: Collection[]): Collection | undefined {
  return before.find((b) => b.kind === c.kind && b.names.some((n) => c.names.includes(n)));
}

/** Chaves novas ou com valor novo, em relação ao passo anterior. */
export function changedKeys(now: HashTable, before: HashTable | undefined): Set<string> {
  const out = new Set<string>();
  if (!before) return out;
  const old = new Map(before.entries.map((e) => [e.key, e.value]));
  for (const e of now.entries) if (!old.has(e.key) || old.get(e.key) !== e.value) out.add(e.key);
  return out;
}

/** Posições do heap que mudaram. */
export function changedPositions(now: HeapTree, before: HeapTree | undefined): Set<number> {
  const out = new Set<number>();
  if (!before) return out;
  now.values.forEach((v, i) => {
    if (before.values[i] !== v) out.add(i);
  });
  return out;
}

/** A tabela cresceu (o hashbrown dobrou o número de posições e redistribuiu os pares). */
export function grew(now: HashTable, before: HashTable | undefined): boolean {
  return !!before && now.buckets > before.buckets;
}

export interface TreeNode {
  index: number;
  value: string;
  x: number;
  y: number;
  parent: number | null;
}

/** Posições da árvore de um heap: nível d tem 2^d nós, espalhados pela largura. */
export function heapLayout(values: string[], width: number, levelHeight: number): TreeNode[] {
  return values.map((value, index) => {
    const depth = Math.floor(Math.log2(index + 1));
    const first = 2 ** depth - 1;
    const slots = 2 ** depth;
    const x = ((index - first + 0.5) / slots) * width;
    return { index, value, x, y: depth * levelHeight, parent: index === 0 ? null : Math.floor((index - 1) / 2) };
  });
}
