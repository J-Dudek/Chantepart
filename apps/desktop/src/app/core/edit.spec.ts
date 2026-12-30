import { insertAfter, neighbour, remove, resize, toggle, transpose } from './edit';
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

describe('corrections de notes', () => {
  it('transpose dans des limites raisonnables', () => {
    expect(transpose(line, 2, 1)[1]?.pitch).toBe(61);
    expect(transpose([note(1, 0, 12, 108)], 1, 12)[0]?.pitch).toBe(108);
    expect(line[1]?.pitch).toBe(60);
  });

  it('allonge en recouvrant les suivantes', () => {
    expect(shape(resize(line, 1, 36))).toEqual([
      [1, 0, 36],
      [3, 36, 12],
      [4, 60, 12],
    ]);
  });

  it('raccourcit en laissant un silence', () => {
    expect(shape(resize(line, 3, 6))[2]).toEqual([3, 24, 6]);
    expect(resize(line, 3, 0)).toEqual(line);
  });

  it('ajoute dans le silence qui suit', () => {
    const { notes, id } = insertAfter(line, 3);
    expect(id).toBe(5);
    expect(shape(notes)[3]).toEqual([5, 48, 12]);
  });

  it('partage la note quand il n’y a pas de place', () => {
    expect(shape(insertAfter(line, 1).notes).slice(0, 2)).toEqual([
      [1, 0, 6],
      [5, 6, 6],
    ]);
    expect(insertAfter([note(1, 0, 3), note(2, 3, 3)], 1).notes).toHaveLength(2);
  });

  it('ajoute à la fin du morceau', () => {
    expect(shape(insertAfter(line, 4).notes).at(-1)).toEqual([5, 72, 12]);
  });

  it('ne crée jamais de chevauchement', () => {
    for (const n of line) {
      for (const ticks of [3, 6, 12, 18, 24, 36, 48]) {
        const out = resize(line, n.id, ticks);
        out.slice(1).forEach((b, i) => {
          const a = out[i]!;
          expect(a.start + a.duration).toBeLessThanOrEqual(b.start);
          expect(b.duration).toBeGreaterThan(0);
        });
      }
    }
  });

  it('retire, marque et parcourt', () => {
    expect(remove(line, 2).map((n) => n.id)).toEqual([1, 3, 4]);
    expect(toggle(line, 2, 'breath')[1]?.breath).toBe(true);
    expect(neighbour(line, null, 1)).toBe(1);
    expect(neighbour(line, 1, 1)).toBe(2);
    expect(neighbour(line, 4, 1)).toBe(4);
    expect(neighbour([], null, 1)).toBeNull();
  });
});
