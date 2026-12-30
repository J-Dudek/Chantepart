import { Note, Score, beatTicks } from './model';

/** Instant d'une position de la partition, en secondes dans l'enregistrement. */
export function seconds(score: Pick<Score, 'beats' | 'compound'>, tick: number): number {
  const { beats } = score;
  const position = tick / beatTicks(score);
  const last = beats.length - 1;
  if (last < 1) {
    return 0;
  }
  const index = Math.min(Math.floor(position), last - 1);
  const a = beats[index]!;
  const b = beats[index + 1]!;
  return a + (b - a) * (position - index);
}

export interface TimedNote {
  id: number;
  from: number;
  to: number;
  /** Hauteur réelle (MIDI). */
  pitch: number;
  legato: boolean;
}

/** Notes à jouer, en sons réels. */
export function timeline(score: Score, transposition: number): TimedNote[] {
  return score.notes.map((note: Note) => ({
    id: note.id,
    from: seconds(score, note.start),
    to: seconds(score, note.start + note.duration),
    pitch: note.pitch - transposition,
    legato: note.slur,
  }));
}

/** Dernière note commencée à l'instant `time`, si elle sonne encore. */
export function sounding(notes: readonly TimedNote[], time: number): number | null {
  let low = 0;
  let high = notes.length;
  while (low < high) {
    const middle = (low + high) >> 1;
    if (notes[middle]!.from <= time) {
      low = middle + 1;
    } else {
      high = middle;
    }
  }
  const note = notes[low - 1];
  return note && time < note.to ? note.id : null;
}

/** 83 → « 1:23 ». */
export function clock(value: number): string {
  const total = Math.max(0, Math.floor(value));
  return `${Math.floor(total / 60)}:${String(total % 60).padStart(2, '0')}`;
}
