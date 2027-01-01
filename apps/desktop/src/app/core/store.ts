import { Injectable, computed, effect, inject, signal } from '@angular/core';
import { Backend } from './backend';
import {
  Engraving,
  ExportFormat,
  Instrument,
  Lang,
  MicLevel,
  ModelInfo,
  Note,
  Opened,
  Paper,
  Patch,
  Picked,
  Progress,
  Score,
  Session,
  Settings,
  View,
  Wanted,
} from './model';
import { between, twins } from './edit';
import { Engraver } from './engraver';
import { I18n } from './i18n/i18n';
import { Library } from './library';
import { Messages } from './messages';
import { Player } from './player';
import { Desk } from './sheet/desk';
import { Updates } from './updates';

export type Phase = 'loading' | 'setup' | 'home' | 'library' | 'working' | 'editor' | 'sheet';

const DEFAULTS: Settings = {
  instrument: 'clarinette-sib',
  level: 'beginner',
  keepKey: false,
  octave: 0,
  spoken: 'melody',
  follow: 'voice',
  rhythm: { tempo: null, meter: null, downbeatShift: 0, compound: null },
  view: { chords: 'none', repeats: false, lyrics: true },
};

const HISTORY = 200;
/** Délai avant la copie de secours d'un changement, en millisecondes. */
const REMEMBER = 400;

/** État de l'application et enchaînement des écrans. */
@Injectable({ providedIn: 'root' })
export class Store {
  private readonly backend = inject(Backend);
  private readonly engraver = inject(Engraver);
  private readonly player = inject(Player);
  private readonly messages = inject(Messages);
  private readonly i18n = inject(I18n);
  private readonly desk = inject(Desk);
  private readonly updates = inject(Updates);
  private readonly library = inject(Library);

  readonly phase = signal<Phase>('loading');
  readonly version = signal('');
  readonly instruments = signal<Instrument[]>([]);
  /** Modèles d'analyse des morceaux et moteur de lecture des partitions encore à installer. */
  readonly missing = signal<ModelInfo[]>([]);
  readonly engine = signal<ModelInfo[]>([]);
  readonly readsScores = signal(true);
  /** Ce que l'on s'apprête à installer. */
  readonly need = signal<'song' | 'score'>('song');
  readonly picked = signal<Picked | null>(null);
  /** Pages gardées, dans l'ordre voulu, par leur rang parmi les fichiers choisis. */
  readonly order = signal<readonly number[]>([]);
  readonly dragging = signal(false);
  readonly progress = signal<Progress | null>(null);
  readonly error = this.messages.error;
  readonly info = this.messages.info;
  readonly question = this.messages.question;
  /** Titre d'un travail interrompu par l'arrêt de l'application. */
  readonly interrupted = signal<string | null>(null);

  readonly session = signal<Session | null>(null);
  readonly settings = signal<Settings>(DEFAULTS);
  readonly score = signal<Score | null>(null);
  readonly engraving = signal<Engraving>({ xml: '', passes: {} });
  /** Notes choisies ; la dernière touchée est `cursor`. */
  readonly selection = signal<readonly number[]>([]);
  readonly cursor = signal<number | null>(null);
  private anchor: number | null = null;
  /** Corriger d'un coup toutes les boucles du morceau. */
  readonly everyLoop = signal(false);
  readonly dirty = signal(false);
  readonly busy = this.messages.busy;

  /** Corrections, dans l'ordre. Elles survivent aux changements d'instrument ou de rythme. */
  readonly patches = signal<readonly Patch[]>([]);
  private readonly past = signal<(readonly Patch[])[]>([]);
  private readonly future = signal<(readonly Patch[])[]>([]);
  readonly canUndo = computed(() => this.past().length > 0);
  readonly canRedo = computed(() => this.future().length > 0);

