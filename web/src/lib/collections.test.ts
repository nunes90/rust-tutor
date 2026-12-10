import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { changedKeys, changedPositions, findCollections, grew, heapLayout, previousOf, type HashTable, type HeapTree } from './collections';
import type { Trace } from './types';

function load(name: string): Trace {
  return JSON.parse(readFileSync(new URL(`../../../tests/expected/${name}.json`, import.meta.url), 'utf8'));
}

describe('coleções', () => {
  const t = load('37_hashmap_heap');
  const last = t.steps[t.steps.length - 1];
  const all = findCollections(last);

  it('HashMap com chave e valor, nas posições da tabela', () => {
    const map = all.find((c) => c.kind === 'map') as HashTable;
    expect(map.names).toEqual(['contagem']);
    expect(map.buckets).toBe(16);
    // "o rato roeu a roupa do rei de roma o rato": 9 palavras diferentes
    expect(map.entries.length).toBe(9);
    const byKey = new Map(map.entries.map((e) => [e.key, e.value]));
    expect(byKey.get('"rato"')).toBe('2');
    expect(byKey.get('"o"')).toBe('2');
    expect(byKey.get('"roma"')).toBe('1');
    expect(new Set(map.entries.map((e) => e.bucket)).size).toBe(9);
  });

  it('HashSet só com as chaves', () => {
    const set = all.find((c) => c.kind === 'set') as HashTable;
    expect(set.names).toEqual(['letras']);
    expect(set.entries.map((e) => e.key).sort()).toEqual(["' '", "'a'", "'l'", "'r'", "'u'", "'z'"]);
    expect(set.entries.every((e) => e.value === undefined)).toBe(true);
  });

  it('BinaryHeap: o maior no topo e cada pai >= filhos', () => {
    const heap = all.find((c) => c.kind === 'heap') as HeapTree;
    expect(heap.names).toEqual(['heap']);
    const values = heap.values.map(Number);
    expect(values.length).toBe(5); // 6 entraram, o 9 saiu
    expect(values[0]).toBe(8);
    values.forEach((v, i) => {
      if (i > 0) expect(values[Math.floor((i - 1) / 2)]).toBeGreaterThanOrEqual(v);
    });
  });

  it('o que mudou de um passo para o outro', () => {
    let sawGrowth = false;
    let sawChange = false;
    for (let i = 1; i < t.steps.length; i++) {
      const now = findCollections(t.steps[i]);
      const before = findCollections(t.steps[i - 1]);
      for (const c of now) {
        const prev = previousOf(c, before);
        if (c.kind === 'heap') {
          if (changedPositions(c, prev as HeapTree | undefined).size) sawChange = true;
        } else {
          if (grew(c, prev as HashTable | undefined)) sawGrowth = true;
          if (changedKeys(c, prev as HashTable | undefined).size) sawChange = true;
        }
      }
    }
    expect(sawGrowth).toBe(true); // a tabela das palavras passa de 8 para 16 posições
    expect(sawChange).toBe(true);
  });

  it('árvore do heap', () => {
    const nodes = heapLayout(['9', '5', '8', '1', '3', '2'], 400, 60);
    expect(nodes.map((n) => n.parent)).toEqual([null, 0, 0, 1, 1, 2]);
    expect(nodes[0].x).toBe(200);
    expect(nodes[3].y).toBe(120);
  });
});
