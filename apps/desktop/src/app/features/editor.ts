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
import { DURATIONS, insertAfter, neighbour, remove, resize, toggle, transpose } from '../core/edit';
import { ExportFormat, LEVELS, RhythmOptions } from '../core/model';
import { Player, Source } from '../core/player';
import { Store } from '../core/store';
import { clock, seconds } from '../core/timing';
import { ScoreView } from './score-view';

@Component({
  selector: 'app-editor',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [ScoreView],
  templateUrl: './editor.html',
  styleUrl: './editor.css',
  host: { '(document:keydown)': 'key($event)' },
})
export class Editor {
  protected readonly store = inject(Store);
  protected readonly player = inject(Player);
  protected readonly levels = LEVELS;
  protected readonly durations = DURATIONS;
  protected readonly speeds = [0.5, 0.6, 0.7, 0.8, 0.9, 1];
  protected readonly clock = clock;

  protected readonly zoom = signal(1);
  protected readonly speed = signal(1);
  protected readonly wanted = signal<Source>('score');
  private readonly menu = viewChild.required<ElementRef<HTMLElement>>('menu');

  protected readonly families = computed(() => {
    const groups = new Map<string, { id: string; name: string }[]>();
    for (const instrument of this.store.instruments()) {
      const group = groups.get(instrument.family) ?? [];
      group.push(instrument);
      groups.set(instrument.family, group);
    }
    return [...groups].map(([name, instruments]) => ({ name, instruments }));
  });

  protected readonly hasAudio = computed(() => this.store.session()?.hasAudio ?? false);
  protected readonly canMix = computed(() => this.hasAudio() && this.store.score()?.shift === 0);
  /** Écoute demandée, ramenée à ce qui est possible pour cette partition. */
  protected readonly source = computed<Source>(() => {
    const wanted = this.wanted();
    if (wanted === 'both') {
      return this.canMix() ? 'both' : 'score';
    }
    return wanted === 'score' || this.hasAudio() ? wanted : 'score';
  });

  protected readonly description = computed(() => {
    const [note, score] = [this.store.selectedNote(), this.store.score()];
    return note && score ? describe(note, score) : '';
  });

  protected readonly range = computed(() => {
    const [instrument, score] = [this.store.instrument(), this.store.score()];
    if (!instrument || !score) {
      return '';
    }
    const [low, high] = instrument.levels[score.level].range;
    const fifths = score.key.fifths;
    return `${pitchName(low, fifths)} à ${pitchName(high, fifths)}`;
  });

  protected readonly duration = computed(() => {
    const score = this.store.score();
    const last = score?.notes.at(-1);
    const end = score && last ? seconds(score.beats, last.start + last.duration) : 0;
    return Math.max(end, this.store.session()?.duration ?? 0);
  });

  // --- Réglages ------------------------------------------------------------

  protected rhythm(patch: Partial<RhythmOptions>): void {
    void this.store.rewrite({ rhythm: { ...this.store.settings().rhythm, ...patch } });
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
      void this.store.rewrite({ octave });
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
    this.withSelection((id) => this.store.edit((notes) => transpose(notes, id, semitones)));
  }

  protected resize(ticks: number): void {
    this.withSelection((id) => this.store.edit((notes) => resize(notes, id, ticks)));
  }

  protected known(ticks: number): boolean {
    return DURATIONS.some((d) => d.ticks === ticks);
  }

  protected mark(name: 'slur' | 'breath'): void {
    this.withSelection((id) => this.store.edit((notes) => toggle(notes, id, name)));
  }

  protected add(): void {
    this.withSelection((id) => {
      let added = id;
      const done = this.store.edit((notes) => {
        const result = insertAfter(notes, id);
        added = result.id;
        return result.notes;
      });
      this.store.selected.set(added);
      return done;
    });
  }

  protected erase(): void {
    this.withSelection((id) => {
      const notes = this.store.score()!.notes;
      const next = neighbour(notes, id, 1);
      const done = this.store.edit((list) => remove(list, id));
      this.store.selected.set(next === id ? neighbour(this.store.score()!.notes, null, 1) : next);
      return done;
    });
  }

  private withSelection(action: (id: number) => Promise<void>): void {
    const id = this.store.selected();
    if (id !== null) {
      void action(id);
    }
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
    const start = this.store.selectedNote() ?? score.notes[0];
    // Une demi-seconde d'élan avant la première note.
    const from = start ? seconds(score.beats, start.start) - 0.5 : 0;
    try {
      await this.player.play(score, instrument, this.source(), {
        from,
        speed: this.speed(),
        rate: session.listenRate,
      });
    } catch (error) {
      this.store.error.set(error instanceof Error ? error.message : String(error));
    }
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
        }
      : {
          ArrowUp: () => this.shift(event.shiftKey ? 12 : 1),
          ArrowDown: () => this.shift(event.shiftKey ? -12 : -1),
          ArrowLeft: () => this.move(-1),
          ArrowRight: () => this.move(1),
          Delete: () => this.erase(),
          Backspace: () => this.erase(),
          Insert: () => this.add(),
          Escape: () => this.store.selected.set(null),
          ...(onControl ? {} : { ' ': () => void this.play() }),
        };
    const action = actions[event.key.length === 1 ? event.key.toLowerCase() : event.key];
    // Les flèches servent déjà à parcourir les boutons radio.
    if (action && !(target.matches('input') && event.key.startsWith('Arrow'))) {
      event.preventDefault();
      action();
    }
  }

  private move(step: 1 | -1): void {
    const notes = this.store.score()?.notes ?? [];
    this.store.selected.set(neighbour(notes, this.store.selected(), step));
  }
}
