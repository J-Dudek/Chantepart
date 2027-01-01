import { BEAT, Note, Score, barTicks } from './model';
import type { NoteType } from './sheet/note-edits';

/** Durées proposées à l'utilisateur, de la double croche à la ronde. */
export const DURATIONS: readonly { ticks: number; type: NoteType; dots: number }[] = [
  { ticks: 3, type: '16th', dots: 0 },
  { ticks: 6, type: 'eighth', dots: 0 },
  { ticks: 9, type: 'eighth', dots: 1 },
  { ticks: 12, type: 'quarter', dots: 0 },
  { ticks: 18, type: 'quarter', dots: 1 },
  { ticks: 24, type: 'half', dots: 0 },
  { ticks: 36, type: 'half', dots: 1 },
  { ticks: 48, type: 'whole', dots: 0 },
];

/** Plus petit déplacement : une double croche. */
export const NUDGE = 3;

type Ids = readonly number[];
const end = (note: Note): number => note.start + note.duration;

function change(notes: readonly Note[], ids: Ids, patch: (note: Note) => Partial<Note>): Note[] {
  const wanted = new Set(ids);
  return notes.map((note) => (wanted.has(note.id) ? { ...note, ...patch(note) } : note));
}

/** Monte ou descend des notes, sans sortir de l'étendue MIDI. */
export function transpose(notes: readonly Note[], ids: Ids, semitones: number): Note[] {
  return change(notes, ids, ({ pitch }) => ({ pitch: Math.min(108, Math.max(21, pitch + semitones)) }));
}

/** Change une durée. Les notes recouvertes sont raccourcies ou retirées. */
export function resize(notes: readonly Note[], ids: Ids, duration: number): Note[] {
  if (duration <= 0) {
    return [...notes];
  }
  const wanted = new Set(ids);
  // Des notes choisies côte à côte se gênent : chacune s'arrête au début de la suivante.
  const sized = notes.map((note, i) => {
    const next = notes.slice(i + 1).find((n) => wanted.has(n.id));
    const room = next && wanted.has(note.id) ? next.start - note.start : Infinity;
    return wanted.has(note.id) ? { ...note, duration: Math.min(duration, room) } : note;
  });
  return clear(sized, wanted);
}

/** Avance ou retarde des notes. Elles recouvrent ce qu'elles rencontrent. */
export function move(notes: readonly Note[], ids: Ids, ticks: number): Note[] {
  const wanted = new Set(ids);
  const first = notes.find((n) => wanted.has(n.id));
  if (!first || first.start + ticks < 0) {
    return [...notes];
  }
  return clear(
    change(notes, ids, ({ start }) => ({ start: start + ticks })),
    wanted,
  );
}

/** Fait place aux notes `kept` : les autres sont raccourcies ou retirées. */
function clear(notes: readonly Note[], kept: ReadonlySet<number>): Note[] {
  const solid = notes.filter((n) => kept.has(n.id));
  const out: Note[] = [...solid];
  for (const note of notes) {
    if (kept.has(note.id)) {
      continue;
    }
    let rest: Note | null = note;
    for (const s of solid) {
      if (!rest || end(rest) <= s.start || rest.start >= end(s)) {
        continue;
      }
      if (rest.start < s.start) {
        rest = { ...rest, duration: s.start - rest.start, slur: false };
      } else if (end(rest) > end(s)) {
        rest = { ...rest, start: end(s), duration: end(rest) - end(s) };
      } else {
        rest = null;
      }
    }
    if (rest) {
      out.push(rest);
    }
  }
  return out.sort((a, b) => a.start - b.start);
}

/** Remplace des notes par des silences. */
export function remove(notes: readonly Note[], ids: Ids): Note[] {
  const wanted = new Set(ids);
  return notes.filter((n) => !wanted.has(n.id));
}

/**
 * Ajoute une note après chacune : dans le silence qui suit s'il y en a un, sinon en
 * partageant la note en deux. Rend aussi les notes ajoutées.
 */
export function insertAfter(notes: readonly Note[], ids: Ids): { notes: Note[]; added: number[] } {
  const wanted = new Set(ids);
  const added: number[] = [];
  let fresh = Math.max(0, ...notes.map((n) => n.id));
  const out = notes.flatMap((note, index) => {
    if (!wanted.has(note.id)) {
      return [note];
    }
    const next = notes[index + 1];
    const room = next ? next.start - end(note) : BEAT;
    const plain = { id: fresh + 1, pitch: note.pitch, slur: false, spoken: note.spoken };
    if (room >= NUDGE) {
      added.push(++fresh);
      return [note, { ...plain, start: end(note), duration: Math.min(room, BEAT), breath: false }];
    }
    const half = split(note.duration);
    if (half === 0) {
      return [note];
    }
    added.push(++fresh);
    return [
      { ...note, duration: half, slur: false, breath: false },
      { ...plain, start: note.start + half, duration: note.duration - half, breath: note.breath },
    ];
  });
  return { notes: out, added };
}

