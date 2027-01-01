import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  afterRenderEffect,
  effect,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';
import { Backend } from '../core/backend';
import { I18n } from '../core/i18n/i18n';
import { Messages } from '../core/messages';
import { Frame } from '../core/model';
import { centre, settle } from '../core/scroll';

/** Pages de l'original, où la mesure choisie est encadrée. */
@Component({
  selector: 'app-original',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `
    <div class="zoom">
      <button
        type="button"
        [attr.aria-label]="t().sheet.originalSmaller"
        [disabled]="scale() <= 1"
        (click)="scale.set(scale() - 0.5)"
      >
        −
      </button>
      <button
        type="button"
        [attr.aria-label]="t().sheet.originalLarger"
        [disabled]="scale() >= 3"
        (click)="scale.set(scale() + 0.5)"
      >
        +
      </button>
    </div>
    <div #view class="view" tabindex="0" role="region" [attr.aria-label]="t().sheet.original">
      <div [style.width.%]="scale() * 100">
        @for (page of pages(); track page; let rank = $index) {
          <div class="page">
            @if (urls()[page]; as url) {
              <img [src]="url" [alt]="t().sheet.originalPage(rank + 1)" (load)="loaded.set(loaded() + 1)" />
              @if (frame(); as box) {
                @if (box.page === rank) {
                  <span
                    #mark
                    class="mark"
                    [style.left.%]="box.x * 100"
                    [style.top.%]="box.y * 100"
                    [style.width.%]="box.width * 100"
                    [style.height.%]="box.height * 100"
                  ></span>
                }
              }
            }
          </div>
        }
      </div>
    </div>
  `,
  styles: `
    :host {
      position: relative;
      display: block;
      background: var(--j6n-surface-2);
    }
    .view {
      height: 100%;
      overflow: auto;
      padding: var(--j6n-space-3);
    }
    .view:focus-visible {
      outline: none;
      box-shadow: inset var(--j6n-ring);
    }
    .page {
      position: relative;
      margin-bottom: var(--j6n-space-3);
      overflow: hidden;
      border-radius: var(--j6n-radius-sm);
      background: #fff;
      box-shadow: var(--j6n-shadow-md);
    }
    img {
      display: block;
      width: 100%;
      height: auto;
    }
    .mark {
      position: absolute;
      border: 2px solid #c2410c;
      border-radius: var(--j6n-radius-sm);
      box-shadow: 0 0 0 9999px rgb(0 0 0 / 14%);
      pointer-events: none;
    }
    .zoom {
      position: absolute;
      z-index: 1;
      right: var(--j6n-space-5);
      bottom: var(--j6n-space-3);
      display: flex;
      gap: var(--j6n-space-1);
    }
    .zoom button {
      width: 32px;
      height: 32px;
      border: 1px solid var(--j6n-border-interactive);
      border-radius: var(--j6n-radius-sm);
      background: var(--j6n-surface);
      color: var(--j6n-text);
      font: inherit;
      cursor: pointer;
    }
    .zoom button:disabled {
      opacity: 0.4;
      cursor: default;
    }
    .zoom button:focus-visible {
      outline: none;
      box-shadow: var(--j6n-ring);
    }
  `,
})
export class Original {
  /** Rang de chaque page dans l'original. */
  readonly pages = input.required<readonly number[]>();
  readonly frame = input<Frame | null>(null);

  protected readonly t = inject(I18n).t;
  private readonly backend = inject(Backend);
  private readonly messages = inject(Messages);
  private readonly view = viewChild.required<ElementRef<HTMLElement>>('view');
  private readonly mark = viewChild<ElementRef<HTMLElement>>('mark');
  protected readonly urls = signal<Readonly<Record<number, string>>>({});
  protected readonly loaded = signal(0);
  protected readonly scale = signal(1);
  private readonly asked = new Set<number>();
  private closed = false;

  constructor() {
    effect(() => {
      for (const page of this.pages()) {
        if (!this.asked.has(page)) {
          this.asked.add(page);
          void this.load(page);
        }
      }
    });
    afterRenderEffect(() => {
      this.loaded();
      this.scale();
      const view = this.view().nativeElement;
      settle(view);
      const mark = this.mark();
      if (this.frame() && mark) {
        centre(view, mark.nativeElement);
      }
    });
    inject(DestroyRef).onDestroy(() => {
      this.closed = true;
      Object.values(this.urls()).forEach((url) => URL.revokeObjectURL(url));
    });
  }

  private async load(page: number): Promise<void> {
    try {
      const url = URL.createObjectURL(await this.backend.originalPage(page));
      if (this.closed) {
        URL.revokeObjectURL(url);
      } else {
        this.urls.update((urls) => ({ ...urls, [page]: url }));
      }
    } catch (error) {
      this.messages.fail(error);
    }
  }
}
