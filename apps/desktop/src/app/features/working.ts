import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { I18n } from '../core/i18n/i18n';
import { Stage } from '../core/model';
import { Store } from '../core/store';

const ANALYSIS: readonly Stage[] = ['decode', 'separate', 'transcribe', 'instruments', 'rhythm'];
const READING: readonly Stage[] = ['clean', 'read', 'reread', 'check'];

@Component({
  selector: 'app-working',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <main>
      <h1>{{ title() }}</h1>
      @if (store.progress(); as progress) {
        <div
          class="j6n-progress j6n-progress--lg"
          role="progressbar"
          aria-valuemin="0"
          aria-valuemax="100"
          [attr.aria-valuenow]="percent()"
          [attr.aria-label]="label()"
        >
          <div class="j6n-progress__bar" [style.width.%]="percent()"></div>
        </div>
        <p class="line">
          <span>{{ label() }}</span><span class="j6n-mono">{{ t().percent(percent()) }}</span>
        </p>
      } @else {
        <div
          class="j6n-progress j6n-progress--lg j6n-progress--indeterminate"
          role="progressbar"
          [attr.aria-label]="t().working.preparing"
        >
          <div class="j6n-progress__bar"></div>
        </div>
        <p class="line">{{ t().working.preparing }}…</p>
      }
      @if (stage() !== 'install') {
        <button type="button" class="j6n-btn j6n-btn--secondary" (click)="store.cancel()">
          {{ t().cancel }}
        </button>
      }
    </main>
  `,
  styles: `
    main {
      display: flex;
      flex-direction: column;
      justify-content: center;
      align-items: flex-start;
      min-height: 100%;
      max-width: 480px;
      margin: 0 auto;
      padding: var(--j6n-space-5);
    }
    h1 {
      font-size: var(--j6n-text-xl);
    }
    .j6n-progress {
      width: 100%;
    }
    /* Le reflet animé prenait, sans carte graphique, le processeur dont l'analyse a besoin. */
    .j6n-progress:not(.j6n-progress--indeterminate) .j6n-progress__bar,
    .j6n-progress:not(.j6n-progress--indeterminate) .j6n-progress__bar::after {
      animation: none;
    }
    .line {
      display: flex;
      justify-content: space-between;
      width: 100%;
    }
  `,
})
export class Working {
  protected readonly store = inject(Store);
  protected readonly t = inject(I18n).t;
  protected readonly stage = computed(() => this.store.progress()?.stage);
  private readonly reading = computed(() => READING.some((stage) => stage === this.stage()));
  protected readonly title = computed(() => {
    const { working } = this.t();
    const stage = this.stage();
    switch (stage) {
      case 'download':
      case 'install':
        return working.stages[stage];
      case 'lyrics':
        return working.lyrics;
      default:
        return this.reading() ? working.reading : working.analysis;
    }
  });
  protected readonly percent = computed(() => Math.floor((this.store.progress()?.ratio ?? 0) * 100));
  protected readonly label = computed(() => {
    const { working } = this.t();
    const stage = this.stage();
    if (!stage || stage === 'download') {
      return working.fetching;
    }
    const steps = this.reading() ? READING : ANALYSIS;
    const name = working.stages[stage];
    // Les paroles se cherchent en une seule étape.
    return steps.includes(stage) ? working.step(steps.indexOf(stage) + 1, steps.length, name) : name;
  });
}
