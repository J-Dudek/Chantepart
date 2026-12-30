import { BEAT, Note } from './model';

/** Durées proposées à l'utilisateur, de la double croche à la ronde. */
export const DURATIONS: readonly { ticks: number; name: string; symbol: string }[] = [
  { ticks: 3, name: 'Double croche', symbol: '1/4' },
  { ticks: 6, name: 'Croche', symbol: '1/2' },
  { ticks: 12, name: 'Noire', symbol: '1' },
  { ticks: 18, name: 'Noire pointée', symbol: '1½' },
  { ticks: 24, name: 'Blanche', symbol: '2' },
  { ticks: 36, name: 'Blanche pointée', symbol: '3' },
  { ticks: 48, name: 'Ronde', symbol: '4' },
];

const end = (note: Note): number => note.start + note.duration;

function change(notes: readonly Note[], id: number, patch: Partial<Note>): Note[] {
  return notes.map((note) => (note.id === id ? { ...note, ...patch } : note));
}

/** Monte ou descend une note, sans sortir de l'étendue MIDI. */
export function transpose(notes: readonly Note[], id: number, semitones: number): Note[] {
  const note = notes.find((n) => n.id === id);
  if (!note) {
    return [...notes];
  }
  return change(notes, id, { pitch: Math.min(108, Math.max(21, note.pitch + semitones)) });
}

/** Change une durée. Les notes recouvertes sont raccourcies ou retirées. */
export function resize(notes: readonly Note[], id: number, duration: number): Note[] {
  const target = notes.find((n) => n.id === id);
  if (!target || duration <= 0) {
    return [...notes];
  }
  const limit = target.start + duration;
  return change(notes, id, { duration })
    .filter((n) => n.id === id || n.start < target.start || end(n) > limit)
    .map((n) =>
      n.id !== id && n.start > target.start && n.start < limit
        ? { ...n, start: limit, duration: end(n) - limit }
        : n,
    );
}

/** Remplace une note par un silence. */
export function remove(notes: readonly Note[], id: number): Note[] {
  return notes.filter((n) => n.id !== id);
}

/**
 * Ajoute une note après `id` : dans le silence qui suit s'il y en a un,
 * sinon en partageant la note en deux. Rend aussi l'identifiant ajouté.
 */
export function insertAfter(notes: readonly Note[], id: number): { notes: Note[]; id: number } {
  const index = notes.findIndex((n) => n.id === id);
  const note = notes[index];
  if (!note) {
    return { notes: [...notes], id };
  }
  const next = notes[index + 1];
  const room = next ? next.start - end(note) : BEAT;
  const added: Note = {
    id: Math.max(...notes.map((n) => n.id)) + 1,
    start: end(note),
    duration: Math.min(room, BEAT),
    pitch: note.pitch,
    slur: false,
    breath: false,
    spoken: note.spoken,
  };
  let shortened = note;
  if (room < 3) {
    const half = split(note.duration);
    if (half === 0) {
      return { notes: [...notes], id };
    }
    shortened = { ...note, duration: half, slur: false, breath: false };
    added.start = note.start + half;
    added.duration = note.duration - half;
    added.breath = note.breath;
  }
  const out = [...notes];
  out.splice(index, 1, shortened, added);
  return { notes: out, id: added.id };
}

/** Première moitié d'une durée, en restant sur une valeur écrivable (0 si impossible). */
function split(duration: number): number {
  const step = duration % 3 === 0 ? 3 : 4;
  const half = Math.floor(duration / 2 / step) * step;
  return half > 0 ? half : duration > step ? step : 0;
}

export function toggle(notes: readonly Note[], id: number, mark: 'slur' | 'breath'): Note[] {
  const note = notes.find((n) => n.id === id);
  return note ? change(notes, id, { [mark]: !note[mark] }) : [...notes];
}

/** Note voisine, pour se déplacer au clavier. */
export function neighbour(notes: readonly Note[], id: number | null, step: 1 | -1): number | null {
  const index = notes.findIndex((n) => n.id === id);
  if (index < 0) {
    return notes[0]?.id ?? null;
  }
  return notes[index + step]?.id ?? id;
}
