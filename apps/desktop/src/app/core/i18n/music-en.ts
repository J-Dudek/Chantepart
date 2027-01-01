import type { NoteType } from '../sheet/note-edits';
import { type MusicWords, sign } from './music';

/** Figures à l'américaine, les plus répandues à l'écran : « quarter note », et non « crotchet ». */
const NAMES: Record<NoteType, string> = {
  whole: 'whole',
  half: 'half',
  quarter: 'quarter',
  eighth: 'eighth',
  '16th': '16th',
  '32nd': '32nd',
};

const dotted = (dots: number): string => (dots === 0 ? '' : dots > 1 ? 'double-dotted ' : 'dotted ');

export const music: MusicWords = {
  figures: {
    whole: 'whole note',
    half: 'half note',
    quarter: 'quarter note',
    eighth: 'eighth note',
    '16th': '16th note',
    '32nd': '32nd note',
  },
  figure: (type, dots) => `${dotted(dots)}${NAMES[type]} note`,
  rest: (type, dots) => `${dotted(dots)}${NAMES[type]} rest`,
  note: 'note',
  accidentals: { sharp: 'sharp', flat: 'flat', natural: 'natural' },
  pitch: ({ step, octave, alter }) => {
    const altered = alter === 1 ? ' sharp' : alter === -1 ? ' flat' : '';
    return altered ? `${step}${altered} ${octave}` : `${step}${octave}`;
  },
  shortPitch: ({ step, octave, alter }) => `${step}${sign(alter)}${octave}`,
  chord: (notes) => `${notes}-note chord`,
  quarters: (count) =>
    `${count.toLocaleString('en', { maximumFractionDigits: 2 })} quarter note${count === 1 ? '' : 's'}`,
  key: (fifths) => {
    const count = Math.abs(fifths);
    return count === 0
      ? 'no sharps or flats'
      : `${count} ${fifths > 0 ? 'sharp' : 'flat'}${count > 1 ? 's' : ''}`;
  },
};