  /** Instruments rangés par famille, dans la langue du moment. */
  readonly families = computed(() => {
    const groups = new Map<string, { id: string; name: string }[]>();
    for (const { id, name, family } of this.instruments()) {
      const group = this.i18n.say(family);
      groups.set(group, [...(groups.get(group) ?? []), { id, name: this.i18n.say(name) }]);
    }
    return [...groups].map(([name, instruments]) => ({ name, instruments }));
  });
  readonly instrument = computed(() => this.instruments().find((i) => i.id === this.settings().instrument));
  readonly selectedNotes = computed(() => {
    const ids = new Set(this.selection());
    return this.score()?.notes.filter((n) => ids.has(n.id)) ?? [];
  });
  /** Notes que touchera une correction : la sélection et ses copies. */
  readonly targets = computed<readonly number[]>(() => {
    const [score, ids, { passes }] = [this.score(), this.selection(), this.engraving()];
    if (!score || !ids.length) {
      return [];
    }
    const written = (id: number) => passes[id] ?? id;
    const chosen = new Set(ids.map(written));
    const all = score.notes.map((n) => n.id).filter((id) => chosen.has(written(id)));
    return this.everyLoop() && score.loopTicks ? twins(score.notes, all, score.loopTicks) : all;
  });

  /** Modèle des paroles, à télécharger à la première demande. */
  private lyrics: { model: ModelInfo; ready: boolean } | null = null;
  /** Prise au micro en cours. */
  readonly recording = signal<MicLevel | null>(null);
  readonly choosingParts = signal(false);
  /** Écran où l'on revient en quittant une partition. */
  readonly origin = signal<'home' | 'library'>('home');
  /** La partition ouverte est à ranger dans la bibliothèque. */
  readonly shelving = signal(false);

  /** Les corrections se suivent : chacune part du résultat de la précédente. */
  private queue: Promise<unknown> = Promise.resolve();
  /** Réglages de la partition affichée. */
  private shown: Settings = DEFAULTS;
  private turn = 0;
  private engravings = 0;

  constructor() {
    // Chaque changement est copié : rien ne se perd si l'application s'arrête.
    effect((onCleanup) => {
      const session = this.session();
      const [patches, settings] = [this.patches(), this.settings()];
      if (!session || !this.dirty()) {
        return;
      }
      const { title, artist } = session;
      const timer = setTimeout(
        () => void this.backend.remember({ title, artist, patches, settings }).catch(() => undefined),
        REMEMBER,
      );
      onCleanup(() => clearTimeout(timer));
    });
  }

  async start(): Promise<void> {
    try {
      const boot = await this.backend.bootstrap();
      this.i18n.lang.set(boot.lang);
      this.version.set(boot.version);
      this.instruments.set(boot.instruments);
      this.missing.set(boot.missing);
      this.engine.set(boot.engine);
      this.readsScores.set(boot.readsScores);
      this.lyrics = { model: boot.lyrics, ready: boot.hasLyrics };
      this.library.instruments.set(boot.instruments);
      this.library.player.set(boot.player);
      if (boot.player) {
        this.settings.update((s) => ({ ...s, instrument: boot.player!.instrument }));
      }
      await Promise.all([
        this.backend.onProgress((p) => this.progress.set(p)),
        this.backend.onDrag((over) => this.dragging.set(over && this.phase() !== 'working')),
        this.backend.onLevel((level) => this.recording.update((r) => r && level)),
        this.backend.onDropped((p) => void this.choose(p)),
        this.backend.onClose(() => this.mayClose()),
      ]);
      this.phase.set('home');
      this.interrupted.set(boot.interrupted);
      void this.updates.start(boot.updates);
      if (boot.pending) {
        await this.work('home', async () => {
          const opened = await this.backend.resume();
          if (opened) {
            await this.enter(opened);
          }
        });
        return;
      }
      if (boot.picked) {
        await this.choose(boot.picked);
        // « Ouvrir avec Chantepart » : une partition est lue sans autre question.
        if (this.picked()?.kind === 'pages') {
          await this.open(false);
        }
      }
    } catch (error) {
      this.messages.fail(error);
    }
  }

