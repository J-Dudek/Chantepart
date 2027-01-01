import { Injectable } from '@angular/core';
import type { VerovioOptions } from 'verovio';
import type { VerovioToolkit } from 'verovio/esm';
import { Complaint } from './messages';
import { Paper } from './model';
import { Fitted, Heading, Layout, decorate, fit } from './sheet/layout';

/** Page gravée, en dixièmes de millimètre. */
const PAGES: Record<Paper, { width: number; height: number; top: number; side: number }> = {
  A4: { width: 2100, height: 2970, top: 120, side: 120 },
  Letter: { width: 2159, height: 2794, top: 120, side: 120 },
  A5: { width: 1480, height: 2100, top: 70, side: 60 },
  // Gravée sur une page plus petite puis agrandie : les notes se lisent à bout de bras.
  Lyre: { width: 1700, height: 1198, top: 45, side: 45 },
};

/** Grave du MusicXML en SVG avec Verovio (WebAssembly, chargé à la demande). */
@Injectable({ providedIn: 'root' })
export class Engraver {
  private toolkit?: Promise<VerovioToolkit>;

  /** Une seule longue page, à la largeur de la fenêtre. */
  async screen(xml: string, width: number, zoom: number): Promise<string> {
    const scale = 40 * zoom;
    const [page] = await this.render(xml, {
      scale,
      pageWidth: Math.round((width * 100) / scale),
      pageHeight: 60_000,
      adjustPageHeight: true,
      header: 'none',
      footer: 'none',
      pageMarginTop: 60,
      pageMarginBottom: 60,
      pageMarginLeft: 20,
      pageMarginRight: 20,
    });
    return page ?? '';
  }

  /** Pages prêtes à imprimer. */
  async paper(xml: string, format: Paper): Promise<string[]> {
    const page = PAGES[format];
    const toolkit = await this.ready();
    toolkit.setOptions({ breaks: 'auto' });
    toolkit.loadData(xml);
    // Verovio ignore la taille du titre écrite en MusicXML : on la fixe dans sa propre notation.
    const mei = toolkit
      .getMEI()
      .replace(/(<rend [^>]*halign="center" valign="top")/, '$1 fontsize="x-large"');
    return this.render(mei, {
      scale: 100,
      pageWidth: page.width,
      pageHeight: page.height,
      adjustPageHeight: false,
      header: 'encoded',
      footer: 'none',
      pageMarginTop: page.top,
      pageMarginBottom: page.top - 10,
      pageMarginLeft: page.side,
      pageMarginRight: page.side,
    });
  }

  /** Pages d'une partie importée, à la taille qui remplit le mieux le papier. */
  async pages(xml: string, heading: Heading, layout: Layout): Promise<{ pages: string[]; fitted: Fitted }> {
    const toolkit = await this.ready();
    const resize = (unit: number) => {
      toolkit.setOptions({ unit });
      toolkit.redoLayout();
      return toolkit.getPageCount();
    };
    const fitted = fit(xml, layout, (source, options) => {
      toolkit.resetOptions();
      toolkit.setOptions(options);
      if (!toolkit.loadData(source)) {
        throw new Complaint((t) => t.messages.notEngraved);
      }
      return resize;
    });
    const count = resize(fitted.options.unit ?? 9);
    const pages = Array.from({ length: count }, (_, i) => toolkit.renderToSVG(i + 1));
    toolkit.resetOptions();
    return { pages: decorate(pages, heading, layout.paper, textWidth), fitted };
  }

  private async render(xml: string, options: VerovioOptions): Promise<string[]> {
    const toolkit = await this.ready();
    toolkit.resetOptions();
    toolkit.setOptions({
      breaks: 'auto',
      svgViewBox: true,
      // Sans blancs de mise en forme, le dessin est presque moitié moins lourd à afficher.
      svgFormatRaw: true,
      spacingSystem: 10,
      ...options,
    });
    if (!toolkit.loadData(xml)) {
      throw new Complaint((t) => t.messages.notEngraved);
    }
    return Array.from({ length: toolkit.getPageCount() }, (_, i) => toolkit.renderToSVG(i + 1));
  }

  private ready(): Promise<VerovioToolkit> {
    return (this.toolkit ??= this.load());
  }

  private async load(): Promise<VerovioToolkit> {
    const [{ default: createModule }, { VerovioToolkit: Toolkit }] = await Promise.all([
      import('verovio/wasm'),
      import('verovio/esm'),
    ]);
    return new Toolkit(await createModule());
  }
}

let pen: CanvasRenderingContext2D | null | undefined;

/** Largeur d'un texte dans la police des en-têtes. */
function textWidth(text: string, size: number, style: 'bold' | 'italic'): number {
  pen ??= document.createElement('canvas').getContext('2d');
  if (!pen) {
    return text.length * size * 0.5;
  }
  pen.font = `${style} 100px 'Liberation Serif', 'Times New Roman', serif`;
  return (pen.measureText(text).width * size) / 100;
}
