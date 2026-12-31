import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Bootstrap,
  Engraving,
  ExportFormat,
  MicLevel,
  ModelInfo,
  Note,
  Paper,
  Patch,
  Picked,
  Progress,
  Score,
  Session,
  Settings,
  Track,
  View,
} from './model';

/** Seul point de contact avec le moteur. */
@Injectable({ providedIn: 'root' })
export class Backend {
  bootstrap(): Promise<Bootstrap> {
    return invoke('bootstrap');
  }

  installModels(): Promise<ModelInfo[]> {
    return invoke('install_models');
  }

  importModel(): Promise<ModelInfo[] | null> {
    return invoke('import_model');
  }

  pickFile(): Promise<Picked | null> {
    return invoke('pick_file');
  }

  openPicked(solo: boolean): Promise<Session> {
    return invoke('open_picked', { solo });
  }

  /** Le morceau ouvert, une fois fini le traitement en cours. */
  resume(): Promise<Session | null> {
    return invoke('resume');
  }

  /** Rouvre le travail interrompu par l'arrêt de l'application. */
  recover(): Promise<Session> {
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