  /** Change de langue, pour cette fois et les suivantes. */
  async speak(lang: Lang): Promise<void> {
    this.i18n.lang.set(lang);
    try {
      await this.backend.setLanguage(lang);
      // L'en-tête de la partition nomme l'instrument et le niveau.
      await this.draw();
    } catch (error) {
      this.messages.fail(error);
    }
  }

  /** Installe la nouvelle version. L'application se ferme, puis se rouvre. */
  async update(): Promise<void> {
    await this.work('home', async () => {
      await this.backend.installUpdate();
      this.updates.later();
    });
  }

  // --- Modèles -------------------------------------------------------------

  async install(): Promise<void> {
    await this.work('setup', async () => {
      if (this.need() === 'song') {
        this.missing.set(await this.backend.installModels());
      } else {
        this.engine.set(await this.backend.installEngine());
      }
    });
    await this.installed();
  }

  async importModel(): Promise<void> {
    await this.work('setup', async () => {
      const missing = await this.backend.importModel();
      if (missing) {
        this.missing.set(missing.models);
        this.engine.set(missing.engine);
      }
    });
    await this.installed();
  }

  /** Reprend là où l'installation a interrompu l'utilisateur. */
  private async installed(): Promise<void> {
    if (this.error() || this.lacks(this.need())) {
      return;
    }
    this.phase.set('home');
    if (this.need() === 'score' && this.picked()) {
      await this.open(false);
    }
  }

  private lacks(need: 'song' | 'score'): boolean {
    return (need === 'song' ? this.missing() : this.engine()).length > 0;
  }

  /** Vrai si l'installation doit passer d'abord ; l'écran s'affiche alors. */
  private mustInstall(need: 'song' | 'score'): boolean {
    if (!this.lacks(need)) {
      return false;
    }
    this.need.set(need);
    this.phase.set('setup');
    return true;
  }

  // --- Ouverture -----------------------------------------------------------

  async browse(wanted: Wanted): Promise<void> {
    try {
      const picked = await this.backend.pickFile(wanted);
      if (picked) {
        await this.choose(picked);
      }
    } catch (error) {
      this.messages.fail(error);
    }
  }

  /**
   * Un projet ou un MusicXML s'ouvre aussitôt ; un morceau attend le choix du type d'analyse,
   * et des pages attendent les suivantes.
   */
  async choose(picked: Picked): Promise<void> {
    if (this.phase() === 'working' || this.phase() === 'loading' || this.recording()) {
      return;
    }
    if (picked.kind === 'unsupported') {
      const name = picked.names[0];
      this.messages.complain(({ messages }) => messages.unsupported(name ?? messages.thisFile));
      return;
    }
    if (!(await this.leaveSession())) {
      return;
    }
    this.messages.calm();
    const known = this.picked()?.kind === 'pages' ? this.picked()!.names.length : 0;
    const all = picked.names.map((_, i) => i);
    const kept = this.order().filter((i) => i < known);
    const fresh = all.slice(known);
    this.order.set([...kept, ...(fresh.length ? fresh : all.filter((i) => !kept.includes(i)))]);
    this.picked.set(picked);
    this.phase.set('home');
    if (picked.kind === 'project' || picked.kind === 'musicXml') {
      await this.open(false);
    } else if (picked.kind === 'audio') {
      this.mustInstall('song');
    }
  }

  /** Renonce aux fichiers choisis. */
  async unpick(): Promise<void> {
    this.picked.set(null);
    this.order.set([]);
    this.phase.set('home');
    await this.backend.unpick();
  }

  removePage(rank: number): void {
    this.order.update((order) => order.filter((_, i) => i !== rank));
    if (!this.order().length) {
      void this.unpick();
    }
  }

