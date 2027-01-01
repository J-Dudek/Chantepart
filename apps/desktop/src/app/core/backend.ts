import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Bootstrap,
  Engraving,
  ExportFormat,
  Issue,
  Lang,
  MicLevel,
  ModelInfo,
  Note,
  Opened,
  Paper,
  Part,
  Patch,
  Performance,
  Picked,
  Player,
  Playing,
  Progress,
  Release,
  Score,
  ScoreFormat,
  Settings,
  Shelf,
  Track,
  View,
  Wanted,
  Wish,
} from './model';

/** Seul point de contact avec le moteur. */
@Injectable({ providedIn: 'root' })
export class Backend {
  bootstrap(): Promise<Bootstrap> {
    return invoke('bootstrap', { locale: navigator.language });
  }

  /** Langue des fenêtres de fichiers, des partitions et des prochains lancements. */
  setLanguage(lang: Lang): Promise<void> {
    return invoke('set_language', { lang });
  }

  /** Version plus récente, s'il y en a une. */
  findUpdate(): Promise<Release | null> {
    return invoke('find_update');
  }

  /** Installe la nouvelle version ; l'application se relance ensuite. */
  installUpdate(): Promise<void> {
    return invoke('install_update');
  }

  openDownloads(): Promise<void> {
    return invoke('open_downloads');
  }

  /** Chercher ou non une mise à jour à chaque lancement. */
  setUpdates(enabled: boolean): Promise<void> {
    return invoke('set_updates', { enabled });
  }

  installModels(): Promise<ModelInfo[]> {
    return invoke('install_models');
  }

  /** Installe le moteur de lecture des partitions. */
  installEngine(): Promise<ModelInfo[]> {
    return invoke('install_engine');
  }

  importModel(): Promise<{ models: ModelInfo[]; engine: ModelInfo[] } | null> {
    return invoke('import_model');
  }

  pickFile(wanted: Wanted): Promise<Picked | null> {
    return invoke('pick_file', { wanted });
  }

  /** Renonce aux fichiers choisis. */
  unpick(): Promise<void> {
    return invoke('unpick');
  }

  /** `order` range les pages d'une partition, par leur rang dans la liste des fichiers. */
  openPicked(solo: boolean, order: readonly number[]): Promise<Opened> {
    return invoke('open_picked', { solo, order });
  }

  /** Le travail ouvert, une fois fini le traitement en cours. */
  resume(): Promise<Opened | null> {
    return invoke('resume');
  }

  /** Rouvre le travail interrompu par l'arrêt de l'application. */
  recover(): Promise<Opened> {
    return invoke('recover');
  }

  /** Copie de secours des corrections et des réglages. */
  remember(draft: {
    title: string;
    artist: string;
    patches: readonly Patch[];
    settings: Settings;
  }): Promise<void> {
    return invoke('remember', { draft });
  }

  /** Quitte le morceau ouvert, ou renonce au travail interrompu. */
  leave(): Promise<void> {
    return invoke('leave');
  }

  cancel(): Promise<void> {
    return invoke('cancel');
  }

  arrange(options: Settings, patches: readonly Patch[]): Promise<Score> {
    return invoke('arrange', { options, patches });
  }

  /** Corrige la partition : `notes` remplace ce que donnent `options` et `patches`. */
  amend(
    options: Settings,
    patches: readonly Patch[],
    notes: readonly Note[],
  ): Promise<{ patches: Patch[]; score: Score }> {
    return invoke('amend', { options, patches, notes });
  }

  engrave(score: Score, view: View): Promise<Engraving> {
    return invoke('engrave', { score, view });
  }

  commonShift(parts: Settings[]): Promise<number> {
    return invoke('common_shift', { parts });
  }

  findLyrics(): Promise<number> {
    return invoke('find_lyrics');
  }

  startRecording(): Promise<void> {
    return invoke('record_start');
  }

  stopRecording(keep: boolean): Promise<Picked | null> {
    return invoke('record_stop', { keep });
  }

  async audio(track: Track): Promise<Int16Array> {
    return new Int16Array(await invoke<ArrayBuffer>('audio', { track }));
  }

  /** La partition jouée par l'instrument : stéréo entrelacée. */
  async perform(score: Score, speed: number): Promise<Int16Array> {
    return new Int16Array(await invoke<ArrayBuffer>('perform', { score, speed }));
  }

