import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  afterNextRender,
  inject,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { I18n } from '../core/i18n/i18n';
import { LEVELS, Level } from '../core/model';
import { Messages } from '../core/messages';
import { Desk } from '../core/sheet/desk';
import { Store } from '../core/store';

/** Réécrit la partie pour un autre instrument ou un autre niveau. */
@Component({
  selector: 'app-version',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <dialog #dialog class="j6n-modal" aria-labelledby="version" (close)="closed.emit()">
      <div class="j6n-modal__header">
        <h2 class="j6n-modal__title" id="version">{{ t().version.title }}</h2>
      </div>
      <div class="j6n-modal__body">
        <p>{{ t().version.text(desk.part()?.label ?? '') }}</p>
        <div class="j6n-field">
          <label class="j6n-label" for="target">{{ t().version.target }}</label>
          <select id="target" class="j6n-select" (change)="instrument.set(value($event))">
            @for (family of store.families(); track family.name) {
              <optgroup [label]="family.name">
                @for (item of family.instruments; track item.id) {
                  <option [value]="item.id" [selected]="item.id === instrument()">{{ item.name }}</option>
                }
              </optgroup>
            }
          </select>
        </div>
        <fieldset>
          <legend class="j6n-label">{{ t().version.difficulty }}</legend>
          <label class="j6n-check">
            <input type="radio" name="wish" [checked]="level() === null" (change)="level.set(null)" />
            {{ t().version.allNotes }}
          </label>
          @for (item of levels; track item) {
            <label class="j6n-check">
              <input type="radio" name="wish" [checked]="level() === item" (change)="level.set(item)" />
              {{ t().levels[item] }}
            </label>
          }
        </fieldset>
        <div class="j6n-field">
          <label class="j6n-label" for="octave">{{ t().version.pitch }}</label>
          <select id="octave" class="j6n-select" (change)="octave.set(+value($event))">
            <option value="1">{{ t().version.octaveUp }}</option>
            <option value="0" selected>{{ t().version.octaveBest }}</option>
            <option value="-1">{{ t().version.octaveDown }}</option>
          </select>
        </div>
        @if (level() !== null) {
          <label class="j6n-check">
            <input type="checkbox" [checked]="keepKey()" (change)="keepKey.set(!keepKey())" />
            {{ t().version.keepKey }}
          </label>
          <p class="j6n-hint">{{ t().version.melodyOnly }}</p>
        }
      </div>
      <div class="j6n-modal__footer">
        <button type="button" class="j6n-btn j6n-btn--secondary" (click)="dialog.close()">
          {{ t().cancel }}
        </button>
        <button type="button" class="j6n-btn" [disabled]="messages.busy()" (click)="create()">
          {{ t().version.create }}
        </button>
      </div>
    </dialog>
  `,
  styles: `
    .j6n-modal__body {
      display: grid;
      gap: var(--j6n-space-4);
    }
    p {
      margin: 0;
    }
    fieldset {
      display: grid;
      gap: var(--j6n-space-1);
      margin: 0;
      padding: 0;
      border: 0;
    }
  `,
})
export class Version {
  readonly closed = output();

  protected readonly t = inject(I18n).t;
  protected readonly store = inject(Store);
  protected readonly desk = inject(Desk);
  protected readonly messages = inject(Messages);
  protected readonly levels = LEVELS;
  protected readonly instrument = signal(this.desk.part()?.instrument ?? 'clarinette-sib');
  protected readonly level = signal<Level | null>(null);
  protected readonly octave = signal(0);
  protected readonly keepKey = signal(true);
  private readonly dialog = viewChild.required<ElementRef<HTMLDialogElement>>('dialog');

  constructor() {
    afterNextRender(() => this.dialog().nativeElement.showModal());
  }

  protected value(event: Event): string {
    return (event.target as HTMLSelectElement).value;
  }

  protected async create(): Promise<void> {
    await this.desk.addVersion({
      instrument: this.instrument(),
      level: this.level(),
      octave: this.octave(),
      keepKey: this.keepKey(),
    });
    // Un refus s'explique dans la page, que la fenêtre cacherait.
    this.dialog().nativeElement.close();
  }
}
