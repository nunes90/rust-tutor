// Testes da lógica pura, usando os traces esperados do traçador (tests/expected/) como dados reais.

import { readFileSync } from 'node:fs';
import { describe as group, expect, it } from 'vitest';
import {
  breakpointKey, continueTo, previousLine, reverseContinueTo, stats, stdoutUntil, stepBack, stepInto, stepOut, stepOver,
} from './navigation';
import { borrowKind, borrowNote, captureNote, decodePrimitive, describe, frameName, isExpired, referenceNote, describeObject, heapById, isGone, objectRows, ownershipNote, parseBytes, pathForRange, shortenPath, shortType } from './format';
import type { Step, Trace } from './types';
import { arrayStats, changedPositions, findArrays, findPointers, functionLines, indexNames } from './arrays';
import { findStructures, learnSchema, userField } from './structures';
import { readFileSync as readSource } from 'node:fs';

function load(name: string): Trace {
  return JSON.parse(readFileSync(new URL(`../../../tests/expected/${name}.json`, import.meta.url), 'utf8'));
}

function findVar(step: Step, name: string) {
  return step.frames.flatMap((f) => f.locals).find((v) => v.name === name)!;
}

group('navegação', () => {
  const t = load('02_funcoes'); // linhas: 9, 10, 4, 6, 12, 13, 15, 16, 17 (4 e 6 dentro de quadrado)
  const s = t.steps;

  it('step into entra na função; step over pula o corpo', () => {
    expect(s[stepInto(1, s)].line).toBe(4);
    expect(s[stepOver(1, s)].line).toBe(12);
  });

  it('step out sai da função', () => {
    expect(s[stepOut(2, s)].line).toBe(12);
  });

  it('não passa das pontas', () => {
    expect(stepBack(0, s)).toBe(0);
    expect(stepInto(s.length - 1, s)).toBe(s.length - 1);
  });

  it('continua até o breakpoint, para frente e para trás', () => {
    const bp = new Set([breakpointKey(null, 13)]);
    expect(s[continueTo(0, s, bp)].line).toBe(13);
    expect(continueTo(5, s, bp)).toBe(s.length - 1);
    expect(s[reverseContinueTo(8, s, bp)].line).toBe(13);
    expect(reverseContinueTo(3, s, bp)).toBe(0);
  });

  it('num projeto, o breakpoint vale só no seu arquivo', () => {
    const at = (file: string, line: number) => ({ file, line, depth: 1, stdout_len: 0, frames: [], heap: [] }) as Step;
    const p = [at('src/main.rs', 3), at('src/conta.rs', 3), at('src/main.rs', 4)];
    expect(continueTo(0, p, new Set([breakpointKey('src/conta.rs', 3)]), true)).toBe(1);
    expect(continueTo(1, p, new Set([breakpointKey('src/main.rs', 3)]), true)).toBe(2);
  });

  it('linha anterior', () => {
    expect(previousLine(0, s)).toBeNull();
    expect(previousLine(2, s)).toBe(10);
  });
});

group('resumo e console', () => {
  it('conta frames, variáveis e heap', () => {
    const t = load('08_colecoes');
    const last = t.steps[t.steps.length - 2];
    const st = stats(last);
    expect(st.frames).toBe(1);
    expect(st.variables).toBe(10);
    expect(st.heapObjects).toBe(7); // o literal "oi" é estático, não conta
  });

  it('corta a saída em bytes, não em caracteres', () => {
    expect(stdoutUntil('ação\nfim', 6)).toBe('ação');
  });
});

