// Tipos do trace (docs/formato-do-trace.md, versão 4) e das respostas da API (docs/api.md).

export type Role = 'data' | 'tag' | 'niche' | 'padding' | 'unused';

export type PointsTo =
  /**
   * `offset` e `size`: o trecho do objeto que o ponteiro enxerga, quando ele aponta
   * para dentro de um objeto maior (`&v[1]` → o elemento 1 do buffer). `size` 0 é
   * o fim do bloco (o `end` de um iterador).
   */
  | { kind: 'heap' | 'static'; id: string; offset?: number; size?: number }
  | { kind: 'stack'; addr: string; frame?: number; var?: string; offset?: number }
  | { kind: 'empty'; capacity: number | null }
  | { kind: 'null' | 'invalid' | 'unsized' | 'other'; addr: string }
  /** Ponteiro para a vtable de um trait object, com o tipo concreto ("programa::Quadrado"). */
  | { kind: 'vtable'; addr: string; type: string };

export interface Segment {
  path: string;
  offset: number;
  size: number;
  role: Role;
  type?: string;
  pointer?: boolean;
  points_to?: PointsTo;
}

export interface EnumInfo {
  path: string;
  type: string;
  active: string | null;
  variants?: Record<string, [string, number, number][]>;
  kind: 'niche' | 'tag' | 'unknown';
  discriminant: { offset: number; size: number };
  niche_in?: string;
}

export interface Layout {
  segments: Segment[];
  enums: EnumInfo[];
}

/** Uma variável da stack ou um objeto do heap: os dois têm endereço, bytes e layout. */
export interface Block {
  addr?: string;
  type?: string;
  size?: number;
  bytes?: string;
  layout?: Layout;
}

/** Estado de ownership vindo da MIR (fase 6). */
export interface Ownership {
  state: 'live' | 'moved' | 'partially_moved' | 'dropped';
  /** Linha onde aconteceu o move ou o drop. */
  line?: number;
  /** Para onde o valor foi: outra variável ("t") ou uma função ("consome()"). */
  to?: string | null;
  /** Campo movido, num move parcial. */
  field?: number;
}

/** Um empréstimo ativo da variável neste passo (borrow checker, NLL). */
export interface Loan {
  /** Quem segura a referência: uma variável ("r") ou a função que a recebeu ("push()"). */
  holder: string;
  mut: boolean;
  /** Linha do empréstimo. */
  line: number;
  /** Última linha em que o empréstimo vale. */
  until: number;
  /** Campo emprestado (índices), quando não é a variável inteira. */
  field: number[] | null;
  /** `&mut` reservado para uma chamada que ainda não começou (empréstimo em duas fases). */
  reserved?: boolean;
}

/** O empréstimo que uma variável de referência segura (ela é o `r` de `let r = &x`). */
export interface HeldReference {
  of: string;
  mut: boolean;
  field: number[] | null;
  line: number;
  until: number;
  /** false: o último uso já passou (NLL); a variável existe, mas não pode mais ser usada. */
  active: boolean;
  /** O dono mudou depois (&mut, reatribuição, move, drop): o endereço pode não valer mais. */
  invalidated?: boolean;
  /** Linha em que o dono mudou. */
  changed_at?: number;
}

export interface Variable extends Block {
  name: string;
  is_arg: boolean;
  decl_line: number;
  value?: string;
  changed?: boolean;
  error?: string;
  ownership?: Ownership;
  borrowed?: Loan[];
  reference?: HeldReference;
  /** Variável de fora capturada por uma closure (só nos frames de closures). */
  captured?: { mode: 'ref' | 'mut' | 'move'; decl_line: number };
}

export interface HeapObject extends Block {
  id: string;
  kind: 'heap' | 'static';
  collection?: 'Vec' | 'String' | 'VecDeque' | 'HashMap' | 'slice' | 'str';
  len?: number;
  capacity?: number;
  text?: string;
  head?: number;
  buckets?: number;
  occupied?: number[];
  /** A coleção dona deste Vec (um BinaryHeap guarda os itens num Vec). */
  owner?: 'BinaryHeap';
  truncated?: boolean;
}

