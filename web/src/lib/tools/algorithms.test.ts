import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { ALGORITHMS, sameEstimate } from './algorithms';

describe('tabela de algoritmos', () => {
  it('cada linha aponta para uma função que existe no exemplo', () => {
    for (const a of ALGORITHMS) {
      const code = readFileSync(new URL(`../../../../examples/${a.example}.rs`, import.meta.url), 'utf8');
      expect(code, a.name).toMatch(new RegExp(`fn ${a.fn}\\b`));
    }
  });
  it('compara com o analisador', () => {
    expect(sameEstimate('O(n · m)', 'O(n·m)')).toBe(true);
    expect(sameEstimate('O(n·m)', 'O(n²)')).toBe(false);
    expect(sameEstimate('O(n²)', 'O(n log n)')).toBe(false);
  });
});
