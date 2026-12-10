import { describe, expect, it } from 'vitest';
import { childPath, crumbs, filterEntries, tildePath } from './folders';

describe('seletor de pastas', () => {
  it('quebra o caminho em pedaços, com ~ dentro da pasta do usuário', () => {
    expect(crumbs('/home/lucas/Projects/livro', '/home/lucas')).toEqual([
      { label: '~', path: '/home/lucas' },
      { label: 'Projects', path: '/home/lucas/Projects' },
      { label: 'livro', path: '/home/lucas/Projects/livro' },
    ]);
    expect(crumbs('/srv/codigo', '/home/lucas')).toEqual([
      { label: '/', path: '/' },
      { label: 'srv', path: '/srv' },
      { label: 'codigo', path: '/srv/codigo' },
    ]);
    expect(crumbs('/', '/home/lucas')).toEqual([{ label: '/', path: '/' }]);
    // /home/lucas2 não está dentro de /home/lucas
    expect(crumbs('/home/lucas2', '/home/lucas')[0].label).toBe('/');
  });
  it('monta o caminho da subpasta', () => {
    expect(childPath('/', 'home')).toBe('/home');
    expect(childPath('/home', 'lucas')).toBe('/home/lucas');
  });
  it('filtra sem maiúsculas nem acentos', () => {
    const e = [{ name: 'Enumerações' }, { name: 'structs' }, { name: 'ENUM_extra' }];
    expect(filterEntries(e, 'enumera').map((x) => x.name)).toEqual(['Enumerações']);
    expect(filterEntries(e, 'enum').length).toBe(2);
    expect(filterEntries(e, '  ').length).toBe(3);
  });
  it('mostra ~ no lugar da pasta do usuário', () => {
    expect(tildePath('/home/lucas/Projects', '/home/lucas')).toBe('~/Projects');
    expect(tildePath('/home/lucas', '/home/lucas')).toBe('~');
    expect(tildePath('/srv', '/home/lucas')).toBe('/srv');
  });
});
