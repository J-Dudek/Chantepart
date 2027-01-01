import {
  ChangeDetectionStrategy,
  Component,
  ElementRef,
  afterNextRender,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import { I18n } from '../core/i18n/i18n';
import { Library } from '../core/library';
import { Messages } from '../core/messages';
import { Store } from '../core/store';
import { simple } from '../core/voices';

/** Range la partition ouverte dans la bibliothèque. */
@Component({
  selector: 'app-shelve',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <dialog #dialog class="j6n-modal" aria-labelledby="shelve" (close)="store.shelving.set(false)">
      <div class="j6n-modal__header">
        <h2 class="j6n-modal__title" id="shelve">{{ t().library.shelveTitle }}</h2>
      </div>
      <div class="j6n-modal__body">
        <p>{{ t().library.shelveText }}</p>
        <div class="j6n-field">
          <label class="j6n-label" for="into">{{ t().library.into }}</label>
          <select id="into" class="j6n-select" (change)="into.set(value($event) || null)">
            <option value="" [selected]="into() === null">
              {{ t().library.newPiece(store.shownTitle() || t().untitled) }}
            </option>
            @for (piece of library.pieces(); track piece.file) {
              <option [value]="piece.file" [selected]="into() === piece.file">
                {{ t().library.withPiece(piece.title || t().untitled) }}
              </option>
            }
          </select>
        </div>
      </div>
      <div class="j6n-modal__footer">
        <button type="button" class="j6n-btn j6n-btn--secondary" (click)="dialog.close()">
          {{ t().cancel }}
        </button>
        <button type="button" class="j6n-btn" [disabled]="messages.busy()" (click)="store.shelve(into())">
          {{ t().library.keep }}
        </button>
      </div>
    </dialog>
  `,
})
export class Shelve {
  protected readonly store = inject(Store);
  protected readonly library = inject(Library);
  protected readonly messages = inject(Messages);
  protected readonly t = inject(I18n).t;
  /** Morceau à compléter, ou `null` pour un nouveau. */
  protected readonly into = signal<string | null>(null);
  private readonly dialog = viewChild.required<ElementRef<HTMLDialogElement>>('dialog');

  constructor() {
    afterNextRender(() => this.dialog().nativeElement.showModal());
    void this.propose();
  }

  /** Propose le morceau du même titre, s'il y en a un. */
  private async propose(): Promise<void> {
    await this.messages.quietly(() => this.library.load());
    const title = simple(this.store.shownTitle());
    const known = this.library.pieces().find((piece) => title && simple(piece.title) === title);
    this.into.set(known?.file ?? null);
  }

  protected value(event: Event): string {
    return (event.target as HTMLSelectElement).value;
  }
}
