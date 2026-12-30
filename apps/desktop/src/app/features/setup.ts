import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Store } from '../core/store';

@Component({
  selector: 'app-setup',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <main>
      <img src="logo.svg" alt="" width="72" height="72" />
      <h1>Une dernière étape avant de commencer</h1>
      <p>
        Pour reconnaître le chant, Chantepart a besoin de deux modèles d’analyse ({{ total() }}&nbsp;Mo). Ils
        sont téléchargés une seule fois ; ensuite, tout fonctionne sans connexion et vos morceaux ne quittent
        pas votre ordinateur.
      </p>
      <ul>
        @for (model of store.missing(); track model.name) {
          <li>
            <strong>{{ model.name }}</strong>
            <span>{{ model.role }}</span>
            <span class="j6n-muted">{{ model.licence }}</span>
          </li>
        }
      </ul>
      <div class="j6n-row">
        <button type="button" class="j6n-btn" (click)="store.install()">Télécharger les modèles</button>
        <button type="button" class="j6n-btn j6n-btn--ghost" (click)="store.browse()">
          Ouvrir un projet existant
        </button>
      </div>
      <details>
        <summary>Le téléchargement est bloqué sur ce poste ?</summary>
        <p>Récupérez ces fichiers depuis un autre ordinateur, puis importez-les un par un :</p>
        <ul>
          @for (model of store.missing(); track model.name) {
            <li>
              <code>{{ model.url }}</code>
            </li>
          }
        </ul>
        <button type="button" class="j6n-btn j6n-btn--secondary j6n-btn--sm" (click)="store.importModel()">
          Importer un fichier
        </button>
      </details>
    </main>
  `,
  styles: `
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
  `,
})
export class Setup {
  protected readonly store = inject(Store);
  protected readonly total = computed(() =>
    Math.round(this.store.missing().reduce((sum, m) => sum + m.size, 0) / 1e6),
  );
}
