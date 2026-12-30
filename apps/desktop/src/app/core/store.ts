import { Injectable, computed, inject, signal } from '@angular/core';
import { Backend } from './backend';
import {
  Bootstrap,
  ExportFormat,
  Instrument,
  ModelInfo,
  Note,
  Picked,
  Progress,
  Score,
  Session,
  Settings,
} from './model';
import { Engraver } from './engraver';
import { Player } from './player';

export type Phase = 'loading' | 'setup' | 'home' | 'working' | 'editor';

export interface Question {
  title: string;
  text: string;
  accept: string;
  resolve: (answer: boolean) => void;
}

export const DEFAULTS: Settings = {
  instrument: 'clarinette-sib',
  level: 'beginner',
  keepKey: false,
  octave: 0,
  spoken: 'rhythm',
  follow: 'voice',
  rhythm: { tempo: null, meter: null, downbeatShift: 0 },
};

const HISTORY = 200;
const CANCELLED = 'Opération annulée.';

const message = (error: unknown): string =>
  typeof error === 'string' ? error : error instanceof Error ? error.message : String(error);

/** État de l'application et enchaînement des écrans. */
@Injectable({ providedIn: 'root' })
export class Store {
  private readonly backend = inject(Backend);
  private readonly engraver = inject(Engraver);
  private readonly player = inject(Player);

  readonly phase = signal<Phase>('loading');
  readonly version = signal('');
  readonly instruments = signal<Instrument[]>([]);
  readonly missing = signal<ModelInfo[]>([]);
  readonly picked = signal<Picked | null>(null);
  readonly dragging = signal(false);
  readonly progress = signal<Progress | null>(null);
  readonly error = signal('');
  readonly info = signal('');
  readonly question = signal<Question | null>(null);

  readonly session = signal<Session | null>(null);
  readonly settings = signal<Settings>(DEFAULTS);
  readonly score = signal<Score | null>(null);
  readonly xml = signal('');
  readonly selected = signal<number | null>(null);
  readonly dirty = signal(false);
  readonly busy = signal(false);

  private readonly past = signal<Note[][]>([]);
  private readonly future = signal<Note[][]>([]);
  readonly canUndo = computed(() => this.past().length > 0);
  readonly canRedo = computed(() => this.future().length > 0);

  readonly instrument = computed(() => this.instruments().find((i) => i.id === this.settings().instrument));
  readonly selectedNote = computed(() => this.score()?.notes.find((n) => n.id === this.selected()));

  /** Partitions corrigées à la main, par « instrument/niveau ». */
  private edited: Record<string, Score> = {};
  private turn = 0;
  private engraving = 0;

  async start(): Promise<void> {
    try {
      const boot: Bootstrap = await this.backend.bootstrap();
      this.version.set(boot.version);
      this.instruments.set(boot.instruments);
      this.missing.set(boot.missing);
      await Promise.all([
        this.backend.onProgress((p) => this.progress.set(p)),
        this.backend.onDrag((over) => this.dragging.set(over && this.phase() !== 'working')),
        this.backend.onDropped((p) => void this.choose(p)),
        this.backend.onClose(() => this.mayClose()),
      ]);
      this.phase.set(boot.missing.length ? 'setup' : 'home');
      if (boot.picked) {
        await this.choose(boot.picked);
      }
    } catch (error) {
      this.error.set(message(error));
    }
  }

  // --- Modèles -------------------------------------------------------------

  async install(): Promise<void> {
    await this.work('setup', async () => this.installed(await this.backend.installModels()));
  }

  async importModel(): Promise<void> {
    await this.work('setup', async () => {
      const missing = await this.backend.importModel();
      if (missing) {
        this.installed(missing);
      }
    });
  }

  private installed(missing: ModelInfo[]): void {
    this.missing.set(missing);
    if (!missing.length) {
      this.phase.set('home');
    }
  }

  // --- Ouverture -----------------------------------------------------------

  async browse(): Promise<void> {
    try {
      const picked = await this.backend.pickFile();
      if (picked) {
        await this.choose(picked);
      }
    } catch (error) {
      this.error.set(message(error));
    }
  }

