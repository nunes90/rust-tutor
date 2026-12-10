import { describe, expect, it } from 'vitest';
import { decodeShare, encodeShare } from './share';

describe('link de compartilhamento', () => {
  it('vai e volta, com acentos e emoji', async () => {
    const state = { code: 'fn main() {\n    println!("olá, ação 🦀");\n}\n', stdin: '42\n', name: 'teste.rs', step: 3, tab: 'memoria' };
    const hash = await encodeShare(state);
    expect(hash.startsWith('#c=')).toBe(true);
    expect(hash).toMatch(/^#c=[A-Za-z0-9_-]+$/);
    expect(await decodeShare(hash)).toEqual(state);
  });

  it('comprime código repetitivo', async () => {
    const code = 'let x = 1;\n'.repeat(500);
    const hash = await encodeShare({ code, stdin: '' });
    expect(hash.length).toBeLessThan(code.length / 10);
  });

  it('recusa o que não é um link válido', async () => {
    expect(await decodeShare('')).toBeNull();
    expect(await decodeShare('#outra-coisa')).toBeNull();
    expect(await decodeShare('#c=nao-e-deflate')).toBeNull();
  });

  it('descarta campos estranhos', async () => {
    const hash = await encodeShare({ code: 'fn main() {}', stdin: '', name: '../../etc/passwd', step: -1 });
    const back = await decodeShare(hash);
    expect(back?.name).toBeUndefined();
    expect(back?.step).toBeUndefined();
  });
});

import { imageFileName } from './exportImage';

describe('nome da imagem', () => {
  it('exemplo, passo e aba', () => {
    expect(imageFileName('28_merge_sort.rs', 11, 'chamadas', 'png')).toBe('rust-tutor-28_merge_sort-passo-12-chamadas.png');
    expect(imageFileName('meu arquivo (1).rs', null, 'memoria', 'svg')).toBe('rust-tutor-meu_arquivo_1_-memoria.svg');
  });
});
