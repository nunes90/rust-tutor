// O layout de um tipo (struct ou enum) como faixas sobre os bytes: os campos
// na ordem da memória, o padding, a tag ou o nicho de cada variante. Os dados
// vêm do campo `types` do trace (tracer/type_layout.py).

import { shortType } from './format';
import type { Block, Step, TypeLayout, TypeVariant } from './types';

export type ByteRole = 'data' | 'pointer' | 'tag' | 'niche' | 'padding' | 'unused';

export interface Band {
  offset: number;
  size: number;
  role: ByteRole;
  /** Nome curto do campo (ou "padding", "tag"...). */
  label: string;
  /** Tipo do campo, já encurtado. */
  type?: string;
  title: string;
  /** O campo guarda o nicho do enum (o valor que marca as outras variantes). */
  niche?: boolean;
}

const POINTER = /^(&|\*|alloc::boxed::Box<|core::ptr::non_null::NonNull<|alloc::rc::Rc<|alloc::sync::Arc<)/;

function fieldBand(name: string, offset: number, size: number, type: string): Band {
  return {
    offset,
    size,
    role: POINTER.test(type) ? 'pointer' : 'data',
    label: name,
    type: shortType(type),
    title: `${name}: ${shortType(type)}, offset ${offset}, ${size} ${size === 1 ? 'byte' : 'bytes'}`,
  };
}

/** Completa com `gap` os bytes que nenhuma faixa cobre, e ordena por offset. */
export function fillGaps(bands: Band[], size: number, gap: 'padding' | 'unused'): Band[] {
  const covered = new Array<boolean>(size).fill(false);
  for (const b of bands) for (let i = b.offset; i < Math.min(size, b.offset + b.size); i++) covered[i] = true;
  const out = [...bands];
  let i = 0;
  while (i < size) {
    if (covered[i]) {
      i++;
      continue;
    }
    let j = i;
    while (j < size && !covered[j]) j++;
    const n = j - i;
    out.push({
      offset: i,
      size: n,
      role: gap,
      label: gap === 'padding' ? 'padding' : 'sem uso',
      title: `${gap === 'padding' ? 'padding' : 'sem uso nesta variante'}: offset ${i}, ${n} ${n === 1 ? 'byte' : 'bytes'}`,
    });
    i = j;
  }
  return out.filter((b) => b.size > 0).sort((a, b) => a.offset - b.offset);
}

/** Os campos de uma struct na ordem da memória, com o padding entre eles. */
export function structBands(t: TypeLayout): Band[] {
  const fields = (t.fields ?? []).filter((f) => f.size > 0).map((f) => fieldBand(f.name, f.offset, f.size, f.type));
  return fillGaps(fields, t.size, 'padding');
}

/** Uma variante de enum sobre os bytes do tipo: os campos dela, a tag ou o nicho, e o que fica sem uso. */
export function variantBands(t: TypeLayout, v: TypeVariant): Band[] {
  const d = t.discriminant;
  const bands = v.fields.filter((f) => f.size > 0).map((f) => fieldBand(f.name, f.offset, f.size, f.type));
  if (d && d.kind === 'tag') {
    bands.push({
      offset: d.offset,
      size: d.size,
      role: 'tag',
      label: 'tag',
      title: `tag: offset ${d.offset}, ${d.size} ${d.size === 1 ? 'byte' : 'bytes'}${v.value !== null ? `, vale ${v.value} nesta variante` : ''}`,
    });
  } else if (d && d.kind === 'niche') {
    if (v.name === d.dataful) {
      // a variante com os dados: o nicho mora num dos campos dela
      for (const b of bands) {
        if (b.offset < d.offset + d.size && d.offset < b.offset + b.size) {
          b.niche = true;
          b.title += '; guarda o nicho: um valor que ele nunca tem marca as outras variantes';
        }
      }
    } else {
      bands.push({
        offset: d.offset,
        size: d.size,
        role: 'niche',
        label: 'nicho',
        title: `nicho: offset ${d.offset}, ${d.size} ${d.size === 1 ? 'byte' : 'bytes'}${v.value !== null ? `, vale ${v.value} nesta variante` : ''}`,
      });
    }
  }
  return fillGaps(bands, t.size, 'unused');
}

/** O único "campo" de um enum sem dados: a tag, que é o valor inteiro. */
export function cEnumBands(t: TypeLayout): Band[] {
  return [
    {
      offset: 0,
      size: t.size,
      role: 'tag',
      label: 'tag',
      title: `tag: ${t.size} ${t.size === 1 ? 'byte' : 'bytes'}; cada variante é um número`,
    },
  ];
}