  /** Un projet s'ouvre aussitôt ; un morceau attend le choix du type d'analyse. */
  async choose(picked: Picked): Promise<void> {
    if (this.phase() === 'working' || this.phase() === 'loading') {
      return;
    }
    if (picked.kind === 'unsupported') {
      this.error.set(`« ${picked.name} » n’est ni un morceau ni un projet Chantepart.`);
      return;
    }
    if (picked.kind === 'audio' && this.missing().length) {
      this.error.set('Installez d’abord les modèles d’analyse.');
      return;
    }
    if (!(await this.leaveSession())) {
      return;
    }
    this.error.set('');
    this.picked.set(picked);
    this.phase.set('home');
    if (picked.kind === 'project') {
      await this.open(false);
    }
  }

  async open(solo: boolean): Promise<void> {
    await this.work('home', async () => {
      const session = await this.backend.openPicked(solo);
      this.player.reset();
      this.picked.set(null);
      this.session.set(session);
      this.edited = { ...session.scores };
      const saved = session.settings ?? {};
      this.settings.set({
        ...DEFAULTS,
        instrument: this.settings().instrument,
        level: this.settings().level,
        // Morceau instrumental : il n'y a que les instruments à suivre.
        follow: session.hasVoice ? 'voice' : 'instruments',
        ...saved,
        rhythm: { ...DEFAULTS.rhythm, ...saved.rhythm },
      });
      this.score.set(null);
      this.xml.set('');
      await this.load();
      this.dirty.set(!session.saved);
      this.phase.set('editor');
    });
  }

  cancel(): void {
    void this.backend.cancel();
  }

  async home(): Promise<void> {
    if (await this.leaveSession()) {
      this.phase.set('home');
    }
  }

  private async leaveSession(): Promise<boolean> {
    if (this.session() && this.dirty()) {
      const leave = await this.ask({
        title: 'Quitter ce morceau sans l’enregistrer ?',
        text: 'L’analyse et vos corrections seront perdues.',
        accept: 'Quitter sans enregistrer',
      });
      if (!leave) {
        return false;
      }
    }
    this.player.reset();
    this.session.set(null);
    this.score.set(null);
    this.picked.set(null);
    this.dirty.set(false);
    return true;
  }

  // --- Partition -----------------------------------------------------------

  /** Change d'instrument ou de niveau. Les corrections de chacun sont conservées. */
  async show(patch: Pick<Partial<Settings>, 'instrument' | 'level'>): Promise<void> {
    await this.apply({ ...this.settings(), ...patch });
  }

  /** Change un réglage qui réécrit la partition, et donc efface les corrections. */
  async rewrite(patch: Partial<Settings>): Promise<void> {
    const count = Object.keys(this.edited).length;
    if (count) {
      const go = await this.ask({
        title: 'Réécrire la partition ?',
        text:
          count > 1
            ? `Ce réglage efface vos corrections sur ${count} partitions.`
            : 'Ce réglage efface vos corrections de notes.',
        accept: 'Réécrire',
      });
      if (!go) {
        // Rétablit l'affichage des champs déjà modifiés.
        this.settings.set({ ...this.settings() });
        return;
      }
    }
    const kept = this.edited;
    this.edited = {};
    if (await this.apply({ ...this.settings(), ...patch })) {
      this.dirty.set(true);
    } else {
      this.edited = kept;
    }
  }

  private async apply(settings: Settings): Promise<boolean> {
    const before = this.settings();
    this.settings.set(settings);
    try {
      await this.load();
      return true;
    } catch (error) {
      this.settings.set(before);
      this.error.set(message(error));
      return false;
    }
  }

  private async load(): Promise<void> {
    const turn = ++this.turn;
    this.player.stop();
    const known = this.edited[this.key()];
    const score = known ?? (await this.backend.arrange(this.settings()));
    if (turn !== this.turn) {
      return;
    }
    const session = this.session();
    this.past.set([]);
    this.future.set([]);
    this.selected.set(null);
    await this.present({
      ...score,
      title: session?.title ?? score.title,
      artist: session?.artist ?? score.artist,
    });
  }

  private key(): string {
    const { instrument, level } = this.settings();
    return `${instrument}/${level}`;
  }

