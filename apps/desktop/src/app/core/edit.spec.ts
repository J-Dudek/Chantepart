import {
  between,
  copyToLoops,
  insertAfter,
  move,
  neighbour,
  remove,
  resize,
  sing,
  toggle,
  transpose,
  twins,
} from './edit';
import { Note } from './model';

const note = (id: number, start: number, duration: number, pitch = 60): Note => ({
  id,
  start,
  duration,
  pitch,
  slur: false,
  breath: false,
  spoken: false,
});
const line = [note(1, 0, 12), note(2, 12, 12), note(3, 24, 24), note(4, 60, 12)];
const shape = (notes: readonly Note[]) => notes.map((n) => [n.id, n.start, n.duration]);

function sound(notes: readonly Note[]) {
  notes.slice(1).forEach((b, i) => {
    const a = notes[i]!;
    expect(a.start + a.duration).toBeLessThanOrEqual(b.start);
    expect(b.duration).toBeGreaterThan(0);
  });
}

describe('corrections de notes', () => {
  it('transpose dans des limites raisonnables', () => {
    expect(transpose(line, [2, 3], 1).map((n) => n.pitch)).toEqual([60, 61, 61, 60]);
    expect(transpose([note(1, 0, 12, 108)], [1], 12)[0]?.pitch).toBe(108);
    expect(line[1]?.pitch).toBe(60);
  });

  it('allonge en recouvrant les suivantes', () => {
    expect(shape(resize(line, [1], 36))).toEqual([
      [1, 0, 36],
      [3, 36, 12],
      [4, 60, 12],
    ]);
    // Deux notes voisines choisies ensemble gardent chacune leur place.
    expect(shape(resize(line, [1, 2], 24)).slice(0, 2)).toEqual([
      [1, 0, 12],
      [2, 12, 24],
    ]);
  });

  it('raccourcit en laissant un silence', () => {
    expect(shape(resize(line, [3], 6))[2]).toEqual([3, 24, 6]);
    expect(resize(line, [3], 0)).toEqual(line);
  });

  it('avance et retarde sans dépasser le début', () => {
    expect(shape(move(line, [2], 3))).toEqual([
      [1, 0, 12],
      [2, 15, 12],
      [3, 27, 21],
      [4, 60, 12],
    ]);
    expect(shape(move(line, [2], -3)).slice(0, 2)).toEqual([
      [1, 0, 9],
      [2, 9, 12],
    ]);
    expect(move(line, [1, 2], -3)).toEqual(line);
  });

  it('ajoute dans le silence qui suit', () => {
    const { notes, added } = insertAfter(line, [3]);
    expect(added).toEqual([5]);
    expect(shape(notes)[3]).toEqual([5, 48, 12]);
  });

  it('partage la note quand il n’y a pas de place', () => {
    expect(shape(insertAfter(line, [1]).notes).slice(0, 2)).toEqual([
      [1, 0, 6],
      [5, 6, 6],
    ]);
    expect(insertAfter([note(1, 0, 3), note(2, 3, 3)], [1])).toMatchObject({ added: [] });
    expect(insertAfter(line, [1, 2]).added).toEqual([5, 6]);
  });

  it('ajoute à la fin du morceau', () => {
    expect(shape(insertAfter(line, [4]).notes).at(-1)).toEqual([5, 72, 12]);
  });

  it('ne crée jamais de chevauchement', () => {
    const groups = [[1], [2], [3], [4], [1, 2], [2, 4], [1, 2, 3, 4]];
    for (const ids of groups) {
      for (const ticks of [3, 6, 12, 18, 24, 36, 48]) {
        sound(resize(line, ids, ticks));
        sound(move(line, ids, ticks));
        sound(move(line, ids, -ticks));
      }
    }
  });

  it('retire, marque et parcourt', () => {
    expect(remove(line, [2, 4]).map((n) => n.id)).toEqual([1, 3]);
    expect(toggle(line, [2], 'breath')[1]?.breath).toBe(true);
    const mixed = toggle(line, [2], 'slur');
    expect(toggle(mixed, [2, 3], 'slur').map((n) => n.slur)).toEqual([false, true, true, false]);
    expect(sing(line, [2], ' la- ')[1]?.lyric).toBe('la-');
    expect(neighbour(line, null, 1)).toBe(1);
    expect(neighbour(line, 1, 1)).toBe(2);
    expect(neighbour(line, 4, 1)).toBe(4);
    expect(neighbour([], null, 1)).toBeNull();
    expect(between(line, 3, 1)).toEqual([1, 2, 3]);
  });
});

describe('boucles', () => {
  // Trois tours de deux mesures ; le troisième est tout autre.
  const tour = (k: number, pitches: number[]) =>
    pitches.map((p, i) => note(k * 10 + i + 1, k * 96 + i * 12, 12, p));
  const notes = [
    ...tour(0, [60, 62, 64, 65, 67]),
    ...tour(1, [60, 62, 64, 65, 67]),
    ...tour(2, [50, 51, 53, 54, 56]),
  ];
  const score = { notes, compound: false, meter: 4 };

  it('retrouve les notes jumelles', () => {
    expect(twins(notes, [2], 96)).toEqual([2, 12]);
    expect(twins(notes, [22], 96)).toEqual([22]);
  });

  it('recopie un passage corrigé là où il ressemble', () => {
    const fixed = { ...score, notes: transpose(notes, [2], 1) };
    const { notes: out, count } = copyToLoops(fixed, [1, 2, 3, 4], 96);
    expect(count).toBe(1);
    const pitches = (from: number) =>
      out.filter((n) => n.start >= from && n.start < from + 96).map((n) => n.pitch);
    expect(pitches(96)).toEqual([60, 63, 64, 65, 67]);
    expect(pitches(192)).toEqual([50, 51, 53, 54, 56]);
    sound(out);
    // Une seconde fois, il n'y a plus rien à faire.
    expect(copyToLoops({ ...fixed, notes: out }, [1, 2, 3, 4], 96).count).toBe(0);
  });
});
