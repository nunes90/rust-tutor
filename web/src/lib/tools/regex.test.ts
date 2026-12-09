import { describe, expect, it } from 'vitest';
import { pieces, rawString, rustCode } from './regex';

describe('testador de regex', () => {
  it('divide o texto em pedaços dentro e fora das correspondências', () => {
    const m = (start: number, end: number, text: string) => ({ start, end, text, captures: [] });
    expect(pieces('ab12cd3', [m(2, 4, '12'), m(6, 7, '3')])).toEqual([
      { text: 'ab', match: null },
      { text: '12', match: 0 },
      { text: 'cd', match: null },
      { text: '3', match: 1 },
    ]);
  });

  it('string crua com # quando o padrão tem aspas', () => {
    expect(rawString('\\d+')).toBe('r"\\d+"');
    expect(rawString('"x"')).toBe('r#""x""#');
    expect(rawString('"#')).toBe('r##""#"##');
  });

  it('flags viram (?im) no código', () => {
    expect(rustCode('a.b', { case_insensitive: true, multi_line: true }, null)).toContain('Regex::new(r"(?im)a.b")');
  });
});
