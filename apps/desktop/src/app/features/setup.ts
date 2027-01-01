import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { I18n } from '../core/i18n/i18n';
import { Store } from '../core/store';
import { Language } from './language';

@Component({
  selector: 'app-setup',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Language],
  template: `
    <main>
      <img src="logo.svg" alt="" width="72" height="72" />
      @if (song()) {
        <h1>{{ t().setup.song }}</h1>
        <p>{{ t().setup.songText(total()) }}</p>
      } @else {
        <h1>{{ t().setup.score }}</h1>
        <p>{{ t().setup.scoreText(total()) }}</p>
      }
      <ul>
        @for (model of list(); track model.name) {
          <li>
            <strong>{{ model.name }}</strong>
            <span>{{ i18n.say(model.role) }}</span>
            <span class="j6n-muted">{{ i18n.say(model.licence) }}</span>
          </li>
        }
      </ul>
      <div class="j6n-row">
        <button type="button" class="j6n-btn" (click)="store.install()">{{ t().setup.download }}</button>
        <button type="button" class="j6n-btn j6n-btn--ghost" (click)="store.unpick()">
          {{ t().setup.later }}
        </button>
      </div>
      <details>
        <summary>{{ t().setup.blocked }}</summary>
        <p>{{ t().setup.blockedText }}</p>
        <ul>
          @for (model of list(); track model.name) {
            <li>
              <code>{{ model.url }}</code>
            </li>
          }
        </ul>
        <button type="button" class="j6n-btn j6n-btn--secondary j6n-btn--sm" (click)="store.importModel()">
          {{ t().setup.import }}
        </button>
      </details>
      <!-- En dernier : le premier bouton atteint au clavier reste le téléchargement. -->
      <app-language />
    </main>
  `,
  styles: `
    :host {
      position: relative;
      display: block;
      height: 100%;
      overflow-y: auto;
    }
    main {
      max-width: 640px;
      margin: 0 auto;
      padding: var(--j6n-space-7) var(--j6n-space-5);
    }
    h1 {
      font-size: var(--j6n-text-xl);
      margin: var(--j6n-space-4) 0 var(--j6n-space-3);
    }
    ul {
      list-style: none;
      padding: 0;
      margin: var(--j6n-space-5) 0;
    }
    li {
      display: grid;
      gap: 2px;
      padding: var(--j6n-space-3) 0;
      border-top: 1px solid var(--j6n-border);
      font-size: var(--j6n-text-sm);
    }
    code {
      overflow-wrap: anywhere;
      user-select: all;
    }
    details {
      margin-top: var(--j6n-space-6);
      font-size: var(--j6n-text-sm);
    }
    summary {
      cursor: pointer;
    }
    app-language {
      position: absolute;
      top: var(--j6n-space-4);
      right: var(--j6n-space-4);
    }
  `,
})
export class Setup {
  protected readonly store = inject(Store);
  protected readonly i18n = inject(I18n);
  protected readonly t = this.i18n.t;
  protected readonly song = computed(() => this.store.need() === 'song');
  protected readonly list = computed(() => (this.song() ? this.store.missing() : this.store.engine()));
  protected readonly total = computed(() =>
    Math.round(this.list().reduce((sum, file) => sum + file.size, 0) / 1e6),
  );
}