group('valores', () => {
  it('lê inteiros com e sem sinal, floats, bool e char', () => {
    expect(decodePrimitive('i32', parseBytes('ff ff ff ff'))).toBe('-1');
    expect(decodePrimitive('u32', parseBytes('ff ff ff ff'))).toBe('4294967295');
    expect(decodePrimitive('f64', parseBytes('00 00 00 00 00 00 f8 3f'))).toBe('1.5');
    expect(decodePrimitive('bool', parseBytes('01'))).toBe('true');
    expect(decodePrimitive('char', parseBytes('e3 00 00 00'))).toBe("'ã'");
    expect(decodePrimitive('u8', parseBytes('??'))).toBeNull();
  });

  it('encurta caminhos da biblioteca padrão', () => {
    expect(shortenPath('V6.__0.vec.buf.inner.cap.__0')).toBe('V6.0.cap');
    expect(shortenPath('V6.__0.vec.buf.inner.ptr.pointer.pointer')).toBe('V6.0.ptr');
    expect(shortenPath('prox.Some.__0')).toBe('prox.Some.0');
    expect(shortenPath('[3].__0.data_ptr')).toBe('[3].0.data_ptr');
    expect(shortenPath('__1')).toBe('1');
  });

  it('encurta tipos', () => {
    expect(shortType('alloc::vec::Vec<alloc::string::String, alloc::alloc::Global>')).toBe('Vec<String>');
    expect(shortType('core::option::Option<&i32>')).toBe('Option<&i32>');
  });

  it('descreve variáveis de qualquer tipo a partir do layout', () => {
    const ip = load('01_ipaddr');
    const s2 = ip.steps[2];
    const heap = heapById(s2.heap);
    expect(describe(findVar(s2, '_home'), heap)).toBe('V4(127, 0, 0, 1)');
    expect(describe(findVar(s2, '_loopback'), heap)).toBe('V6("::1")');

    const lay = load('04_layout');
    const s = lay.steps[8];
    const h = heapById(s.heap);
    expect(describe(findVar(s, 'p'), h)).toBe('{ b: 2, c: 3, a: 1 }');
    expect(describe(findVar(s, 't'), h)).toBe('(1, 2)');
    expect(describe(findVar(s, 'f'), h)).toBe('Circulo(1.5)');
    expect(describe(findVar(s, 'm'), h)).toBe('Mover{ x: 3, y: -1 }');
    expect(describe(findVar(s, 'd'), h)).toBe('Sul');
    expect(describe(findVar(s, 'a'), h)).toBe('[10, 20, 30]');
    expect(describe(findVar(s, 'r'), h)).toBe('Some(→ n)');
  });

  it('descreve coleções pelo objeto do heap', () => {
    const t = load('08_colecoes');
    const s = t.steps[t.steps.length - 2];
    const h = heapById(s.heap);
    expect(describe(findVar(s, 'v'), h)).toBe('["a", "bc"]');
    expect(describe(findVar(s, 'fatia'), h)).toBe('["a", "bc"]');
    expect(describe(findVar(s, 'lista'), h)).toBe('{ prox: Some({ prox: None, valor: 2 }), valor: 1 }');
    expect(describe(findVar(s, 'r'), h)).toBe('{ strong: 2, weak: 1, value: 7 }');
    expect(describe(findVar(s, 'lit'), h)).toBe('"oi"');
    expect(describe(findVar(s, 'b'), h)).toBe('42');
    expect(describe(findVar(s, 'rn'), h)).toBe('→ n');
    const dq = s.heap.find((o) => o.collection === 'VecDeque')!;
    expect(describeObject(dq)).toBe('[0, 1]');
  });

  it('descreve estruturas recursivas e coleções aninhadas', () => {
    const t = load('09_arvore');
    const s = t.steps[t.steps.length - 2];
    const h = heapById(s.heap);
    expect(describe(findVar(s, 'raiz'), h)).toBe(
      'Some({ esq: Some({ esq: None, dir: None, valor: 3 }), dir: Some({ esq: None, dir: None, valor: 8 }), valor: 5 })');
    expect(describe(findVar(s, 'contador'), h)).toBe('[1, 2, 3]');
    expect(describe(findVar(s, 'notas'), h)).toBe('1 par');
  });
});

group('ownership', () => {
  it('descreve move, move parcial e cópia', () => {
    const t = load('10_ownership');
    const all = t.steps.flatMap((st) => st.frames.flatMap((f) => f.locals));
    const s = all.find((v) => v.name === 's' && v.ownership?.state === 'moved')!;
    expect(ownershipNote(s)).toBe('movida para t na linha 10');
    expect(isGone(s)).toBe(true);
    const tt = all.find((v) => v.name === 't' && v.ownership?.state === 'moved')!;
    expect(ownershipNote(tt)).toBe('movida para consome() na linha 11');
    const par = all.find((v) => v.name === 'par' && v.ownership?.state === 'partially_moved')!;
    expect(ownershipNote(par)).toBe('campo 0 movido na linha 22');
    expect(isGone(par)).toBe(false);
    expect(all.filter((v) => v.name === 'x').every((v) => ownershipNote(v) === null)).toBe(true);
  });
});

