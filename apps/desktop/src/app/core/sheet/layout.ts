import type { VerovioOptions } from 'verovio';
import { Paper } from '../model';
import { child, childrenNamed } from './note-edits';

/** Mise en page d'une partition importée. `null` laisse le réglage automatique. */
export interface Layout {
  paper: Paper;
  /** Hauteur d'une portée, en millimètres. */
  staff: number | null;
  /** Espace entre les lignes, en demi-interlignes. */
  spacing: number | null;
  /** Mesures par ligne. */
  perLine: number | null;
  /** Tout sur une seule page : les autres réglages sont calculés. */
  single: boolean;
}

export const LAYOUT: Layout = { paper: 'A5', staff: null, spacing: null, perLine: null, single: false };

/** Ce qui s'écrit en haut de chaque page. */
export interface Heading {
  title: string;
  composer: string;
  arranger: string;
  label: string;
}

/** Hauteurs de portée automatiques, en millimètres. */
interface Page {
  width: number;
  height: number;
  smallest: number;
  largest: number;
}

/** Pages en dixièmes de millimètre. */
const PAGES: Record<Paper, Page> = {
  A4: { width: 2100, height: 2970, smallest: 6.2, largest: 7.6 },
  Letter: { width: 2159, height: 2794, smallest: 6.2, largest: 7.6 },
  A5: { width: 1480, height: 2100, smallest: 6, largest: 9 },
  // Sur une lyre, la partition se lit à bout de bras.
  Lyre: { width: 2100, height: 1480, smallest: 6.4, largest: 9.6 },
};
export const STAFF = { min: 5, max: 9.6, step: 0.2 };
const SPACING = { min: 0, max: 24, usual: 4 };
export const PER_LINE = { min: 1, max: 12 };

/** Hauteur de portée, en millimètres, pour une `unit` de Verovio. */
const MM_PER_UNIT = 0.8;
const MARGIN = 60;
/** Marge haute, en-tête compris. */
const TOP = 140;
const SMALLEST_UNIT = 4.5;
const PRECISION = 0.05 / MM_PER_UNIT;
/** Part de la taille cédée pour un espacement plus aéré. */
const TOLERANCE = 0.03;
/** Espacements essayés pour tenir sur une page, du plus aéré au plus serré. */
const SPACINGS: readonly VerovioOptions[] = [
  { spacingSystem: SPACING.usual, spacingLinear: 0.25, spacingNonLinear: 0.6 },
  { spacingSystem: 2, spacingLinear: 0.25, spacingNonLinear: 0.6 },
  { spacingSystem: 2, spacingLinear: 0.2, spacingNonLinear: 0.55 },
  { spacingSystem: 1, spacingLinear: 0.2, spacingNonLinear: 0.55 },
  { spacingSystem: 1, spacingLinear: 0.15, spacingNonLinear: 0.5 },
  { spacingSystem: 0, spacingLinear: 0.1, spacingNonLinear: 0.5 },
];

/** Charge une partie et rend une fonction qui compte ses pages selon la taille. */
export type Loader = (xml: string, options: VerovioOptions) => (unit: number) => number;

export interface Fitted {
  options: VerovioOptions;
  /** Hauteur de portée retenue, en millimètres. */
  staff: number;
  /** La partie est trop longue pour la page unique demandée. */
  overflow: boolean;
}

/**
 * Trouve la taille des notes : celle demandée, ou la plus grande qui n'ajoute pas de page. La
 * partie reste chargée avec les options rendues, à la taille `options.unit` près.
 */
