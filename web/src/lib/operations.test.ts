import { describe, expect, it } from 'vitest';
import { applyOperation, parseOperations, validValue } from './operations';

const CODE = `fn main() {
    // rust-tutor: operacao Inserir = inserir(&mut raiz, {valor});
    // rust-tutor: operacao Remover o menor = remover_menor(&mut raiz);
    let mut raiz = None;
    inserir(&mut raiz, 5);
    // rust-tutor: operacoes
}`;

describe('operações', () => {
  it('lê as operações e o marcador', () => {
    const spec = parseOperations(CODE)!;
    expect(spec.markerLine).toBe(6);
    expect(spec.operations.map((o) => o.label)).toEqual(['Inserir', 'Remover o menor']);
    expect(spec.operations.map((o) => o.needsValue)).toEqual([true, false]);
  });

  it('sem marcador ou sem operações, nada', () => {
    expect(parseOperations('fn main() {}')).toBeNull();
    expect(parseOperations('// rust-tutor: operacao A = a();\nfn main() {}')).toBeNull();
  });

  it('acrescenta antes do marcador, com a indentação dele', () => {
    const spec = parseOperations(CODE)!;
    const { code, line } = applyOperation(CODE, spec, spec.operations[0], ' 42 ');
    expect(line).toBe(6);
    expect(code.split('\n')[5]).toBe('    inserir(&mut raiz, 42);');
    expect(code.split('\n')[6]).toBe('    // rust-tutor: operacoes');
    // a segunda operação entra depois da primeira
    const again = applyOperation(code, parseOperations(code)!, spec.operations[1], '');
    expect(again.code.split('\n').slice(5, 8)).toEqual(['    inserir(&mut raiz, 42);', '    remover_menor(&mut raiz);', '    // rust-tutor: operacoes']);
  });

  it('valores aceitos', () => {
    expect(validValue('42')).toBe(true);
    expect(validValue('-7')).toBe(true);
    expect(validValue('"a; b"')).toBe(true);
    expect(validValue('1); fs::remove(x')).toBe(false);
    expect(validValue('')).toBe(false);
  });
});
