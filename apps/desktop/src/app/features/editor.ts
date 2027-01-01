import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { describe, pitchName } from '../core/describe';
import {
  DURATIONS,
  NUDGE,
  copyToLoops,
  insertAfter,
  move,
  neighbour,
  remove,
  resize,
  sing,
  toggle,
  transpose,
} from '../core/edit';
import { I18n } from '../core/i18n/i18n';
import { Messages } from '../core/messages';
import { ExportFormat, LEVELS, Note, RhythmOptions, beatTicks } from '../core/model';
import { Player, Source } from '../core/player';
import { Store } from '../core/store';
import { clock, seconds } from '../core/timing';
import { Ensemble } from './ensemble';
import { Language } from './language';
import { Pick, ScoreView } from './score-view';

@Component({
  selector: 'app-editor',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Ensemble, Language, ScoreView],
  templateUrl: './editor.html',
  styleUrl: './editor.css',
  host: { '(document:keydown)': 'key($event)' },
})
export class Editor {
  protected readonly store = inject(Store);
  protected readonly player = inject(Player);
  protected readonly i18n = inject(I18n);
  protected readonly t = this.i18n.t;
  private readonly messages = inject(Messages);
  protected readonly levels = LEVELS;
  protected readonly durations = DURATIONS;
  protected readonly meters = ['2/4', '3/4', '4/4', '6/8', '9/8', '12/8'];
  protected readonly speeds = [0.5, 0.6, 0.7, 0.8, 0.9, 1];
  protected readonly clock = clock;

  protected readonly zoom = signal(1);
  protected readonly speed = signal(1);
  protected readonly wanted = signal<Source>('score');
  /** Répéter la sélection, pour la travailler. */
  protected readonly looping = signal(false);
  private readonly menu = viewChild.required<ElementRef<HTMLElement>>('menu');

  /** Notes désignées comme sur le dessin ; un passage répété n'est écrit qu'une fois. */
  protected readonly marks = computed(() => {
    const { passes } = this.store.engraving();
    const drawn = (id: number) => `n${passes[id] ?? id}`;
    const cursor = this.store.cursor();
    const sounding = this.player.note();
    return {
      selected: this.store.selection().map(drawn),
      twins: this.store.targets().map(drawn),
      cursor: cursor === null ? null : drawn(cursor),
      playing: typeof sounding === 'number' ? drawn(sounding) : null,
    };
  });

  protected readonly hasAudio = computed(() => this.store.session()?.hasAudio ?? false);
  protected readonly canMix = computed(() => this.hasAudio() && this.store.score()?.shift === 0);
  /** Écoute demandée, ramenée à ce qui est possible pour cette partition. */
  protected readonly source = computed<Source>(() => {
    const wanted = this.wanted();
    if (wanted === 'both' || wanted === 'band') {
      return this.canMix() ? wanted : 'score';
    }
    return wanted === 'score' || this.hasAudio() ? wanted : 'score';
  });

  protected readonly description = computed(() => {
    const score = this.store.score();
    return score ? describe(this.store.selectedNotes(), score, this.t()) : '';
  });
  /** Réglages communs à toute la sélection. */
  protected readonly common = computed(() => {
    const notes = this.store.selectedNotes();
    const [first] = notes;
    return {
      duration: notes.every((n) => n.duration === first?.duration) ? first?.duration : undefined,
      slur: notes.every((n) => n.slur),
      breath: notes.every((n) => n.breath),
    };
  });
  protected readonly lyric = computed(() => this.store.selectedNotes()[0]?.lyric ?? '');
  /** Nombre de copies corrigées en même temps que la sélection. */
  protected readonly copies = computed(() => this.store.targets().length - this.store.selection().length);
  protected readonly meter = computed(() => {
    const score = this.store.score();
    return !score ? '' : score.compound ? `${score.meter * 3}/8` : `${score.meter}/4`;
  });
  protected readonly hasLyrics = computed(
    () => !!this.store.session()?.words || !!this.store.score()?.notes.some((n) => n.lyric),
  );