  /** Avance une page d'un rang. */
  raisePage(rank: number): void {
    this.order.update((order) =>
      order.map((page, i) => (i === rank - 1 ? order[rank]! : i === rank ? order[rank - 1]! : page)),
    );
  }

  // --- Micro ---------------------------------------------------------------

  async record(): Promise<void> {
    if (!(await this.leaveSession()) || this.mustInstall('song')) {
      return;
    }
    this.messages.calm();
    this.recording.set({ seconds: 0, peak: 0 });
    try {
      await this.backend.startRecording();
    } catch (error) {
      this.recording.set(null);
      this.messages.fail(error);
    }
  }

  async stopRecording(keep: boolean): Promise<void> {
    this.recording.set(null);
    try {
      const picked = await this.backend.stopRecording(keep);
      if (picked) {
        this.picked.set(picked);
        this.order.set([0]);
        await this.open(true);
      }
    } catch (error) {
      this.messages.fail(error);
    }
  }

  async open(solo: boolean): Promise<void> {
    if (this.picked()?.kind === 'pages' && this.mustInstall('score')) {
      return;
    }
    await this.work('home', async () => {
      await this.enter(await this.backend.openPicked(solo, this.order()));
    });
    // Un projet illisible ne reste pas proposé.
    if (this.phase() === 'home' && this.picked()?.kind !== 'audio' && this.picked()?.kind !== 'pages') {
      await this.unpick();
    }
  }

  /** Rouvre le travail interrompu par l'arrêt de l'application. */
  async recover(): Promise<void> {
    await this.work('home', async () => this.enter(await this.backend.recover()));
  }

  /** Renonce au travail interrompu. */
  async discard(): Promise<void> {
    this.interrupted.set(null);
    await this.backend.leave();
  }

  /** Affiche ce qui vient d'être analysé, lu ou rouvert. */
  private async enter(opened: Opened, origin: 'home' | 'library' = 'home'): Promise<void> {
    this.player.reset();
    this.origin.set(origin);
    this.interrupted.set(null);
    this.picked.set(null);
    this.order.set([]);
    if (opened.kind === 'score') {
      this.desk.open(opened.view);
      this.desk.shelved.set(origin === 'library');
      this.phase.set('sheet');
    } else {
      await this.enterSong(opened.view);
    }
  }

  private async enterSong(session: Session): Promise<void> {
    this.dirty.set(false);
    this.session.set(session);
    this.patches.set(session.patches);
    this.past.set([]);
    this.future.set([]);
    this.everyLoop.set(false);
    const saved = session.settings ?? {};
    this.settings.set({
      ...DEFAULTS,
      instrument: this.settings().instrument,
      level: this.settings().level,
      // Morceau instrumental : il n'y a que les instruments à suivre.
      follow: session.hasVoice ? 'voice' : 'instruments',
      ...saved,
      rhythm: { ...DEFAULTS.rhythm, ...saved.rhythm },
      view: { ...DEFAULTS.view, ...saved.view },
    });
    this.score.set(null);
    this.engraving.set({ xml: '', passes: {} });
    this.select(null);
    await this.load();
    this.dirty.set(session.dirty);
    this.phase.set('editor');
  }

  cancel(): void {
    void this.backend.cancel();
  }

  /** Quitte la partition ouverte, pour l'accueil ou la bibliothèque d'où elle vient. */
  async home(): Promise<void> {
    if (await this.leaveSession()) {
      if (this.origin() === 'library') {
        await this.openLibrary();
      } else {
        this.phase.set('home');
      }
    }
  }

  // --- Bibliothèque ----------------------------------------------------------

  async openLibrary(): Promise<void> {
    await this.messages.quietly(async () => {
      await this.library.load();
      this.phase.set('library');
    });
  }

  closeLibrary(): void {
    this.phase.set('home');
  }

