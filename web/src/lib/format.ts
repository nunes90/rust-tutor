// Transformar bytes e caminhos do trace em texto legível.

import type { Block, EnumInfo, HeapObject, Loan, Segment, Variable } from './types';

/** "ff 00 ?? 7f" → [255, 0, null, 127] */
export function parseBytes(text: string | undefined): (number | null)[] {
  if (!text) return [];
  return text.split(' ').filter(Boolean).map((b) => (b === '??' ? null : parseInt(b, 16)));
}

const INT = /^(i|u)(8|16|32|64|128|size)$/;

/** Lê um valor primitivo a partir dos bytes (little-endian). `null` se o tipo não é primitivo. */
export function decodePrimitive(type: string | undefined, bytes: (number | null)[]): string | null {
  if (!type || bytes.length === 0 || bytes.some((b) => b === null)) return null;
  const raw = bytes as number[];
  const m = INT.exec(type);
  if (m) {
    let value = 0n;
    for (let k = raw.length - 1; k >= 0; k--) value = (value << 8n) | BigInt(raw[k]);
    if (m[1] === 'i') {
      const bits = BigInt(raw.length * 8);
      if (value >> (bits - 1n)) value -= 1n << bits;
    }
    return value.toString();
  }
  const view = new DataView(new Uint8Array(raw).buffer);
  if (type === 'f64' && raw.length === 8) return formatFloat(view.getFloat64(0, true));
  if (type === 'f32' && raw.length === 4) return formatFloat(view.getFloat32(0, true));
  if (type === 'bool' && raw.length === 1) return raw[0] === 0 ? 'false' : raw[0] === 1 ? 'true' : null;
  if (type === 'char' && raw.length === 4) {
    const code = view.getUint32(0, true);
    return code <= 0x10ffff ? `'${String.fromCodePoint(code)}'` : null;
  }
  if (isPointerType(type)) {
    let value = 0n;
    for (let k = raw.length - 1; k >= 0; k--) value = (value << 8n) | BigInt(raw[k]);
    return '0x' + value.toString(16);
  }
  return null;
}

function formatFloat(x: number): string {
  return Number.isInteger(x) ? x.toFixed(1) : String(x);
}

export function isPointerType(type: string | undefined): boolean {
  return !!type && (type.startsWith('*') || type.startsWith('&'));
}

// Campos internos da biblioteca padrão que só alongam o caminho.
const STD_INTERNALS = new Set(['vec', 'buf', 'inner', 'pointer', 'base', 'table', 'value', 'data']);

/**
 * Encurta caminhos do DWARF para leitura:
 *   "V6.__0.vec.buf.inner.cap.__0" → "V6.0.cap"
 *   "V6.__0.vec.buf.inner.ptr.pointer.pointer" → "V6.0.ptr"
 *   "prox.Some.__0" → "prox.Some.0"
 * `__N` vira `N` depois de uma variante (nome com maiúscula) ou no começo; depois de um
 * campo comum (`cap.__0`), é só um invólucro e some.
 */
export function shortenPath(path: string): string {
  if (!path) return '';
  const out: string[] = [];
  for (const token of path.split('.')) {
    if (STD_INTERNALS.has(token)) continue;
    const tuple = /^__(\d+)$/.exec(token);
    if (tuple) {
      const prev = out[out.length - 1];
      if (prev === undefined || /^[A-Z]/.test(prev) || /^\d+$/.test(prev) || prev.startsWith('[')) {
        out.push(tuple[1]);
      }
      continue;
    }
    out.push(token);
  }
  return out.join('.') || path.split('.').pop()!;
}

/** Nome curto de um tipo: "alloc::vec::Vec<alloc::string::String, alloc::alloc::Global>" → "Vec<String>" */
export function shortType(type: string | undefined): string {
  if (!type) return '';
  return type
    .replace(/, alloc::alloc::Global/g, '')
    .replace(/, std::hash::random::RandomState/g, '')
    .replace(/\b[a-z_][a-z0-9_]*::/g, '')
    .replace(/\*mut /g, '&');
}

export function heapById(heap: HeapObject[]): Map<string, HeapObject> {
  return new Map(heap.map((o) => [o.id, o]));
}

/** Até quantos ponteiros a leitura curta segue (evita textos enormes e laços de Rc). */
const MAX_DEPTH = 2;

