// Estruturas de dados: acha os nós (objetos do heap que apontam para objetos do
// mesmo tipo), as arestas (os campos que apontam para nós, com None como ∅) e as
// raízes (variáveis da stack), e calcula a posição de cada nó: lista na horizontal,
// árvore em níveis, o resto como grafo em camadas. Tudo sai do trace.

import { heapById, pointedPart, readPath, shortType } from './format';
import type { HeapObject, Step } from './types';

/** Invólucros da biblioteca padrão no caminho até um campo do usuário. */
const WRAPPERS = new Set(['Some', 'pointer', 'ptr', 'value', 'inner', 'alloc', 'phantom', '__0', '__1']);
/** Campos internos de Rc e RefCell que não são dados do usuário. */
const STD_COUNTERS = new Set(['strong', 'weak', 'borrow']);
/** Ordem dos filhos: esquerda antes da direita, qualquer que seja a ordem na memória. */
const CHILD_RANK: Record<string, number> = {
  esq: 0, esquerda: 0, left: 0, l: 0, menor: 0, prox: 0, next: 0, filho: 0,
  dir: 1, direita: 1, right: 1, r: 1, maior: 1, ant: 1, prev: 1,
};

/** Caminho até o campo do usuário: "prox.Some.__0" → {name: "prox", prefix: "prox"}. */
export function userField(path: string): { name: string; prefix: string } | null {
  const tokens = path.split('.');
  for (let i = 0; i < tokens.length; i++) {
    if (!WRAPPERS.has(tokens[i]) && !/^__\d+$/.test(tokens[i])) {
      return { name: tokens[i], prefix: tokens.slice(0, i + 1).join('.') };
    }
  }
  return null;
}

export interface Schema {
  /** Tipos de nó e, para cada um, os campos de aresta (caminho completo), em ordem de filho. */
  edges: Map<string, string[]>;
}

/** Aprende, no trace inteiro, quais tipos são nós e quais campos são arestas. */
export function learnSchema(steps: Step[]): Schema {
  const edges = new Map<string, Map<string, string>>(); // tipo → prefixo → nome
  for (const step of steps) {
    const heap = heapById(step.heap);
    for (const obj of step.heap) {
      for (const seg of obj.layout?.segments ?? []) {
        const t = seg.points_to;
        if (!t || t.kind !== 'heap') continue;
        const target = heap.get(t.id);
        if (!target || target.type !== obj.type || target.collection) continue;
        const field = userField(seg.path);
        if (!field) continue;
        if (!edges.has(obj.type!)) edges.set(obj.type!, new Map());
        edges.get(obj.type!)!.set(field.prefix, field.name);
      }
    }
  }
  const ordered = new Map<string, string[]>();
  for (const [type, fields] of edges) {
    const list = [...fields.entries()];
    list.sort((a, b) => (CHILD_RANK[a[1]] ?? 0.5) - (CHILD_RANK[b[1]] ?? 0.5));
    ordered.set(type, list.map(([prefix]) => prefix));
  }
  return { edges: ordered };
}

export interface NodeField {
  name: string;
  value: string;
}

export interface StructNode {
  id: string;
  type: string;
  fields: NodeField[];
  /** Um filho por campo de aresta, na ordem do esquema; null é None. */
  children: { field: string; target: string | null }[];
  /** Coluna e linha na grade do desenho (coluna pode ser fracionária numa árvore). */
  col: number;
  row: number;
}

export interface Root {
  /** Nome da variável, com o campo quando ela aponta para dentro do nó ("no → esq"). */
  label: string;
  target: string;
  /** Campo do nó para onde a variável aponta; se ele é None, o rótulo vai para o ∅. */
  field?: string;
  /** O campo é None: o rótulo fica em cima do ∅ (onde um nó novo vai entrar). */
  atNull?: boolean;
}

export interface Structure {
  kind: 'list' | 'tree' | 'graph';
  typeName: string;
  nodes: StructNode[];
  roots: Root[];
  /** Pontas None: desenhadas como ∅ na posição de um filho que não existe. */
  nulls: { from: string; field: string; col: number; row: number }[];
  cols: number;
  rows: number;
}

