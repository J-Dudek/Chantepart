import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { I18n, LANGUAGES } from '../core/i18n/i18n';
import type { Lang } from '../core/model';
import { Store } from '../core/store';

/** Choix de la langue. Chacune est écrite sous son propre nom, pour s'y retrouver dans tous les cas. */
@Component({
  selector: 'app-language',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <svg viewBox="0 0 24 24" width="16" height="16" aria-hidden="true">
      <circle cx="12" cy="12" r="9" />
      <path d="M3 12h18M12 3c5 5 5 13 0 18M12 3c-5 5-5 13 0 18" />
    </svg>
    <select [attr.aria-label]="i18n.t().language" (change)="choose($event)">
      @for (language of languages; track language.id) {
        <option [value]="language.id" [lang]="language.id" [selected]="language.id === i18n.lang()">
          {{ language.name }}
        </option>
      }
    </select>
  `,
  styles: `
    :host {
      display: inline-flex;
      align-items: center;
      gap: var(--j6n-space-2);
      color: var(--j6n-text-muted);
      font-size: var(--j6n-text-sm);
    }
    svg {
      flex: none;
      fill: none;
      stroke: currentcolor;
      stroke-width: 1.5;
    }
    select {
      min-height: 32px;
      padding: 0 var(--j6n-space-2);
      border: 1px solid var(--j6n-border-interactive);
      border-radius: var(--j6n-radius-sm);
      background: var(--j6n-surface);
      color: var(--j6n-text);
      font: inherit;
      cursor: pointer;
    }
    select:focus-visible {
      outline: none;
      box-shadow: var(--j6n-ring);
    }
  `,
})
export class Language {
  protected readonly i18n = inject(I18n);
  protected readonly languages = LANGUAGES;
  private readonly store = inject(Store);

  protected choose(event: Event): void {
    void this.store.speak((event.target as HTMLSelectElement).value as Lang);
  }
}
