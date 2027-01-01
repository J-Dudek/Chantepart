import type { Accidental, NoteType, Step } from '../sheet/note-edits';

/** Hauteur d'une note. `octave` suit la notation anglo-saxonne, celle de MusicXML : la 440 = la 4. */
export interface Pitch {
  step: Step;
  octave: number;
  alter: number;
}

/** Vocabulaire musical d'une langue. */
export interface MusicWords {
  /** Nom des figures de note. */
  figures: Readonly<Record<NoteType, string>>;
  /** Figure et ses points : « noire pointée ». */
  figure: (type: NoteType, dots: number) => string;
  /** Silence de même durée qu'une figure : « soupir pointé ». */
  rest: (type: NoteType, dots: number) => string;
  /** Note dont la figure n'est pas connue. */
  note: string;
  accidentals: Readonly<Record<Accidental, string>>;
  /** Note en toutes lettres : « fa dièse 4 ». */
  pitch: (pitch: Pitch) => string;
  /** Note avec ses signes : « fa♯ 4 ». */
  shortPitch: (pitch: Pitch) => string;
  chord: (notes: number) => string;
  /** Durée comptée en noires. */
  quarters: (count: number) => string;
  /** Armure, de -7 (sept bémols) à 7 (sept dièses). */
  key: (fifths: number) => string;
}

const LETTERS: readonly Step[] = ['C', 'D', 'E', 'F', 'G', 'A', 'B'];
const DEGREES = { sharp: [0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6], flat: [0, 1, 1, 2, 2, 3, 4, 4, 5, 5, 6, 6] };
const SEMITONES = [0, 2, 4, 5, 7, 9, 11];

/** Note d'un numéro MIDI, écrite avec des bémols si l'armure en porte. */
export function pitchOf(midi: number, fifths: number): Pitch {
  const chroma = ((midi % 12) + 12) % 12;
  const degree = DEGREES[fifths < 0 ? 'flat' : 'sharp'][chroma]!;
  return { step: LETTERS[degree]!, octave: Math.floor(midi / 12) - 1, alter: chroma - SEMITONES[degree]! };
}

export const sign = (alter: number): string => (alter === 1 ? '♯' : alter === -1 ? '♭' : '');
