// Tabela de complexidade dos algoritmos da galeria: os valores conhecidos
// (melhor, médio e pior caso) ao lado do que o analisador estima para a mesma
// função, lendo o código do exemplo.

export interface Algorithm {
  name: string;
  /** Exemplo da galeria (arquivo sem .rs) e a função dele. */
  example: string;
  fn: string;
  best: string;
  average: string;
  worst: string;
  space: string;
  note?: string;
}

export const ALGORITHMS: Algorithm[] = [
  { name: 'Busca binária', example: '15_ordenacao', fn: 'busca_binaria', best: 'O(1)', average: 'O(log n)', worst: 'O(log n)', space: 'O(1)', note: 'vetor ordenado' },
  { name: 'Bolha', example: '15_ordenacao', fn: 'bolha', best: 'O(n²)', average: 'O(n²)', worst: 'O(n²)', space: 'O(1)', note: 'sem parada antecipada; com ela, o melhor caso é O(n)' },
  { name: 'Seleção', example: '27_selecao_insercao', fn: 'selecao', best: 'O(n²)', average: 'O(n²)', worst: 'O(n²)', space: 'O(1)' },
  { name: 'Inserção', example: '27_selecao_insercao', fn: 'insercao', best: 'O(n)', average: 'O(n²)', worst: 'O(n²)', space: 'O(1)', note: 'quase ordenado: perto de O(n)' },
  { name: 'Merge sort', example: '28_merge_sort', fn: 'merge_sort', best: 'O(n log n)', average: 'O(n log n)', worst: 'O(n log n)', space: 'O(n)' },
  { name: 'Quick sort', example: '29_quick_sort', fn: 'quick_sort', best: 'O(n log n)', average: 'O(n log n)', worst: 'O(n²)', space: 'O(n)', note: 'pior caso: o pivô sempre na ponta (nesta versão, um vetor já ordenado); a pilha média é O(log n)' },
  { name: 'Dois ponteiros', example: '31_dois_ponteiros', fn: 'par_com_soma', best: 'O(1)', average: 'O(n)', worst: 'O(n)', space: 'O(1)', note: 'vetor ordenado' },
  { name: 'Janela deslizante', example: '31_dois_ponteiros', fn: 'maior_janela', best: 'O(n)', average: 'O(n)', worst: 'O(n)', space: 'O(1)' },
  { name: 'LCS (programação dinâmica)', example: '30_prog_dinamica', fn: 'lcs', best: 'O(n · m)', average: 'O(n · m)', worst: 'O(n · m)', space: 'O(n · m)', note: 'n e m: os tamanhos das duas palavras' },
  { name: 'Fatorial recursivo', example: '26_recursao', fn: 'fatorial', best: 'O(n)', average: 'O(n)', worst: 'O(n)', space: 'O(n)', note: 'o espaço é a pilha de chamadas' },
  { name: 'Fibonacci ingênuo', example: '26_recursao', fn: 'fib', best: 'O(2ⁿ)', average: 'O(2ⁿ)', worst: 'O(2ⁿ)', space: 'O(n)', note: 'mais justo: O(1,62ⁿ); guardando os valores já calculados, O(n)' },
  { name: 'Busca ingênua em string', example: '34_busca_strings', fn: 'ingenua', best: 'O(m)', average: 'O(n · m)', worst: 'O(n · m)', space: 'O(1)', note: 'n: o texto; m: o padrão' },
  { name: 'KMP', example: '34_busca_strings', fn: 'kmp', best: 'O(n + m)', average: 'O(n + m)', worst: 'O(n + m)', space: 'O(m)', note: 'o while anda para trás no máximo tantas vezes quanto o for andou para a frente (análise amortizada), o que o analisador não enxerga' },
  { name: 'Caminhos em grade (programação dinâmica)', example: '35_caminhos_grade', fn: 'contar_caminhos', best: 'O(n · m)', average: 'O(n · m)', worst: 'O(n · m)', space: 'O(n · m)', note: 'n linhas e m colunas' },
  { name: 'Busca em largura (BFS) na grade', example: '35_caminhos_grade', fn: 'distancias', best: 'O(n · m)', average: 'O(n · m)', worst: 'O(n · m)', space: 'O(n · m)', note: 'cada célula entra na fila uma vez; criar a tabela de distâncias já custa n · m' },
  { name: 'Subconjuntos (backtracking)', example: '32_backtracking', fn: 'subconjuntos', best: 'O(2ⁿ)', average: 'O(2ⁿ)', worst: 'O(2ⁿ)', space: 'O(n)', note: 'contando a cópia de cada subconjunto, O(n · 2ⁿ)' },
];

/** O analisador conta uma variável só: n · m vira n², e os dois batem quando n = m. */
export function sameEstimate(known: string, estimate: string): boolean {
  const norm = (s: string) => s.replace(/n · m/g, 'n²').replace(/\s+/g, '');
  return norm(known) === norm(estimate);
}