  protected readonly range = computed(() => {
    const [instrument, score] = [this.store.instrument(), this.store.score()];
    if (!instrument || !score) {
      return '';
    }
    const [low, high] = instrument.levels[score.level].range;
    const name = (pitch: number) => pitchName(pitch, score.key.fifths, this.t());
    return this.t().song.rangeValue(name(low), name(high));
  });

  protected readonly duration = computed(() => {
    const score = this.store.score();
    const last = score?.notes.at(-1);
    const end = score && last ? seconds(score, last.start + last.duration) : 0;
    return Math.max(end, this.store.session()?.duration ?? 0);
  });

  // --- Réglages ------------------------------------------------------------

  protected rhythm(patch: Partial<RhythmOptions>): void {
    void this.store.change({ rhythm: { ...this.store.settings().rhythm, ...patch } });
  }

  protected setMeter(value: string): void {
    const [beats, unit] = value.split('/').map(Number) as [number, number];
    const compound = unit === 8;
    this.rhythm({ meter: compound ? beats / 3 : beats, compound });
  }

  protected tempo(input: HTMLInputElement): void {
    const value = Number(input.value);
    if (value >= 40 && value <= 240) {
      this.rhythm({ tempo: value });
    } else {
      input.value = String(Math.round(this.store.score()?.tempo ?? 100));
    }
  }

  protected scaleTempo(factor: number): void {
    const tempo = (this.store.score()?.tempo ?? 100) * factor;
    if (tempo >= 40 && tempo <= 240) {
      this.rhythm({ tempo });
    }
  }

  protected octave(step: number): void {
    const octave = this.store.settings().octave + step;
    if (Math.abs(octave) <= 2) {
      void this.store.change({ octave });
    }
  }

  protected pick({ id, mode }: Pick): void {
    const note = id && /^n(\d+)-/.exec(id)?.[1];
    // Un clic à côté, touche enfoncée, ne fait pas perdre une longue sélection.
    if (note || mode === 'one') {
      this.store.select(note ? Number(note) : null, mode);
    }
  }

  protected value(event: Event): string {
    return (event.target as HTMLInputElement).value;
  }

  protected checked(event: Event): boolean {
    return (event.target as HTMLInputElement).checked;
  }

  protected export(format: ExportFormat): void {
    this.menu().nativeElement.hidePopover();
    void this.store.export(format);
  }

  // --- Corrections ---------------------------------------------------------

  protected shift(semitones: number): void {
    void this.store.edit((notes, ids) => ({ notes: transpose(notes, ids, semitones) }));
  }

  protected resize(ticks: number): void {
    void this.store.edit((notes, ids) => ({ notes: resize(notes, ids, ticks) }));
  }

  protected known(ticks: number | undefined): boolean {
    return DURATIONS.some((d) => d.ticks === ticks);
  }

  /** Avance ou retarde la sélection d'une double croche. */
  protected nudge(step: 1 | -1): void {
    void this.store.edit((notes, ids) => ({ notes: move(notes, ids, step * NUDGE) }));
  }

  protected mark(name: 'slur' | 'breath'): void {
    void this.store.edit((notes, ids) => ({ notes: toggle(notes, ids, name) }));
  }

  protected add(): void {
    void this.store.edit((notes, ids) => {
      const { notes: next, added } = insertAfter(notes, ids);
      return { notes: next, select: added.slice(0, 1) };
    });
  }

  protected erase(): void {
    void this.store.edit((notes, ids) => {
      const last = this.store.selectedNotes().at(-1);
      const left = remove(notes, ids);
      const next = left.find((n) => n.start > (last?.start ?? 0)) ?? left.at(-1);
      return { notes: left, select: next ? [next.id] : [] };
    });
  }

