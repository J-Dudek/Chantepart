import { Page } from '@playwright/test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import type {
  Engraving,
  Failure,
  Instrument,
  Lang,
  ModelInfo,
  Note,
  Part,
  Piece,
  Player,
  Release,
  Score,
  Shelf,
} from '../src/app/core/model';
import { PAGE, SHEET } from './score';

const fixture = JSON.parse(readFileSync(join(import.meta.dirname, 'fixture.json'), 'utf8')) as {
  score: Score;
  instruments: Instrument[];
  engraving: Engraving;
};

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
  options: {
    missing?: boolean;
    hold?: boolean;
    rap?: boolean;
    loop?: boolean;
    pending?: boolean;
    interrupted?: string;
    /** Fichiers choisis. */
    files?: { kind: string; names: string[] };
    /** Ces fichiers sont donnés au lancement. */
    atStart?: boolean;
    /** Le moteur de lecture n'est pas encore installé. */
    noEngine?: boolean;
    /** Version plus récente à annoncer ; « panne » si la recherche échoue. */
    release?: Release | 'panne';
    /** L'utilisateur ne veut pas de recherche au lancement. */
    noUpdates?: boolean;
    /** Morceaux de la bibliothèque. */
    library?: Piece[];
    player?: Player;
  } = {},
) {
  await page.addInitScript(
    ({
      data,
      sheet,
      scan,
      files,
      atStart,
      noEngine,
      missing,
      hold,
      rap,
      loop,
      pending,
      interrupted,
      release,
      noUpdates,
      library,
      player,
    }) => {
      const handlers = new Map<number, (event: unknown) => void>();
      const listeners = new Map<string, number[]>();
      const both = (fr: string, en: string) => ({ fr, en });
      const models: ModelInfo[] = [
        {
          name: 'Modèle A',
          role: both('Isole la voix', 'Separates the voice'),
          url: 'https://example.org/a',
          licence: both('MIT', 'MIT'),
          size: 6e7,
          file: 'a',
        },
      ];
      let cancelled: ((reason: Failure) => void) | undefined;
      const score = { ...data.score, loopTicks: loop ? 192 : null };
      // Une fausse correction retient simplement toutes les notes.
      const arrange = (o: Record<string, unknown>, patches: { notes: Note[] }[]) => ({
        ...score,
        instrument: o['instrument'],
        level: o['level'],
        notes: patches.at(-1)?.notes ?? score.notes,
      });
      const session = {
        title: data.score.title,
        artist: data.score.artist,
        duration: 16,
        hasAudio: true,
        spoken: rap ? 0.6 : 0,
        hasVoice: true,
        hasLead: true,
        saved: false,
        dirty: true,
        words: 0,
        patches: [],
        settings: null,
        listenRate: 32000,
        performRate: 44100,
      };
      window.calls = [];
      window.fire = (event, payload) =>
        listeners.get(event)?.forEach((id) => handlers.get(id)?.({ event, id, payload }));

      const shelf: Shelf = { folder: '/documents/Chantepart', pieces: library };
      const keep = (into: string | null, piece: Omit<Piece, 'file'>) => {
        const known = shelf.pieces.find((p) => p.file === into);
        if (known) {
          known.parts.push(...piece.parts);
        } else {
          shelf.pieces.push({ ...piece, file: `${piece.title}.chantepart` });
        }
        return shelf;
      };

      interface Args {
        options: Record<string, unknown>;
        patches: { notes: Note[] }[];
        notes: Note[];
        keep: boolean;
        part: Record<string, unknown>;
        wish: { instrument: string; level: string | null };
        playing: { xml: string };
        xml: string;
        outputs: unknown[];
        event: string;
        handler: number;
        locale: string;
        lang: Lang;
        parts: Part[];
        into: string | null;
        file: string;
        score: Score;
      }
      const answers: Record<string, (args: Args) => unknown> = {
        // La langue choisie survit au rechargement, comme dans le dossier du vrai moteur.
        bootstrap: ({ locale }) => ({
          lang: sessionStorage.getItem('langue') ?? (locale.startsWith('fr') ? 'fr' : 'en'),
          version: '0.0.0',
          instruments: data.instruments,
          missing: missing ? models : [],
          picked: atStart ? files : null,
          engine: noEngine
            ? [
                {
                  ...models[0]!,
                  name: 'Audiveris',
                  role: both('Lit la musique imprimée', 'Reads printed music'),
                },
              ]
            : [],
          readsScores: true,
          lyrics: { ...models[0]!, name: 'Modèle P', size: 4.9e8 },
          hasLyrics: false,
          pending,
          interrupted,
          updates: !noUpdates,
          player,
        }),
        open_library: () => shelf,
        choose_library: () => ({ ...shelf, folder: '/reseau/Fanfare' }),
        open_piece: () => ({ kind: 'score', view: { ...sheet, saved: true, dirty: false } }),
        piece_parts: ({ file }) => ({
          parts: shelf.pieces
            .find((p) => p.file === file)!
            .parts.map((voice) => ({ ...sheet.parts[0]!, ...voice })),
          settings: null,
        }),
        shelve_parts: ({ parts, into }) => keep(into, { ...parts[0]!, parts }),
        shelve_song: ({ score: { title, artist }, into }) =>
          keep(into, { title, composer: artist, arranger: '', parts: [] }),
        remove_piece: ({ file }) => {
          shelf.pieces = shelf.pieces.filter((p) => p.file !== file);
          return shelf;
        },
        replace_part: ({ part }) => ({ ...part, xml: sheet.parts[1]!.xml, issues: [] }),
        find_update: () =>
          release === 'panne'
            ? Promise.reject(
                Object.assign(new Error(), {
                  ...both('GitHub ne répond pas.', 'GitHub is not responding.'),
                  cancelled: false,
                }),
              )
            : release,
        install_update: () => new Promise((_, reject) => (cancelled = reject)),
        set_language: ({ lang }) => sessionStorage.setItem('langue', lang),
        install_models: () => [],
        install_engine: () => [],
        pick_file: () => files,
        open_picked: () =>
          hold
            ? new Promise((_, reject) => (cancelled = reject))
            : files.kind === 'audio'
              ? { kind: 'song', view: session }
              : { kind: 'score', view: sheet },
        original_page: () => Uint8Array.from(atob(scan), (c) => c.charCodeAt(0)).buffer,
        inspect: ({ xml }) =>
          xml.includes('<duration>1</duration>') ? sheet.parts[0]!.issues.filter((i) => !i.fixed) : [],
        version: ({ part, wish }) => ({
          ...part,
          instrument: wish.instrument,
          label: wish.level ? `${wish.instrument}, ${wish.level}` : wish.instrument,
        }),
        follow_part: ({ playing }) => {
          const ids = [...playing.xml.matchAll(/id="(note-\d+)"/g)].map((m) => m[1]);
          return {
            notes: ids.map((id, i) => ({ id, from: i, to: i + 1 })),
            bars: [{ measure: 1, from: 0 }],
            duration: ids.length,
            tempo: 60,
          };
        },
        perform_part: () => new ArrayBuffer(44100 * 4 * 12),
        export_scores: ({ outputs }) => (outputs.length > 1 ? 'Fanfare' : 'Marche des étoiles.pdf'),
        save_parts: () => true,
        resume: () =>
          new Promise((resolve) =>
            setTimeout(() => resolve({ kind: 'song', view: { ...session, title: 'Repris' } }), 300),
          ),
        recover: () => ({ kind: 'song', view: { ...session, settings: { instrument: 'flute' } } }),
        cancel: () => cancelled?.({ ...both('Opération annulée.', 'Operation cancelled.'), cancelled: true }),
        arrange: ({ options: o, patches }) => arrange(o, patches),
        amend: ({ options: o, patches, notes }) => {
          const next = [...patches, { notes }];
          return { patches: next, score: arrange(o, next) };
        },
        engrave: () => data.engraving,
        common_shift: () => 2,
        export_parts: () => 'Fanfare',
        find_lyrics: () => 12,
        record_start: () => undefined,
        record_stop: ({ keep }) => (keep ? { names: ['Enregistrement 1.wav'], kind: 'audio' } : null),
        audio: () => new ArrayBuffer(64000),
        perform: () => new ArrayBuffer(44100 * 4 * 20),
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
          // Comme le vrai, il rend toujours une promesse, même pour une erreur.
          invoke: (command: string, args = {} as Args) => {
            window.calls.push({ command, args: JSON.parse(JSON.stringify(args)) as Call['args'] });
            return new Promise((resolve) => resolve(answers[command]?.(args)));
          },
        },
      });
    },
    {
      data: fixture,
      sheet: SHEET,
      scan: PAGE,
      files: options.files ?? { kind: 'audio', names: ['clair.mp3'] },
      atStart: options.atStart ?? false,
      noEngine: options.noEngine ?? false,
      missing: options.missing ?? false,
      hold: options.hold ?? false,
      rap: options.rap ?? false,
      loop: options.loop ?? false,
      pending: options.pending ?? false,
      interrupted: options.interrupted ?? null,
      release: options.release ?? null,
      noUpdates: options.noUpdates ?? false,
      library: options.library ?? [],
      player: options.player ?? null,
    },
  );
  await page.goto('/');
}

export const calls = (page: Page, command: string): Promise<Call[]> =>
  page.evaluate((name) => window.calls.filter((c) => c.command === name), command);

/** Ouvre un morceau et attend la partition. */
export async function openSong(page: Page, options: { rap?: boolean; loop?: boolean } = {}) {
  await fakeEngine(page, options);
  await page.getByRole('button', { name: /Choisir un morceau|Choose a song/ }).click();
  await page.getByRole('button', { name: /morceau complet|full song/ }).click();
  await page.locator('g.note').first().waitFor();
}

/** Lit une partition et attend sa gravure ; `before` agit d'abord sur l'accueil. */
export async function openScore(page: Page, before?: () => Promise<void>) {
  await fakeEngine(page, { files: { kind: 'pages', names: ['marche.pdf'] } });
  await before?.();
  await page.getByRole('button', { name: /Choisir une partition|Choose a score/ }).click();
  await page.getByRole('button', { name: /Lire la partition|Read the score/ }).click();
  await page.locator('g.note').first().waitFor();
}
