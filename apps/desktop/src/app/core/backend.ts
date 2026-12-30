import { Injectable } from '@angular/core';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  Bootstrap,
  ExportFormat,
  ModelInfo,
  Picked,
  Progress,
  Score,
  Session,
  Settings,
  Track,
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

  cancel(): Promise<void> {
    return invoke('cancel');
  }

  arrange(options: Settings): Promise<Score> {
    return invoke('arrange', { options });
  }

  engrave(score: Score): Promise<string> {
    return invoke('engrave', { score });
  }

  async audio(track: Track): Promise<Int16Array> {
    return new Int16Array(await invoke<ArrayBuffer>('audio', { track }));
  }

  saveProject(project: {
    title: string;
    artist: string;
    scores: Record<string, Score>;
    settings: Settings;
    choose: boolean;
  }): Promise<boolean> {
    return invoke('save_project', project);
  }

  exportScore(score: Score, format: ExportFormat, pages: string[]): Promise<string | null> {
    return invoke('export_score', { score, format, pages });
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