export interface Frame {
  function: string;
  /** Nome legível de um método de impl de trait ("Nome::drop"); `function` traz "{impl#1}::drop". */
  label?: string;
  /** Arquivo do frame: "main.rs", ou "src/conta.rs" num projeto (versão 4). */
  file?: string | null;
  line: number;
  /** Número da chamada (versão 5): distingue fib(n - 1) de fib(n - 2) no mesmo nível. */
  call?: number;
  locals: Variable[];
}

export interface Step {
  file?: string | null;
  line: number | null;
  depth: number;
  stdout_len: number;
  panic?: boolean;
  signal?: string;
  frames: Frame[];
  heap: HeapObject[];
}

export interface CompileError {
  level: 'error' | 'warning';
  code: string | null;
  message: string;
  file?: string | null;
  line: number | null;
  column: number | null;
  end_line: number | null;
  end_column: number | null;
  label: string | null;
  rendered: string | null;
}

export type StopReason =
  | 'exited' | 'panic' | 'signal' | 'compile_error' | 'max_steps' | 'timeout' | 'left_user_code' | string;

/** Um campo no layout de um tipo (campo `types` do trace). */
export interface TypeField {
  name: string;
  offset: number;
  size: number;
  align: number | null;
  type: string;
}

export interface TypeVariant {
  name: string;
  /** Valor da tag (ou do nicho) que marca a variante; null na que guarda o nicho. */
  value: string | null;
  fields: TypeField[];
}

/** O layout de uma struct ou de um enum do programa, lido das informações de depuração. */
export interface TypeLayout {
  /** Sem o nome do crate: `Ponto`, `Par<u64>`, `conta::Conta`. */
  name: string;
  kind: 'struct' | 'enum' | 'c_enum';
  size: number;
  align: number | null;
  /** Structs: na ordem declarada, com o offset de cada um. */
  fields?: TypeField[];
  /** Enums: na ordem declarada. */
  variants?: TypeVariant[];
  discriminant?: {
    offset: number;
    size: number;
    kind: 'tag' | 'niche';
    /** Campo onde mora o nicho (`V6.0.vec.buf.inner.cap`). */
    niche_in?: string;
    /** A variante que guarda o nicho num campo dela. */
    dataful?: string;
  };
}

export interface Trace {
  version: number;
  source?: string | null;
  /** Presente quando o trace é de um projeto Cargo. */
  project?: { bin: string; root?: string } | null;
  rustc: string;
  stop_reason: StopReason;
  exit_code?: number | null;
  panic?: { message: string; line: number; column?: number; file?: string } | null;
  signal?: string | null;
  compile_errors: CompileError[];
  warnings?: CompileError[];
  ownership?: { available: boolean; reason?: string; borrows?: boolean; borrows_reason?: string };
  steps: Step[];
  /** Valor devolvido por chamada que terminou (versão 5); null para `()`. */
  returns?: Record<string, string | null>;
  /** O crate do programa (`programa`, ou o do binário num projeto). */
  crate?: string;
  /** Layout das structs e dos enums do programa. */
  types?: TypeLayout[];
  stdout: string;
  stderr: string;
  output_truncated?: boolean;
}

export interface RunOutput {
  stdout: string;
  stderr: string;
  exit_code: number | null;
  signal: number | null;
  timed_out: boolean;
  truncated: boolean;
  duration_ms: number;
}

/** Resposta de POST /api/run (docs/api.md). */
export interface RunResponse {
  compiled: boolean;
  compile_errors: CompileError[];
  warnings?: CompileError[];
  run: RunOutput | null;
}

export interface Example {
  name: string;
  title: string;
  code: string;
  stdin: string;
  /** Nome curto para o seletor ("Move e drop"). */
  label: string;
  /** Capítulo do livro (The Rust Programming Language), se for de um. */
  chapter: number | null;
  /** Seção da galeria ("Ownership", "Algoritmos", "Outros"). */
  section: string;
}

/** Um arquivo de um projeto Cargo (POST /api/project/open). */
export interface ProjectFile {
  path: string;
  size: number;
  /** Nulo quando o arquivo passa do limite de tamanho. */
  content: string | null;
}

export interface ProjectInfo {
  root: string;
  name: string;
  bins: string[];
  default_bin: string | null;
  files: ProjectFile[];
  truncated: boolean;
}

export interface Health {
  rustc: string;
  gdb: string;
  edition: string;
  trace_version: number;
  /** Projeto passado em `serve --project`. */
  project?: string | null;
}
