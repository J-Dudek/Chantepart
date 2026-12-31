/** Types échangés avec le moteur. Ils reflètent les structures Rust. */

export type Level = 'beginner' | 'intermediate' | 'expert';

export const LEVELS: readonly { id: Level; name: string }[] = [
  { id: 'beginner', name: 'Débutant' },
  { id: 'intermediate', name: 'Intermédiaire' },
  { id: 'expert', name: 'Expert' },
];

/** Durée d'une noire, en unités de la partition. */
export const BEAT = 12;

export interface Instrument {
  id: string;
  name: string;
  family: string;
  transposition: number;
  levels: Record<Level, { range: [number, number]; maxAccidentals: number }>;
}

/** Écriture des passages parlés ou rappés : rythme seul, silence ou intonation. */
export type Spoken = 'melody' | 'rhythm' | 'rest';

/** Mélodie à écrire. */
export type Follow = 'voice' | 'instruments';

export interface Note {
  id: number;
  start: number;
  duration: number;
  pitch: number;
  slur: boolean;
  breath: boolean;
  /** Voix parlée : tête de note en croix. */
  spoken: boolean;
  /** Syllabe chantée ; un tiret final annonce la suite du mot. */
  lyric?: string;
}

/** Correction, telle que le moteur la conserve. Opaque pour l'interface. */
export type Patch = Readonly<Record<string, unknown>>;

export interface Score {
  instrument: string;
  level: Level;
  title: string;
  artist: string;
  /** Nombre de temps par mesure. */
  meter: number;
  /** Temps divisés en trois (6/8, 12/8). */
  compound: boolean;
  tempo: number;
  key: { fifths: number; minor: boolean };
  keyName: string;
  shift: number;
  chords: { start: number; root: number; minor: boolean }[];
  /** Durée de la boucle du morceau, s'il en répète une. */
  loopTicks: number | null;
  beats: number[];
  notes: Note[];
  notices: string[];
}

export interface RhythmOptions {
  tempo: number | null;
  meter: number | null;
  downbeatShift: number;
  compound: boolean | null;
}

export type Chords = 'none' | 'instrument' | 'concert';

/** Ce que l'on écrit en plus des notes. */
export interface View {
  chords: Chords;
  repeats: boolean;
  lyrics: boolean;
}

export interface Engraving {
  xml: string;
  /** Notes des passages répétés → note écrite qui les représente. */
  passes: Record<number, number>;
}

export interface Settings {
  instrument: string;
  level: Level;
  keepKey: boolean;
  octave: number;
  spoken: Spoken;
  follow: Follow;
  rhythm: RhythmOptions;
  view: View;
  /** Transposition imposée, pour accorder plusieurs pupitres. */
  shift?: number | null;
  /** Pupitres exportés ensemble. */
  ensemble?: string[];
}

export interface ModelInfo {
  name: string;
  role: string;
  url: string;
  licence: string;
  size: number;
  file: string;
}

export interface Bootstrap {
  version: string;
  instruments: Instrument[];
  missing: ModelInfo[];
  /** Fichier donné au lancement. */
  picked: Picked | null;
  /** Modèle facultatif des paroles. */
  lyrics: ModelInfo;
  hasLyrics: boolean;
  /** L'interface vient d'être rechargée : un traitement ou un morceau l'attend. */
  pending: boolean;
  /** Titre d'un travail interrompu par l'arrêt de l'application. */
  interrupted: string | null;
}

export interface Session {
  title: string;
  artist: string;
  duration: number;
  hasAudio: boolean;
  /** Part de la voix parlée ou rappée (0 à 1). */
  spoken: number;
  hasVoice: boolean;
  hasLead: boolean;
  saved: boolean;
  dirty: boolean;
  /** Nombre de mots reconnus. */
  words: number;
  patches: Patch[];
  settings: Partial<Settings> | null;
  listenRate: number;
  /** Fréquence de la partition jouée par le moteur. */
  performRate: number;
}

export interface Picked {
  name: string;
  kind: 'audio' | 'project' | 'unsupported';
}

/** Prise au micro en cours. */
export interface MicLevel {
  seconds: number;
  peak: number;
}

export type Stage = 'download' | 'decode' | 'separate' | 'transcribe' | 'instruments' | 'rhythm' | 'lyrics';

export interface Progress {
  stage: Stage;
  ratio: number;
}

export type ExportFormat = 'pdfA4' | 'pdfA5' | 'pdfLyre' | 'musicXml' | 'midi' | 'wav';
export type Paper = 'A4' | 'A5' | 'Lyre';
export type Track = 'mix' | 'voice' | 'backing';

/** Durée d'un temps : une noire, ou une noire pointée. */
export const beatTicks = (score: Pick<Score, 'compound'>): number => (score.compound ? (BEAT * 3) / 2 : BEAT);
export const barTicks = (score: Pick<Score, 'compound' | 'meter'>): number => score.meter * beatTicks(score);
