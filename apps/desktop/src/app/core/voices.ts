import type { Piece, Player, Voice } from './model';

/** Voix d'un même instrument, de la première à la dernière. */
export interface VoiceGroup {
  /** Identifiant de l'instrument ; `null` pour les parties sans instrument connu. */
  instrument: string | null;
  /** Rang de chaque voix parmi les parties du morceau. */
  voices: { rank: number; voice: Voice }[];
  /** C'est l'instrument du musicien. */
  mine: boolean;
}

/**
 * Parties d'un morceau rangées par instrument, dans l'ordre de `order` ; celles du musicien
 * d'abord, et les parties sans instrument à la fin.
 */
export function groups(
  parts: readonly Voice[],
  order: readonly string[],
  player: Player | null,
): VoiceGroup[] {
  const found = new Map<string | null, VoiceGroup>();
  parts.forEach((voice, rank) => {
    const { instrument } = voice;
    const mine = instrument !== null && instrument === player?.instrument;
    const group = found.get(instrument) ?? { instrument, voices: [], mine };
    group.voices.push({ rank, voice });
    found.set(instrument, group);
  });
  const place = ({ instrument }: VoiceGroup): number => {
    const rank = instrument === null ? order.length + 1 : order.indexOf(instrument);
    return rank < 0 ? order.length : rank;
  };
  return [...found.values()]
    .map((group) => ({
      ...group,
      voices: [...group.voices].sort((a, b) => (a.voice.desk ?? 0) - (b.voice.desk ?? 0)),
    }))
    .sort((a, b) => Number(b.mine) - Number(a.mine) || place(a) - place(b));
}

/**
 * Rang de la partie d'un musicien dans un morceau : son instrument, et sa voix. Sans partie pour sa
 * voix, la plus proche. Rien si son instrument n'y joue pas.
 */
export function partFor(parts: readonly Voice[], player: Player): number | null {
  const wanted = player.desk ?? 1;
  const distance = (voice: Voice) => Math.abs((voice.desk ?? 1) - wanted);
  let best: number | null = null;
  parts.forEach((voice, rank) => {
    if (voice.instrument === player.instrument && !voice.percussion) {
      if (best === null || distance(voice) < distance(parts[best]!)) {
        best = rank;
      }
    }
  });
  return best;
}

/** Texte sans accent, majuscule ni ponctuation, pour comparer et chercher. */
export function simple(text: string): string {
  return text
    .normalize('NFD')
    .replace(/\p{M}/gu, '')
    .toLowerCase()
    .replace(/[^\p{L}\p{N}]+/gu, ' ')
    .trim();
}

/** Morceaux dont le titre ou un auteur contient chaque mot cherché. */
export function matching(pieces: readonly Piece[], search: string): Piece[] {
  const words = simple(search).split(' ').filter(Boolean);
  return pieces.filter(({ title, composer, arranger }) => {
    const text = simple(`${title} ${composer} ${arranger}`);
    return words.every((word) => text.includes(word));
  });
}
