import type { VerovioOptions } from 'verovio';
import { Heading, LAYOUT, Layout, decorate, fit, headline, prepare } from './layout';

const pause = '<note><rest measure="yes"/><duration>4</duration></note>';
const note = '<note><pitch><step>C</step><octave>5</octave></pitch><duration>4</duration></note>';
const score = (measures: string[]) =>
  '<score-partwise><credit><credit-words>Titre</credit-words></credit><part-list><score-part id="P1">' +
  '<part-name>Trompette</part-name><part-abbreviation>Tp</part-abbreviation></score-part></part-list>' +
  `<part id="P1">${measures.map((m, i) => `<measure number="${i + 1}">${m}</measure>`).join('')}</part></score-partwise>`;

const HEADING: Heading = {
  title: 'Marche des étoiles',
  composer: 'J. Martin',
  arranger: 'P. Dupont',
  label: '2e Trompette',
};
/** Chaque lettre fait la moitié de sa taille. */
const width = (text: string, size: number) => text.length * size * 0.5;

describe('mise en page', () => {
  /** Une partie dont la longueur augmente avec la taille et l'espacement. */
  const loader = (length: number) => {
    const loaded: VerovioOptions[] = [];
    return {
      loaded,
      load: (_: string, options: VerovioOptions) => {
        loaded.push(options);
        const loose = 1 + (options.spacingSystem ?? 0) / 20;
        return (unit: number) => Math.ceil((unit * unit * loose * length) / 1000);
      },
    };
  };
  const layout = (patch: Partial<Layout>): Layout => ({ ...LAYOUT, ...patch });

  it('prend la plus grande taille qui n’ajoute pas de page', () => {
    expect(fit(score([note]), layout({}), loader(1).load).staff).toBeCloseTo(9);
    // À 6 mm, la partie tient sur une page ; à 9 mm, il en faudrait deux.
    const { staff } = fit(score([note]), layout({}), loader(10).load);
    expect(staff).toBeGreaterThan(6.5);
    expect(staff).toBeLessThan(8);
  });

  it('respecte les réglages imposés', () => {
    const { loaded, load } = loader(1);
    const { staff, options } = fit(score([note]), layout({ staff: 6.4, spacing: 12, perLine: 3 }), load);
    expect(staff).toBeCloseTo(6.4);
    expect(options).toMatchObject({ breaks: 'line', spacingSystem: 12, pageWidth: 1480 });
    expect(loaded).toHaveLength(1);
  });

  it('serre les lignes pour tenir sur une page, ou y renonce', () => {
    const tight = fit(score([note]), layout({ single: true }), loader(22).load);
    expect(tight.overflow).toBe(false);
    expect(tight.options.spacingSystem).toBeLessThan(4);
    const long = fit(score([note]), layout({ single: true, staff: 9 }), loader(200).load);
    expect(long.overflow).toBe(true);
    expect(long.staff).toBeLessThan(9);
  });

  it('réunit les mesures de silence et coupe les lignes', () => {
    const start = '<attributes><divisions>1</divisions></attributes>';
    const xml = prepare(score([start + note, pause, pause, pause, note, pause, note]), 2);
    expect(xml).toContain('<multiple-rest>3</multiple-rest>');
    expect(xml.match(/multiple-rest/g)).toHaveLength(2);
    expect(xml.match(/new-system="yes"/g)).toHaveLength(3);
    expect(xml).not.toContain('credit');
    expect(xml).toContain('print-object="no"');
  });
});

describe('en-tête', () => {
  it('met le titre à gauche, les auteurs puis l’instrument à droite', () => {
    const [title, label, authors] = headline(HEADING, 2100, width);
    expect(title).toMatchObject({ text: 'Marche des étoiles', x: 60, anchor: 'start', size: 53 });
    expect(label).toMatchObject({ text: '2e Trompette', x: 2040, anchor: 'end' });
    expect(authors!.text).toBe('J. Martin · arr. P. Dupont');
    expect(authors!.x).toBeLessThan(2040 - width('2e Trompette', label!.size));
  });

  it('raccourcit quand la place manque, l’instrument en dernier', () => {
    const lines = headline({ ...HEADING, title: 'Un titre vraiment très long '.repeat(4) }, 1480, width);
    expect(lines[0]!.text).toMatch(/…$/);
    expect(lines[1]!.text).toBe('2e Trompette');
    const used = lines.slice(0, 2).reduce((sum, line) => sum + width(line.text, line.size), 0);
    expect(used).toBeLessThan(1360);
  });

  it('écrit l’en-tête et le numéro sur chaque page, sans interpréter le titre', () => {
    const svg = '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1480 2100"><g/></svg>';
    const pages = decorate([svg, svg], { ...HEADING, title: '<b>Air</b> & danse' }, 'A5', width);
    expect(pages).toHaveLength(2);
    expect(pages[1]).toContain('&lt;b&gt;Air&lt;/b&gt; &amp; danse');
    expect(pages[1]).toContain('2/2');
  });
});
