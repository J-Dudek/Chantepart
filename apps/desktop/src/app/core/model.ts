/** Types échangés avec le moteur. Ils reflètent les structures Rust. */

export type Lang = 'fr' | 'en';

/** Texte du moteur, dans chaque langue. */
export type Text = Readonly<Record<Lang, string>>;

/** Échec d'une commande du moteur. */
export interface Failure extends Text {
  /** L'utilisateur a renoncé : il n'y a rien à lui annoncer. */
  cancelled: boolean;
}

export type Level = 'beginner' | 'intermediate' | 'expert';

export const LEVELS: readonly Level[] = ['beginner', 'intermediate', 'expert'];

/** Durée d'une noire, en unités de la partition. */
export const BEAT = 12;

export interface Instrument {
  id: string;
  name: Text;
  family: Text;
  transposition: number;
  levels: Record<Level, { range: [number, number]; maxAccidentals: number }>;
}

/** Écriture des passages parlés ou rappés : rythme seul, silence ou intonation. */
type Spoken = 'melody' | 'rhythm' | 'rest';

/** Mélodie à écrire. */
type Follow = 'voice' | 'instruments';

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
  keyName: Text;
  shift: number;
  chords: { start: number; root: number; minor: boolean }[];
  /** Durée de la boucle du morceau, s'il en répète une. */
  loopTicks: number | null;
  beats: number[];
  notes: Note[];
  notices: Text[];
}

export interface RhythmOptions {
  tempo: number | null;
  meter: number | null;
  downbeatShift: number;
  compound: boolean | null;
}

type Chords = 'none' | 'instrument' | 'concert';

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
  role: Text;
  url: string;
  licence: Text;
  size: number;
  file: string;
}

export interface Bootstrap {
  /** Langue choisie, sinon celle du système. */
  lang: Lang;
  version: string;
  instruments: Instrument[];
  missing: ModelInfo[];
  /** Fichier donné au lancement. */
  picked: Picked | null;
  /** Modèle facultatif des paroles. */
  lyrics: ModelInfo;
  hasLyrics: boolean;
  /** Ce qui manque au moteur de lecture des partitions. */
  engine: ModelInfo[];
  /** Ce moteur existe pour cet ordinateur. */
  readsScores: boolean;
  /** L'interface vient d'être rechargée : un traitement ou un morceau l'attend. */
  pending: boolean;
  /** Titre d'un travail interrompu par l'arrêt de l'application. */
  interrupted: string | null;
  /** Chercher une mise à jour à chaque lancement. */
  updates: boolean;
  player: Player | null;
}

/** Musicien qui se sert de l'application : ses parties passent devant. */
export interface Player {
  instrument: string;
  /** Pupitre : 2 pour une deuxième clarinette. */
  desk: number | null;
}

/** Partie en bref. */
export interface Voice {
  label: string;
  instrument: string | null;
  desk: number | null;
  percussion: boolean;
}

/** Morceau de la bibliothèque. */
export interface Piece {
  /** Nom du fichier, dans le dossier de la bibliothèque. */
  file: string;
  title: string;
  composer: string;
  arranger: string;
  parts: Voice[];
}

/** Ce que contient la bibliothèque. */
export interface Shelf {
  folder: string;
  pieces: Piece[];
}

/** Version plus récente de l'application. */
export interface Release {
  version: string;
  /** L'application sait l'installer elle-même. */
  automatic: boolean;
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
  kind: 'audio' | 'project' | 'pages' | 'musicXml' | 'unsupported';
  /** Noms des fichiers : un seul, ou les pages d'une partition. */
  names: string[];
}

/** Ce que l'on cherche à ouvrir. */
export type Wanted = 'song' | 'score' | 'project';

/** Ce qui vient de s'ouvrir. */
export type Opened = { kind: 'song'; view: Session } | { kind: 'score'; view: Sheet };

/** Remarque sur une partie lue. */
export interface Issue {
  /** Numéro de la mesure ; absent si la remarque porte sur toute la partie. */
  measure: number | null;
  text: Text;
  /** Déjà réparée à la lecture. */
  fixed: boolean;
}

/** Place d'une mesure sur une page de l'original, en fractions de la page. */
export interface Frame {
  measure: number;
  page: number;
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Partie d'une partition importée. */
export interface Part {
  title: string;
  composer: string;
  arranger: string;
  label: string;
  /** Instrument pour lequel elle est écrite, s'il est connu. */
  instrument: string | null;
  desk: number | null;
  percussion: boolean;
  xml: string;
  issues: Issue[];
  /** Pages de l'original, par leur rang. */
  pages: number[];
  frames: Frame[];
}

/** Partition importée, telle que le moteur la donne. */
export interface Sheet {
  parts: Part[];
  /** Nombre de pages de l'original. */
  pages: number;
  notices: Text[];
  saved: boolean;
  dirty: boolean;
  settings: unknown;
  performRate: number;
}

/** Version voulue d'une partie, pour un autre instrument ou un autre niveau. */
export interface Wish {
  instrument: string;
  /** Aucun : toutes les notes. */
  level: Level | null;
  octave: number;
  keepKey: boolean;
}

/** Façon de jouer une partie importée. */
export interface Playing {
  xml: string;
  instrument: string | null;
  tempo: number | null;
  speed: number;
}

/** Instants d'une partie jouée, reprises déroulées, en secondes. */
export interface Performance {
  notes: { id: string; from: number; to: number }[];
  bars: { measure: number; from: number }[];
  duration: number;
  tempo: number;
}

export type ScoreFormat = 'pdf' | 'musicXml' | 'midi' | 'wav';

/** Prise au micro en cours. */
export interface MicLevel {
  seconds: number;
  peak: number;
}

export type Stage =
  | 'download'
  | 'decode'
  | 'separate'
  | 'transcribe'
  | 'instruments'
  | 'rhythm'
  | 'lyrics'
  | 'clean'
  | 'read'
  | 'reread'
  | 'check'
  | 'install';

export interface Progress {
  stage: Stage;
  ratio: number;
}

export type ExportFormat = 'pdfA4' | 'pdfLetter' | 'pdfA5' | 'pdfLyre' | 'musicXml' | 'midi' | 'wav';
export type Paper = 'A4' | 'Letter' | 'A5' | 'Lyre';
export type Track = 'mix' | 'voice' | 'backing';

/** Durée d'un temps : une noire, ou une noire pointée. */
export const beatTicks = (score: Pick<Score, 'compound'>): number => (score.compound ? (BEAT * 3) / 2 : BEAT);
export const barTicks = (score: Pick<Score, 'compound' | 'meter'>): number => score.meter * beatTicks(score);