group('referências para dentro de um objeto', () => {
  const t = load('11_referencias');
  const at = (line: number) => t.steps.find((s) => s.line === line)!;

  it('self de um método chamado em v[0] mostra só o elemento 0', () => {
    const step = t.steps.find((s) => s.frames[0].function.endsWith('mover'))!;
    const heap = heapById(step.heap);
    const self = findVar(step, 'self');
    expect(describe(self, heap)).toBe('{ x: 1, y: 2 }');
    expect(describe(self, heap, true)).toBe('→ h1[0]');
  });

  it('&v[1] e &v[1].y apontam para o elemento e para o campo', () => {
    const step = at(18); // antes do Box
    const heap = heapById(step.heap);
    expect(describe(findVar(step, 'segundo'), heap)).toBe('{ x: 3, y: 4 }');
    expect(describe(findVar(step, 'y'), heap)).toBe('4');
    expect(describe(findVar(step, 'y'), heap, true)).toBe('→ h1[1].y');
    // não há cópia solta do elemento: só o buffer do Vec
    expect(step.heap.map((o) => o.id)).toEqual(['h1']);
  });

  it('campo de um Box: o Box vê o objeto inteiro, a referência só o campo', () => {
    const step = at(21);
    const heap = heapById(step.heap);
    expect(describe(findVar(step, 'caixa'), heap)).toBe('{ x: 7, y: 8 }');
    expect(describe(findVar(step, 'campo'), heap)).toBe('8');
  });

  it('o fim do iterador aponta para o fim do buffer', () => {
    const step = t.steps.filter((s) => s.line === 22).at(-1)!;
    const iter = findVar(step, 'iter');
    const ends = (iter.layout?.segments ?? []).filter((s) => s.points_to && 'size' in s.points_to && s.points_to.size === 0);
    expect(ends.length).toBeGreaterThan(0);
    expect(describe({ ...iter, layout: { segments: ends, enums: [] }, type: '&x' }, heapById(step.heap))).toBe('fim de h1');
  });

  it('caminho de um trecho e linhas com caminho', () => {
    const step = at(19);
    const buffer = step.heap[0];
    expect(pathForRange(buffer.layout!.segments, 8, 8)).toBe('[1]');
    expect(pathForRange(buffer.layout!.segments, 12, 4)).toBe('[1].y');
    expect(objectRows(buffer, heapById(step.heap)).map((r) => r.path)).toEqual(['[0]', '[1]', '[2]']);
  });
});

group('empréstimos', () => {
  const t = load('12_emprestimos');
  const numerosAt = (line: number, fn = 'main') => {
    const step = t.steps.find((s) => s.line === line && s.frames[0].function.endsWith(fn))!;
    return step.frames.flatMap((f) => f.locals).find((v) => v.name === 'numeros')!;
  };

  it('dois & ao mesmo tempo: só leitura até o último uso', () => {
    const v = numerosAt(22);
    expect(borrowKind(v)).toBe('shared');
    expect(borrowNote(v)).toBe('emprestada com & para r1 e r2: só leitura até a linha 22');
  });

  it('o & acaba no último uso (NLL), não no fim do bloco', () => {
    expect(borrowKind(numerosAt(23))).toBeNull();
  });

  it('&mut para uma variável bloqueia a dona', () => {
    const v = numerosAt(26);
    expect(borrowKind(v)).toBe('mut');
    expect(borrowNote(v)).toBe('emprestada com &mut para ultimo: bloqueada até a linha 26');
  });

  it('a referência diz até onde vale e depois aparece encerrada', () => {
    const at = (line: number) => t.steps.find((s) => s.line === line)!.frames[0].locals.find((v) => v.name === 'r1')!;
    expect(referenceNote(at(22))).toBe('empréstimo & de numeros até a linha 22');
    expect(isExpired(at(23))).toBe(true);
    expect(referenceNote(at(23))).toBe('empréstimo de numeros encerrado: último uso na linha 22');
  });

  it('referência encerrada mas intacta continua com o ponteiro; invalidada, não', () => {
    const r1 = (line: number) => t.steps.find((s) => s.line === line)!.frames[0].locals.find((v) => v.name === 'r1')!;
    expect((r1(23).layout?.segments ?? []).some((s) => s.points_to)).toBe(true);
    expect(referenceNote(r1(25))).toBe('empréstimo de numeros encerrado; numeros mudou na linha 24');
  });

  it('referência encerrada não segue o ponteiro (o Vec realocou no push)', () => {
    const step = t.steps.find((s) => s.line === 28)!;
    const ultimo = step.frames[0].locals.find((v) => v.name === 'ultimo')!;
    expect(isExpired(ultimo)).toBe(true);
    expect((ultimo.layout?.segments ?? []).some((s) => s.points_to)).toBe(false);
  });

  it('dentro da função, a variável de quem chamou aparece emprestada para ela', () => {
    expect(borrowNote(numerosAt(14, 'dobrar'))).toBe('emprestada com &mut para dobrar(): bloqueada');
    expect(borrowNote(numerosAt(4, 'maior'))).toBe('emprestada com & para maior(): só leitura');
  });
});

