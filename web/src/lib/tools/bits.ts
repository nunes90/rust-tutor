// Inteiros do Rust, bit a bit: tipos de u8 a i128, literais, operações com as
// regras de overflow do Rust (operador em modo debug, wrapping_*, checked_*,
// saturating_*, overflowing_*) e casts com `as`. Tudo em BigInt, para os 128 bits.
// Os testes comparam com casos gerados por um programa Rust (tests/tools/gen_bits.rs).

export const INT_TYPES = ['u8', 'u16', 'u32', 'u64', 'u128', 'usize', 'i8', 'i16', 'i32', 'i64', 'i128', 'isize'] as const;
export type IntType = (typeof INT_TYPES)[number];

export interface TypeInfo {
  name: IntType;
  bits: number;
  signed: boolean;
  min: bigint;
  max: bigint;
}

/** Tamanho, sinal e limites de um tipo. `usize` e `isize`: 64 bits (como num computador de 64 bits). */
export function typeInfo(name: IntType): TypeInfo {
  const signed = name.startsWith('i');
  const rest = name.slice(1);
  const bits = rest === 'size' ? 64 : Number(rest);
  const min = signed ? -(1n << BigInt(bits - 1)) : 0n;
  const max = signed ? (1n << BigInt(bits - 1)) - 1n : (1n << BigInt(bits)) - 1n;
  return { name, bits, signed, min, max };
}

/** Reduz um inteiro qualquer ao tipo, como o hardware faz (complemento de dois). */
export function wrap(value: bigint, t: TypeInfo): bigint {
  const size = 1n << BigInt(t.bits);
  let v = ((value % size) + size) % size;
  if (t.signed && v > t.max) v -= size;
  return v;
}

/** Os bits do valor, do mais significativo para o menos, com a largura do tipo. */
export function toBits(value: bigint, t: TypeInfo): string {
  const raw = value < 0n ? value + (1n << BigInt(t.bits)) : value;
  return raw.toString(2).padStart(t.bits, '0');
}

/** Valor a partir dos bits (complemento de dois para os com sinal). */
export function fromBits(bits: string, t: TypeInfo): bigint {
  return wrap(BigInt('0b' + (bits || '0')), t);
}

export function toHex(value: bigint, t: TypeInfo): string {
  const raw = value < 0n ? value + (1n << BigInt(t.bits)) : value;
  return '0x' + raw.toString(16).padStart(t.bits / 4, '0');
}

export type Parsed = { ok: true; value: bigint } | { ok: false; error: string };

/**
 * Lê um literal como o Rust: decimal, 0x, 0o, 0b, com `_` e sinal; aceita o sufixo
 * do próprio tipo (`255u8`). Fora do intervalo, o erro é o do compilador.
 */
export function parseLiteral(text: string, t: TypeInfo): Parsed {
  let s = text.trim().replace(/_/g, '');
  if (s === '') return { ok: false, error: 'digite um número' };
  const suffix = s.match(/(u8|u16|u32|u64|u128|usize|i8|i16|i32|i64|i128|isize)$/);
  if (suffix) {
    if (suffix[1] !== t.name) return { ok: false, error: `o sufixo ${suffix[1]} não é do tipo ${t.name}` };
    s = s.slice(0, -suffix[1].length);
  }
  let negative = false;
  if (s.startsWith('-')) {
    negative = true;
    s = s.slice(1);
  }
  let value: bigint;
  try {
    if (/^0x[0-9a-f]+$/i.test(s) || /^0b[01]+$/i.test(s) || /^0o[0-7]+$/i.test(s)) value = BigInt(s.toLowerCase());
    else if (/^\d+$/.test(s)) value = BigInt(s);
    else return { ok: false, error: `"${text.trim()}" não é um literal inteiro` };
  } catch {
    return { ok: false, error: `"${text.trim()}" não é um literal inteiro` };
  }
  if (negative) {
    if (!t.signed) return { ok: false, error: `não dá para aplicar o - unário a ${t.name}` };
    value = -value;
  }
  if (value < t.min || value > t.max) {
    // Como o rustc: "literal out of range for `u8`" (e, com sinal, o intervalo).
    return { ok: false, error: `literal fora do intervalo de ${t.name} (${t.min} a ${t.max})` };
  }
  return { ok: true, value };
}

// ---------------------------------------------------------------- operações

/** Resultado de uma variante: um valor, `None`, um pânico ou "não existe para este tipo". */
export type Outcome =
  | { kind: 'value'; value: bigint }
  | { kind: 'none' }
  | { kind: 'pair'; value: bigint; overflow: boolean }
  | { kind: 'panic'; message: string }
  | { kind: 'missing' };

