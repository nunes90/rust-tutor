// Navegação pelo trace. Tudo acontece sobre a lista de passos já gravada, então
// voltar no tempo custa o mesmo que avançar.

import type { Step } from './types';

export function clamp(i: number, steps: Step[]): number {
  return Math.max(0, Math.min(i, steps.length - 1));
}

/** Próximo passo (step into: entra nas funções). */
export function stepInto(i: number, steps: Step[]): number {
  return clamp(i + 1, steps);
}

export function stepBack(i: number, steps: Step[]): number {
  return clamp(i - 1, steps);
}

/** Step over: próximo passo no mesmo frame ou num mais externo (pula o corpo das chamadas). */
export function stepOver(i: number, steps: Step[]): number {
  const depth = steps[i]?.depth ?? 0;
  for (let j = i + 1; j < steps.length; j++) {
    if (steps[j].depth <= depth) return j;
  }
  return steps.length - 1;
}

/** Step out: próximo passo num frame mais externo (termina a função atual). */
export function stepOut(i: number, steps: Step[]): number {
  const depth = steps[i]?.depth ?? 0;
  for (let j = i + 1; j < steps.length; j++) {
    if (steps[j].depth < depth) return j;
  }
  return steps.length - 1;
}

/** Continua até o próximo passo numa linha com breakpoint; sem nenhum, vai ao fim. */
export function continueTo(i: number, steps: Step[], breakpoints: Set<number>): number {
  for (let j = i + 1; j < steps.length; j++) {
    const line = steps[j].line;
    if (line !== null && breakpoints.has(line)) return j;
  }
  return steps.length - 1;
}

/** O mesmo, para trás; sem nenhum, vai ao começo. */
export function reverseContinueTo(i: number, steps: Step[], breakpoints: Set<number>): number {
  for (let j = i - 1; j >= 0; j--) {
    const line = steps[j].line;
    if (line !== null && breakpoints.has(line)) return j;
  }
  return 0;
}

/** Linha executada no passo anterior (o Python Tutor destaca as duas). */
export function previousLine(i: number, steps: Step[]): number | null {
  return i > 0 ? steps[i - 1].line : null;
}

export interface Stats {
  frames: number;
  variables: number;
  stackBytes: number;
  heapObjects: number;
  heapBytes: number;
}

export function stats(step: Step | undefined): Stats {
  if (!step) return { frames: 0, variables: 0, stackBytes: 0, heapObjects: 0, heapBytes: 0 };
  const locals = step.frames.flatMap((f) => f.locals);
  return {
    frames: step.frames.length,
    variables: locals.length,
    stackBytes: locals.reduce((sum, v) => sum + (v.size ?? 0), 0),
    heapObjects: step.heap.filter((o) => o.kind === 'heap').length,
    heapBytes: step.heap.filter((o) => o.kind === 'heap').reduce((sum, o) => sum + (o.size ?? 0), 0),
  };
}

/** Saída do programa até o passo: os primeiros `stdout_len` bytes (UTF-8, não caracteres). */
export function stdoutUntil(stdout: string, len: number): string {
  const bytes = new TextEncoder().encode(stdout);
  return new TextDecoder().decode(bytes.slice(0, len));
}
