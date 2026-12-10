import type { Example, Health, ProjectInfo, RunResponse, Trace, TypeLayout } from './types';

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  let response: Response;
  try {
    response = await fetch(path, init);
  } catch {
    throw new Error('O servidor não respondeu. Rode `cargo run -- serve` na pasta server.');
  }
  const body = await response.json().catch(() => null);
  if (!response.ok) {
    throw new Error(body?.error ?? `O servidor respondeu ${response.status}.`);
  }
  return body as T;
}

export function fetchExamples(): Promise<Example[]> {
  return request<Example[]>('/api/examples');
}

export function fetchRun(code: string, stdin: string): Promise<RunResponse> {
  return request<RunResponse>('/api/run', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code, stdin }),
  });
}

export function fetchTrace(code: string, stdin: string): Promise<Trace> {
  return request<Trace>('/api/trace', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code, stdin }),
  });
}

export function fetchHealth(): Promise<Health> {
  return request<Health>('/api/health');
}

function post<T>(path: string, body: unknown): Promise<T> {
  return request<T>(path, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body),
  });
}

export type ReprCResult = { ok: true; types: TypeLayout[] } | { ok: false; reason: string };

/** O layout dos tipos com #[repr(C)] em cada struct e enum (um arquivo ou um projeto). */
export function fetchReprC(source: { code: string } | { path: string; bin: string }): Promise<ReprCResult> {
  return post<ReprCResult>('/api/layout/repr-c', source);
}

export interface DirListing {
  /** A pasta listada, canônica. */
  path: string;
  parent: string | null;
  /** A pasta do usuário (o `~`). */
  home: string | null;
  /** A própria pasta tem Cargo.toml. */
  cargo: boolean;
  entries: { name: string; cargo: boolean }[];
  truncated: boolean;
}

/** As subpastas de `path` (vazio: a pasta do usuário), para escolher o projeto. */
export function listDirs(path: string): Promise<DirListing> {
  return post<DirListing>('/api/fs/dirs', { path });
}

/** Lê o projeto Cargo em `path` (pasta, subpasta ou Cargo.toml; aceita `~`). */
export function openProject(path: string): Promise<ProjectInfo> {
  return post<ProjectInfo>('/api/project/open', { path });
}

export function fetchProjectTrace(root: string, bin: string, stdin: string): Promise<Trace> {
  return post<Trace>('/api/project/trace', { path: root, bin, stdin });
}

export function fetchProjectRun(root: string, bin: string, stdin: string): Promise<RunResponse> {
  return post<RunResponse>('/api/project/run', { path: root, bin, stdin });
}

export interface RegexFlags {
  case_insensitive: boolean;
  multi_line: boolean;
  dot_matches_new_line: boolean;
  ignore_whitespace: boolean;
  swap_greed: boolean;
}

export interface RegexCapture {
  start: number;
  end: number;
  text: string;
}

export interface RegexMatch extends RegexCapture {
  /** Um por grupo; o 0 é a correspondência inteira; null se o grupo não participou. */
  captures: (RegexCapture | null)[];
}

export type RegexResult =
  | {
      status: 'ok';
      groups: { index: number; name: string | null }[];
      matches: RegexMatch[];
      truncated: boolean;
      replaced: string | null;
      explanation: { depth: number; text: string; start: number; end: number }[];
    }
  | { status: 'error'; message: string; start: number | null; end: number | null };

/** Roda o padrão com o crate regex no servidor. Posições em unidades UTF-16. */
export function fetchRegex(
  body: { pattern: string; text: string; flags: RegexFlags; replacement: string | null },
  signal?: AbortSignal,
): Promise<RegexResult> {
  return request<RegexResult>('/api/regex', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(body),
    signal,
  });
}

export interface ComplexityReason {
  line: number;
  code: string;
  text: string;
  kind: 'time' | 'space';
  cost: string;
  dominant: boolean;
}

export interface ComplexityFunction {
  name: string;
  line: number;
  end_line: number;
  time: string;
  time_class: string;
  space: string;
  space_class: string;
  n_meaning: string | null;
  reasons: ComplexityReason[];
}

export interface ComplexityResult {
  ok: boolean;
  error: { message: string; line: number; column: number } | null;
  functions: ComplexityFunction[];
}

export function fetchComplexity(code: string, signal?: AbortSignal): Promise<ComplexityResult> {
  return request<ComplexityResult>('/api/complexity', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ code }),
    signal,
  });
}
