import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Store } from '../core/store';

@Component({
  selector: 'app-setup',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <main>
      <img src="logo.svg" alt="" width="72" height="72" />
      @if (song()) {
        <h1>Une étape avant le premier morceau</h1>
        <p>
          Pour reconnaître le chant, Chantepart a besoin de deux modèles d’analyse ({{ total() }}&nbsp;Mo).
          Ils sont téléchargés une seule fois ; ensuite, tout fonctionne sans connexion et vos morceaux ne
          quittent pas votre ordinateur.
        </p>
      } @else {
        <h1>Une étape avant la première partition</h1>
        <p>
          Les partitions sont lues par Audiveris, un logiciel libre indépendant de Chantepart ({{
            total()
          }}&nbsp;Mo). Il est téléchargé une seule fois chez ses auteurs, sans rien installer sur votre
          système ; ensuite, tout fonctionne sans connexion et vos partitions ne quittent pas votre
          ordinateur.
        </p>
      }
      <ul>
        @for (model of list(); track model.name) {
          <li>
            <strong>{{ model.name }}</strong>
            <span>{{ model.role }}</span>
            <span class="j6n-muted">{{ model.licence }}</span>
          </li>
        }
      </ul>
      <div class="j6n-row">
        <button type="button" class="j6n-btn" (click)="store.install()">Télécharger</button>
        <button type="button" class="j6n-btn j6n-btn--ghost" (click)="store.unpick()">Pas maintenant</button>
      </div>
      <details>
        <summary>Le téléchargement est bloqué sur ce poste ?</summary>
        <p>Récupérez ces fichiers depuis un autre ordinateur, puis importez-les un par un :</p>
        <ul>
          @for (model of list(); track model.name) {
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
  protected readonly song = computed(() => this.store.need() === 'song');
  protected readonly list = computed(() => (this.song() ? this.store.missing() : this.store.engine()));
  protected readonly total = computed(() =>
    Math.round(this.list().reduce((sum, file) => sum + file.size, 0) / 1e6),
  );
}