group('closures e traits', () => {
  const t = load('13_closures');

  it('closures aparecem como frames, inclusive as chamadas por .map()', () => {
    const names = t.steps.map((s) => frameName(s.frames[0]));
    expect(names).toContain('main::{closure#0}');
    expect(names.filter((n) => n === 'main::{closure#3}')).toHaveLength(3); // um por elemento
    expect(names).toContain('aplicar<{closure_env#0}>');
  });

  it('cada captura diz como foi feita', () => {
    const capture = (fn: string, name: string) =>
      t.steps.find((s) => s.frames[0].function.endsWith(fn))!.frames[0].locals.find((v) => v.name === name)!;
    expect(capture('{closure#0}', 'base').captured?.mode).toBe('ref');
    expect(capture('{closure#1}', 'contador').captured?.mode).toBe('mut');
    expect(captureNote(capture('{closure#2}', 'nome'))).toMatch(/^movida para dentro da closure/);
  });

  it('uma closure que captura com &mut segura o empréstimo enquanto é chamada', () => {
    const step = t.steps.find((s) => s.frames[0].function.endsWith('{closure#1}'))!;
    const contador = step.frames[1].locals.find((v) => v.name === 'contador')!;
    expect(borrowKind(contador)).toBe('mut');
    expect(contador.borrowed?.[0].holder).toBe('incrementar');
  });

  it('derive fica de fora; Display e Drop aparecem com o nome do tipo', () => {
    const traits = load('14_traits');
    const names = traits.steps.map((s) => frameName(s.frames[0]));
    expect(names).toContain('Nome::fmt');
    expect(names).toContain('Nome::drop');
    expect(names.some((n) => /clone|eq/.test(n))).toBe(false);
  });
});

group('visão de array', () => {
  const t = load('15_ordenacao');
  const source = readSource(new URL('../../../examples/15_ordenacao.rs', import.meta.url), 'utf8').split('\n');
  const lineText = (_file: string | null | undefined, line: number) => source[line - 1] ?? '';
  const inBolha = t.steps.map((s, i) => [s, i] as const).filter(([s]) => s.frames[0].function.endsWith('bolha'));

  it('acha o buffer do Vec pela fatia, com os dois nomes', () => {
    const [step] = inBolha[3];
    const arrays = findArrays(step);
    expect(arrays).toHaveLength(1);
    expect(arrays[0].names).toEqual(['v', 'numeros']);
    expect(arrays[0].numeric).toBe(true);
    expect(arrays[0].values).toHaveLength(6);
  });

  it('os índices usize do frame viram marcadores; n aponta para o fim', () => {
    const [step] = inBolha.find(([s]) => s.frames[0].locals.some((v) => v.name === 'j'))!;
    const names = findPointers(step, findArrays(step)[0]).map((p) => p.name);
    expect(names).toContain('j');
    expect(names).toContain('n');
    expect(findPointers(step, findArrays(step)[0]).find((p) => p.name === 'n')!.value).toBe(6);
  });

  it('conta trocas, escritas e comparações da bolha', () => {
    const [, last] = inBolha[inBolha.length - 1];
    const key = findArrays(t.steps[last])[0].key;
    const stats = arrayStats(t.steps, last + 1, key, lineText);
    expect(stats.swaps).toBe(7);
    expect(stats.writes).toBe(14);
    expect(stats.comparisons).toBe(15);
  });

  it('posições que mudaram', () => {
    expect(changedPositions(['5', '2', '8'], ['2', '5', '8'])).toEqual([0, 1]);
    expect(changedPositions(undefined, ['1'])).toEqual([]);
  });
});