/** Première moitié d'une durée, en restant sur une valeur écrivable (0 si impossible). */
function split(duration: number): number {
  const step = duration % 3 === 0 ? 3 : 4;
  const half = Math.floor(duration / 2 / step) * step;
  return half > 0 ? half : duration > step ? step : 0;
}

/** Met une marque partout, ou la retire si toutes les notes l'ont déjà. */
export function toggle(notes: readonly Note[], ids: Ids, mark: 'slur' | 'breath'): Note[] {
  const wanted = new Set(ids);
  const all = notes.every((n) => !wanted.has(n.id) || n[mark]);
  return change(notes, ids, () => ({ [mark]: !all }));
}

export function sing(notes: readonly Note[], ids: Ids, lyric: string): Note[] {
  return change(notes, ids, () => ({ lyric: lyric.trim().slice(0, 40) }));
}

/** Note voisine, pour se déplacer au clavier. */
export function neighbour(notes: readonly Note[], id: number | null, step: 1 | -1): number | null {
  const index = notes.findIndex((n) => n.id === id);
  if (index < 0) {
    return notes[0]?.id ?? null;
  }
  return notes[index + step]?.id ?? id;
}

/** Notes de `from` à `to`, dans un sens ou dans l'autre. */
export function between(notes: readonly Note[], from: number, to: number): number[] {
  const [a, b] = [from, to].map((id) => notes.findIndex((n) => n.id === id)) as [number, number];
  return a < 0 || b < 0 ? [to] : notes.slice(Math.min(a, b), Math.max(a, b) + 1).map((n) => n.id);
}

/** Ajoute les notes identiques placées au même endroit des autres boucles. */
export function twins(notes: readonly Note[], ids: Ids, loop: number): number[] {
  const wanted = new Set(ids);
  const place = (n: Note) => `${n.start % loop}/${n.duration}/${n.pitch}`;
  const places = new Set(notes.filter((n) => wanted.has(n.id)).map(place));
  return notes.filter((n) => places.has(place(n))).map((n) => n.id);
}

/**
 * Recopie le passage choisi sur les autres boucles, là où elles lui ressemblent déjà.
 * Les boucles différentes (introduction, pont…) restent intactes.
 */
export function copyToLoops(
  score: Pick<Score, 'notes' | 'compound' | 'meter'>,
  ids: Ids,
  loop: number,
): { notes: Note[]; count: number } {
  const wanted = new Set(ids);
  const source = score.notes.filter((n) => wanted.has(n.id));
  const [first, last] = [source[0], source.at(-1)];
  if (!first || !last) {
    return { notes: [...score.notes], count: 0 };
  }
  // On remplace des mesures entières quand le passage en couvre, sinon les notes seules.
  const bar = barTicks(score);
  const whole = last.start - first.start >= bar / 2;
  const from = whole ? Math.floor(first.start / bar) * bar : first.start;
  const to = whole ? Math.ceil(end(last) / bar) * bar : end(last);
  if (to - from > loop) {
    return { notes: [...score.notes], count: 0 };
  }
  const model = score.notes.filter((n) => n.start >= from && n.start < to);
  let notes = [...score.notes];
  let fresh = Math.max(...notes.map((n) => n.id));
  let count = 0;
  const total = end(notes.at(-1)!);
  for (let shift = -Math.floor(from / loop) * loop; from + shift < total; shift += loop) {
    if (shift === 0) {
      continue;
    }
    const here = notes.filter((n) => n.start >= from + shift && n.start < to + shift);
    const alike = model.filter((m) =>
      here.some((h) => Math.abs(h.start - m.start - shift) <= NUDGE && (h.pitch - m.pitch) % 12 === 0),
    );
    if (alike.length * 2 < Math.max(model.length, here.length)) {
      continue;
    }
    const copies = model.map((m) => ({ ...m, id: ++fresh, start: m.start + shift }));
    const same = (a: Note, b?: Note) => JSON.stringify({ ...a, id: 0 }) === JSON.stringify({ ...b, id: 0 });
    if (here.length === copies.length && copies.every((c, i) => same(c, here[i]))) {
      continue;
    }
    notes = clear(
      [
        ...remove(
          notes,
          here.map((n) => n.id),
        ),
        ...copies,
      ],
      new Set(copies.map((c) => c.id)),
    );
    count++;
  }
  return { notes, count };
}
