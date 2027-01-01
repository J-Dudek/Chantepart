import { en } from '../i18n/en';
import { fr } from '../i18n/fr';
import { NoteFacts } from './draft';
import { noteName } from './names';

function facts(overrides: Partial<NoteFacts>): NoteFacts {
  return {
    id: 'note-1',
    measure: '1',
    pitch: { step: 'F', octave: 5, alter: 0 },
    accidental: null,
    type: 'quarter',
    dots: 0,
    chord: 1,
    grace: false,
    sourceMeasure: '1',
    ...overrides,
  };
}

describe('noms des notes', () => {
  it('compte les octaves à la française, do 3 au milieu du piano', () => {
    expect(fr.music.pitch({ step: 'C', octave: 4, alter: 0 })).toBe('do 3');
    expect(fr.music.pitch({ step: 'F', octave: 5, alter: 1 })).toBe('fa dièse 4');
    expect(fr.music.pitch({ step: 'B', octave: 3, alter: -1 })).toBe('si bémol 2');
  });

  it('nomme une note avec sa figure, et son accord', () => {
    expect(noteName(facts({ dots: 1 }), fr)).toBe('noire pointée · fa 4');
    expect(noteName(facts({ type: 'eighth', chord: 2 }), fr)).toBe('croche · fa 4 (accord de 2 notes)');
  });

  it('nomme un silence d’après sa durée', () => {
    expect(noteName(facts({ pitch: null, type: 'half' }), fr)).toBe('demi-pause');
    expect(noteName(facts({ pitch: null, type: 'quarter', dots: 1 }), fr)).toBe('soupir pointé');
    expect(noteName(facts({ pitch: null, type: null }), fr)).toBe('pause');
  });

  it('suit l’usage anglais', () => {
    const sharp = { step: 'F', octave: 5, alter: 1 } as const;
    expect(noteName(facts({ dots: 1, pitch: sharp }), en)).toBe('dotted quarter note · F sharp 5');
    expect(noteName(facts({ type: 'eighth', chord: 2 }), en)).toBe('eighth note · F5 (2-note chord)');
    expect(noteName(facts({ pitch: null, type: 'half', dots: 2 }), en)).toBe('double-dotted half rest');
  });
});