/** Leitura curta do conteúdo de um objeto do heap. */
export function describeObject(obj: HeapObject, heap: Map<string, HeapObject> = new Map(), depth = 0): string {
  if (obj.text !== undefined) return JSON.stringify(obj.text);
  if (obj.collection === 'Vec' || obj.collection === 'slice' || obj.collection === 'VecDeque') {
    const items = elementValues(obj, heap, depth);
    return items ? `[${items.join(', ')}]` : `${obj.len} itens`;
  }
  if (obj.collection === 'HashMap') return `${obj.len} ${obj.len === 1 ? 'par' : 'pares'}`;
  return readValue(obj, heap, depth) ?? shortType(obj.type);
}

/** Valores dos elementos de um buffer, na ordem lógica; `null` se algum não tiver leitura. */
export function elementValues(obj: HeapObject, heap: Map<string, HeapObject> = new Map(), depth = 0): string[] | null {
  const bytes = parseBytes(obj.bytes);
  const segs = obj.layout?.segments ?? [];
  const n = obj.len ?? 0;
  const order =
    obj.collection === 'VecDeque' && obj.head !== undefined && obj.capacity
      ? Array.from({ length: n }, (_, k) => ((obj.head ?? 0) + k) % (obj.capacity ?? 1))
      : Array.from({ length: n }, (_, k) => k);
  const values: string[] = [];
  for (const index of order) {
    const v = readGroup(segs, bytes, heap, obj.layout?.enums ?? [], `[${index}]`, depth);
    if (v === null) return null;
    values.push(v);
  }
  return values;
}

/**
 * Leitura curta de uma variável, a partir do layout:
 *   inteiro → "7"; String → "\"oi\""; Vec<i32> → "[10, 20, 30]";
 *   enum → "V4(127, 0, 0, 1)"; struct → "{ a: 1, b: 2, c: 3 }"; &n → "→ n".
 * Cai no texto do GDB quando não sabe ler.
 */
export function describe(block: Block & { value?: string }, heap: Map<string, HeapObject>, refs = false): string {
  const t = block.type ?? '';
  const segs = block.layout?.segments ?? [];
  const isHandle = /^(&|\*)/.test(t) || /\b(String|Vec|VecDeque|Box|HashMap|HashSet|BinaryHeap)\b/.test(t);
  if (isHandle && !block.layout?.enums.some((e) => e.path === '')) {
    const pointed = pointerSummary(segs, heap, 0, refs);
    if (pointed !== null) return pointed;
  }
  return readValue(block, heap, 0, refs) ?? fallback(block);
}

function fallback(block: { value?: string; type?: string }): string {
  if (block.value && block.value.length < 60) return block.value.replace(/\b[a-z_][a-z0-9_]*::/g, '');
  return shortType(block.type);
}

/** Leitura de um bloco inteiro (variável ou objeto): valor simples, enum ou campos. */
function readValue(block: Block, heap: Map<string, HeapObject>, depth: number, refs = false): string | null {
  const segs = block.layout?.segments ?? [];
  const bytes = parseBytes(block.bytes);
  const enums = block.layout?.enums ?? [];
  const data = segs.filter((s) => s.role === 'data');
  if (data.length === 1 && data[0].path === '' && !data[0].pointer && !enums.length) {
    return decodePrimitive(block.type, bytes.slice(data[0].offset, data[0].offset + data[0].size));
  }
  return readGroup(segs, bytes, heap, enums, '', depth, refs);
}

/**
 * Lê o campo em `path` (ou o valor inteiro, com path ""):
 *   - enum nesse caminho → nome da variante + os dados dela;
 *   - um único dado primitivo → o valor;
 *   - um ponteiro que representa o campo todo (Box, &T, String, Vec) → o destino;
 *   - senão, os subcampos.
 */
function readGroup(segs: Segment[], bytes: (number | null)[], heap: Map<string, HeapObject>,
                   enums: EnumInfo[], path: string, depth: number, refs = false): string | null {
  const start = path ? path + '.' : '';
  const own = segs.filter((s) => s.path !== '' && (s.path === path || s.path.startsWith(start)));
  const en = enums.find((e) => e.path === path);
  if (en) {
    const variant = en.active ?? '?';
    const inner = summarizeChildren(segs, bytes, heap, enums, start + variant, depth, refs);
    return variant + inner;
  }
  const data = own.filter((s) => s.role === 'data');
  if (data.length === 0) return null;
  if (data.length === 1 && data[0].path === path && !data[0].pointer) {
    return decodePrimitive(data[0].type, bytes.slice(data[0].offset, data[0].offset + data[0].size));
  }
  const heads = new Set(data.map((s) => s.path.slice(start.length).split('.')[0]));
  const handle = heads.size === 1 || data.some((s) => s.path === path);
  // `data_ptr` + `length`: um &str ou &[T] dentro de outra coisa (o par de um HashMap<&str, _>)
  if (handle || [...heads].every((h) => STD_INTERNALS.has(h) || h === 'len' || h === 'length' || h === 'data_ptr')) {
    const pointed = pointerSummary(data, heap, depth, refs);
    if (pointed !== null) return pointed;
  }
  return summarizeChildren(segs, bytes, heap, enums, path, depth, refs) || null;
}