function fieldsOf(obj: HeapObject, edgePrefixes: string[], heap: Map<string, HeapObject>): NodeField[] {
  const seen = new Set<string>();
  const fields: NodeField[] = [];
  for (const seg of obj.layout?.segments ?? []) {
    const field = userField(seg.path);
    if (!field || seen.has(field.prefix) || STD_COUNTERS.has(field.name)) continue;
    if (edgePrefixes.some((p) => field.prefix === p || field.prefix.startsWith(p + '.'))) continue;
    seen.add(field.prefix);
    const value = readPath(obj, heap, field.prefix, true);
    if (value !== null) fields.push({ name: field.name, value: tidy(value) });
  }
  return fields;
}

/** Coleção vazia lida pelos campos internos ("{ buf: { cap: (0) }, len: 0 }") ou "(vazio)" → "[]". */
function tidy(value: string): string {
  if (value === '(vazio)' || /\blen: 0\b/.test(value)) return '[]';
  return value;
}

function childrenOf(obj: HeapObject, edgePrefixes: string[], nodes: Set<string>): StructNode['children'] {
  return edgePrefixes.map((prefix) => {
    const seg = (obj.layout?.segments ?? []).find(
      (s) => s.points_to?.kind === 'heap' && (s.path === prefix || s.path.startsWith(prefix + '.')),
    );
    const id = seg?.points_to && 'id' in seg.points_to ? seg.points_to.id : null;
    return { field: userField(prefix)?.name ?? prefix, target: id && nodes.has(id) ? id : null };
  });
}

/** As estruturas do passo, já com posição. */
export function findStructures(step: Step | undefined, schema: Schema): Structure[] {
  if (!step || schema.edges.size === 0) return [];
  const heap = heapById(step.heap);
  const nodeObjs = step.heap.filter((o) => schema.edges.has(o.type ?? ''));
  if (nodeObjs.length === 0) return [];
  const nodeIds = new Set(nodeObjs.map((o) => o.id));
  const nodes = new Map<string, StructNode>();
  for (const obj of nodeObjs) {
    const prefixes = schema.edges.get(obj.type!)!;
    nodes.set(obj.id, {
      id: obj.id,
      type: obj.type!,
      fields: fieldsOf(obj, prefixes, heap),
      children: childrenOf(obj, prefixes, nodeIds),
      col: 0,
      row: 0,
    });
  }

  // Raízes: variáveis que apontam para um nó. Numa recursão, cada chamada tem o seu
  // `no`: vale o do frame mais recente (frames[0] vem primeiro).
  const roots: Root[] = [];
  const named = new Set<string>();
  for (const frame of step.frames) {
    for (const v of frame.locals) {
      if (named.has(v.name)) continue;
      for (const seg of v.layout?.segments ?? []) {
        const t = seg.points_to;
        if (!t || t.kind !== 'heap' || !nodes.has(t.id)) continue;
        const part = pointedPart(t, heap.get(t.id)!);
        const field = part && part !== 'end' ? userField(part)?.name : undefined;
        const atNull = field !== undefined && nodes.get(t.id)!.children.some((c) => c.field === field && c.target === null);
        roots.push({ label: field ? `${v.name} → ${field}` : v.name, target: t.id, field, atNull });
        named.add(v.name);
        break;
      }
    }
  }

  // Componentes: a partir de quem não tem pai (e das raízes), tudo o que se alcança.
  const parents = new Map<string, number>();
  for (const n of nodes.values()) {
    for (const c of n.children) if (c.target) parents.set(c.target, (parents.get(c.target) ?? 0) + 1);
  }
  const starts = [
    ...[...nodes.keys()].filter((id) => !parents.has(id)),
    ...roots.map((r) => r.target),
    ...nodes.keys(), // ciclos sem entrada
  ];
  const assigned = new Set<string>();
  const structures: Structure[] = [];
  for (const start of starts) {
    if (assigned.has(start)) continue;
    const members: string[] = [];
    const queue = [start];
    while (queue.length) {
      const id = queue.shift()!;
      if (assigned.has(id)) continue;
      assigned.add(id);
      members.push(id);
      for (const c of nodes.get(id)!.children) if (c.target && !assigned.has(c.target)) queue.push(c.target);
    }
    structures.push(layout(members.map((id) => nodes.get(id)!), nodes, roots, parents));
  }
  return structures;
}

