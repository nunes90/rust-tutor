import { describe, expect, it } from 'vitest';
import { inlineCode } from './complexity';

describe('inlineCode', () => {
  it('separa os trechos entre crases', () => {
    expect(inlineCode('chama `bolha`, que custa O(n²)')).toEqual([
      { code: false, text: 'chama ' },
      { code: true, text: 'bolha' },
      { code: false, text: ', que custa O(n²)' },
    ]);
  });
  it('crase sem par fica como texto', () => {
    expect(inlineCode('a `b')).toEqual([{ code: false, text: 'a `b' }]);
    expect(inlineCode('`x` e `y')).toEqual([
      { code: true, text: 'x' },
      { code: false, text: ' e `y' },
    ]);
  });
});