export function fit(xml: string, layout: Layout, load: Loader): Fitted {
  const page = PAGES[layout.paper];
  const base: VerovioOptions = {
    scale: 100,
    pageWidth: page.width,
    pageHeight: page.height,
    pageMarginTop: TOP,
    pageMarginBottom: MARGIN,
    pageMarginLeft: MARGIN,
    pageMarginRight: MARGIN,
    header: 'none',
    footer: 'none',
    adjustPageHeight: false,
    justifyVertically: true,
    svgViewBox: true,
    ...SPACINGS[0],
  };
  const done = (options: VerovioOptions, unit: number, overflow = false): Fitted => ({
    options: { ...options, unit },
    staff: unit * MM_PER_UNIT,
    overflow,
  });
  const high = page.largest / MM_PER_UNIT;

  if (layout.single) {
    const source = prepare(xml, null);
    const attempt = (spacing: VerovioOptions) => {
      const options = { ...base, breaks: 'auto' as const, ...spacing };
      const pages = load(source, options);
      return { options, fits: (unit: number) => pages(unit) <= 1 };
    };
    const tightest = attempt(SPACINGS.at(-1)!);
    if (tightest.fits(SMALLEST_UNIT)) {
      // Le plus serré donne la plus grande taille ; on garde le plus aéré qui en approche.
      const best = largest(tightest.fits, SMALLEST_UNIT, high);
      const wanted = Math.max(SMALLEST_UNIT, best * (1 - TOLERANCE));
      for (const spacing of SPACINGS.slice(0, -1)) {
        const looser = attempt(spacing);
        if (looser.fits(wanted)) {
          return done(looser.options, largest(looser.fits, wanted, high));
        }
      }
      return done(attempt(SPACINGS.at(-1)!).options, best);
    }
  }

  const { staff, spacing, perLine } = layout.single ? LAYOUT : layout;
  const options: VerovioOptions = {
    ...base,
    breaks: perLine ? 'line' : 'auto',
    spacingSystem: spacing ?? SPACING.usual,
  };
  const pages = load(prepare(xml, perLine), options);
  if (staff !== null) {
    return done(options, staff / MM_PER_UNIT, layout.single);
  }
  const low = page.smallest / MM_PER_UNIT;
  const count = pages(low);
  return done(
    options,
    largest((unit) => pages(unit) <= count, low, high),
    layout.single,
  );
}

/** Plus grande taille qui convient, sachant que `low` convient. */
function largest(fits: (unit: number) => boolean, low: number, high: number): number {
  if (fits(high)) {
    return high;
  }
  while (high - low > PRECISION) {
    const middle = (low + high) / 2;
    if (fits(middle)) {
      low = middle;
    } else {
      high = middle;
    }
  }
  return low;
}

/**
 * Partie prête à graver : ni nom d'instrument (il est dans l'en-tête), ni coupures d'origine.
 * Les mesures de silence qui se suivent n'en font qu'une, comptée.
 */
export function prepare(xml: string, perLine: number | null): string {
  const document = bare(xml);
  for (const part of childrenNamed(document.documentElement, 'part')) {
    const measures = childrenNamed(part, 'measure');
    gatherRests(measures);
    measures.forEach((measure, index) => {
      if (perLine && index > 0 && index % perLine === 0) {
        const hint = document.createElement('print');
        hint.setAttribute('new-system', 'yes');
        measure.prepend(hint);
      }
    });
  }
  return new XMLSerializer().serializeToString(document);
}

/** Partie à montrer à l'écran, chaque mesure restant visible. */
export function forScreen(xml: string): string {
  return new XMLSerializer().serializeToString(bare(xml));
}

function bare(xml: string): XMLDocument {
  const document = new DOMParser().parseFromString(xml, 'application/xml');
  const root = document.documentElement;
  for (const element of [
    ...childrenNamed(root, 'credit'),
    ...root.querySelectorAll('part-abbreviation, part-name-display, part-abbreviation-display'),
    ...root.querySelectorAll('measure > print, measure-style'),
  ]) {
    element.remove();
  }
  root.querySelectorAll('score-part > part-name').forEach((e) => e.setAttribute('print-object', 'no'));
  return document;
}

/** Une mesure entière de silence, sans rien d'autre d'écrit. */
function silent(measure: Element): boolean {
  return Array.from(measure.children).every(
    (e) => e.tagName === 'backup' || child(e, 'rest')?.getAttribute('measure') === 'yes',
  );
}

function gatherRests(measures: readonly Element[]): void {
  for (let from = 0; from < measures.length; from++) {
    const first = measures[from]!;
    const own = Array.from(first.children).filter((e) => e.tagName === 'note' || e.tagName === 'backup');
    const starts =
      own.length > 0 &&
      own.every((e) => e.tagName === 'backup' || child(e, 'rest')?.getAttribute('measure') === 'yes') &&
      !child(first, 'barline');
    if (!starts) {
      continue;
    }
    let to = from + 1;
    while (to < measures.length && silent(measures[to]!)) {
      to++;
    }
    const count = to - from;
    if (count > 1) {
      const document = first.ownerDocument;
      let attributes = child(first, 'attributes');
      if (!attributes) {
        attributes = document.createElement('attributes');
        first.prepend(attributes);
      }
      const style = document.createElement('measure-style');
      const rest = document.createElement('multiple-rest');
      rest.textContent = String(count);
      style.append(rest);
      attributes.append(style);
    }
    from = to - 1;
  }
}

