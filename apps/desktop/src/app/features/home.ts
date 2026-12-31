import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { Store } from '../core/store';
import { clock } from '../core/timing';

@Component({
  selector: 'app-home',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <main>
      <header>
        <img src="logo.svg" alt="" width="72" height="72" />
        <h1>Chantepart</h1>
        <p>Un morceau ou une partition, écrits pour votre instrument et votre niveau.</p>
      </header>

      @if (store.interrupted() !== null) {
        <section class="interrupted" aria-labelledby="interrupted">
          <h2 id="interrupted">Reprendre « {{ store.interrupted() || 'Sans titre' }} » ?</h2>
          <p>Chantepart s’est arrêté avant l’enregistrement. Votre travail est intact.</p>
          <div class="actions">
            <button type="button" class="j6n-btn" (click)="store.recover()">Reprendre</button>
            <button type="button" class="j6n-btn j6n-btn--ghost" (click)="store.discard()">Y renoncer</button>
          </div>
        </section>
      }

      @if (store.recording(); as take) {
        <section aria-labelledby="take">
          <h2 id="take">Enregistrement en cours</h2>
          <p class="take j6n-mono">{{ clock(take.seconds) }}</p>
          <div
            class="meter"
            role="meter"
            aria-label="Niveau du micro"
            aria-valuemin="0"
            aria-valuemax="100"
            [attr.aria-valuenow]="level()"
          >
            <div [style.width.%]="level()"></div>
          </div>
          <p class="j6n-muted">
            Chantez ou jouez seul, près du micro. Un bruit de fond régulier ne gêne pas, une musique si.
          </p>
          <div class="actions">
            <button type="button" class="j6n-btn" (click)="store.stopRecording(true)">
              Terminer et écrire la partition
            </button>
            <button type="button" class="j6n-btn j6n-btn--secondary" (click)="store.stopRecording(false)">
              Abandonner
            </button>
          </div>
        </section>
      } @else if (store.picked(); as picked) {
        @if (picked.kind === 'pages') {
          <section aria-labelledby="picked">
            <h2 id="picked">
              {{
                store.order().length === 1 ? 'Partition à lire' : store.order().length + ' fichiers à lire'
              }}
            </h2>
            <ol class="files">
              @for (page of store.order(); track page) {
                <li>
                  <span>{{ picked.names[page] }}</span>
                  @if (store.order().length > 1) {
                    <button
                      type="button"
                      [attr.aria-label]="'Avancer ' + picked.names[page]"
                      [disabled]="$first"
                      (click)="store.raisePage($index)"
                    >
                      ↑
                    </button>
                    <button
                      type="button"
                      [attr.aria-label]="'Retirer ' + picked.names[page]"
                      (click)="store.removePage($index)"
                    >
                      ×
                    </button>
                  }
                </li>
              }
            </ol>
            <p class="j6n-muted">
              Les fichiers forment les pages d’une même partition, dans cet ordre. Comptez une demi-minute par
              page, un peu plus pour une photo.
            </p>
            <div class="actions">
              <button type="button" class="j6n-btn" (click)="store.open(false)">Lire la partition</button>
              <button type="button" class="j6n-btn j6n-btn--secondary" (click)="store.browse('score')">
                Ajouter des pages
              </button>
              <button type="button" class="j6n-btn j6n-btn--ghost" (click)="store.unpick()">Annuler</button>
            </div>
          </section>
        } @else {
          <section aria-labelledby="picked">
            <h2 id="picked">{{ picked.names[0] }}</h2>
            <p>Que contient ce fichier ?</p>
            <div class="choices">
              <button type="button" class="choice" (click)="store.open(false)">
                <strong>Un morceau complet</strong>
                <span>La voix est d’abord séparée des instruments. Comptez quelques minutes.</span>
              </button>
              <button type="button" class="choice" (click)="store.open(true)">
                <strong>Une voix seule</strong>
                <span>Un chant a cappella ou un enregistrement au micro. Quelques secondes suffisent.</span>
              </button>
            </div>
            <button type="button" class="j6n-btn j6n-btn--ghost j6n-btn--sm" (click)="store.unpick()">
              Choisir un autre fichier
            </button>
          </section>
        }
      } @else {
        <div class="choices">
          <section class="j6n-upload" aria-labelledby="song">
            <h2 id="song">Depuis un morceau</h2>
            <p>La mélodie chantée devient une partition.</p>
            <button type="button" class="j6n-btn" (click)="store.browse('song')">Choisir un morceau</button>
            <button type="button" class="j6n-btn j6n-btn--secondary j6n-btn--sm" (click)="store.record()">
              Chanter au micro
            </button>
            <p class="j6n-upload__hint">MP3, WAV, FLAC, OGG, M4A ou AIFF, 15 minutes au plus</p>
          </section>
          <section class="j6n-upload" aria-labelledby="score">
            <h2 id="score">Depuis une partition</h2>
            <p>Un scan ou une photo devient une partition nette, à corriger, transposer et imprimer.</p>
            <button type="button" class="j6n-btn" (click)="store.browse('score')">
              Choisir une partition
            </button>
            <p class="j6n-upload__hint">PDF, JPEG, PNG, TIFF, WebP ou MusicXML, 40 pages au plus</p>
            @if (!store.readsScores()) {
              <p class="j6n-upload__hint">Sur cet ordinateur, seuls les fichiers MusicXML s’ouvrent.</p>
            }
          </section>
        </div>
        <p class="project">
          Glissez vos fichiers n’importe où dans la fenêtre, ou
          <button type="button" class="j6n-btn j6n-btn--ghost j6n-btn--sm" (click)="store.browse('project')">
            ouvrez un projet
          </button>
        </p>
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
      max-width: 760px;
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
      align-content: start;
      justify-items: center;
      gap: var(--j6n-space-3);
      padding: var(--j6n-space-6) var(--j6n-space-5);
    }
    .j6n-upload h2 {
      margin: 0;
    }
    .files {
      display: grid;
      gap: var(--j6n-space-1);
      margin: var(--j6n-space-3) 0;
      padding-left: var(--j6n-space-5);
    }
    .files li::marker {
      color: var(--j6n-text-muted);
    }
    .files span {
      display: inline-block;
      min-width: 0;
      margin-right: var(--j6n-space-3);
      overflow-wrap: anywhere;
    }
    .files button {
      width: 32px;
      height: 32px;
      margin-right: var(--j6n-space-1);
      border: 1px solid var(--j6n-border-interactive);
      border-radius: var(--j6n-radius-sm);
      background: var(--j6n-surface);
      color: var(--j6n-text);
      font: inherit;
      cursor: pointer;
    }
    .files button:disabled {
      opacity: 0.4;
      cursor: default;
    }
    .files button:focus-visible {
      outline: none;
      box-shadow: var(--j6n-ring);
    }
    .j6n-upload p {
      margin: 0;
    }
    .interrupted {
      padding: var(--j6n-space-4) var(--j6n-space-5);
      border-radius: var(--j6n-radius-lg);
      background: var(--j6n-accent-soft);
    }
    .interrupted h2 {
      margin-top: 0;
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
    .take {
      margin: var(--j6n-space-3) 0;
      font-size: var(--j6n-text-2xl);
    }
    .meter {
      height: 10px;
      overflow: hidden;
      border-radius: var(--j6n-radius-sm);
      background: var(--j6n-surface-2);
    }
    .meter div {
      height: 100%;
      background: var(--j6n-accent);
      transition: width 80ms linear;
    }
    .actions,
    .project {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: var(--j6n-space-3);
      margin: 0;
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
  protected readonly clock = clock;
  /** Niveau en décibels ramené de 0 à 100, plus parlant que la crête brute. */
  protected readonly level = computed(() => {
    const peak = this.store.recording()?.peak ?? 0;
    return Math.round(Math.max(0, Math.min(100, 100 + 40 * Math.log10(Math.max(peak, 1e-4)))));
  });
}