  async openPiece(file: string): Promise<void> {
    await this.work('library', async () => this.enter(await this.backend.openPiece(file), 'library'));
  }

  /** Titre de la partition ouverte. */
  readonly shownTitle = computed(() => this.session()?.title ?? this.desk.part()?.title ?? '');

  /** Range la partition ouverte, dans un nouveau morceau ou avec les parties de `into`. */
  async shelve(into: string | null): Promise<void> {
    const score = this.score();
    const song = this.session() && score;
    const keep = song
      ? () => this.backend.shelveSong(song, this.settings().view, into)
      : () => this.backend.shelveParts(this.desk.parts(), this.desk.layout(), into);
    if (await this.library.shelve(this.shownTitle(), keep)) {
      this.shelving.set(false);
      if (!song) {
        this.desk.dirty.set(false);
        this.desk.shelved.set(true);
      }
    }
  }

  /** Du travail serait perdu en quittant. */
  private get unsaved(): boolean {
    return this.session() ? this.dirty() : this.desk.dirty();
  }

  private async leaveSession(): Promise<boolean> {
    const { messages, untitled } = this.i18n.t();
    if (this.unsaved) {
      const song = !!this.session();
      const leave = await this.ask({
        title: song ? messages.leaveSong : messages.leaveScore,
        text: song ? messages.leaveSongText : messages.leaveScoreText,
        accept: messages.leaveYes,
      });
      if (!leave) {
        return false;
      }
    }
    const interrupted = this.interrupted();
    if (interrupted !== null) {
      const drop = await this.ask({
        title: messages.discard(interrupted || untitled),
        text: messages.discardText,
        accept: messages.discardYes,
      });
      if (!drop) {
        return false;
      }
      await this.discard();
    }
    if (this.session() || this.desk.sheet()) {
      await this.backend.leave();
    }
    this.player.reset();
    this.session.set(null);
    this.score.set(null);
    this.desk.close();
    this.dirty.set(false);
    return true;
  }

  // --- Partition -----------------------------------------------------------

  /** Change un réglage. Les corrections sont reportées sur la nouvelle partition. */
  async change(patch: Partial<Settings>): Promise<void> {
    if (await this.apply({ ...this.settings(), ...patch })) {
      this.dirty.set(true);
    }
  }

  /** Change l'affichage, sans toucher aux notes. */
  async view(patch: Partial<View>): Promise<void> {
    const settings = this.settings();
    this.settings.set({ ...settings, view: { ...settings.view, ...patch } });
    this.dirty.set(true);
    await this.draw();
  }

  private async apply(settings: Settings): Promise<boolean> {
    const before = this.settings();
    this.settings.set(settings);
    try {
      await this.load();
      return true;
    } catch (error) {
      this.settings.set(before);
      this.messages.fail(error);
      return false;
    }
  }

  private async load(): Promise<void> {
    const turn = ++this.turn;
    const settings = this.settings();
    this.player.stop();
    await this.enqueue(async () => {
      // Un autre réglage a pu suivre entre-temps.
      if (turn !== this.turn) {
        return;
      }
      const score = await this.backend.arrange(settings, this.patches());
      this.shown = settings;
      await this.present(score, this.starts(this.selection()));
    });
  }

  /** Affiche une partition venue du moteur, en gardant la sélection aux mêmes endroits. */
  private async present(score: Score, starts: readonly number[]): Promise<void> {
    const session = this.session();
    const wanted = new Set(starts);
    const kept = score.notes.filter((n) => wanted.has(n.start)).map((n) => n.id);
    this.score.set({
      ...score,
      title: session?.title ?? score.title,
      artist: session?.artist ?? score.artist,
    });
    this.selection.set(kept);
    this.cursor.set(kept.at(-1) ?? null);
    this.anchor = kept[0] ?? null;
    await this.draw();
  }