// --- En-tête ---------------------------------------------------------------------

/** Mesure la largeur d'un texte, dans l'unité de sa taille. */
export type Measure = (text: string, size: number, style: 'bold' | 'italic') => number;

interface Style {
  look: 'bold' | 'italic';
  size: number;
  minimum: number;
}

/** Tailles en dixièmes de millimètre. */
const TITLE: Style = { look: 'bold', size: 53, minimum: 42 };
const LABEL: Style = { look: 'bold', size: 42, minimum: 32 };
const CREDITS: Style = { look: 'italic', size: 30, minimum: 25 };
const GAP = 35;
const BASELINE = 108;
const SVG = 'http://www.w3.org/2000/svg';

export interface Line {
  text: string;
  look: 'bold' | 'italic';
  size: number;
  x: number;
  anchor: 'start' | 'end';
}

/**
 * En-tête sur une ligne : le titre à gauche ; à droite l'instrument et son pupitre, précédés des
 * auteurs en plus petit. Quand la place manque, l'instrument reste entier et les auteurs sont
 * raccourcis les premiers.
 */
export function headline(heading: Heading, width: number, measure: Measure): Line[] {
  const [left, right] = [MARGIN, width - MARGIN];
  const room = right - left;
  const fitted = (text: string, style: Style, space: number) => {
    let { size } = style;
    while (size > style.minimum && measure(text, size, style.look) > space) {
      size = Math.max(size - 1.5, style.minimum);
    }
    let shown = text;
    while (shown.length > 1 && measure(shown, size, style.look) > space) {
      shown = shown.replace(/\s*.…?$/u, '') + '…';
    }
    return { text: shown, look: style.look, size, width: measure(shown, size, style.look) };
  };
  const out: Line[] = [];
  const label = heading.label ? fitted(heading.label, LABEL, room * 0.4) : null;
  if (label) {
    out.push({ ...pick(label), x: right, anchor: 'end' });
  }
  const rest = room - (label ? label.width + GAP : 0);
  const authors = [heading.composer, heading.arranger && `arr. ${heading.arranger}`]
    .filter(Boolean)
    .join(' · ');
  const wanted = authors ? measure(authors, CREDITS.size, CREDITS.look) + GAP : 0;
  const title = fitted(heading.title, TITLE, Math.max(rest - wanted, rest * 0.6));
  if (heading.title) {
    out.unshift({ ...pick(title), x: left, anchor: 'start' });
  }
  const space = rest - (heading.title ? title.width : 0) - GAP;
  if (authors && space > CREDITS.size * 3) {
    out.push({ ...pick(fitted(authors, CREDITS, space)), x: left + rest, anchor: 'end' });
  }
  return out;
}

function pick({ text, look, size }: { text: string; look: 'bold' | 'italic'; size: number }) {
  return { text, look, size };
}

/** Écrit l'en-tête et le numéro de page sur les pages gravées. */
export function decorate(
  pages: readonly string[],
  heading: Heading,
  paper: Paper,
  measure: Measure,
): string[] {
  const { width, height } = PAGES[paper];
  const lines = headline(heading, width, measure);
  return pages.map((svg, index) => {
    const document = new DOMParser().parseFromString(svg, 'image/svg+xml');
    const root = document.documentElement;
    const write = (line: Line, y: number) => {
      const text = document.createElementNS(SVG, 'text');
      const values = {
        x: line.x,
        y,
        'font-size': `${line.size}px`,
        'font-family': "'Liberation Serif', 'Times New Roman', serif",
        'text-anchor': line.anchor,
        ...(line.look === 'bold' ? { 'font-weight': 'bold' } : { 'font-style': 'italic' }),
      };
      for (const [name, value] of Object.entries(values)) {
        text.setAttribute(name, String(value));
      }
      text.textContent = line.text;
      root.append(text);
    };
    lines.forEach((line) => write(line, BASELINE));
    if (pages.length > 1) {
      const text = `${index + 1}/${pages.length}`;
      write({ text, look: 'italic', size: 28, x: width / 2 + 20, anchor: 'end' }, height - 22);
    }
    return new XMLSerializer().serializeToString(document);
  });
}
