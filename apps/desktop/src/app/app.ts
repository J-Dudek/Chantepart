import { ChangeDetectionStrategy, Component, ElementRef, effect, inject, viewChild } from '@angular/core';
import { I18n } from './core/i18n/i18n';
import { Messages } from './core/messages';
import { Store } from './core/store';
import { Editor } from './features/editor';
import { Home } from './features/home';
import { LibraryScreen } from './features/library';
import { Setup } from './features/setup';
import { SheetScreen } from './features/sheet';
import { Shelve } from './features/shelve';
import { Working } from './features/working';

@Component({
  selector: 'app-root',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Editor, Home, LibraryScreen, Setup, SheetScreen, Shelve, Working],
  template: `
    @switch (store.phase()) {
      @case ('loading') {
        <main class="centre">
          <p class="j6n-muted">{{ t().loading }}</p>
        </main>
      }
      @case ('setup') {
        <app-setup />
      }
      @case ('home') {
        <app-home />
      }
      @case ('library') {
        <app-library />
      }
      @case ('working') {
        <app-working />
      }
      @case ('editor') {
        <app-editor />
      }
      @case ('sheet') {
        <app-sheet />
      }
    }

    @if (store.shelving()) {
      <app-shelve />
    }

    <div class="messages">
      <div role="alert">
        @if (messages.error(); as text) {
          <div class="j6n-alert j6n-alert--danger">
            <p class="j6n-alert__body">{{ text }}</p>
            <button
              type="button"
              class="j6n-close j6n-alert__close"
              [attr.aria-label]="t().close"
              (click)="messages.calm()"
            >
              ×
            </button>
          </div>
        }
      </div>
      <div role="status">
        @if (messages.info(); as text) {
          <div class="j6n-alert j6n-alert--success">
            <p class="j6n-alert__body">{{ text }}</p>
            <button
              type="button"
              class="j6n-close j6n-alert__close"
              [attr.aria-label]="t().close"
              (click)="messages.hush()"
            >
              ×
            </button>
          </div>
        }
      </div>
    </div>

    @if (store.dragging()) {
      <div class="drop" aria-hidden="true">
        <p>{{ t().drop }}</p>
      </div>
    }

    <dialog #dialog class="j6n-modal" aria-labelledby="question" (cancel)="store.answer(false)">
      @if (store.question(); as question) {
        <div class="j6n-modal__header">
          <h2 class="j6n-modal__title" id="question">{{ question.title }}</h2>
        </div>
        <div class="j6n-modal__body">
          <p>{{ question.text }}</p>
        </div>
        <div class="j6n-modal__footer">
          <button type="button" class="j6n-btn j6n-btn--secondary" (click)="store.answer(false)">
            {{ t().cancel }}
          </button>
          <button type="button" class="j6n-btn" (click)="store.answer(true)">{{ question.accept }}</button>
        </div>
      }
    </dialog>
  `,
  styles: `
    /* Chaque écran défile pour lui-même. Un défilement commun pouvait survivre au changement d'écran :
       WebKit ne le ramène pas au début tant que la page glisse, et le menu du haut restait caché. */
    :host {
      display: block;
      height: 100vh;
    }
    .centre {
      display: grid;
      place-items: center;
      height: 100%;
    }
    .messages {
      position: fixed;
      z-index: 20;
      top: var(--j6n-space-4);
      left: 50%;
      width: min(560px, calc(100vw - 32px));
      transform: translateX(-50%);
    }
    .messages .j6n-alert {
      box-shadow: var(--j6n-shadow-md);
      background: var(--j6n-surface);
    }
    .drop {
      position: fixed;
      z-index: 30;
      inset: 0;
      display: grid;
      place-items: center;
      background: color-mix(in oklch, var(--j6n-bg) 85%, transparent);
      outline: 3px dashed var(--j6n-accent);
      outline-offset: -20px;
      font-size: var(--j6n-text-xl);
      font-weight: 600;
    }
  `,
})
export class App {
  protected readonly store = inject(Store);
  protected readonly messages = inject(Messages);
  protected readonly t = inject(I18n).t;
  private readonly dialog = viewChild.required<ElementRef<HTMLDialogElement>>('dialog');

  constructor() {
    void this.store.start();
    effect(() => {
      const dialog = this.dialog().nativeElement;
      if (this.store.question()) {
        dialog.showModal();
      } else if (dialog.open) {
        dialog.close();
      }
    });
    // Les confirmations s'effacent seules, pas les erreurs.
    effect((onCleanup) => {
      if (this.messages.info()) {
        const timer = setTimeout(() => this.messages.hush(), 5000);
        onCleanup(() => clearTimeout(timer));
      }
    });
  }
}
