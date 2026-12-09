// Funções puras do testador de regex (a correspondência em si roda no servidor).
import type { RegexMatch } from '../api';

export interface Piece {
  text: string;
  /** Índice da correspondência, ou null para o texto entre elas. */
  match: number | null;
}

/** Divide o texto em pedaços: dentro e fora das correspondências (posições UTF-16). */
export function pieces(text: string, matches: RegexMatch[]): Piece[] {
  const out: Piece[] = [];
  let at = 0;
  matches.forEach((m, i) => {
    if (m.start > at) out.push({ text: text.slice(at, m.start), match: null });
    // correspondência vazia (ex.: `a*` no meio de "bbb"): um marcador sem texto
    out.push({ text: text.slice(m.start, m.end), match: i });
    at = Math.max(at, m.end);
  });
  if (at < text.length) out.push({ text: text.slice(at), match: null });
  return out;
}

/** O padrão como string crua do Rust: r"..." com quantos # forem precisos. */
export function rawString(pattern: string): string {
  let hashes = '';
  while (pattern.includes('"' + hashes)) hashes += '#';
  return `r${hashes}"${pattern}"${hashes}`;
}

/** Código Rust que faz o mesmo que a ferramenta. */
export function rustCode(pattern: string, flags: Record<string, boolean>, replacement: string | null): string {
  const inline = [
    flags.case_insensitive && 'i',
    flags.multi_line && 'm',
    flags.dot_matches_new_line && 's',
    flags.ignore_whitespace && 'x',
    flags.swap_greed && 'U',
  ]
    .filter(Boolean)
    .join('');
  const full = inline ? `(?${inline})${pattern}` : pattern;
  const lines = ['use regex::Regex;', '', `let re = Regex::new(${rawString(full)}).unwrap();`];
  if (replacement !== null) {
    lines.push(`let novo = re.replace_all(texto, ${JSON.stringify(replacement)});`);
  } else {
    lines.push('for caps in re.captures_iter(texto) {', '    println!("{:?}", &caps[0]);', '}');
  }
  return lines.join('\n');
}
