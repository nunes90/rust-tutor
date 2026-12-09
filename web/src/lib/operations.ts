// Botões de operação: um programa declara, em comentários, operações que o app
// pode acrescentar a ele (inserir, buscar, remover...) e a linha onde elas entram:
//
//     // rust-tutor: operacao Inserir = inserir(&mut raiz, {valor});
//     // rust-tutor: operacao Remover o menor = remover_menor(&mut raiz);
//     ...
//     // rust-tutor: operacoes
//
// A chamada entra numa linha nova logo antes do marcador `operacoes`, com a
// indentação dele, e o programa roda de novo. `{valor}` vira o que a pessoa digitou.

export interface Operation {
  label: string;
  template: string;
  needsValue: boolean;
}

export interface OperationSpec {
  operations: Operation[];
  /** Linha (1 em diante) do marcador `// rust-tutor: operacoes`. */
  markerLine: number;
}

const OP = /^\s*\/\/\s*rust-tutor:\s*operacao\s+(.+?)\s*=\s*(.+?)\s*$/;
const MARKER = /^\s*\/\/\s*rust-tutor:\s*operacoes\s*$/;

export function parseOperations(code: string): OperationSpec | null {
  const lines = code.split('\n');
  const operations: Operation[] = [];
  let markerLine = -1;
  lines.forEach((text, i) => {
    const op = OP.exec(text);
    if (op) operations.push({ label: op[1], template: op[2], needsValue: op[2].includes('{valor}') });
    else if (MARKER.test(text)) markerLine = i + 1;
  });
  if (!operations.length || markerLine < 0) return null;
  return { operations, markerLine };
}

/** Valor aceito: um literal simples (número, char, string, true/false), sem quebrar a linha. */
export function validValue(value: string): boolean {
  const v = value.trim();
  return v !== '' && !/[;\n{}]/.test(v.replace(/"(\\.|[^"\\])*"/g, '""')) && v.length <= 60;
}

/** O código com a operação acrescentada, e a linha onde ela entrou. */
export function applyOperation(code: string, spec: OperationSpec, op: Operation, value: string): { code: string; line: number } {
  const lines = code.split('\n');
  const marker = lines[spec.markerLine - 1] ?? '';
  const indent = /^\s*/.exec(marker)?.[0] ?? '';
  const call = op.template.replaceAll('{valor}', value.trim());
  lines.splice(spec.markerLine - 1, 0, indent + call);
  return { code: lines.join('\n'), line: spec.markerLine };
}
