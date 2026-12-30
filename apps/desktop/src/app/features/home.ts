import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { Store } from '../core/store';

@Component({
  selector: 'app-home',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <main>
      <header>
        <img src="logo.svg" alt="" width="72" height="72" />
        <h1>Chantepart</h1>
        <p>La mélodie chantée d’un morceau, écrite pour votre instrument.</p>
      </header>

      @if (store.picked(); as picked) {
        <section aria-labelledby="picked">
          <h2 id="picked">{{ picked.name }}</h2>
          <p>Que contient ce fichier ?</p>
          <div class="choices">
            <button type="button" class="choice" (click)="store.open(false)">
              <strong>Une chanson complète</strong>
              <span>La voix est d’abord séparée des instruments. Comptez quelques minutes.</span>
            </button>
            <button type="button" class="choice" (click)="store.open(true)">
              <strong>Une voix seule</strong>
              <span>Un chant a cappella ou un enregistrement au micro. Quelques secondes suffisent.</span>
            </button>
          </div>
          <button type="button" class="j6n-btn j6n-btn--ghost j6n-btn--sm" (click)="store.picked.set(null)">
            Choisir un autre fichier
          </button>
        </section>
      } @else {
        <section class="j6n-upload">
          <p><strong>Glissez un morceau ici</strong></p>
          <button type="button" class="j6n-btn" (click)="store.browse()">Choisir un fichier</button>
          <p class="j6n-upload__hint">
            MP3, WAV, FLAC, OGG, M4A, AIFF ou projet .chantepart, 15 minutes au plus
          </p>
        </section>
      }

      <footer>
        <p>
          Tout se passe sur votre ordinateur. Une partition tirée d’une œuvre protégée est réservée à votre
          usage personnel.
        </p>
        <p>Version {{ store.version() }}</p>
      </footer>
    </main>
  `,
  styles: `
    main {
      display: flex;
      flex-direction: column;
      justify-content: center;
      gap: var(--j6n-space-6);
      min-height: 100%;
      max-width: 640px;
      margin: 0 auto;
      padding: var(--j6n-space-5);
    }
    h1 {
      margin: var(--j6n-space-3) 0 var(--j6n-space-2);
      font-size: var(--j6n-text-2xl);
    }
    h2 {
      font-size: var(--j6n-text-lg);
      overflow-wrap: anywhere;
    }
    .j6n-upload {
      display: grid;
      justify-items: center;
      gap: var(--j6n-space-3);
      padding: var(--j6n-space-7) var(--j6n-space-5);
    }
    .j6n-upload p {
      margin: 0;
    }
    .choices {
      display: grid;
      grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
      gap: var(--j6n-space-3);
      margin: var(--j6n-space-4) 0;
    }
    .choice {
      display: grid;
      align-content: start;
      gap: var(--j6n-space-2);
      padding: var(--j6n-space-5);
      border: 1px solid var(--j6n-border-interactive);
      border-radius: var(--j6n-radius-lg);
      background: var(--j6n-surface);
      color: var(--j6n-text);
      font: inherit;
      text-align: left;
      cursor: pointer;
    }
    .choice:hover {
      border-color: var(--j6n-accent);
      background: var(--j6n-accent-soft);
    }
    .choice:focus-visible {
      outline: none;
      box-shadow: var(--j6n-ring);
    }
    .choice span {
      font-size: var(--j6n-text-sm);
    }
    footer {
      font-size: var(--j6n-text-xs);
      color: var(--j6n-text-muted);
    }
    footer p {
      margin: 0 0 var(--j6n-space-1);
    }
  `,
})
export class Home {
  protected readonly store = inject(Store);
}
