import { DURATIONS } from './edit';
import { pitchOf } from './i18n/music';
import type { Words } from './i18n/fr';
import { BEAT, Note, Score, barTicks } from './model';

/** Note d'un numéro MIDI : « sol♯ 3 » en français (la 440 = la 3), « G♯4 » en anglais. */
export const pitchName = (pitch: number, fifths: number, { music }: Words): string =>
  music.shortPitch(pitchOf(pitch, fifths));

/** Nom d'une durée, en figure ou en nombre de noires. */
export function lengthName(ticks: number, { music }: Words): string {
  const known = DURATIONS.find((d) => d.ticks === ticks);
  return known ? music.figure(known.type, known.dots) : music.quarters(ticks / BEAT);
}

/** Décrit la sélection : une note en détail, plusieurs en résumé. */
export function describe(notes: readonly Note[], score: Score, words: Words): string {
  const [first, last] = [notes[0], notes.at(-1)];
  if (!first || !last) {
    return '';
  }
  const bar = (note: Note) => Math.floor(note.start / barTicks(score)) + 1;
  if (notes.length > 1) {
    return words.song.several(notes.length, bar(first), bar(last));
  }
  const sound = first.spoken ? words.song.spokenNote : pitchName(first.pitch, score.key.fifths, words);
  return words.song.one(sound, lengthName(first.duration, words), bar(first));
}
