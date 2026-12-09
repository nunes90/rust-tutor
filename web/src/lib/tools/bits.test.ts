// Compara a calculadora de bits com o Rust: cada linha de bits.fixture.txt foi
// gerada por tests/tools/gen_bits.rs (rustc em modo debug).
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { binary, cast, parseLiteral, rotate, typeInfo, toBits, unary, type IntType, type Outcome } from './bits';

const lines = readFileSync(new URL('./bits.fixture.txt', import.meta.url), 'utf8').trim().split('\n');

function show(o: Outcome): string {
  switch (o.kind) {
    case 'value':
      return `v:${o.value}`;
    case 'none':
      return 'none';
    case 'pair':
      return `p:${o.value}:${o.overflow}`;
    case 'panic':
      return `panic:${o.message}`;
    case 'missing':
      return '-';
  }
}

describe('calculadora de bits contra o Rust', () => {
  it('operações binárias: operador, wrapping, checked, saturating e overflowing', () => {
    const wrong: string[] = [];
    for (const line of lines.filter((l) => l.startsWith('bin\t'))) {
      const [, type, op, a, b, ...expected] = line.split('\t');
      const t = typeInfo(type as IntType);
      const v = binary(op as never, BigInt(a), BigInt(b), t);
      const got = [v.plain, v.wrapping, v.checked, v.saturating, v.overflowing].map(show);
      // checked em pânico não acontece; o gerador escreve "panic" sem mensagem
      if (got.join('\t') !== expected.join('\t')) wrong.push(`${line}\n  ts: ${got.join('\t')}`);
    }
    expect(wrong.slice(0, 5)).toEqual([]);
  });

  it('unárias: neg, !, contagens, reverse_bits, swap_bytes, abs e rotações', () => {
    const wrong: string[] = [];
    for (const line of lines.filter((l) => l.startsWith('un\t'))) {
      const [, type, a, ...expected] = line.split('\t');
      const t = typeInfo(type as IntType);
      const u = unary(BigInt(a), t);
      const got = [
        ...[u.neg.plain, u.neg.wrapping, u.neg.checked, u.neg.saturating, u.neg.overflowing].map(show),
        `v:${u.not}`,
        String(u.countOnes),
        String(u.leadingZeros),
        String(u.trailingZeros),
        `v:${u.reverseBits}`,
        `v:${u.swapBytes}`,
        u.abs === null ? '-' : show(u.abs),
        `v:${rotate(BigInt(a), 3, true, t)}`,
        `v:${rotate(BigInt(a), 3, false, t)}`,
      ];
      if (got.join('\t') !== expected.join('\t')) wrong.push(`${line}\n  ts: ${got.join('\t')}`);
    }
    expect(wrong.slice(0, 5)).toEqual([]);
  });

  it('casts com as', () => {
    const wrong: string[] = [];
    for (const line of lines.filter((l) => l.startsWith('cast\t'))) {
      const [, , a, to, expected] = line.split('\t');
      const got = `v:${cast(BigInt(a), typeInfo(to as IntType))}`;
      if (got !== expected) wrong.push(`${line}  ts: ${got}`);
    }
    expect(wrong.slice(0, 5)).toEqual([]);
  });

  it('literais como o compilador', () => {
    const u8 = typeInfo('u8');
    const i8 = typeInfo('i8');
    expect(parseLiteral('0xFF', u8)).toEqual({ ok: true, value: 255n });
    expect(parseLiteral('0b1010_1010', u8)).toEqual({ ok: true, value: 170n });
    expect(parseLiteral('255u8', u8)).toEqual({ ok: true, value: 255n });
    expect(parseLiteral('-128', i8)).toEqual({ ok: true, value: -128n });
    expect(parseLiteral('256', u8).ok).toBe(false);
    expect(parseLiteral('-1', u8).ok).toBe(false);
    expect(parseLiteral('12i32', u8).ok).toBe(false);
    expect(toBits(-1n, i8)).toBe('11111111');
  });
});
