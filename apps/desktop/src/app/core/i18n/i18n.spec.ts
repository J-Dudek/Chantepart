import { TestBed } from '@angular/core/testing';
import { describe as summary, lengthName, pitchName } from '../describe';
import type { Note, Score } from '../model';
import { en } from './en';
import { fr } from './fr';
import { I18n } from './i18n';
import { pitchOf } from './music';

/** Mots qui s'écrivent de la même façon dans les deux langues. */
const SHARED = new Set([
  'MIDI',
  'Expert',
  'Instrument',
  'Instruments',
  'Notes',
  'Note',
  'Octave',
  'Tempo',
  'Original',
  'normal',
  'note',
  'A4',
  'A5',
]);

const entries = (words: object, path = ''): [string, unknown][] =>
  Object.entries(words).flatMap(([key, value]: [string, unknown]) =>
    typeof value === 'object' && value ? entries(value, `${path}${key}.`) : [[path + key, value]],
  );

describe('dictionnaires', () => {
  it('ont les mêmes entrées, avec les mêmes valeurs à insérer', () => {
    const shape = (words: object) =>
      entries(words).map(([path, value]) => [path, typeof value === 'function' ? value.length : 'texte']);
    expect(Object.fromEntries(shape(en))).toEqual(Object.fromEntries(shape(fr)));
  });

  it('ne laissent aucun texte sans traduction', () => {
    const french = new Map(entries(fr));
    const same = entries(en).filter(
      ([path, value]) => typeof value === 'string' && french.get(path) === value,
    );
    expect(same.filter(([, value]) => !SHARED.has(value as string))).toEqual([]);
  });

  it('accordent les nombres selon l’usage de chaque langue', () => {
    expect(fr.sheet.result(1, '9', false)).toBe('1 page, portées de 9 mm');
    expect(en.sheet.result(2, '9', false)).toBe('2 pages, 9 mm staves');
    expect(fr.song.copied(1)).toBe('Passage recopié sur 1 autre boucle.');
    expect(en.song.copied(3)).toBe('Passage copied to 3 other loops.');
    expect(fr.music.quarters(1.5)).toBe('1,5 noire');
    expect(en.music.quarters(1.5)).toBe('1.5 quarter notes');
    expect([fr.music.key(-3), fr.music.key(1), fr.music.key(0)]).toEqual([
      '3 bémols',
      '1 dièse',
      'sans altération',
    ]);
    expect([en.music.key(-3), en.music.key(1)]).toEqual(['3 flats', '1 sharp']);
  });
});

describe('notes dans chaque langue', () => {
  it('écrit la même hauteur à la française et à l’anglaise', () => {
    // Le la 440 est le la 3 en France, A4 ailleurs.
    expect([pitchName(69, 0, fr), pitchName(69, 0, en)]).toEqual(['la 3', 'A4']);
    expect([pitchName(61, 2, fr), pitchName(61, 2, en)]).toEqual(['do♯ 3', 'C♯4']);
    expect([pitchName(61, -2, fr), pitchName(61, -2, en)]).toEqual(['ré♭ 3', 'D♭4']);
  });

  it('retrouve chaque numéro MIDI', () => {
    const semitones = { C: 0, D: 2, E: 4, F: 5, G: 7, A: 9, B: 11 };
    for (let midi = 21; midi <= 108; midi++) {
      for (const fifths of [-3, 3]) {
        const { step, octave, alter } = pitchOf(midi, fifths);
        expect(12 * (octave + 1) + semitones[step] + alter).toBe(midi);
      }
    }
  });

  it('nomme les durées connues, et compte les autres en noires', () => {
    expect([lengthName(18, fr), lengthName(18, en)]).toEqual(['noire pointée', 'dotted quarter note']);
    expect([lengthName(30, fr), lengthName(30, en)]).toEqual(['2,5 noires', '2.5 quarter notes']);
  });

  it('résume une sélection', () => {
    const score = { meter: 4, compound: false, key: { fifths: 0, minor: false } } as Score;
    const note = (start: number, spoken = false) => ({ start, duration: 12, pitch: 60, spoken }) as Note;
    expect(summary([note(0), note(60)], score, en)).toBe('2 notes, measures 1 to 2');
    expect(summary([note(0, true)], score, en)).toBe('spoken, quarter note, measure 1');
    expect(summary([note(0), note(60)], score, fr)).toBe('2 notes, mesures 1 à 2');
  });
});

describe('I18n', () => {
  it('rend les textes du moteur dans la langue du moment', () => {
    const i18n = TestBed.inject(I18n);
    i18n.lang.set('fr');
    expect([i18n.say({ fr: 'oui', en: 'yes' }), i18n.number(6.25)]).toEqual(['oui', '6,25']);
    i18n.lang.set('en');
    expect([i18n.say({ fr: 'oui', en: 'yes' }), i18n.number(6.25)]).toEqual(['yes', '6.25']);
    expect(i18n.t().close).toBe('Close');
  });
});