  private async draw(): Promise<void> {
    const score = this.score();
    if (!score) {
      return;
    }
    const turn = ++this.engravings;
    try {
      const engraving = await this.backend.engrave(score, this.settings().view);
      if (turn === this.engravings) {
        this.engraving.set(engraving);
      }
    } catch (error) {
      this.messages.fail(error);
    }
  }

  private starts(ids: readonly number[], notes = this.score()?.notes ?? []): number[] {
    const wanted = new Set(ids);
    return notes.filter((n) => wanted.has(n.id)).map((n) => n.start);
  }

  // --- Sélection -----------------------------------------------------------

  select(id: number | null, mode: 'one' | 'range' | 'toggle' = 'one'): void {
    const notes = this.score()?.notes ?? [];
    if (id === null) {
      this.selection.set([]);
      this.anchor = null;
    } else if (mode === 'range' && this.anchor !== null) {
      this.selection.set(between(notes, this.anchor, id));
    } else if (mode === 'toggle') {
      this.selection.update((ids) => (ids.includes(id) ? ids.filter((i) => i !== id) : [...ids, id]));
      this.anchor = id;
    } else {
      this.selection.set([id]);
      this.anchor = id;
    }
    this.cursor.set(id);
  }

  selectAll(): void {
    const ids = this.score()?.notes.map((n) => n.id) ?? [];
    this.selection.set(ids);
    this.anchor = ids[0] ?? null;
    this.cursor.set(ids[0] ?? null);
  }

  // --- Corrections ---------------------------------------------------------

  /**
   * Applique une correction aux notes visées. `change` rend les nouvelles notes et, s'il
   * le faut, celles à choisir ensuite.
   */
  edit(
    change: (notes: readonly Note[], ids: readonly number[]) => { notes: Note[]; select?: readonly number[] },
  ): Promise<void> {
    return this.correct(async () => {
      const score = this.score();
      if (!score) {
        return;
      }
      const { notes, select } = change(score.notes, this.targets());
      if (JSON.stringify(notes) === JSON.stringify(score.notes)) {
        return;
      }
      const before = this.patches();
      const { patches, score: next } = await this.backend.amend(this.shown, before, notes);
      this.past.update((p) => [...p.slice(-HISTORY), before]);
      this.future.set([]);
      this.patches.set(patches);
      this.dirty.set(true);
      await this.present(next, this.starts(select ?? this.selection(), notes));
    });
  }

  undo(): Promise<void> {
    return this.travel(this.past, this.future);
  }

  redo(): Promise<void> {
    return this.travel(this.future, this.past);
  }

  /** Revient à la partition d'origine. `undo` rétablit les corrections. */
  clearPatches(): Promise<void> {
    return this.correct(async () => {
      this.past.update((p) => [...p, this.patches()]);
      this.future.set([]);
      await this.restore([]);
    });
  }

  private travel(from: typeof this.past, to: typeof this.past): Promise<void> {
    return this.correct(async () => {
      const patches = from().at(-1);
      if (!patches) {
        return;
      }
      from.update((list) => list.slice(0, -1));
      to.update((list) => [...list, this.patches()]);
      await this.restore(patches);
    });
  }

  private async restore(patches: readonly Patch[]): Promise<void> {
    this.patches.set(patches);
    this.dirty.set(true);
    const starts = this.starts(this.selection());
    await this.present(await this.backend.arrange(this.shown, patches), starts);
  }

  private correct(task: () => Promise<void>): Promise<void> {
    return this.enqueue(task).catch((error: unknown) => this.messages.fail(error));
  }

  private enqueue(task: () => Promise<void>): Promise<void> {
    const done = this.queue.then(task);
    this.queue = done.catch(() => undefined);
    return done;
  }

  async rename(patch: { title?: string; artist?: string }): Promise<void> {
    const session = this.session();
    const score = this.score();
    if (!session || !score) {
      return;
    }
    this.session.set({ ...session, ...patch });
    this.dirty.set(true);
    this.score.set({ ...score, ...patch });
    await this.draw();
  }