/**
 * Agrupa pelo próximo nível do caminho e lê cada grupo:
 * "(a, b)" para tuplas e variantes tuple-like, "[a, b]" para arrays,
 * "{ x: 1 }" para campos com nome. Campos internos da biblioteca padrão
 * (base, table...) são atravessados quando são o único campo.
 */
function summarizeChildren(segs: Segment[], bytes: (number | null)[], heap: Map<string, HeapObject>,
                           enums: EnumInfo[], path: string, depth: number, refs = false): string {
  const start = path ? path + '.' : '';
  const heads: string[] = [];
  for (const s of segs) {
    if (!s.path || !s.path.startsWith(start) || s.path === path) continue;
    const head = s.path.slice(start.length).split('.')[0];
    if (!head || head.startsWith('<') || heads.includes(head)) continue;
    heads.push(head);
  }
  // campos que são enums sem dados ativos (ex.: prox: None) só aparecem pelo enum
  for (const e of enums) {
    if (!e.path.startsWith(start) || e.path === path) continue;
    const head = e.path.slice(start.length);
    if (head && !head.includes('.') && !heads.includes(head)) heads.push(head);
  }
  if (heads.length === 0) return '';
  if (heads.length === 1 && STD_INTERNALS.has(heads[0])) {
    return readGroup(segs, bytes, heap, enums, start + heads[0], depth, refs) ?? '';
  }
  const parts: string[] = [];
  let tuple = true;
  let array = true;
  for (const head of heads) {
    const value = readGroup(segs, bytes, heap, enums, start + head, depth, refs);
    if (value === null) continue;
    tuple &&= /^__\d+$/.test(head);
    array &&= /^\[\d+\]$/.test(head);
    parts.push(/^(__\d+|\[\d+\])$/.test(head) ? value : `${head}: ${value}`);
  }
  if (parts.length === 0) return '';
  if (array) return `[${parts.join(', ')}]`;
  return tuple ? `(${parts.join(', ')})` : `{ ${parts.join(', ')} }`;
}

/**
 * Leitura do destino de um ponteiro. Com `refs`, objetos com estrutura própria
 * viram só a referência ("→ h3"), porque a tela de memória já os desenha com seta;
 * textos, números e listas de números continuam aparecendo inteiros.
 */
function pointerSummary(segs: Segment[], heap: Map<string, HeapObject>, depth: number, refs = false): string | null {
  const ptr = segs.find((s) => s.points_to);
  if (!ptr?.points_to) return null;
  const t = ptr.points_to;
  if (t.kind === 'heap' || t.kind === 'static') {
    const obj = heap.get(t.id);
    if (!obj) return '→ ?';
    const part = pointedPart(t, obj);
    if (part === 'end') return `fim de ${obj.id}`;
    if (part !== null) {
      // Um pedaço do objeto (um elemento, um campo): só ele, não o objeto inteiro.
      const value = depth >= MAX_DEPTH ? '…' : readPath(obj, heap, part, refs);
      if (refs || value === null) return `→ ${obj.id}${partLabel(part)}`;
      return value;
    }
    if (refs && !isInlineable(obj)) return `→ ${obj.id}`;
    return depth >= MAX_DEPTH ? '…' : describeObject(obj, heap, depth + 1);
  }
  if (t.kind === 'stack') return t.var ? `→ ${t.var}` : '→ stack';
  if (t.kind === 'empty') return '(vazio)';
  if (t.kind === 'vtable') return `vtable de ${shortType(t.type)}`;
  if (t.kind === 'null') return 'nulo';
  return '?';
}

/**
 * Que parte de `obj` o ponteiro enxerga: `null` se é o objeto inteiro, `'end'` se
 * aponta para logo depois do fim, ou o caminho do trecho ("[1]", "saldo").
 */
export function pointedPart(t: { offset?: number; size?: number }, obj: Block): string | null | 'end' {
  if (t.size === undefined) return null;
  const offset = t.offset ?? 0;
  if (t.size === 0) return 'end';
  if (offset === 0 && t.size >= (obj.size ?? 0)) return null;
  return pathForRange(obj.layout?.segments ?? [], offset, t.size);
}

