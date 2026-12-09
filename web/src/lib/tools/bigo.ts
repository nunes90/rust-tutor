// Classes de complexidade: quantas operações cada uma faz para um n, em log10
// (2ⁿ e n! estouram o Number cedo: 1000! tem 2568 dígitos), e o tempo estimado.

export interface Complexity {
  id: string;
  label: string;
  /** log10 do número de operações para n (n >= 1). */
  log10: (n: number) => number;
  /** Onde isso aparece em Rust. */
  examples: string;
}

const log10 = Math.log10;
const log2 = Math.log2;

/** log10(n!), exato até 10⁵ (soma) e por Stirling acima disso. */
export function log10Factorial(n: number): number {
  if (n < 2) return 0;
  if (n <= 100_000) {
    let s = 0;
    for (let k = 2; k <= n; k++) s += log10(k);
    return s;
  }
  return (n * Math.log(n) - n + 0.5 * Math.log(2 * Math.PI * n)) / Math.LN10;
}

/**
 * log10 Γ(x + 1), que vale log10(x!) nos inteiros e liga os pontos sem degraus
 * (para desenhar a curva de n!). Aproximação de Lanczos (g = 7).
 */
export function log10GammaPlusOne(x: number): number {
  const g = 7;
  const c = [
    0.99999999999980993, 676.5203681218851, -1259.1392167224028, 771.32342877765313, -176.61502916214059,
    12.507343278686905, -0.13857109526572012, 9.9843695780195716e-6, 1.5056327351493116e-7,
  ];
  const z = x; // Γ(z + 1)
  let a = c[0];
  const t = z + g + 0.5;
  for (let i = 1; i < g + 2; i++) a += c[i] / (z + i);
  const ln = 0.5 * Math.log(2 * Math.PI) + (z + 0.5) * Math.log(t) - t + Math.log(a);
  return ln / Math.LN10;
}

const SUP: Record<string, string> = { '0': '⁰', '1': '¹', '2': '²', '3': '³', '4': '⁴', '5': '⁵', '6': '⁶', '7': '⁷', '8': '⁸', '9': '⁹', '.': '·', '-': '⁻' };

/** 10 elevado a `exp`, escrito com expoente sobrescrito (10²⁰). */
export function powerOfTen(exp: number): string {
  return '10' + [...String(exp)].map((ch) => SUP[ch] ?? ch).join('');
}

/** log10 de uma quantidade que pode ser zero (log n em n = 1): zero vira -Infinity. */
const safe = (v: number) => (v <= 0 ? -Infinity : log10(v));

export const CLASSES: Complexity[] = [
  { id: '1', label: 'O(1)', log10: () => 0, examples: 'v[i], HashMap::get (em média), Vec::push (amortizado)' },
  { id: 'log', label: 'O(log n)', log10: (n) => safe(log2(n)), examples: 'binary_search, BTreeMap::get' },
  { id: 'n', label: 'O(n)', log10: (n) => log10(n), examples: 'iter().sum(), contains, Vec::insert(0, x)' },
  { id: 'nlogn', label: 'O(n log n)', log10: (n) => log10(n) + safe(log2(n)), examples: 'sort, sort_unstable' },
  { id: 'n2', label: 'O(n²)', log10: (n) => 2 * log10(n), examples: 'ordenação por bolha, dois laços aninhados' },
  { id: 'n3', label: 'O(n³)', log10: (n) => 3 * log10(n), examples: 'três laços aninhados, multiplicação de matrizes ingênua' },
  { id: '2n', label: 'O(2ⁿ)', log10: (n) => n * log10(2), examples: 'fibonacci recursivo ingênuo, todos os subconjuntos' },
  { id: 'fact', label: 'O(n!)', log10: (n) => log10Factorial(n), examples: 'todas as permutações (força bruta)' },
];

/** Operações para mostrar: inteiras até 10¹⁵, depois em notação científica. */
export function formatOps(lg: number): string {
  if (lg === -Infinity) return '0';
  if (lg < 15) {
    const v = 10 ** lg;
    return v < 10 ? v.toLocaleString('pt-BR', { maximumFractionDigits: 2 }) : Math.round(v).toLocaleString('pt-BR');
  }
  const exp = Math.floor(lg);
  const mant = 10 ** (lg - exp);
  return `${mant.toLocaleString('pt-BR', { maximumFractionDigits: 1 })} × ${powerOfTen(exp)}`;
}

const UNITS: [string, number][] = [
  ['ns', 1e-9],
  ['µs', 1e-6],
  ['ms', 1e-3],
  ['s', 1],
  ['min', 60],
  ['h', 3600],
  ['dias', 86400],
  ['anos', 31_557_600],
];
/** log10 da idade do universo em segundos (≈ 13,8 bilhões de anos). */
const UNIVERSE = log10(13.8e9 * 31_557_600);

/** Tempo para `lg` (log10) operações a `perSecond` operações por segundo. */
export function formatTime(lg: number, perSecond = 1e9): string {
  if (lg === -Infinity) return 'nada';
  const seconds = lg - log10(perSecond);
  if (seconds > UNIVERSE) {
    const times = seconds - UNIVERSE;
    return times < 3 ? `${Math.round(10 ** times).toLocaleString('pt-BR')} vezes a idade do universo` : `${powerOfTen(Math.floor(times))} vezes a idade do universo`;
  }
  const s = 10 ** seconds;
  if (s < 1e-9) return 'menos de 1 ns';
  let unit = UNITS[0];
  for (const u of UNITS) if (s >= u[1]) unit = u;
  const v = s / unit[1];
  return `${v.toLocaleString('pt-BR', { maximumFractionDigits: v < 10 ? 1 : 0 })} ${unit[0]}`;
}
