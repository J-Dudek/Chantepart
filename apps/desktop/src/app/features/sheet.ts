import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  computed,
  effect,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { Engraver } from '../core/engraver';
import { I18n } from '../core/i18n/i18n';
import { Messages } from '../core/messages';
import { Issue, Paper, Part, ScoreFormat } from '../core/model';
import { Player } from '../core/player';
import { Desk, heading } from '../core/sheet/desk';
import { PER_LINE, STAFF, forScreen } from '../core/sheet/layout';
import { ACCIDENTAL_SIGNS, KEYS, noteName } from '../core/sheet/names';
import { ACCIDENTALS, Accidental, NOTE_TYPES, NoteType } from '../core/sheet/note-edits';
import { Store } from '../core/store';
import { clock } from '../core/timing';
import { Language } from './language';
import { Original } from './original';
import { PageView } from './page-view';
import { ScoreView } from './score-view';
import { Version } from './version';

/** Touches des figures, celles de MuseScore. */
const FIGURE_KEYS: Readonly<Record<string, NoteType>> = {
  '7': 'whole',
  '6': 'half',
  '5': 'quarter',
  '4': 'eighth',
  '3': '16th',
  '2': '32nd',
};

const PAPERS: readonly Paper[] = ['A4', 'Letter', 'A5', 'Lyre'];

const range = (from: number, to: number, step = 1): number[] =>
  Array.from({ length: Math.round((to - from) / step) + 1 }, (_, i) => +(from + i * step).toFixed(1));

/** Correction et mise en page d'une partition importée. */
@Component({
  selector: 'app-sheet',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Language, Original, PageView, ScoreView, Version],
  templateUrl: './sheet.html',
  styleUrls: ['./editor.css', './sheet.css'],
  host: { '(document:keydown)': 'key($event)' },
})
export class SheetScreen {
  protected readonly store = inject(Store);
  protected readonly desk = inject(Desk);
  protected readonly messages = inject(Messages);
  protected readonly i18n = inject(I18n);
  protected readonly t = this.i18n.t;
  protected readonly player = inject(Player);
  private readonly engraver = inject(Engraver);

  protected readonly types = NOTE_TYPES;
  protected readonly accidentals = ACCIDENTALS;
  protected readonly accidentalSigns = ACCIDENTAL_SIGNS;
  protected readonly keys = KEYS;
  protected readonly papers = PAPERS;
  protected readonly sizes = range(STAFF.min, STAFF.max, STAFF.step);
  protected readonly perLine = range(PER_LINE.min, PER_LINE.max);
  protected readonly spacings = [
    { value: 0, id: 'tight' },
    { value: null, id: 'normal' },
    { value: 10, id: 'wide' },
    { value: 18, id: 'widest' },
  ] as const;
  protected readonly speeds = [0.5, 0.6, 0.7, 0.8, 0.9, 1];
  protected readonly clock = clock;

  protected readonly zoom = signal(1);
  protected readonly speed = signal(1);
  protected readonly looping = signal(false);
  protected readonly comparing = signal(true);
  protected readonly choosing = signal(false);
  protected readonly pages = signal<readonly string[]>([]);
  protected readonly paging = signal(false);
  /** Mise en page obtenue : nombre de pages, hauteur des portées, débordement. */
  private readonly laid = signal<{ pages: number; staff: number; overflow: boolean } | null>(null);
  protected readonly result = computed(() => {
    const laid = this.laid();
    return laid ? this.t().sheet.result(laid.pages, this.i18n.number(laid.staff, 1), laid.overflow) : '';
  });
  private readonly menu = viewChild.required<ElementRef<HTMLElement>>('menu');