/**
 * Caminho comum aos segmentos que ficam dentro de [offset, offset + size):
 * o elemento "[1]" de um buffer, o campo "saldo" de uma struct.
 */
export function pathForRange(segs: Segment[], offset: number, size: number): string | null {
  const inside = segs.filter((s) => s.path && s.offset >= offset && s.offset + s.size <= offset + size);
  if (inside.length === 0) return null;
  let parts = inside[0].path.split('.');
  for (const s of inside.slice(1)) {
    const other = s.path.split('.');
    let n = 0;
    while (n < parts.length && n < other.length && parts[n] === other[n]) n++;
    parts = parts.slice(0, n);
  }
  return parts.length ? parts.join('.') : null;
}

/** "[1]" fica colado ao id ("h3[1]"); um campo ganha ponto ("h3.saldo"). */
export function partLabel(path: string): string {
  return path.startsWith('[') ? path : `.${shortenPath(path)}`;
}

/** Lê o campo em `path` de um bloco (ex.: "[2]", "valor", "Some.__0"). */
export function readPath(block: Block, heap: Map<string, HeapObject>, path: string, refs = false): string | null {
  return readGroup(block.layout?.segments ?? [], parseBytes(block.bytes), heap, block.layout?.enums ?? [], path, 1, refs);
}

/** Objetos curtos o bastante para aparecer inteiros no lugar de uma referência. */
function isInlineable(obj: HeapObject): boolean {
  if (obj.text !== undefined) return true;
  const segs = obj.layout?.segments ?? [];
  if (segs.length === 1 && segs[0].path === '' && !segs[0].pointer) return true;
  if (obj.collection === 'Vec' || obj.collection === 'slice' || obj.collection === 'VecDeque') {
    return !segs.some((s) => s.pointer) && (obj.len ?? 0) <= 12;
  }
  return false;
}

/** Linhas de um objeto do heap para desenhar: elementos de buffers ou campos de structs. */
export interface Row {
  /** Caminho no layout do objeto ("[1]", "saldo"); vazio para o objeto todo. */
  path: string;
  label: string;
  value: string;
  /** Ponteiros dentro da linha, com destino. */
  pointers: Segment[];
}

export function objectRows(obj: HeapObject, heap: Map<string, HeapObject>): Row[] {
  const segs = obj.layout?.segments ?? [];
  const withTarget = (prefix: string) =>
    segs.filter((s) => s.points_to && (s.path === prefix || s.path.startsWith(prefix + '.')));
  if (obj.text !== undefined) return [{ path: '', label: '', value: JSON.stringify(obj.text), pointers: [] }];
  const isBuffer = obj.collection === 'Vec' || obj.collection === 'slice' || obj.collection === 'VecDeque' || obj.collection === 'HashMap';
  if (isBuffer) {
    let indices: number[];
    if (obj.collection === 'HashMap') indices = obj.occupied ?? [];
    else if (obj.collection === 'VecDeque' && obj.capacity)
      indices = Array.from({ length: obj.len ?? 0 }, (_, k) => ((obj.head ?? 0) + k) % obj.capacity!);
    else indices = Array.from({ length: obj.len ?? 0 }, (_, k) => k);
    return indices.slice(0, 64).map((i) => ({
      path: `[${i}]`,
      label: `[${i}]`,
      value: readPath(obj, heap, `[${i}]`, true) ?? '?',
      pointers: withTarget(`[${i}]`),
    }));
  }
  const heads: string[] = [];
  for (const s of segs) {
    if (!s.path) continue;
    const head = s.path.split('.')[0];
    if (!head.startsWith('<') && !heads.includes(head)) heads.push(head);
  }
  for (const e of obj.layout?.enums ?? []) {
    if (e.path && !e.path.includes('.') && !heads.includes(e.path)) heads.push(e.path);
  }
  if (heads.length === 0) return [{ path: '', label: '', value: describeObject(obj, heap), pointers: withTarget('') }];
  return heads.map((h) => ({ path: h, label: shortenPath(h), value: readPath(obj, heap, h, true) ?? '…', pointers: withTarget(h) }));
}

/**
 * Nome de um frame para a tela: sem o nome do crate e sem caminhos dentro dos genéricos.
 * "ex::aplicar<ex::main::{closure_env#0}>" → "aplicar<{closure_env#0}>"; com `label`, ele.
 */