  // --- Paroles -------------------------------------------------------------

  async findLyrics(): Promise<void> {
    const { lyrics } = this;
    const session = this.session();
    if (!lyrics || !session) {
      return;
    }
    if (!lyrics.ready) {
      const { messages } = this.i18n.t();
      const { name, size, licence } = lyrics.model;
      const go = await this.ask({
        title: messages.lyrics,
        text: messages.lyricsText(name, Math.round(size / 1e6), this.i18n.say(licence)),
        accept: messages.lyricsYes,
      });
      if (!go) {
        return;
      }
    }
    await this.work('editor', async () => {
      const words = await this.backend.findLyrics();
      lyrics.ready = true;
      this.session.set({ ...session, words });
      this.dirty.set(true);
      await this.load();
      if (!words) {
        this.messages.tell((t) => t.messages.noLyrics);
      }
      this.phase.set('editor');
    });
  }

  // --- Fichiers ------------------------------------------------------------

  async save(choose = false): Promise<void> {
    const session = this.session();
    if (!session) {
      return;
    }
    await this.quietly(async () => {
      const { title, artist } = session;
      await this.queue;
      const patches = this.patches();
      const settings = this.settings();
      if (await this.backend.saveProject({ title, artist, patches, settings, choose })) {
        this.dirty.set(false);
        this.messages.tell((t) => t.messages.saved);
      }
    });
  }

  async export(format: ExportFormat): Promise<void> {
    const score = this.score();
    if (!score) {
      return;
    }
    await this.quietly(async () => {
      const { view } = this.settings();
      const papers: Partial<Record<ExportFormat, Paper>> = {
        pdfA4: 'A4',
        pdfLetter: 'Letter',
        pdfA5: 'A5',
        pdfLyre: 'Lyre',
      };
      const paper = papers[format];
      const pages = paper
        ? await this.engraver.paper((await this.backend.engrave(score, view)).xml, paper)
        : [];
      const name = await this.backend.exportScore(score, view, format, pages);
      if (name) {
        this.messages.tell((t) => t.messages.ready(name));
      }
    });
  }

  /** Exporte un PDF par instrument, tous dans la même tonalité. */
  async exportParts(instruments: string[], level: Settings['level'], paper: Paper): Promise<void> {
    const session = this.session();
    if (!session || !instruments.length) {
      return;
    }
    await this.quietly(async () => {
      const settings = { ...this.settings(), ensemble: instruments };
      this.settings.set(settings);
      const wanted = instruments.map((instrument) => ({ ...settings, instrument, level }));
      const shift = settings.keepKey ? 0 : await this.backend.commonShift(wanted);
      const parts = [];
      for (const options of wanted) {
        const score = await this.backend.arrange({ ...options, shift }, this.patches());
        Object.assign(score, { title: session.title, artist: session.artist });
        const { xml } = await this.backend.engrave(score, settings.view);
        parts.push({ score, pages: await this.engraver.paper(xml, paper) });
      }
      const folder = await this.backend.exportParts(parts, paper);
      if (folder) {
        this.choosingParts.set(false);
        this.messages.tell((t) => t.messages.allReady(parts.length, folder));
      }
    });
  }

  // --- Outils --------------------------------------------------------------

  answer(value: boolean): void {
    this.messages.answer(value);
  }

  private readonly ask = this.messages.ask.bind(this.messages);

  private mayClose(): boolean {
    if (this.recording()) {
      void this.stopRecording(false);
    }
    if (!this.unsaved) {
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
    this.messages.calm();
    this.progress.set(null);
    this.phase.set('working');
    try {
      await task();
      if (this.phase() === 'working') {
        this.phase.set(fallback);
      }
    } catch (error) {
      this.messages.fail(error);
      this.phase.set(fallback);
    }
  }

  private readonly quietly = this.messages.quietly.bind(this.messages);
}
