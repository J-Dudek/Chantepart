import { ChangeDetectionStrategy, Component, computed, inject } from '@angular/core';
import { I18n } from '../core/i18n/i18n';
import { Store } from '../core/store';
import { clock } from '../core/timing';
import { Updates } from '../core/updates';
import { Language } from './language';

@Component({
  selector: 'app-home',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Language],
  template: `
    <main>
      <app-language />
      <header>
        <img src="logo.svg" alt="" width="72" height="72" />
        <h1>Chantepart</h1>
        <p>{{ t().home.tagline }}</p>
      </header>

      @if (!store.picked() && !store.recording() && updates.release(); as release) {
        <section class="notice" aria-labelledby="release">
          <h2 id="release">{{ t().updates.ready(release.version) }}</h2>
          <p>{{ release.automatic ? t().updates.automatic : t().updates.byHand }}</p>
          <div class="actions">
            @if (release.automatic) {
              <button type="button" class="j6n-btn" (click)="store.update()">
                {{ t().updates.install }}
              </button>
            } @else {
              <button type="button" class="j6n-btn" (click)="updates.openDownloads()">
                {{ t().updates.page }}
              </button>
            }
            <button type="button" class="j6n-btn j6n-btn--ghost" (click)="updates.later()">
              {{ t().updates.later }}
            </button>
          </div>
        </section>
      }

      @if (store.interrupted() !== null) {
        <section class="notice" aria-labelledby="interrupted">
          <h2 id="interrupted">{{ t().home.resume(store.interrupted() || t().untitled) }}</h2>
          <p>{{ t().home.resumeText }}</p>
          <div class="actions">
            <button type="button" class="j6n-btn" (click)="store.recover()">{{ t().home.resumeYes }}</button>
            <button type="button" class="j6n-btn j6n-btn--ghost" (click)="store.discard()">
              {{ t().home.resumeNo }}
            </button>
          </div>
        </section>
      }

      @if (store.recording(); as take) {
        <section aria-labelledby="take">
          <h2 id="take">{{ t().home.recording }}</h2>
          <p class="take j6n-mono">{{ clock(take.seconds) }}</p>
          <div
            class="meter"
            role="meter"
            [attr.aria-label]="t().home.micLevel"
            aria-valuemin="0"
            aria-valuemax="100"
            [attr.aria-valuenow]="level()"
          >
            <div [style.width.%]="level()"></div>
          </div>
          <p class="j6n-muted">{{ t().home.micHint }}</p>
          <div class="actions">
            <button type="button" class="j6n-btn" (click)="store.stopRecording(true)">
              {{ t().home.finish }}
            </button>
            <button type="button" class="j6n-btn j6n-btn--secondary" (click)="store.stopRecording(false)">
              {{ t().home.abandon }}
            </button>
          </div>
        </section>
      } @else if (store.picked(); as picked) {
        @if (picked.kind === 'pages') {
          <section aria-labelledby="picked">
            <h2 id="picked">{{ t().home.toRead(store.order().length) }}</h2>
            <ol class="files">
              @for (page of store.order(); track page) {
                <li>
                  <span>{{ picked.names[page] }}</span>
                  @if (store.order().length > 1) {
                    <button
                      type="button"
                      [attr.aria-label]="t().home.forward(picked.names[page]!)"
                      [disabled]="$first"
                      (click)="store.raisePage($index)"
                    >
                      ↑
                    </button>
                    <button
                      type="button"
                      [attr.aria-label]="t().home.remove(picked.names[page]!)"
                      (click)="store.removePage($index)"
                    >
                      ×
                    </button>
                  }
                </li>
              }
            </ol>
            <p class="j6n-muted">{{ t().home.pagesHint }}</p>
            <div class="actions">
              <button type="button" class="j6n-btn" (click)="store.open(false)">{{ t().home.read }}</button>
              <button type="button" class="j6n-btn j6n-btn--secondary" (click)="store.browse('score')">
                {{ t().home.addPages }}
              </button>
              <button type="button" class="j6n-btn j6n-btn--ghost" (click)="store.unpick()">
                {{ t().cancel }}
              </button>
            </div>
          </section>
        } @else {
          <section aria-labelledby="picked">
            <h2 id="picked">{{ picked.names[0] }}</h2>
            <p>{{ t().home.inside }}</p>
            <div class="choices">
              <button type="button" class="choice" (click)="store.open(false)">
                <strong>{{ t().home.wholeSong }}</strong>
                <span>{{ t().home.wholeSongText }}</span>
              </button>
              <button type="button" class="choice" (click)="store.open(true)">
                <strong>{{ t().home.voiceOnly }}</strong>
                <span>{{ t().home.voiceOnlyText }}</span>
              </button>
            </div>
            <button type="button" class="j6n-btn j6n-btn--ghost j6n-btn--sm" (click)="store.unpick()">
              {{ t().home.otherFile }}
            </button>
          </section>
        }
      } @else {
        <div class="choices">
          <section class="j6n-upload" aria-labelledby="song">
            <h2 id="song">{{ t().home.song }}</h2>
            <p>{{ t().home.songText }}</p>
            <button type="button" class="j6n-btn" (click)="store.browse('song')">
              {{ t().home.chooseSong }}
            </button>
            <button type="button" class="j6n-btn j6n-btn--secondary j6n-btn--sm" (click)="store.record()">
              {{ t().home.sing }}
            </button>
            <p class="j6n-upload__hint">{{ t().home.songFormats }}</p>
          </section>
          <section class="j6n-upload" aria-labelledby="score">
            <h2 id="score">{{ t().home.score }}</h2>
            <p>{{ t().home.scoreText }}</p>
            <button type="button" class="j6n-btn" (click)="store.browse('score')">
              {{ t().home.chooseScore }}
            </button>
            <p class="j6n-upload__hint">{{ t().home.scoreFormats }}</p>
            @if (!store.readsScores()) {
              <p class="j6n-upload__hint">{{ t().home.onlyMusicXml }}</p>
            }
          </section>
        </div>
        <p class="project">
          {{ t().home.dropHint }}
          <button type="button" class="j6n-btn j6n-btn--ghost j6n-btn--sm" (click)="store.browse('project')">
            {{ t().home.openProject }}
          </button>
        </p>
        <section class="shelf" aria-labelledby="library">
          <div>
            <h2 id="library">{{ t().library.title }}</h2>
            <p>{{ t().library.tagline }}</p>
          </div>
          <button type="button" class="j6n-btn j6n-btn--secondary" (click)="store.openLibrary()">
            {{ t().library.open }}
          </button>
        </section>
      }

      <footer>
        <p>{{ t().home.legal }}</p>
        <p class="version">
          {{ t().home.version(store.version()) }}
          <button
            type="button"
            class="j6n-btn j6n-btn--ghost j6n-btn--sm"
            [disabled]="updates.looking()"
            (click)="updates.look()"
          >
            {{ t().updates.look }}
          </button>
          <label class="j6n-check">
            <input
              #atLaunch
              type="checkbox"
              [checked]="updates.atLaunch()"
              (change)="updates.remember(atLaunch.checked)"
            />
            {{ t().updates.atLaunch }}
          </label>
        </p>
      </footer>
    </main>
  `,
  styles: `
    :host {
      position: relative;
      display: block;
      height: 100%;
      overflow-y: auto;
    }
    app-language {
      position: absolute;
      top: var(--j6n-space-4);
      right: var(--j6n-space-4);
    }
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
    .notice {
      padding: var(--j6n-space-4) var(--j6n-space-5);
      border-radius: var(--j6n-radius-lg);
      background: var(--j6n-accent-soft);
    }
    .notice h2 {
      margin-top: 0;
    }
    .shelf {
      display: flex;
      flex-wrap: wrap;
      justify-content: space-between;
      align-items: center;
      gap: var(--j6n-space-3) var(--j6n-space-5);
      padding: var(--j6n-space-4) var(--j6n-space-5);
      border: 1px solid var(--j6n-border);
      border-radius: var(--j6n-radius-lg);
    }
    .shelf :is(h2, p) {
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
    .version {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: var(--j6n-space-1) var(--j6n-space-3);
    }
    .version .j6n-check {
      font-size: inherit;
    }
  `,
})
export class Home {
  protected readonly store = inject(Store);
  protected readonly updates = inject(Updates);
  protected readonly t = inject(I18n).t;
  protected readonly clock = clock;
  /** Niveau en décibels ramené de 0 à 100, plus parlant que la crête brute. */
  protected readonly level = computed(() => {
    const peak = this.store.recording()?.peak ?? 0;
    return Math.round(Math.max(0, Math.min(100, 100 + 40 * Math.log10(Math.max(peak, 1e-4)))));
  });
}
