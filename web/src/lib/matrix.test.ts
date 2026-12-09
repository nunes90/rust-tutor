import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { changedCells, findMatrices, integerVars, matrixPointers, referencedCells } from './matrix';
import type { Trace } from './types';

function load(name: string): Trace {
  return JSON.parse(readFileSync(new URL(`../../../tests/expected/${name}.json`, import.meta.url), 'utf8'));
}

describe('tabela (Vec<Vec<T>>)', () => {
  const t = load('30_prog_dinamica');
  const last = [...t.steps].reverse().find((s) => findMatrices(s).length > 0)!;

  it('acha a tabela dp inteira', () => {
    const [m] = findMatrices(last);
    expect(m.names).toEqual(['dp']);
    expect(m.rows.length).toBe(5);
    expect(m.cols).toBe(5);
    // LCS("CASA", "ASSA") = 3, no canto
    expect(m.rows[4][4]).toBe('3');
    expect(m.rows[0].every((v) => v === '0')).toBe(true);
  });

  it('índices, células citadas e células que mudaram', () => {
    const i = t.steps.findIndex((s, k) => k > 0 && findMatrices(s).length > 0 && changedCells(findMatrices(t.steps[k - 1])[0], findMatrices(s)[0]).size > 0);
    const m = findMatrices(t.steps[i])[0];
    const before = findMatrices(t.steps[i - 1])[0];
    const changed = changedCells(before, m);
    expect(changed.size).toBe(1);
    const p = matrixPointers(t.steps[i], m);
    expect(p.rows.map((r) => r.name)).toEqual(['i']);
    expect(p.cols.map((c) => c.name)).toEqual(['j']);
    const vars = integerVars(t.steps[i], m);
    const refs = referencedCells('dp[i][j] = dp[i - 1][j].max(dp[i][j - 1]);', ['dp'], vars);
    const [r, c] = [vars.get('i')!, vars.get('j')!];
    expect([...refs].sort()).toEqual([`${r},${c}`, `${r - 1},${c}`, `${r},${c - 1}`].sort());
  });

  it('sem tabela nos outros exemplos', () => {
    expect(load('15_ordenacao').steps.some((s) => findMatrices(s).length > 0)).toBe(false);
  });
});
