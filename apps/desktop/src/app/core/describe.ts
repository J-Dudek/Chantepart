import { BEAT, Note, Score } from './model';
import { DURATIONS } from './edit';

const SHARPS = ['do', 'do♯', 'ré', 'ré♯', 'mi', 'fa', 'fa♯', 'sol', 'sol♯', 'la', 'la♯', 'si'];
const FLATS = ['do', 'ré♭', 'ré', 'mi♭', 'mi', 'fa', 'sol♭', 'sol', 'la♭', 'la', 'si♭', 'si'];

/** « sol♯ 3 », avec la numérotation française des octaves (la 440 = la 3). */
export function pitchName(pitch: number, fifths: number): string {
  const names = fifths < 0 ? FLATS : SHARPS;
  return `${names[((pitch % 12) + 12) % 12]} ${Math.floor(pitch / 12) - 2}`;
}

export function describe(note: Note, score: Score): string {
  const bar = score.meter * BEAT;
  const length =
    DURATIONS.find((d) => d.ticks === note.duration)?.name.toLowerCase() ??
    `${(note.duration / BEAT).toLocaleString('fr-FR', { maximumFractionDigits: 2 })} temps`;
  const sound = note.spoken ? 'parlé' : pitchName(note.pitch, score.key.fifths);
  return `${sound}, ${length}, mesure ${Math.floor(note.start / bar) + 1}`;
}
