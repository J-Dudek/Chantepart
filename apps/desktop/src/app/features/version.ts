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
        <h2 class="j6n-modal__title" id="version">Transposer ou simplifier</h2>
      </div>
      <div class="j6n-modal__body">
        <p>Une nouvelle partie est créée à côté de « {{ desk.part()?.label }} », qui ne change pas.</p>
        <div class="j6n-field">
          <label class="j6n-label" for="target">Pour</label>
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
          <legend class="j6n-label">Difficulté</legend>
          <label class="j6n-check">
            <input type="radio" name="wish" [checked]="level() === null" (change)="level.set(null)" />
            Toutes les notes, comme l’original
          </label>
          @for (item of levels; track item.id) {
            <label class="j6n-check">
              <input type="radio" name="wish" [checked]="level() === item.id" (change)="level.set(item.id)" />
              {{ item.name }}
            </label>
          }
        </fieldset>
        <div class="j6n-field">
          <label class="j6n-label" for="octave">Hauteur</label>
          <select id="octave" class="j6n-select" (change)="octave.set(+value($event))">
            <option value="1">Une octave plus haut</option>
            <option value="0" selected>À la meilleure octave pour l’instrument</option>
            <option value="-1">Une octave plus bas</option>
          </select>
        </div>
        @if (level() !== null) {
          <label class="j6n-check">
            <input type="checkbox" [checked]="keepKey()" (change)="keepKey.set(!keepKey())" />
            Garder la tonalité, pour jouer avec les autres
          </label>
          <p class="j6n-hint">
            Seule la mélodie est reprise : nuances et articulations restent sur l’original.
          </p>
        }
      </div>
      <div class="j6n-modal__footer">
        <button type="button" class="j6n-btn j6n-btn--secondary" (click)="dialog.close()">Annuler</button>
        <button type="button" class="j6n-btn" [disabled]="messages.busy()" (click)="create()">Créer</button>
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
