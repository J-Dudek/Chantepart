import { describe, expect, it } from 'vitest';
import type { Piece, Voice } from './model';
import { groups, matching, partFor } from './voices';

const voice = (label: string, instrument: string | null, desk: number | null = null): Voice => ({
  label,
  instrument,
  desk,
  percussion: false,
});
const ORDER = ['flute', 'clarinette', 'trompette'];
const PARTS = [
  voice('Trompette', 'trompette'),
  voice('Clarinette 2', 'clarinette', 2),
  voice('Batterie', null),
  voice('Clarinette 1', 'clarinette', 1),
  voice('Cornemuse', 'cornemuse'),
  voice('Flûte', 'flute'),
];
const piece = (title: string, parts: Voice[]): Piece => ({
  file: `${title}.chantepart`,
  title,
  composer: 'Émile Zola',
  arranger: '',
  parts,
});

describe('voix', () => {
  it('range les parties par instrument, celles du musicien d’abord', () => {
    const names = (player: string | null) =>
      groups(PARTS, ORDER, player ? { instrument: player, desk: null } : null).map((g) => g.instrument);
    expect(names(null)).toEqual(['flute', 'clarinette', 'trompette', 'cornemuse', null]);
    expect(names('trompette')).toEqual(['trompette', 'flute', 'clarinette', 'cornemuse', null]);
    const clarinets = groups(PARTS, ORDER, null)[1]!;
    expect(clarinets.voices.map((v) => v.rank)).toEqual([3, 1]);
  });

  it('choisit la voix la plus proche', () => {
    const rank = (instrument: string, desk: number | null) => partFor(PARTS, { instrument, desk });
    expect(rank('clarinette', 2)).toBe(1);
    expect(rank('clarinette', 3)).toBe(1);
    expect(rank('clarinette', null)).toBe(3);
    expect(rank('trompette', 2)).toBe(0);
    expect(rank('tuba', null)).toBeNull();
  });

  it('cherche sans tenir compte des accents', () => {
    const pieces = [piece('Été indien', []), piece('Marche', [])];
    expect(matching(pieces, 'ete').map((p) => p.title)).toEqual(['Été indien']);
    expect(matching(pieces, ' zola MARCHE ').map((p) => p.title)).toEqual(['Marche']);
    expect(matching(pieces, '')).toHaveLength(2);
  });
});
