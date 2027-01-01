import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  afterNextRender,
  computed,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { I18n } from '../core/i18n/i18n';
import { LEVELS, Level, Paper } from '../core/model';
import { Store } from '../core/store';

const USUAL = ['flute', 'clarinette-sib', 'saxophone-alto', 'saxophone-tenor', 'trompette-sib', 'trombone'];

/** Choix des pupitres à exporter ensemble. */
@Component({
  selector: 'app-ensemble',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <dialog #dialog class="j6n-modal" aria-labelledby="parts" (close)="store.choosingParts.set(false)">
      <div class="j6n-modal__header">
        <h2 class="j6n-modal__title" id="parts">{{ t().ensemble.title }}</h2>
      </div>
      <div class="j6n-modal__body">
        <p>{{ t().ensemble.text }}</p>
        <fieldset>
          <legend class="j6n-label">{{ t().ensemble.instruments }}</legend>
          <div class="list">
            @for (instrument of store.instruments(); track instrument.id) {
              <label class="j6n-check">
                <input
                  type="checkbox"
                  [checked]="chosen().has(instrument.id)"
                  (change)="flip(instrument.id)"
                />
                {{ i18n.say(instrument.name) }}
              </label>
            }
          </div>
        </fieldset>
        <div class="row">
          <div class="j6n-field">
            <label class="j6n-label" for="parts-level">{{ t().song.level }}</label>
            <select id="parts-level" class="j6n-select" (change)="level.set($any(value($event)))">
              @for (item of levels; track item) {
                <option [value]="item" [selected]="item === level()">{{ t().levels[item] }}</option>
              }
            </select>
          </div>
          <div class="j6n-field">
            <label class="j6n-label" for="parts-paper">{{ t().editing.paper }}</label>
            <select id="parts-paper" class="j6n-select" (change)="paper.set($any(value($event)))">
              @for (item of papers; track item) {
                <option [value]="item" [selected]="item === paper()">{{ t().ensemble.papers[item] }}</option>
              }
            </select>
          </div>
        </div>
      </div>
      <div class="j6n-modal__footer">
        <button type="button" class="j6n-btn j6n-btn--secondary" (click)="dialog.close()">
          {{ t().cancel }}
        </button>
        <button
          type="button"
          class="j6n-btn"
          [disabled]="!list().length || store.busy()"
          (click)="store.exportParts(list(), level(), paper())"
        >
          {{ store.busy() ? t().ensemble.engraving : t().ensemble.export(list().length) }}
        </button>
      </div>
    </dialog>
  `,
  styles: `
    fieldset {
      margin: 0 0 var(--j6n-space-4);
      padding: 0;
      border: 0;
    }
    .list {
      display: grid;
      grid-template-columns: repeat(auto-fill, minmax(190px, 1fr));
      gap: var(--j6n-space-1) var(--j6n-space-3);
    }
    .row {
      display: grid;
      grid-template-columns: 1fr 1fr;
      gap: var(--j6n-space-3);
    }
  `,
})
export class Ensemble {
  protected readonly store = inject(Store);
  protected readonly i18n = inject(I18n);
  protected readonly t = this.i18n.t;
  protected readonly levels = LEVELS;
  protected readonly papers: readonly Paper[] = ['Lyre', 'A5', 'A4', 'Letter'];
  protected readonly level = signal<Level>(this.store.settings().level);
  protected readonly paper = signal<Paper>('Lyre');
  protected readonly chosen = signal<ReadonlySet<string>>(
    new Set(this.store.settings().ensemble ?? [this.store.settings().instrument, ...USUAL]),
  );
  /** Dans l'ordre de la liste des instruments. */
  protected readonly list = computed(() =>
    this.store
      .instruments()
      .map((i) => i.id)
      .filter((id) => this.chosen().has(id)),
  );
  private readonly dialog = viewChild.required<ElementRef<HTMLDialogElement>>('dialog');

  constructor() {
    afterNextRender(() => this.dialog().nativeElement.showModal());
  }

  protected value(event: Event): string {
    return (event.target as HTMLSelectElement).value;
  }

  protected flip(id: string): void {
    this.chosen.update((ids) => {
      const next = new Set(ids);
      if (!next.delete(id)) {
        next.add(id);
      }
      return next;
    });
  }
}
