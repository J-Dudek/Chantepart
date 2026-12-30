import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Stage } from '../core/model';
import { Store } from '../core/store';

const ANALYSIS: readonly { id: Stage; name: string }[] = [
  { id: 'decode', name: 'Lecture du morceau' },
  { id: 'separate', name: 'Isolation de la voix' },
  { id: 'transcribe', name: 'Reconnaissance des notes' },
  { id: 'instruments', name: 'Écoute des instruments' },
  { id: 'rhythm', name: 'Recherche du rythme' },
];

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
          <span>{{ label() }}</span><span class="j6n-mono">{{ percent() }}&nbsp;%</span>
        </p>
      } @else {
        <div
          class="j6n-progress j6n-progress--lg j6n-progress--indeterminate"
          role="progressbar"
          aria-label="Préparation"
        >
          <div class="j6n-progress__bar"></div>
        </div>
        <p class="line">Préparation…</p>
      }
      <button type="button" class="j6n-btn j6n-btn--secondary" (click)="store.cancel()">Annuler</button>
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
  protected readonly title = computed(() => {
    const stage = this.store.progress()?.stage;
    return stage === 'download'
      ? 'Téléchargement des modèles'
      : stage === 'lyrics'
        ? 'Recherche des paroles'
        : 'Analyse en cours';
  });
  protected readonly percent = computed(() => Math.floor((this.store.progress()?.ratio ?? 0) * 100));
  protected readonly label = computed(() => {
    const stage = this.store.progress()?.stage;
    if (stage === 'lyrics') {
      return 'Écoute de la voix';
    }
    const index = ANALYSIS.findIndex((s) => s.id === stage);
    return index < 0
      ? 'Téléchargement'
      : `Étape ${index + 1} sur ${ANALYSIS.length} : ${ANALYSIS[index]!.name}`;
  });
}
