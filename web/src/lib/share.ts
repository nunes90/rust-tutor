// Link de compartilhamento: o código (e a entrada, o passo e a aba) vai na
// própria URL, depois do #, comprimido. Nada é guardado no servidor: quem abre o
// link roda o programa de novo e chega ao mesmo passo. O que vem depois do #
// nem é enviado ao servidor pelo navegador.

export interface SharedState {
  code: string;
  stdin: string;
  /** Nome do arquivo, para o título e o Baixar. */
  name?: string;
  /** Passo (0 em diante) e aba abertos, se havia um passo a passo. */
  step?: number;
  tab?: string;
}

const PREFIX = '#c=';

/** URLs acima disto ainda funcionam no navegador, mas alguns apps de mensagem cortam. */
export const LONG_LINK = 8000;

function toBase64Url(bytes: Uint8Array): string {
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(bin).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function fromBase64Url(text: string): Uint8Array {
  const b64 = text.replace(/-/g, '+').replace(/_/g, '/');
  const bin = atob(b64 + '='.repeat((4 - (b64.length % 4)) % 4));
  return Uint8Array.from(bin, (c) => c.charCodeAt(0));
}

async function pipe(bytes: Uint8Array, stream: CompressionStream | DecompressionStream): Promise<Uint8Array> {
  const out = new Blob([bytes as BlobPart]).stream().pipeThrough(stream);
  return new Uint8Array(await new Response(out).arrayBuffer());
}

/** O fragmento (`#c=...`) com o estado comprimido. */
export async function encodeShare(state: SharedState): Promise<string> {
  const json = JSON.stringify({ v: 1, ...state });
  const packed = await pipe(new TextEncoder().encode(json), new CompressionStream('deflate-raw'));
  return PREFIX + toBase64Url(packed);
}

/** O estado de um fragmento `#c=...`; null se não for um link do rust-tutor ou estiver corrompido. */
export async function decodeShare(hash: string): Promise<SharedState | null> {
  if (!hash.startsWith(PREFIX)) return null;
  try {
    const bytes = await pipe(fromBase64Url(hash.slice(PREFIX.length)), new DecompressionStream('deflate-raw'));
    const data = JSON.parse(new TextDecoder().decode(bytes));
    if (data?.v !== 1 || typeof data.code !== 'string') return null;
    return {
      code: data.code,
      stdin: typeof data.stdin === 'string' ? data.stdin : '',
      name: typeof data.name === 'string' && /^[\w.-]{1,80}$/.test(data.name) ? data.name : undefined,
      step: Number.isInteger(data.step) && data.step >= 0 ? data.step : undefined,
      tab: typeof data.tab === 'string' ? data.tab : undefined,
    };
  } catch {
    return null;
  }
}