function layout(members: StructNode[], all: Map<string, StructNode>, roots: Root[], parents: Map<string, number>): Structure {
  const ids = new Set(members.map((n) => n.id));
  const edgeCount = Math.max(...members.map((n) => n.children.length));
  const acyclicTree = members.every((n) => (parents.get(n.id) ?? 0) <= 1);
  const kind: Structure['kind'] = edgeCount <= 1 && acyclicTree ? 'list' : acyclicTree ? 'tree' : 'graph';
  const nulls: Structure['nulls'] = [];
  const head = members.find((n) => !parents.has(n.id)) ?? members[0];
  const placed = new Set<string>();
  let cols = 0;
  let rows = 0;

  if (kind === 'list') {
    let node: StructNode | undefined = head;
    let col = 0;
    while (node && !placed.has(node.id)) {
      placed.add(node.id);
      node.col = col;
      node.row = 0;
      const next: { field: string; target: string | null } | undefined = node.children[0];
      if (next && next.target === null) nulls.push({ from: node.id, field: next.field, col: col + 1, row: 0 });
      node = next?.target ? all.get(next.target) : undefined;
      col += 1;
    }
    cols = col + (nulls.length ? 1 : 0);
    rows = 1;
  } else if (kind === 'tree') {
    let next = 0;
    const place = (node: StructNode, depth: number): number => {
      placed.add(node.id);
      node.row = depth;
      rows = Math.max(rows, depth + 1);
      const real = node.children.filter((c) => c.target && !placed.has(c.target));
      if (real.length === 0) {
        node.col = next++;
        return node.col;
      }
      const xs = node.children.map((c) => {
        if (c.target && !placed.has(c.target)) return place(all.get(c.target)!, depth + 1);
        const x = next++; // None ocupa uma coluna: um filho só à direita fica à direita
        nulls.push({ from: node.id, field: c.field, col: x, row: depth + 1 });
        rows = Math.max(rows, depth + 2);
        return x;
      });
      node.col = (Math.min(...xs) + Math.max(...xs)) / 2;
      return node.col;
    };
    place(head, 0);
    cols = next;
  } else {
    // Grafo: camadas pela distância a partir do começo.
    const layers: string[][] = [];
    const queue: [string, number][] = [[head.id, 0]];
    while (queue.length) {
      const [id, depth] = queue.shift()!;
      if (placed.has(id) || !ids.has(id)) continue;
      placed.add(id);
      (layers[depth] ??= []).push(id);
      for (const c of all.get(id)!.children) if (c.target) queue.push([c.target, depth + 1]);
    }
    layers.forEach((layer, depth) =>
      layer.forEach((id, i) => {
        all.get(id)!.col = i;
        all.get(id)!.row = depth;
      }),
    );
    cols = Math.max(...layers.map((l) => l.length));
    rows = layers.length;
  }
  // Nós que sobraram (um ciclo alcançado por outro caminho): numa linha extra.
  const rest = members.filter((n) => !placed.has(n.id));
  rest.forEach((n, i) => {
    n.col = i;
    n.row = rows;
  });
  if (rest.length) rows += 1;

  return {
    kind,
    typeName: shortType(head.type).replace(/^RcInner</, 'Rc<').replace(/^ArcInner</, 'Arc<'),
    nodes: members,
    roots: roots.filter((r) => ids.has(r.target)),
    nulls,
    cols: Math.max(cols, 1),
    rows: Math.max(rows, 1),
  };
}
