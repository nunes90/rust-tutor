import { describe, expect, it } from 'vitest';
import { CLASSES, formatOps, formatTime, log10Factorial, log10GammaPlusOne } from './bigo';

const at = (id: string, n: number) => CLASSES.find((c) => c.id === id)!.log10(n);

describe('Big-O', () => {
  it('fatorial em log10, exato e por Stirling', () => {
    expect(log10Factorial(5)).toBeCloseTo(Math.log10(120), 10);
    expect(log10Factorial(1000)).toBeCloseTo(2567.6046, 3); // 1000! tem 2568 dígitos
    expect(log10Factorial(200_000)).toBeCloseTo(973_350.1524, 3); // soma exata: 973350,15236
  });

  it('gama liga os fatoriais', () => {
    for (const n of [1, 2, 5, 10, 20, 50]) expect(log10GammaPlusOne(n)).toBeCloseTo(log10Factorial(n), 8);
    expect(log10GammaPlusOne(2.5)).toBeGreaterThan(log10Factorial(2));
    expect(log10GammaPlusOne(2.5)).toBeLessThan(log10Factorial(3));
  });

  it('operações em cada classe', () => {
    expect(formatOps(at('n2', 1000))).toBe('1.000.000');
    expect(formatOps(at('nlogn', 1024))).toBe('10.240');
    expect(formatOps(at('log', 1))).toBe('0');
    expect(formatOps(at('2n', 100))).toBe('1,3 × 10³⁰');
  });

  it('tempo a 10⁹ operações por segundo', () => {
    expect(formatTime(at('n', 1e9))).toBe('1 s');
    expect(formatTime(at('n2', 1e6))).toBe('17 min');
    expect(formatTime(at('2n', 100))).toMatch(/idade do universo/);
    expect(formatTime(at('1', 10))).toBe('1 ns');
  });
});