  /** Écrit une syllabe. Avec Entrée, passe à la note suivante. */
  protected async sing(input: HTMLInputElement, enter?: Event): Promise<void> {
    enter?.preventDefault();
    const text = input.value;
    if (text !== this.lyric()) {
      await this.store.edit((notes, ids) => ({ notes: sing(notes, ids, text) }));
    }
    if (enter) {
      this.move(1);
      input.value = this.lyric();
      input.select();
    }
  }

  protected copyToLoops(): void {
    let count = 0;
    void this.store
      .edit((_, ids) => {
        const score = this.store.score()!;
        // Une seule boucle sert de modèle, même si la sélection en touche plusieurs.
        const chosen = this.store.selection().length ? this.store.selection() : ids;
        const result = copyToLoops(score, chosen, score.loopTicks!);
        count = result.count;
        return { notes: result.notes };
      })
      .then(() => this.messages.tell((t) => t.song.copied(count)));
  }

  // --- Lecture -------------------------------------------------------------

  protected async play(): Promise<void> {
    if (this.player.playing()) {
      this.player.stop();
      return;
    }
    const [score, instrument, session] = [this.store.score(), this.store.instrument(), this.store.session()];
    if (!score || !instrument || !session) {
      return;
    }
    const chosen = this.store.selectedNotes();
    const start = chosen[0] ?? score.notes[0];
    // Une demi-seconde d'élan avant la première note.
    const from = start ? seconds(score, start.start) - 0.5 : 0;
    try {
      await this.player.play(score, this.source(), {
        from,
        speed: this.speed(),
        rate: session.listenRate,
        performRate: session.performRate,
        loop: this.looping() ? this.passage(chosen.length > 1 ? chosen : score.notes) : null,
      });
    } catch (error) {
      this.messages.fail(error);
    }
  }

  /** Bornes d'un passage à répéter, arrondies au temps pour garder la pulsation. */
  private passage(notes: readonly Note[]): { from: number; to: number } | null {
    const [score, first, last] = [this.store.score(), notes[0], notes.at(-1)];
    if (!score || !first || !last) {
      return null;
    }
    const beat = beatTicks(score);
    return {
      from: Math.max(0, seconds(score, Math.floor(first.start / beat) * beat)),
      to: seconds(score, Math.ceil((last.start + last.duration) / beat) * beat),
    };
  }

  // --- Clavier -------------------------------------------------------------

  protected key(event: KeyboardEvent): void {
    const target = event.target as HTMLElement;
    const typing = target.matches('input:not([type=radio]):not([type=checkbox]), select, textarea');
    if (this.store.question() || typing) {
      return;
    }
    const command = event.ctrlKey || event.metaKey;
    const onControl = target.matches('button, input, summary, a');
    const actions: Record<string, () => void> = command
      ? {
          z: () => void (event.shiftKey ? this.store.redo() : this.store.undo()),
          y: () => void this.store.redo(),
          s: () => void this.store.save(event.shiftKey),
          a: () => this.store.selectAll(),
        }
      : {
          ArrowUp: () => this.shift(event.shiftKey ? 12 : 1),
          ArrowDown: () => this.shift(event.shiftKey ? -12 : -1),
          ArrowLeft: () => (event.altKey ? this.nudge(-1) : this.move(-1, event.shiftKey)),
          ArrowRight: () => (event.altKey ? this.nudge(1) : this.move(1, event.shiftKey)),
          Delete: () => this.erase(),
          Backspace: () => this.erase(),
          Insert: () => this.add(),
          Escape: () => this.store.select(null),
          ...(onControl ? {} : { ' ': () => void this.play() }),
        };
    const action = actions[event.key.length === 1 ? event.key.toLowerCase() : event.key];
    // Les flèches servent déjà à parcourir les boutons radio.
    if (action && !(target.matches('input') && event.key.startsWith('Arrow'))) {
      event.preventDefault();
      action();
    }
  }

  private move(step: 1 | -1, extend = false): void {
    const notes = this.store.score()?.notes ?? [];
    this.store.select(neighbour(notes, this.store.cursor(), step), extend ? 'range' : 'one');
  }
}