group('estruturas de dados', () => {
  const t = load('16_estruturas');
  const schema = learnSchema(t.steps);
  const last = t.steps[t.steps.length - 2];

  it('nome do campo sem os invólucros da biblioteca padrão', () => {
    expect(userField('prox.Some.__0')?.name).toBe('prox');
    expect(userField('value.value.next.Some.__0.ptr.pointer')?.name).toBe('next');
    expect(userField('esq.Some.__0')?.prefix).toBe('esq');
  });

  it('aprende os tipos de nó e os campos de aresta, esquerda antes da direita', () => {
    const tipos = [...schema.edges.keys()].map((k) => k.split('::').pop());
    expect(tipos.sort()).toEqual(['Arvore', 'No']);
    const arvore = [...schema.edges.entries()].find(([k]) => k.endsWith('Arvore'))![1];
    expect(arvore).toEqual(['esq', 'dir']);
  });

  it('lista na horizontal, terminando em ∅', () => {
    const lista = findStructures(last, schema).find((s) => s.typeName === 'No')!;
    expect(lista.kind).toBe('list');
    const ordem = [...lista.nodes].sort((a, b) => a.col - b.col).map((n) => n.fields[0].value);
    expect(ordem).toEqual(['1', '2', '3']);
    expect(lista.nulls).toHaveLength(1);
    expect(lista.roots.map((r) => r.label)).toContain('lista');
  });

  it('árvore de busca: em ordem (por coluna), as chaves saem ordenadas', () => {
    const arvore = findStructures(last, schema).find((s) => s.typeName === 'Arvore')!;
    expect(arvore.kind).toBe('tree');
    const porColuna = [...arvore.nodes].sort((a, b) => a.col - b.col).map((n) => Number(n.fields[0].value));
    expect(porColuna).toEqual([20, 30, 40, 50, 60, 70]);
    const raiz = arvore.nodes.find((n) => n.row === 0)!;
    expect(raiz.fields[0]).toEqual({ name: 'chave', value: '50' });
    expect(arvore.roots.map((r) => r.label)).toContain('raiz');
  });

  it('dentro de inserir, o parâmetro aponta para o campo de um nó', () => {
    const step = t.steps.find((s) => s.frames.length >= 3 && s.frames[0].function.endsWith('inserir'))!;
    const labels = findStructures(step, schema).flatMap((s) => s.roots.map((r) => r.label));
    expect(labels.some((l) => /^no → (esq|dir)$/.test(l))).toBe(true);
  });

  it('a árvore do exemplo 09 também é reconhecida', () => {
    const arvore09 = load('09_arvore');
    const s = learnSchema(arvore09.steps);
    const found = findStructures(arvore09.steps[arvore09.steps.length - 2], s);
    expect(found.some((x) => x.kind === 'tree' && x.nodes.length === 3)).toBe(true);
  });
});

group('índices de cada array', () => {
  const t = load('34_busca_strings');
  const source = readSource(new URL('../../../examples/34_busca_strings.rs', import.meta.url), 'utf8').split('\n');
  const lineText = (l: number) => source[l - 1] ?? '';
  it('em texto[i] != padrao[j], o i é do texto e o j, do padrão', () => {
    const k = t.steps.findIndex((s) => s.frames[0].function.endsWith('::kmp') && s.line === 36);
    const step = t.steps[k];
    const lines = functionLines(lineText, step.frames[0].line);
    expect(lines[0]).toContain('fn kmp');
    const arrays = findArrays(step);
    const texto = arrays.find((a) => a.names.includes('texto'))!;
    const padrao = arrays.find((a) => a.names.includes('padrao'))!;
    const names = (a: typeof texto) => findPointers(step, a, indexNames(lines, a.names)).map((p) => p.name);
    expect(names(texto)).toEqual(['i']);
    expect(names(padrao)).toEqual(['j']);
  });
});

group('índices pelo uso', () => {
  it('swap conta, comentário não', () => {
    const lines = ['fn selecao(v: &mut [i32]) {', '    // v[k] não conta', '    if v[j] < v[menor] {', '    v.swap(i, menor);'];
    expect([...indexNames(lines, ['v'])!].sort()).toEqual(['i', 'j', 'menor']);
    expect(indexNames(['fn f(v: &[i32]) {', '    v.len()'], ['v'])).toBeNull();
  });
});

group('vetor de vetores na aba Array', () => {
  it('o Vec externo (só cabeçalhos) não vira array; as linhas, sim', () => {
    const t = load('30_prog_dinamica');
    const step = t.steps[45];
    const arrays = findArrays(step);
    expect(arrays.every((a) => !a.values.every((x) => x.startsWith('→')))).toBe(true);
    expect(arrays.some((a) => a.names.includes('dp'))).toBe(false);
  });
});