  private readonly xml = computed(() => this.desk.part()?.xml ?? '');
  protected readonly screen = computed(() => (this.xml() ? forScreen(this.xml()) : ''));
  protected readonly selection = computed(() => {
    const id = this.desk.selected();
    return id ? [id] : [];
  });
  protected readonly playing = computed(() => {
    const note = this.player.note();
    return typeof note === 'string' ? note : null;
  });
  protected readonly paper = computed(() => this.t().sheet.papers[this.desk.layout().paper]);
  protected readonly toCheck = computed(() => this.desk.part()?.issues.filter((i) => !i.fixed) ?? []);
  protected readonly repaired = computed(() => this.desk.part()?.issues.filter((i) => i.fixed) ?? []);
  protected readonly hasOriginal = computed(
    () => !!this.desk.sheet()?.pages && !!this.desk.part()?.pages.length,
  );
  /** Place de la mesure choisie sur l'original. */
  protected readonly frame = computed(() => {
    const source = this.desk.facts()?.sourceMeasure;
    return this.desk.part()?.frames.find((f) => String(f.measure) === source) ?? null;
  });
  protected readonly signature = computed(() => {
    const id = this.desk.selected();
    return id ? (this.desk.draft()?.signature(id) ?? null) : null;
  });
  /** Mesures de silence qui se suivent à l'endroit choisi. */
  protected readonly rests = computed(() => {
    const id = this.desk.selected();
    return id ? (this.desk.draft()?.rests(id) ?? 0) : 0;
  });
  protected readonly times = computed(() => {
    const own = this.signature();
    const usual = ['2/4', '3/4', '4/4', '5/4', '2/2', '3/8', '6/8', '9/8', '12/8'];
    const current = own && `${own.beats}/${own.beatType}`;
    return current && !usual.includes(current) ? [current, ...usual] : usual;
  });
  protected readonly description = computed(() => {
    const [facts, id] = [this.desk.facts(), this.desk.selected()];
    const fill = id && this.desk.draft()?.fill(id);
    if (!facts || !fill) {
      return '';
    }
    const { actual, expected } = fill;
    const words = this.t();
    const short = words.sheet.filled(words.music.quarters(actual), this.i18n.number(expected));
    const place = words.sheet.one(noteName(facts, words), facts.measure);
    return actual === expected ? place : place + short;
  });

  constructor() {
    // La mise en page se refait à chaque changement, tant qu'on la regarde.
    effect((onCleanup) => {
      const [part, layout] = [this.desk.part(), this.desk.layout()];
      if (this.desk.tab() !== 'pages' || !part) {
        return;
      }
      let stale = false;
      const timer = setTimeout(() => {
        this.paging.set(true);
        void this.engraver
          .pages(part.xml, heading(part), layout)
          .then(({ pages, fitted }) => {
            if (!stale) {
              this.pages.set(pages);
              this.laid.set({ pages: pages.length, staff: fitted.staff, overflow: fitted.overflow });
            }
          })
          .catch((error: unknown) => this.messages.fail(error))
          .finally(() => !stale && this.paging.set(false));
      }, 60);
      onCleanup(() => {
        stale = true;
        clearTimeout(timer);
      });
    });
    // Le son suit la partie affichée.
    effect(() => {
      this.xml();
      this.player.stop();
    });
  }

  protected value(event: Event): string {
    return (event.target as HTMLInputElement).value;
  }

  /** Valeur d'une liste où le premier choix laisse faire l'application. */
  protected number(value: string): number | null {
    return value === '' ? null : Number(value);
  }

  protected doubts(part: Part): number {
    return part.issues.filter((issue) => !issue.fixed).length;
  }

  protected show(index: number): void {
    this.desk.show(index);
  }

  /** Va à la mesure d'une remarque. */
  protected visit(issue: Issue): void {
    if (issue.measure) {
      this.desk.tab.set('notes');
      this.desk.selected.set(this.desk.draft()?.firstOf(String(issue.measure)) ?? null);
    }
  }

  protected export(format: ScoreFormat, all = false): void {
    this.menu().nativeElement.hidePopover();
    void this.desk.export(format, all);
  }

  // --- Corrections -----------------------------------------------------------

  protected move(degrees: number): void {
    this.desk.edit((draft, id) => draft.moved(id, degrees));
  }

  protected alter(sign: Accidental | null): void {
    this.desk.edit((draft, id) => draft.withAccidental(id, sign));
  }

  protected resize(type: NoteType, dots: number): void {
    this.desk.edit((draft, id) => draft.withDuration(id, type, dots));
  }

  protected dot(): void {
    const facts = this.desk.facts();
    if (facts?.type) {
      this.resize(facts.type, facts.dots ? 0 : 1);
    }
  }

  protected insert(kind: 'note' | 'rest'): void {
    this.desk.edit((draft, id) => draft.inserted(id, kind, 'after'));
  }

