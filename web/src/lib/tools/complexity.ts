/** Um texto com trechos entre crases: as partes ímpares são código. */
export function inlineCode(text: string): { code: boolean; text: string }[] {
  const parts = text.split('`');
  // crase sem par: o resto fica como texto comum
  if (parts.length % 2 === 0) {
    const last = parts.pop() ?? '';
    parts[parts.length - 1] += '`' + last;
  }
  return parts.map((t, i) => ({ code: i % 2 === 1, text: t })).filter((p) => p.text !== '');
}
