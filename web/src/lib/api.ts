import type { Example, RunResponse, Trace } from './types';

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
