import { describe, expect, it } from 'vitest';
import fixture from './typeLayout.fixture.json';
import {
  cEnumBands,
  clip,
  fieldOrders,
  instanceRoles,
  instancesInTrace,
  isOfType,
  paddingBytes,
  rowStarts,
  sourceOrder,
  structBands,
  variantBands,
  variantMark,
} from './typeLayout';
import type { Step, TypeLayout } from './types';

// saída de tracer/type_layout.py para structs e enums de exemplo
const T = fixture as unknown as Record<string, TypeLayout>;
const brief = (bands: { offset: number; size: number; role: string; label: string }[]) =>
  bands.map((b) => `${b.offset}+${b.size} ${b.role} ${b.label}`);

describe('layout de tipos', () => {
  it('struct: campos na ordem da memória e o padding', () => {
    expect(brief(structBands(T.Ponto))).toEqual(['0+4 data b', '4+2 data c', '6+1 data a', '7+1 padding padding']);
    expect(fieldOrders(T.Ponto)).toEqual({ declared: ['a', 'b', 'c'], memory: ['b', 'c', 'a'] });
    expect(paddingBytes(T.Ponto)).toBe(1);
  });

  it('enum com tag: cada variante com a tag e o que fica sem uso', () => {
    const [circulo, ret, nada] = T.Forma.variants!;
    expect(brief(variantBands(T.Forma, circulo))).toEqual(['0+4 tag tag', '4+4 unused sem uso', '8+8 data r']);
    expect(brief(variantBands(T.Forma, ret))).toEqual(['0+4 tag tag', '4+4 data l', '8+4 data a', '12+4 unused sem uso']);
    expect(brief(variantBands(T.Forma, nada))).toEqual(['0+4 tag tag', '4+12 unused sem uso']);
    expect(variantMark(T.Forma, ret)).toBe('tag = 1');
  });

  it('enum com nicho: o campo que guarda o nicho e o valor que marca a outra variante', () => {
    const [v4, v6] = T.IpAddr.variants!;
    expect(brief(variantBands(T.IpAddr, v4))).toEqual([
      '0+8 niche nicho',
      '8+1 data 0',
      '9+1 data 1',
      '10+1 data 2',
      '11+1 data 3',
      '12+12 unused sem uso',
    ]);
    const v6Bands = variantBands(T.IpAddr, v6);
    expect(v6Bands.map((b) => b.niche ?? false)).toEqual([true]);
    expect(variantMark(T.IpAddr, v4)).toBe('nicho = 0xffffffffffffffff');
    expect(variantMark(T.IpAddr, v6)).toBe('os dados (guardam o nicho)');
  });

  it('enum sem dados: o valor inteiro é a tag', () => {
    expect(brief(cEnumBands(T.Cor))).toEqual(['0+1 tag tag']);
    expect(T.Cor.variants!.map((v) => v.value)).toEqual(['0', '5', '6']);
  });

  it('acha as instâncias pelo nome do tipo, sem repetir valores', () => {
    expect(isOfType('programa::Ponto', 'programa', T.Ponto)).toBe(true);
    expect(isOfType('&programa::Ponto', 'programa', T.Ponto)).toBe(false);
    expect(isOfType('programa::PontoX', 'programa', T.Ponto)).toBe(false);
    const v = (name: string, bytes: string) => ({ name, type: 'programa::Ponto', bytes, is_arg: false, decl_line: 1 });
    const step = (line: number, locals: ReturnType<typeof v>[]): Step =>
      ({ line, depth: 0, frames: [{ function: 'programa::main', line, locals }], heap: [] }) as unknown as Step;
    const steps = [step(3, [v('p', '01 00 00 00 02 00 03 00')]), step(4, [v('p', '01 00 00 00 02 00 03 00'), v('q', '09 00 00 00 02 00 03 00')])];
    const found = instancesInTrace(steps, 'programa', T.Ponto);
    expect(found.map((i) => `${i.label} ${i.where}`)).toEqual(['p passo 1, linha 3', 'q passo 2, linha 4']);
  });

  it('o papel de cada byte de uma instância vem do layout dela', () => {
    const block = {
      bytes: '00 00 00 00',
      layout: {
        segments: [
          { path: '', offset: 0, size: 4, role: 'data' as const },
          { path: 'x', offset: 0, size: 2, role: 'data' as const },
          { path: '<tag>', offset: 2, size: 1, role: 'tag' as const },
        ],
        enums: [],
      },
    };
    expect(instanceRoles(block, 4)).toEqual(['data', 'data', 'tag', 'data']);
  });

  it('quebra os bytes em linhas e corta as faixas', () => {
    expect(rowStarts(24, 16)).toEqual([0, 16]);
    expect(clip({ offset: 12, size: 8, role: 'data', label: 'x', title: '' }, 16, 16)).toEqual({ start: 0, span: 4 });
    expect(clip({ offset: 0, size: 4, role: 'data', label: 'x', title: '' }, 16, 16)).toBeNull();
  });

  it('ordena os tipos como aparecem no código', () => {
    const code = 'enum Forma {}\nstruct Ponto {}\nenum Cor {}';
    expect(sourceOrder([T.Ponto, T.Cor, T.Forma], code).map((t) => t.name)).toEqual(['Forma', 'Ponto', 'Cor']);
  });
});
