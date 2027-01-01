import type { NoteType, Step } from '../sheet/note-edits';
import { type MusicWords, sign } from './music';

const STEPS: Record<Step, string> = { C: 'do', D: 'ré', E: 'mi', F: 'fa', G: 'sol', A: 'la', B: 'si' };

const figures: Record<NoteType, string> = {
  whole: 'ronde',
  half: 'blanche',
  quarter: 'noire',
  eighth: 'croche',
  '16th': 'double croche',
  '32nd': 'triple croche',
};

/** Silences, et leur genre pour l'accord de « pointé ». */
const RESTS: Record<NoteType, [string, 'f' | 'm']> = {
  whole: ['pause', 'f'],
  half: ['demi-pause', 'f'],
  quarter: ['soupir', 'm'],
  eighth: ['demi-soupir', 'm'],
  '16th': ['quart de soupir', 'm'],
  '32nd': ['huitième de soupir', 'm'],
};

function dotted(dots: number, gender: 'f' | 'm'): string {
  if (dots === 0) {
    return '';
  }
  const word = gender === 'f' ? 'pointée' : 'pointé';
  return dots > 1 ? ` doublement ${word}` : ` ${word}`;
}

/**
 * Les octaves se comptent à la française, depuis le do du milieu du piano : « do 3 », soit C4 en
 * notation anglo-saxonne.
 */
export const music: MusicWords = {
  figures,
  figure: (type, dots) => `${figures[type]}${dotted(dots, 'f')}`,
  rest: (type, dots) => {
    const [name, gender] = RESTS[type];
    return `${name}${dotted(dots, gender)}`;
  },
  note: 'note',
  accidentals: { sharp: 'dièse', flat: 'bémol', natural: 'bécarre' },
  pitch: ({ step, octave, alter }) => {
    const altered = alter === 1 ? ' dièse' : alter === -1 ? ' bémol' : '';
    return `${STEPS[step]}${altered} ${octave - 1}`;
  },
  shortPitch: ({ step, octave, alter }) => `${STEPS[step]}${sign(alter)} ${octave - 1}`,
  chord: (notes) => `accord de ${notes} notes`,
  quarters: (count) =>
    `${count.toLocaleString('fr', { maximumFractionDigits: 2 })} noire${count >= 2 ? 's' : ''}`,
  key: (fifths) => {
    const count = Math.abs(fifths);
    return count === 0
      ? 'sans altération'
      : `${count} ${fifths > 0 ? 'dièse' : 'bémol'}${count > 1 ? 's' : ''}`;
  },
};