  private async present(score: Score): Promise<void> {
    const engraving = ++this.engraving;
    this.score.set(score);
    const xml = await this.backend.engrave(score);
    if (engraving === this.engraving) {
      this.xml.set(xml);
    }
  }

  /** Applique une correction de notes. */
  async edit(change: (notes: readonly Note[]) => Note[]): Promise<void> {
    const score = this.score();
    if (!score) {
      return;
    }
    const notes = change(score.notes);
    if (JSON.stringify(notes) === JSON.stringify(score.notes)) {
      return;
    }
    this.past.update((p) => [...p.slice(-HISTORY), score.notes]);
    this.future.set([]);
    await this.replace(notes);
  }

  async undo(): Promise<void> {
    await this.travel(this.past, this.future);
  }

  async redo(): Promise<void> {
    await this.travel(this.future, this.past);
  }

  private async travel(from: typeof this.past, to: typeof this.past): Promise<void> {
    const score = this.score();
    const notes = from().at(-1);
    if (!score || !notes) {
      return;
    }
    from.update((list) => list.slice(0, -1));
    to.update((list) => [...list, score.notes]);
    await this.replace(notes);
  }

  private async replace(notes: Note[]): Promise<void> {
    const score = { ...this.score()!, notes };
    this.edited[this.key()] = score;
    this.dirty.set(true);
    if (!notes.some((n) => n.id === this.selected())) {
      this.selected.set(null);
    }
    try {
      await this.present(score);
    } catch (error) {
      this.error.set(message(error));
    }
  }

  async rename(patch: { title?: string; artist?: string }): Promise<void> {
    const session = this.session();
    const score = this.score();
    if (!session || !score) {
      return;
    }
    this.session.set({ ...session, ...patch });
    this.dirty.set(true);
    await this.present({ ...score, ...patch });
  }

  // --- Fichiers ------------------------------------------------------------

  async save(choose = false): Promise<void> {
    const session = this.session();
    if (!session) {
      return;
    }
    await this.quietly(async () => {
      const { title, artist } = session;
      const scores = this.edited;
      const settings = this.settings();
      if (await this.backend.saveProject({ title, artist, scores, settings, choose })) {
        this.dirty.set(false);
        this.info.set('Projet enregistré.');
      }
    });
  }

  async export(format: ExportFormat): Promise<void> {
    const score = this.score();
    if (!score) {
      return;
    }
    await this.quietly(async () => {
      const paper = format === 'pdfA4' ? 'A4' : format === 'pdfA5' ? 'A5' : null;
      const pages = paper ? await this.engraver.paper(await this.backend.engrave(score), paper) : [];
      const name = await this.backend.exportScore(score, format, pages);
      if (name) {
        this.info.set(`« ${name} » est prêt.`);
      }
    });
  }

  // --- Outils --------------------------------------------------------------

  answer(value: boolean): void {
    this.question()?.resolve(value);
    this.question.set(null);
  }

  private ask(question: Omit<Question, 'resolve'>): Promise<boolean> {
    this.answer(false);
    return new Promise((resolve) => this.question.set({ ...question, resolve }));
  }

  private mayClose(): boolean {
    if (!this.dirty()) {
      return true;
    }
    void this.leaveSession().then((leave) => {
      if (leave) {
        void this.backend.close();
      }
    });
    return false;
  }

  /** Traitement long, avec écran de progression. Revient à `fallback` en cas d'échec. */
  private async work(fallback: Phase, task: () => Promise<void>): Promise<void> {
    this.error.set('');
    this.progress.set(null);
    this.phase.set('working');
    try {
      await task();
      if (this.phase() === 'working') {
        this.phase.set(fallback);
      }
    } catch (error) {
      const text = message(error);
      this.error.set(text === CANCELLED ? '' : text);
      this.phase.set(fallback);
    }
  }

  private async quietly(task: () => Promise<void>): Promise<void> {
    if (this.busy()) {
      return;
    }
    this.busy.set(true);
    this.error.set('');
    this.info.set('');
    try {
      await task();
    } catch (error) {
      this.error.set(message(error));
    } finally {
      this.busy.set(false);
    }
  }
}
