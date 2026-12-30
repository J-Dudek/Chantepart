/** Types échangés avec le moteur. Ils reflètent les structures Rust. */

export type Level = 'beginner' | 'intermediate' | 'expert';

export const LEVELS: readonly { id: Level; name: string }[] = [
  { id: 'beginner', name: 'Débutant' },
  { id: 'intermediate', name: 'Intermédiaire' },
  { id: 'expert', name: 'Expert' },
];

/** Douzièmes de temps : la plus petite unité de la partition. */
export const BEAT = 12;

export interface Instrument {
  id: string;
  name: string;
  family: string;
  transposition: number;
  levels: Record<Level, { range: [number, number]; maxAccidentals: number }>;
  timbre: string;
}

/** Écriture des passages parlés ou rappés : rythme seul, silence ou intonation. */
export type Spoken = 'rhythm' | 'rest' | 'pitch';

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
}

export interface Score {
  instrument: string;
  level: Level;
  title: string;
  artist: string;
  meter: number;
  tempo: number;
  key: { fifths: number; minor: boolean };
  keyName: string;
  shift: number;
  beats: number[];
  notes: Note[];
  notices: string[];
}

export interface RhythmOptions {
  tempo: number | null;
  meter: number | null;
  downbeatShift: number;
}

export interface Settings {
  instrument: string;
  level: Level;
  keepKey: boolean;
  octave: number;
  spoken: Spoken;
  follow: Follow;
  rhythm: RhythmOptions;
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
  scores: Record<string, Score>;
  settings: Partial<Settings> | null;
  listenRate: number;
}

export interface Picked {
  name: string;
  kind: 'audio' | 'project' | 'unsupported';
}

export type Stage = 'download' | 'decode' | 'separate' | 'transcribe' | 'instruments' | 'rhythm';

export interface Progress {
  stage: Stage;
  ratio: number;
}

export type ExportFormat = 'pdfA4' | 'pdfA5' | 'musicXml' | 'midi';
export type Track = 'mix' | 'voice';
