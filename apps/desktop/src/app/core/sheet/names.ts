import type { Words } from '../i18n/fr';
import { NoteFacts } from './draft';
import { Accidental } from './note-edits';

export const ACCIDENTAL_SIGNS: Record<Accidental, string> = {
  sharp: '♯',
  flat: '♭',
  natural: '♮',
};

/** Armures, des bémols aux dièses. */
export const KEYS: readonly number[] = Array.from({ length: 15 }, (_, i) => i - 7);

/** « noire pointée · fa dièse 4 », « demi-pause », « croche · la 3 (accord de 2 notes) ». */
export function noteName(note: NoteFacts, { music }: Words): string {
  if (!note.pitch) {
    return music.rest(note.type ?? 'whole', note.dots);
  }
  const figure = note.type ? music.figure(note.type, note.dots) : music.note;
  const chord = note.chord > 1 ? ` (${music.chord(note.chord)})` : '';
  return `${figure} · ${music.pitch(note.pitch)}${chord}`;
}
