// Apoio do seletor de pastas: o caminho em pedaços clicáveis e o filtro.

export interface Crumb {
  label: string;
  path: string;
}

/**
 * `/home/lucas/Projects` em pedaços: `/`, `home`, `lucas`, `Projects`, cada um
 * com o caminho até ele. Dentro da pasta do usuário, começa por `~`.
 */
export function crumbs(path: string, home: string | null): Crumb[] {
  const inHome = home && home !== '/' && (path === home || path.startsWith(home + '/'));
  const out: Crumb[] = [];
  let rest: string;
  let base: string;
  if (inHome) {
    out.push({ label: '~', path: home });
    rest = path.slice(home.length);
    base = home;
  } else {
    out.push({ label: '/', path: '/' });
    rest = path;
    base = '';
  }
  for (const part of rest.split('/').filter(Boolean)) {
    base = `${base}/${part}`;
    out.push({ label: part, path: base });
  }
  return out;
}

/** O caminho de uma subpasta. */
export function childPath(dir: string, name: string): string {
  return dir.endsWith('/') ? dir + name : `${dir}/${name}`;
}

/** As pastas cujo nome contém o filtro (sem distinguir maiúsculas nem acentos). */
export function filterEntries<T extends { name: string }>(entries: T[], filter: string): T[] {
  const norm = (s: string) => s.normalize('NFD').replace(/\p{M}/gu, '').toLowerCase();
  const f = norm(filter.trim());
  return f ? entries.filter((e) => norm(e.name).includes(f)) : entries;
}

/** Mostra o caminho com `~` no lugar da pasta do usuário. */
export function tildePath(path: string, home: string | null): string {
  if (home && home !== '/' && (path === home || path.startsWith(home + '/'))) return '~' + path.slice(home.length);
  return path;
}
