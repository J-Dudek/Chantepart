import { ChangeDetectionStrategy, Component, ElementRef, effect, inject, input } from '@angular/core';
import { I18n } from '../core/i18n/i18n';

/** Pages prêtes à imprimer, l'une sous l'autre. */
@Component({
  selector: 'app-page-view',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: '',
  host: { '[class.landscape]': 'landscape()' },
  styles: `
    :host {
      display: grid;
      justify-items: center;
      gap: var(--j6n-space-5);
      transition: opacity var(--j6n-dur-2);
    }
    :host ::ng-deep svg {
      display: block;
      width: min(100%, 680px);
      height: auto;
      border-radius: var(--j6n-radius-sm);
      background: #fff;
      box-shadow: var(--j6n-shadow-md);
      color: #1b1b1b;
    }
    :host(.landscape) ::ng-deep svg {
      width: min(100%, 960px);
    }
    /* Le dessin de Verovio est lui-même un SVG dans la page. */
    :host ::ng-deep svg svg {
      width: 100%;
      box-shadow: none;
    }
  `,
})
export class PageView {
  readonly pages = input.required<readonly string[]>();
  readonly landscape = input(false);

  constructor() {
    const { t } = inject(I18n);
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    effect(() => {
      const pages = this.pages();
      const { sheet } = t();
      host.replaceChildren(
        ...pages.map((svg, i) => {
          // Analysée comme document à part, jamais comme HTML : aucun script ne peut s'exécuter.
          const page = new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement;
          page.setAttribute('role', 'img');
          page.setAttribute('aria-label', sheet.page(i + 1, pages.length));
          return document.adoptNode(page);
        }),
      );
    });
  }
}
