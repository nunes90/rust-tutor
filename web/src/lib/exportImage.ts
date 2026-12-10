// Exporta a aba aberta da visualização como imagem (PNG ou SVG), com o
// html-to-image: o navegador desenha uma cópia do HTML, com os estilos
// calculados e as fontes embutidas. A área exportada é o conteúdo inteiro da
// aba (marcado com data-export), não só a parte visível na rolagem.

import { toPng, toSvg } from 'html-to-image';

export type ImageFormat = 'png' | 'svg';

/** O maior lado, em pixels CSS: acima disto o PNG fica pesado demais (e o canvas falha). */
const MAX_SIDE = 6000;

/** O elemento a exportar dentro de um painel: o marcado com data-export, ou o painel. */
export function exportTarget(panel: HTMLElement): HTMLElement {
  return panel.querySelector<HTMLElement>('[data-export]') ?? panel;
}

/** `rust-tutor-28_merge_sort-passo-12-chamadas.png` */
export function imageFileName(base: string, step: number | null, tab: string, format: ImageFormat): string {
  const clean = base.replace(/\.rs$/, '').replace(/[^\w-]+/g, '_') || 'codigo';
  const at = step === null ? '' : `-passo-${step + 1}`;
  return `rust-tutor-${clean}${at}-${tab}.${format}`;
}

/** Propriedades de desenho que o html-to-image perde nos elementos SVG estilizados por classe. */
const SVG_PROPS = [
  'fill',
  'fill-opacity',
  'stroke',
  'stroke-width',
  'stroke-dasharray',
  'stroke-linecap',
  'stroke-linejoin',
  'stroke-opacity',
  'opacity',
  'font-family',
  'font-size',
  'font-weight',
  'text-anchor',
  'dominant-baseline',
];

/**
 * Copia os estilos calculados dos elementos SVG para o atributo style deles
 * (sem isso, `fill: none` de uma classe some e as setas saem como manchas
 * pretas). Devolve como desfazer.
 */
function inlineSvgStyles(node: HTMLElement): () => void {
  const saved: [Element, string | null][] = [];
  for (const el of node.querySelectorAll('svg, svg *')) {
    const computed = getComputedStyle(el);
    saved.push([el, el.getAttribute('style')]);
    const extra = SVG_PROPS.map((p) => `${p}:${computed.getPropertyValue(p)}`).join(';');
    el.setAttribute('style', `${el.getAttribute('style') ?? ''};${extra}`);
  }
  return () => {
    for (const [el, style] of saved) {
      if (style === null) el.removeAttribute('style');
      else el.setAttribute('style', style);
    }
  };
}

export async function exportImage(panel: HTMLElement, format: ImageFormat, fileName: string): Promise<void> {
  const root = document.documentElement;
  root.classList.add('exporting');
  const restore = inlineSvgStyles(exportTarget(panel));
  try {
    await render(panel, format, fileName);
  } finally {
    restore();
    root.classList.remove('exporting');
  }
}

async function render(panel: HTMLElement, format: ImageFormat, fileName: string): Promise<void> {
  const node = exportTarget(panel);
  const width = Math.min(node.scrollWidth, MAX_SIDE);
  const height = Math.min(node.scrollHeight, MAX_SIDE);
  const background = getComputedStyle(document.documentElement).getPropertyValue('--paper').trim() || '#ffffff';
  const options = {
    width,
    height,
    backgroundColor: background,
    pixelRatio: format === 'png' ? 2 : 1,
    // a cópia mostra tudo, sem as barras de rolagem do original
    // (e sem o zoom da árvore de chamadas: a imagem sai no tamanho normal)
    style: { overflow: 'visible', maxHeight: 'none', maxWidth: 'none', height: `${height}px`, width: `${width}px`, transform: 'none' },
    // botões e campos não entram na imagem
    filter: (el: Node) => !(el instanceof HTMLElement && el.dataset.exportSkip !== undefined),
  };
  const url = format === 'png' ? await toPng(node, options) : await toSvg(node, options);
  const a = document.createElement('a');
  a.href = url;
  a.download = fileName;
  a.click();
}