  protected chord(): void {
    this.desk.edit((draft, id) => draft.withChordNote(id));
  }

  protected erase(): void {
    this.desk.edit((draft, id) => draft.without(id));
  }

  protected setKey(fifths: number): void {
    this.desk.edit((draft, id) => draft.withKey(id, fifths));
  }

  protected setTime(value: string): void {
    const [beats, unit] = value.split('/').map(Number) as [number, number];
    this.desk.edit((draft, id) => draft.withTime(id, beats, unit));
  }

  protected setRests(input: HTMLInputElement): void {
    const count = Math.round(Number(input.value));
    if (count >= 1 && count <= 200) {
      this.desk.edit((draft, id) => draft.withRests(id, count));
    } else {
      input.value = String(this.rests());
    }
  }

  protected addMeasure(): void {
    this.desk.edit((draft, id) => draft.withMeasureAfter(id));
  }

  protected removeMeasure(): void {
    this.desk.edit((draft, id) => draft.withoutMeasure(id));
  }

  // --- Lecture ---------------------------------------------------------------

  protected async play(): Promise<void> {
    if (this.player.playing()) {
      this.player.stop();
      return;
    }
    const [part, sheet, facts] = [this.desk.part(), this.desk.sheet(), this.desk.facts()];
    if (!part || !sheet) {
      return;
    }
    try {
      const heard = await this.player.playPart(part, {
        note: this.desk.selected(),
        measure: facts ? Number(facts.measure) : null,
        bar: this.looping(),
        speed: this.speed(),
        rate: sheet.performRate,
      });
      if (!heard) {
        this.messages.tell((t) => t.sheet.nothingToPlay);
      }
    } catch (error) {
      this.messages.fail(error);
    }
  }

  // --- Clavier ---------------------------------------------------------------

  protected key(event: KeyboardEvent): void {
    const target = event.target as HTMLElement;
    const typing = target.matches('input:not([type=radio]):not([type=checkbox]), select, textarea');
    if (this.messages.question() || this.choosing() || typing || event.altKey) {
      return;
    }
    const command = event.ctrlKey || event.metaKey;
    const name = event.key.length === 1 ? event.key.toLowerCase() : event.key;
    const action = command ? this.command(name, event.shiftKey) : this.stroke(name, target);
    // Les flèches servent déjà à parcourir les boutons radio.
    if (action && !(target.matches('input') && event.key.startsWith('Arrow'))) {
      event.preventDefault();
      action();
    }
  }

  private command(name: string, shift: boolean): (() => void) | undefined {
    const actions: Record<string, () => void> = {
      z: () => (shift ? this.desk.redo() : this.desk.undo()),
      y: () => this.desk.redo(),
      s: () => void this.desk.save(shift),
      ArrowUp: () => this.move(7),
      ArrowDown: () => this.move(-7),
    };
    return actions[name];
  }

  private stroke(name: string, target: HTMLElement): (() => void) | undefined {
    if (name === ' ') {
      return target.matches('button, input, summary, a') ? undefined : () => void this.play();
    }
    if (this.desk.tab() !== 'notes') {
      return undefined;
    }
    if (name === 'ArrowLeft' || name === 'ArrowRight') {
      return () => this.go(name === 'ArrowLeft' ? -1 : 1);
    }
    const facts = this.desk.facts();
    if (!facts) {
      return undefined;
    }
    const figure = FIGURE_KEYS[name];
    if (figure) {
      return () => this.resize(figure, facts.dots);
    }
    const actions: Record<string, () => void> = {
      ArrowUp: () => this.move(1),
      ArrowDown: () => this.move(-1),
      Delete: () => this.erase(),
      Backspace: () => this.erase(),
      Insert: () => this.insert('note'),
      '+': () => this.insert('note'),
      '0': () => this.insert('rest'),
      '.': () => this.dot(),
      Escape: () => this.desk.selected.set(null),
    };
    return actions[name];
  }

  private go(step: 1 | -1): void {
    const ids = this.desk.draft()?.ids() ?? [];
    const next = ids[ids.indexOf(this.desk.selected() ?? '') + step];
    if (next) {
      this.desk.selected.set(next);
    }
  }
}