export function frameName(f: { function: string; label?: string }): string {
  if (f.label) return f.label;
  const name = f.function;
  const open = name.indexOf('<');
  const head = open < 0 ? name : name.slice(0, open);
  const generics = open < 0 ? '' : name.slice(open).replace(/\b[a-z_][a-z0-9_]*::/g, '');
  const parts = head.split('::');
  return (parts.length > 1 ? parts.slice(1).join('::') : head) + generics;
}

/** Frase curta sobre o ownership de uma variável; `null` se ela está viva (o normal). */
export function ownershipNote(v: Variable): string | null {
  const o = v.ownership;
  if (!o || o.state === 'live') return null;
  const where = o.line ? ` na linha ${o.line}` : '';
  if (o.state === 'moved') return `movida para ${o.to ?? 'outro dono'}${where}`;
  if (o.state === 'partially_moved') return `campo ${o.field ?? '?'} movido${where}`;
  return `liberada${where}`;
}

/** Tipo do empréstimo mais forte em vigor: um `&mut` ativo bloqueia; `&` deixa ler. */
export function borrowKind(v: Variable): 'mut' | 'shared' | 'reserved' | null {
  const list = v.borrowed ?? [];
  if (list.some((b) => b.mut && !b.reserved)) return 'mut';
  if (list.some((b) => !b.mut)) return 'shared';
  return list.length ? 'reserved' : null;
}

function joinNames(names: string[]): string {
  return names.length <= 1 ? names.join('') : `${names.slice(0, -1).join(', ')} e ${names.at(-1)}`;
}

/** Frase curta sobre os empréstimos ativos; `null` se a variável não está emprestada. */
export function borrowNote(v: Variable): string | null {
  const list = v.borrowed ?? [];
  const kind = borrowKind(v);
  if (!kind) return null;
  const what = (b: Loan) => (b.field ? `campo ${b.field.join('.')} ` : '');
  // Uma chamada segura o empréstimo só durante ela; uma variável, até o último uso.
  const until = (bs: Loan[]) => {
    const vars = bs.filter((b) => !b.holder.endsWith('()'));
    return vars.length ? ` até a linha ${Math.max(...vars.map((b) => b.until))}` : '';
  };
  if (kind === 'mut') {
    const b = list.find((x) => x.mut && !x.reserved)!;
    return `${what(b)}emprestada com &mut para ${b.holder}: bloqueada${until([b])}`;
  }
  if (kind === 'shared') {
    const shared = list.filter((b) => !b.mut);
    const field = shared.every((b) => b.field) ? what(shared[0]) : '';
    return `${field}emprestada com & para ${joinNames(shared.map((b) => b.holder))}: só leitura${until(shared)}`;
  }
  return `&mut reservado para ${list[0].holder}`;
}

/** Frase sobre a referência que a variável segura; `null` se ela não é uma referência emprestada. */
export function referenceNote(v: Variable): string | null {
  const r = v.reference;
  if (!r) return null;
  const kind = r.mut ? '&mut' : '&';
  const of = r.field ? `${r.of}.${r.field.join('.')}` : r.of;
  if (r.invalidated) return `empréstimo de ${of} encerrado; ${r.of} mudou na linha ${r.changed_at}`;
  if (!r.active) return `empréstimo de ${of} encerrado: último uso na linha ${r.until}`;
  return `empréstimo ${kind} de ${of} até a linha ${r.until}`;
}

/** Frase sobre uma variável capturada por uma closure; `null` se não é captura. */
export function captureNote(v: Variable): string | null {
  const c = v.captured;
  if (!c) return null;
  if (c.mode === 'move') return `movida para dentro da closure (declarada na linha ${c.decl_line})`;
  if (c.mode === 'mut') return `capturada com &mut: muda a variável da linha ${c.decl_line}`;
  return `capturada com &: lê a variável da linha ${c.decl_line}`;
}

/** Referência cujo empréstimo acabou: os bytes ainda apontam, mas ela não pode ser usada. */
export function isExpired(v: Variable): boolean {
  return v.reference?.active === false;
}

/** Referência encerrada e invalidada: o dono mudou depois, o endereço pode não valer (sem seta). */
export function isInvalidated(v: Variable): boolean {
  return v.reference?.invalidated === true;
}

/** Variável cujo valor já não pertence a ela: não tem seta, aparece esmaecida. */
export function isGone(v: Variable): boolean {
  return v.ownership?.state === 'moved' || v.ownership?.state === 'dropped';
}

/** Chave estável de uma variável na tela: frame contado de baixo (main = 0) + nome. */
export function varKey(frameFromBottom: number, v: Variable): string {
  return `${frameFromBottom}:${v.name}`;
}