/** Como a variante é marcada: "tag = 1", "nicho = 0xffff…", "dados (guarda o nicho)". */
export function variantMark(t: TypeLayout, v: TypeVariant): string {
  const d = t.discriminant;
  if (!d) return '';
  if (d.kind === 'niche' && v.name === d.dataful) return 'os dados (guardam o nicho)';
  if (v.value === null) return '';
  return `${d.kind === 'niche' ? 'nicho' : 'tag'} = ${v.value}`;
}

/** Os campos na ordem em que foram declarados e na ordem da memória (só structs). */
export function fieldOrders(t: TypeLayout): { declared: string[]; memory: string[] } {
  const fields = (t.fields ?? []).filter((f) => f.size > 0);
  return {
    declared: fields.map((f) => f.name),
    memory: [...fields].sort((a, b) => a.offset - b.offset).map((f) => f.name),
  };
}

/** Bytes de padding de uma struct (dentro e no fim). */
export function paddingBytes(t: TypeLayout): number {
  return structBands(t)
    .filter((b) => b.role === 'padding')
    .reduce((n, b) => n + b.size, 0);
}

/** O nome do tipo de um bloco do trace (`programa::Ponto`) bate com este tipo (`Ponto`)? */
export function isOfType(blockType: string | undefined, crate: string | undefined, t: TypeLayout): boolean {
  if (!blockType) return false;
  if (crate && blockType === `${crate}::${t.name}`) return true;
  return !crate && blockType.endsWith(`::${t.name}`);
}

export interface Instance {
  /** Nome da variável, ou "heap" para um objeto no heap. */
  label: string;
  /** Onde ela foi vista: "linha 7", "passo 12". */
  where?: string;
  value?: string;
  block: Block;
}

/** Os valores deste tipo num passo: variáveis de todos os frames e objetos do heap. */
export function instancesInStep(step: Step | undefined, crate: string | undefined, t: TypeLayout): Instance[] {
  if (!step) return [];
  const out: Instance[] = [];
  for (const frame of step.frames) {
    for (const v of frame.locals) {
      if (v.bytes && isOfType(v.type, crate, t)) out.push({ label: v.name, value: v.value, block: v });
    }
  }
  for (const o of step.heap ?? []) {
    if (o.bytes && isOfType(o.type, crate, t)) out.push({ label: 'no heap', block: o });
  }
  return out;
}

/**
 * Valores diferentes deste tipo ao longo do programa todo (pelos bytes),
 * os primeiros `max`: algumas instâncias para comparar.
 */
export function instancesInTrace(steps: Step[], crate: string | undefined, t: TypeLayout, max = 6): Instance[] {
  const seen = new Set<string>();
  const out: Instance[] = [];
  for (const [i, step] of steps.entries()) {
    for (const inst of instancesInStep(step, crate, t)) {
      const key = inst.block.bytes ?? '';
      if (seen.has(key)) continue;
      seen.add(key);
      out.push({ ...inst, where: `passo ${i + 1}, linha ${step.line}` });
      if (out.length >= max) return out;
    }
  }
  return out;
}

/** O papel de cada byte de uma instância, pelo layout dela (a variante ativa). */
export function instanceRoles(block: Block, size: number): ByteRole[] {
  const roles = new Array<ByteRole>(size).fill('padding');
  const segs = (block.layout?.segments ?? []).filter((s) => s.size > 0);
  // do maior para o menor: o segmento mais interno decide
  for (const s of [...segs].sort((a, b) => b.size - a.size)) {
    const role: ByteRole = s.role === 'data' && s.pointer ? 'pointer' : (s.role as ByteRole);
    for (let i = s.offset; i < Math.min(size, s.offset + s.size); i++) roles[i] = role;
  }
  return roles;
}

/** A variante ativa de uma instância de enum. */
export function activeVariant(block: Block): string | null {
  return block.layout?.enums?.find((e) => e.path === '')?.active ?? null;
}

/** Os offsets onde começa cada linha de bytes. */
export function rowStarts(size: number, width: number): number[] {
  const out: number[] = [];
  for (let o = 0; o < Math.max(size, 1); o += width) out.push(o);
  return out;
}

/** O pedaço de uma faixa que cai na linha [from, from + width). */
export function clip(b: Band, from: number, width: number): { start: number; span: number } | null {
  const a = Math.max(b.offset, from);
  const e = Math.min(b.offset + b.size, from + width);
  return a < e ? { start: a - from, span: e - a } : null;
}

/** Os tipos na ordem em que aparecem no código (os genéricos junto do nome base). */
export function sourceOrder(types: TypeLayout[], code: string): TypeLayout[] {
  const pos = (t: TypeLayout) => {
    const base = t.name.split('<')[0].split('::').pop() ?? t.name;
    const m = new RegExp(`\\b(struct|enum)\\s+${base}\\b`).exec(code);
    return m ? m.index : Number.MAX_SAFE_INTEGER;
  };
  return [...types].sort((a, b) => pos(a) - pos(b) || a.name.localeCompare(b.name));
}
