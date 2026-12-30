import { Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';

const fixture = JSON.parse(readFileSync(join(import.meta.dirname, 'fixture.json'), 'utf8'));

export interface Call {
  command: string;
  args: Record<string, unknown>;
}

declare global {
  interface Window {
    calls: Call[];
    fire: (event: string, payload: unknown) => void;
  }
}

/** Remplace le moteur Rust par des réponses enregistrées. */
export async function fakeEngine(
  page: Page,
  options: { missing?: boolean; hold?: boolean; rap?: boolean } = {},
) {
  await page.addInitScript(
    ({ data, missing, hold, rap }) => {
      const handlers = new Map<number, (event: unknown) => void>();
      const listeners = new Map<string, number[]>();
      const models = [
        {
          name: 'Modèle A',
          role: 'Isole la voix',
          url: 'https://example.org/a',
          licence: 'MIT',
          size: 6e7,
          file: 'a',
        },
      ];
      let cancelled: ((reason: string) => void) | undefined;
      window.calls = [];
      window.fire = (event, payload) =>
        listeners.get(event)?.forEach((id) => handlers.get(id)?.({ event, id, payload }));

      const answers: Record<
        string,
        (args: { options: Record<string, unknown>; event: string; handler: number }) => unknown
      > = {
        bootstrap: () => ({
          version: '0.0.0',
          instruments: data.instruments,
          missing: missing ? models : [],
          picked: null,
        }),
        install_models: () => [],
        pick_file: () => ({ name: 'clair.mp3', kind: 'audio' }),
        open_picked: () =>
          hold
            ? new Promise((_, reject) => (cancelled = reject))
            : {
                title: data.score.title,
                artist: data.score.artist,
                duration: 16,
                hasAudio: true,
                spoken: rap ? 0.6 : 0,
                hasVoice: true,
                hasLead: true,
                saved: false,
                scores: {},
                settings: null,
                listenRate: 32000,
              },
        cancel: () => cancelled?.('Opération annulée.'),
        arrange: ({ options: o }) => ({ ...data.score, instrument: o['instrument'], level: o['level'] }),
        engrave: () => data.xml,
        audio: () => new ArrayBuffer(64000),
        save_project: () => true,
        export_score: () => 'Au clair de la lune.pdf',
        'plugin:event|listen': ({ event, handler }) => {
          listeners.set(event, [...(listeners.get(event) ?? []), handler]);
          return handler;
        },
      };
      let next = 1;
      Object.assign(window, {
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => undefined },
        __TAURI_INTERNALS__: {
          metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
          transformCallback: (callback: (event: unknown) => void) => {
            handlers.set(next, callback);
            return next++;
          },
          invoke: async (command: string, args: Record<string, unknown> = {}) => {
            window.calls.push({ command, args: JSON.parse(JSON.stringify(args)) });
            return answers[command]?.(args);
          },
        },
      });
    },
    {
      data: fixture,
      missing: options.missing ?? false,
      hold: options.hold ?? false,
      rap: options.rap ?? false,
    },
  );
  await page.goto('/');
}

export const calls = (page: Page, command: string): Promise<Call[]> =>
  page.evaluate((name) => window.calls.filter((c) => c.command === name), command);

/** Ouvre un morceau et attend la partition. */
export async function openSong(page: Page, options: { rap?: boolean } = {}) {
  await fakeEngine(page, options);
  await page.getByRole('button', { name: 'Choisir un fichier' }).click();
  await page.getByRole('button', { name: /morceau complet/ }).click();
  await page.locator('g.note').first().waitFor();
}