export interface Variants {
  /** O operador (`a + b`) em modo debug, onde overflow é pânico. */
  plain: Outcome;
  wrapping: Outcome;
  checked: Outcome;
  saturating: Outcome;
  overflowing: Outcome;
}

export const BINARY_OPS = ['add', 'sub', 'mul', 'div', 'rem', 'pow', 'shl', 'shr', 'and', 'or', 'xor'] as const;
export type BinaryOp = (typeof BINARY_OPS)[number];

export const OP_SYMBOL: Record<BinaryOp, string> = {
  add: '+', sub: '-', mul: '*', div: '/', rem: '%', pow: 'pow', shl: '<<', shr: '>>', and: '&', or: '|', xor: '^',
};

const value = (v: bigint): Outcome => ({ kind: 'value', value: v });
const panic = (message: string): Outcome => ({ kind: 'panic', message });
const NONE: Outcome = { kind: 'none' };
const MISSING: Outcome = { kind: 'missing' };

const clamp = (v: bigint, t: TypeInfo) => (v > t.max ? t.max : v < t.min ? t.min : v);

/** Divisão inteira do Rust: trunca em direção ao zero (BigInt já faz assim). */
function arith(op: 'add' | 'sub' | 'mul', a: bigint, b: bigint): bigint {
  return op === 'add' ? a + b : op === 'sub' ? a - b : a * b;
}

const OVERFLOW_VERB: Record<'add' | 'sub' | 'mul', string> = { add: 'add', sub: 'subtract', mul: 'multiply' };

/**
 * Todas as variantes de `a op b` no tipo `t`. Em `shl`, `shr` e `pow`, `b` é o
 * `u32` do Rust (o deslocamento, o expoente).
 */
export function binary(op: BinaryOp, a: bigint, b: bigint, t: TypeInfo): Variants {
  switch (op) {
    case 'add':
    case 'sub':
    case 'mul': {
      const exact = arith(op, a, b);
      const wrapped = wrap(exact, t);
      const overflow = exact !== wrapped;
      return {
        plain: overflow ? panic(`attempt to ${OVERFLOW_VERB[op]} with overflow`) : value(exact),
        wrapping: value(wrapped),
        checked: overflow ? NONE : value(exact),
        saturating: value(clamp(exact, t)),
        overflowing: { kind: 'pair', value: wrapped, overflow },
      };
    }
    case 'div':
    case 'rem': {
      const zeroMsg = op === 'div' ? 'attempt to divide by zero' : 'attempt to calculate the remainder with a divisor of zero';
      if (b === 0n) {
        return {
          plain: panic(zeroMsg),
          wrapping: panic(zeroMsg),
          checked: NONE,
          saturating: op === 'div' ? panic(zeroMsg) : MISSING,
          overflowing: panic(zeroMsg),
        };
      }
      // Só MIN / -1 transborda: o resultado (MAX + 1) não cabe.
      const overflow = t.signed && a === t.min && b === -1n;
      if (op === 'div') {
        return {
          plain: overflow ? panic('attempt to divide with overflow') : value(a / b),
          wrapping: value(overflow ? t.min : a / b),
          checked: overflow ? NONE : value(a / b),
          saturating: value(overflow ? t.max : a / b),
          overflowing: { kind: 'pair', value: overflow ? t.min : a / b, overflow },
        };
      }
      return {
        plain: overflow ? panic('attempt to calculate the remainder with overflow') : value(a % b),
        wrapping: value(overflow ? 0n : a % b),
        checked: overflow ? NONE : value(a % b),
        saturating: MISSING, // não existe saturating_rem
        overflowing: { kind: 'pair', value: overflow ? 0n : a % b, overflow },
      };
    }
    case 'pow': {
      // Com |a| >= 2 e expoente maior que o número de bits, o overflow é certo; aí o
      // resultado exato seria astronômico (b vai até u32::MAX), então o wrapping sai
      // por exponenciação modular e o saturating pelo sinal.
      const big = (a > 1n || a < -1n) && b > BigInt(t.bits);
      const exact = big ? null : b === 0n ? 1n : a ** b;
      const wrapped = exact !== null ? wrap(exact, t) : wrap(modPow(a, b, 1n << BigInt(t.bits)), t);
      const overflow = exact === null || exact !== wrapped;
      const negative = a < 0n && b % 2n === 1n;
      const saturated = exact !== null ? clamp(exact, t) : negative ? t.min : t.max;
      return {
        plain: overflow ? panic('attempt to multiply with overflow') : value(exact!),
        wrapping: value(wrapped),
        checked: overflow ? NONE : value(exact!),
        saturating: value(saturated),
        overflowing: { kind: 'pair', value: wrapped, overflow },
      };
    }
    case 'shl':
    case 'shr': {
      const bits = BigInt(t.bits);
      const tooFar = b >= bits;
      const amount = b % bits; // wrapping_shl usa o deslocamento módulo o tamanho
      const shifted = shift(op, a, amount, t);
      const msg = `attempt to shift ${op === 'shl' ? 'left' : 'right'} with overflow`;
      return {
        plain: tooFar ? panic(msg) : value(shifted),
        wrapping: value(shifted),
        checked: tooFar ? NONE : value(shifted),
        saturating: MISSING, // saturating_shl não existe na versão estável
        overflowing: { kind: 'pair', value: shifted, overflow: tooFar },
      };
    }
    case 'and':
    case 'or':
    case 'xor': {
      const r = op === 'and' ? a & b : op === 'or' ? a | b : a ^ b; // BigInt: complemento de dois infinito
      return { plain: value(wrap(r, t)), wrapping: MISSING, checked: MISSING, saturating: MISSING, overflowing: MISSING };
    }
  }
}

