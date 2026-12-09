import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { buildCallTree, callLabel, callState, hasCallTree, layoutCalls } from './calls';
import type { Trace } from './types';

function load(name: string): Trace {
  return JSON.parse(readFileSync(new URL(`../../../tests/expected/${name}.json`, import.meta.url), 'utf8'));
}

describe('árvore de chamadas', () => {
  const t = load('26_recursao');
  const tree = buildCallTree(t.steps, t.returns);

  it('uma chamada por nó, com os filhos em ordem', () => {
    // main, fatorial(4..0) = 5 chamadas, fib(4) = 9 chamadas
    expect(tree.nodes.size).toBe(15);
    const main = tree.nodes.get(tree.root!)!;
    expect(main.name).toBe('main');
    const [fat, fib] = main.children.map((id) => tree.nodes.get(id)!);
    expect(callLabel(fat)).toBe('fatorial(4)');
    expect(fat.ret).toBe('24');
    expect(callLabel(fib)).toBe('fib(4)');
    expect(fib.ret).toBe('3');
    // fib(4) chama fib(3) e fib(2), nessa ordem
    expect(fib.children.map((id) => callLabel(tree.nodes.get(id)!))).toEqual(['fib(3)', 'fib(2)']);
    expect(tree.maxDepth).toBe(5);
    expect(hasCallTree(tree)).toBe(true);
  });

  it('estados num passo', () => {
    const fib = [...tree.nodes.values()].find((n) => callLabel(n) === 'fib(4)')!;
    const i = fib.first + 2; // já dentro de fib(3)
    const stack = new Set(t.steps[i].frames.map((f) => f.call!));
    const current = t.steps[i].frames[0].call!;
    expect(callState(fib, i, stack, current)).toBe('active');
    expect(callState(tree.nodes.get(current)!, i, stack, current)).toBe('current');
    const fat = [...tree.nodes.values()].find((n) => callLabel(n) === 'fatorial(4)')!;
    expect(callState(fat, i, stack, current)).toBe('done');
    const last = [...tree.nodes.values()].at(-1)!;
    expect(callState(last, i, stack, current)).toBe('future');
  });

  it('posições sem sobreposição, pai no meio dos filhos', () => {
    const { placed, width } = layoutCalls(tree, (n) => callLabel(n).length * 8 + 20);
    const byLevel = new Map<number, { x: number; width: number }[]>();
    for (const p of placed.values()) {
      const list = byLevel.get(p.y) ?? [];
      list.push(p);
      byLevel.set(p.y, list);
    }
    for (const list of byLevel.values()) {
      list.sort((a, b) => a.x - b.x);
      for (let k = 1; k < list.length; k++) expect(list[k].x).toBeGreaterThanOrEqual(list[k - 1].x + list[k - 1].width);
    }
    const fib = [...tree.nodes.values()].find((n) => callLabel(n) === 'fib(4)')!;
    const [a, b] = fib.children.map((id) => placed.get(id)!);
    const p = placed.get(fib.id)!;
    expect(p.x + p.width / 2).toBeCloseTo((a.x + a.width / 2 + b.x + b.width / 2) / 2, 0);
    expect(width).toBeGreaterThan(0);
  });

  it('programa sem funções: sem árvore', () => {
    const one = load('01_ipaddr');
    expect(hasCallTree(buildCallTree(one.steps, one.returns))).toBe(false);
  });
});

describe('árvore do merge sort', () => {
  const t = load('28_merge_sort');
  const tree = buildCallTree(t.steps, t.returns);
  it('cada metade com o vetor ordenado que voltou', () => {
    const main = tree.nodes.get(tree.root!)!;
    const raiz = tree.nodes.get(main.children[0])!;
    expect(raiz.name).toBe('merge_sort');
    expect(raiz.ret).toBe('[3, 9, 27, 38, 43]');
    const filhos = raiz.children.map((id) => tree.nodes.get(id)!);
    expect(filhos.map((n) => n.name)).toEqual(['merge_sort', 'merge_sort', 'juntar']);
    expect(filhos.map((n) => n.ret)).toEqual(['[27, 38]', '[3, 9, 43]', '[3, 9, 27, 38, 43]']);
  });
});

describe('árvore do quick sort', () => {
  const t = load('29_quick_sort');
  const tree = buildCallTree(t.steps, t.returns);
  it('fatias com o tamanho delas, não o vetor inteiro', () => {
    const labels = [...tree.nodes.values()].filter((n) => n.name === 'quick_sort').map(callLabel);
    expect(labels[0]).toBe('quick_sort([7, 2, 9, 4, 3, 8])');
    expect(labels[1]).toBe('quick_sort([7, 2, 4, 3])');
    expect(labels).toContain('quick_sort([])');
    expect(labels).toContain('quick_sort([9])');
  });
});

describe('árvore do backtracking', () => {
  const t = load('32_backtracking');
  const tree = buildCallTree(t.steps, t.returns);
  it('o argumento que não muda sai do rótulo', () => {
    const calls = [...tree.nodes.values()].filter((n) => n.name === 'subconjuntos');
    expect(calls.length).toBe(15);
    expect(calls[0].args.find((a) => a.name === 'itens')?.constant).toBe(true);
    expect(callLabel(calls[0])).toBe('subconjuntos(0, [])');
    // 8 folhas: os subconjuntos
    expect(calls.filter((n) => n.children.length === 0).length).toBe(8);
  });
});