  saveProject(project: {
    title: string;
    artist: string;
    patches: readonly Patch[];
    settings: Settings;
    choose: boolean;
  }): Promise<boolean> {
    return invoke('save_project', project);
  }

  exportScore(score: Score, view: View, format: ExportFormat, pages: string[]): Promise<string | null> {
    return invoke('export_score', { score, view, format, pages });
  }

  /** Un PDF par pupitre, dans un dossier choisi. */
  exportParts(parts: { score: Score; pages: string[] }[], paper: Paper): Promise<string | null> {
    return invoke('export_parts', { parts, paper });
  }

  // --- Partitions importées --------------------------------------------------

  /** Page de l'original, en JPEG. */
  async originalPage(page: number): Promise<Blob> {
    return new Blob([await invoke<ArrayBuffer>('original_page', { page })], { type: 'image/jpeg' });
  }

  /** Copie de secours des parties corrigées. */
  rememberParts(parts: readonly Part[], settings: unknown): Promise<void> {
    return invoke('remember_parts', { parts, settings });
  }

  saveParts(parts: readonly Part[], settings: unknown, choose: boolean): Promise<boolean> {
    return invoke('save_parts', { parts, settings, choose });
  }

  version(part: Part, wish: Wish): Promise<Part> {
    return invoke('version', { part, wish });
  }

  inspect(xml: string): Promise<Issue[]> {
    return invoke('inspect', { xml });
  }

  followPart(playing: Playing): Promise<Performance> {
    return invoke('follow_part', { playing });
  }

  /** La partie jouée par son instrument : stéréo entrelacée. */
  async performPart(playing: Playing): Promise<Int16Array> {
    return new Int16Array(await invoke<ArrayBuffer>('perform_part', { playing }));
  }

  /** Une partie dans un fichier, ou plusieurs dans un dossier. Rend le nom choisi. */
  exportScores(
    outputs: readonly { part: Part; pages: string[] }[],
    format: ScoreFormat,
    paper: Paper,
  ): Promise<string | null> {
    return invoke('export_scores', { outputs, format, paper });
  }

  // --- Bibliothèque --------------------------------------------------------

  openLibrary(): Promise<Shelf> {
    return invoke('open_library');
  }

  /** Change le dossier de la bibliothèque. Rend `null` si l'utilisateur a renoncé. */
  chooseLibrary(): Promise<Shelf | null> {
    return invoke('choose_library');
  }

  setPlayer(player: Player | null): Promise<void> {
    return invoke('set_player', { player });
  }

  openPiece(file: string): Promise<Opened> {
    return invoke('open_piece', { file });
  }

  pieceParts(file: string): Promise<{ parts: Part[]; settings: unknown }> {
    return invoke('piece_parts', { file });
  }

  /** Range la partition ouverte, dans un nouveau morceau ou avec les parties de `into`. */
  shelveParts(parts: readonly Part[], settings: unknown, into: string | null): Promise<Shelf> {
    return invoke('shelve_parts', { parts, settings, into });
  }

  shelveSong(score: Score, view: View, into: string | null): Promise<Shelf> {
    return invoke('shelve_song', { score, view, into });
  }

  removePiece(file: string): Promise<Shelf> {
    return invoke('remove_piece', { file });
  }

  /** Remplace une partie par un MusicXML corrigé ailleurs. Rend `null` si l'utilisateur a renoncé. */
  replacePart(part: Part): Promise<Part | null> {
    return invoke('replace_part', { part });
  }

  onLevel(handler: (level: MicLevel) => void): Promise<unknown> {
    return listen<MicLevel>('level', (event) => handler(event.payload));
  }

  onProgress(handler: (progress: Progress) => void): Promise<unknown> {
    return listen<Progress>('progress', (event) => handler(event.payload));
  }

  onDrag(handler: (over: boolean) => void): Promise<unknown> {
    return listen<boolean>('drag', (event) => handler(event.payload));
  }

  onDropped(handler: (picked: Picked) => void): Promise<unknown> {
    return listen<Picked>('dropped', (event) => handler(event.payload));
  }

  /** `allow` décide si la fenêtre peut se fermer. */
  onClose(allow: () => boolean): Promise<unknown> {
    return getCurrentWindow().onCloseRequested((event) => {
      if (!allow()) {
        event.preventDefault();
      }
    });
  }

  close(): Promise<void> {
    return getCurrentWindow().destroy();
  }
}