function modPow(base: bigint, exp: bigint, mod: bigint): bigint {
  let result = 1n;
  let b = ((base % mod) + mod) % mod;
  let e = exp;
  while (e > 0n) {
    if (e & 1n) result = (result * b) % mod;
    b = (b * b) % mod;
    e >>= 1n;
  }
  return result;
}

function shift(op: 'shl' | 'shr', a: bigint, amount: bigint, t: TypeInfo): bigint {
  if (op === 'shl') return wrap(a << amount, t);
  // >> é aritmético nos com sinal (repete o bit de sinal) e lógico nos sem sinal;
  // em BigInt, a >> n já é aritmético, e os sem sinal são sempre >= 0.
  return wrap(a >> amount, t);
}

/** `!a`, `-a` (com variantes) e as consultas de um valor. */
export function unary(a: bigint, t: TypeInfo) {
  const minNeg = t.signed && a === t.min;
  const neg: Variants = t.signed
    ? {
        plain: minNeg ? panic('attempt to negate with overflow') : value(-a),
        wrapping: value(minNeg ? t.min : -a),
        checked: minNeg ? NONE : value(-a),
        saturating: value(minNeg ? t.max : -a),
        overflowing: { kind: 'pair', value: minNeg ? t.min : -a, overflow: minNeg },
      }
    : {
        plain: MISSING, // -x não compila num tipo sem sinal
        wrapping: value(wrap(-a, t)),
        checked: a === 0n ? value(0n) : NONE,
        saturating: MISSING,
        overflowing: { kind: 'pair', value: wrap(-a, t), overflow: a !== 0n },
      };
  const bits = toBits(a, t);
  const ones = [...bits].filter((c) => c === '1').length;
  return {
    not: wrap(~a, t),
    neg,
    countOnes: ones,
    countZeros: t.bits - ones,
    leadingZeros: bits.indexOf('1') === -1 ? t.bits : bits.indexOf('1'),
    trailingZeros: bits.lastIndexOf('1') === -1 ? t.bits : t.bits - 1 - bits.lastIndexOf('1'),
    reverseBits: fromBits([...bits].reverse().join(''), t),
    swapBytes: t.bits === 8 ? a : fromBits(bytesOf(bits).reverse().join(''), t),
    isPowerOfTwo: !t.signed ? ones === 1 : null,
    abs: t.signed ? (minNeg ? panic('attempt to negate with overflow') : value(a < 0n ? -a : a)) : null,
    beBytes: bytesOf(bits).map((b) => parseInt(b, 2)),
  };
}

function bytesOf(bits: string): string[] {
  return bits.match(/.{8}/g) ?? [];
}

/** `a.rotate_left(n)` / `rotate_right`: os bits que saem de um lado entram do outro. */
export function rotate(a: bigint, n: number, left: boolean, t: TypeInfo): bigint {
  const bits = toBits(a, t);
  const k = ((left ? n : -n) % t.bits + t.bits) % t.bits;
  return fromBits(bits.slice(k) + bits.slice(0, k), t);
}

/** `a as U`: trunca ou estende (com o sinal, se a origem tem sinal). */
export function cast(a: bigint, to: TypeInfo): bigint {
  return wrap(a, to);
}
