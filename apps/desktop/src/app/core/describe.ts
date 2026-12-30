import { BEAT, Note, Score, barTicks } from './model';
import { DURATIONS } from './edit';

const SHARPS = ['do', 'do♯', 'ré', 'ré♯', 'mi', 'fa', 'fa♯', 'sol', 'sol♯', 'la', 'la♯', 'si'];
const FLATS = ['do', 'ré♭', 'ré', 'mi♭', 'mi', 'fa', 'sol♭', 'sol', 'la♭', 'la', 'si♭', 'si'];

/** « sol♯ 3 », avec la numérotation française des octaves (la 440 = la 3). */
export function pitchName(pitch: number, fifths: number): string {
  const names = fifths < 0 ? FLATS : SHARPS;
  return `${names[((pitch % 12) + 12) % 12]} ${Math.floor(pitch / 12) - 2}`;
}

/** Décrit la sélection : une note en détail, plusieurs en résumé. */
export function describe(notes: readonly Note[], score: Score): string {
  const [first, last] = [notes[0], notes.at(-1)];
  if (!first || !last) {
    return '';
  }
  const bar = (note: Note) => Math.floor(note.start / barTicks(score)) + 1;
  if (notes.length > 1) {
    const [a, b] = [bar(first), bar(last)];
    return `${notes.length} notes, ${a === b ? `mesure ${a}` : `mesures ${a} à ${b}`}`;
  }
  const length =
    DURATIONS.find((d) => d.ticks === first.duration)?.name.toLowerCase() ??
    `${(first.duration / BEAT).toLocaleString('fr-FR', { maximumFractionDigits: 2 })} noires`;
  const sound = first.spoken ? 'parlé' : pitchName(first.pitch, score.key.fifths);
  return `${sound}, ${length}, mesure ${bar(first)}`;
}
