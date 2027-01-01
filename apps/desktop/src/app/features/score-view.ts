import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  effect,
  inject,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { Engraver } from '../core/engraver';
import { I18n } from '../core/i18n/i18n';
import { Messages } from '../core/messages';
import { centre, settle } from '../core/scroll';

const SIGNS = 'g.note, g.rest, g.mRest';
/** Distance, en points, où un clic vaut pour le signe voisin. */
const CLOSE = 8;

/** Signe touché, ou à côté des signes. */
export interface Pick {
  id: string | null;
  mode: 'one' | 'range' | 'toggle';
}

/**
 * Partition gravée, cliquable, avec suivi de lecture. Les notes sont désignées par le début de
 * leur identifiant : une note tenue par-dessus une barre est dessinée en plusieurs morceaux.
 */
@Component({
  selector: 'app-score-view',
  changeDetection: ChangeDetectionStrategy.OnPush,
  template: `<div #sheet class="sheet" [class.stale]="rendering()"></div>`,
  // Au clavier, les notes se parcourent avec les flèches (voir l'éditeur).
  host: { '(click)': 'pick($event)' },
  styles: `
    :host {
      display: block;
    }
    .sheet {
      min-height: 200px;
      color: #1b1b1b;
      cursor: default;
      transition: opacity var(--j6n-dur-2);
    }
    .stale {
      opacity: 0.6;
    }
    .sheet ::ng-deep svg {
      display: block;
      width: 100%;
      height: auto;
    }
    .sheet ::ng-deep :is(g.note, g.rest, g.mRest) {
      cursor: pointer;
    }
    .sheet ::ng-deep g.wrong {
      color: #b42318;
      fill: #b42318;
    }
    .sheet ::ng-deep :is(g.note, g.rest, g.mRest):hover,
    .sheet ::ng-deep g.playing {
      color: #2c7a4b;
      fill: #2c7a4b;
    }
    .sheet ::ng-deep g.twin {
      color: #b45309;
      fill: #b45309;
    }
    .sheet ::ng-deep g.selected {
      color: #c2410c;
      fill: #c2410c;
    }
    /* Dans une mesure fausse, déjà rouge, la note choisie passe au bleu. */
    .sheet ::ng-deep g.wrong g.selected {
      color: #1d4ed8;
      fill: #1d4ed8;
    }
  `,
})
export class ScoreView {
  readonly xml = input.required<string>();
  readonly zoom = input(1);
  readonly selected = input<readonly string[]>([]);
  /** Autres notes que touchera la correction. */
  readonly twins = input<readonly string[]>([]);
  /** Notes dont la mesure est fausse. */
  readonly wrong = input<readonly string[]>([]);
  readonly playing = input<string | null>(null);
  /** Note à garder sous les yeux. */
  readonly cursor = input<string | null>(null);
  readonly picked = output<Pick>();

  private readonly messages = inject(Messages);
  private readonly t = inject(I18n).t;
  private readonly engraver = inject(Engraver);
  private readonly sheet = viewChild.required<ElementRef<HTMLElement>>('sheet');
  private readonly width = signal(0);
  private readonly drawn = signal(0);
  protected readonly rendering = signal(false);
  private turn = 0;

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    let timer = 0;
    const observer = new ResizeObserver(([entry]) => {
      window.clearTimeout(timer);
      const width = Math.floor(entry!.contentRect.width);
      timer = window.setTimeout(() => this.width.set(width), this.width() ? 150 : 0);
    });
    observer.observe(host);
    inject(DestroyRef).onDestroy(() => observer.disconnect());

    effect(() => {
      const [xml, width, zoom] = [this.xml(), this.width(), this.zoom()];
      if (xml && width > 100) {
        void this.draw(xml, width, zoom);
      }
    });
    effect(() => {
      this.drawn();
      this.sheet().nativeElement.firstElementChild?.setAttribute('aria-label', this.t().editing.score);
    });
    effect(() => {
      this.drawn();
      this.mark('wrong', this.wrong(), 'g.measure');
    });
    effect(() => {
      this.drawn();
      this.mark('twin', this.twins());
      this.mark('selected', this.selected());
      this.reveal(this.cursor(), 'instant');
    });
    effect(() => {
      this.drawn();
      const note = this.playing();
      this.mark('playing', note === null ? [] : [note]);
      const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
      this.reveal(note, calm ? 'instant' : 'smooth');
    });
  }

  private async draw(xml: string, width: number, zoom: number): Promise<void> {
    const turn = ++this.turn;
    this.rendering.set(true);
    try {
      const svg = await this.engraver.screen(xml, width, zoom);
      if (turn !== this.turn) {
        return;
      }
      // Analysé comme document à part, jamais comme HTML : aucun script ne peut s'exécuter.
      const parsed = new DOMParser().parseFromString(svg, 'image/svg+xml').documentElement;
      parsed.setAttribute('role', 'img');
      const sheet = this.sheet().nativeElement;
      sheet.replaceChildren(document.adoptNode(parsed));
      const panel = sheet.closest('.scroll');
      if (panel) {
        settle(panel);
      }
      this.drawn.update((n) => n + 1);
    } catch (error) {
      this.messages.fail(error);
    } finally {
      if (turn === this.turn) {
        this.rendering.set(false);
      }
    }
  }

  private pieces(id: string): Element[] {
    // Un projet venu d'ailleurs peut porter des identifiants quelconques.
    const safe = CSS.escape(id);
    return [...this.sheet().nativeElement.querySelectorAll(`g[id="${safe}"], g.note[id^="${safe}-"]`)];
  }

  private mark(name: string, ids: readonly string[], around?: string): void {
    const { nativeElement } = this.sheet();
    nativeElement.querySelectorAll(`.${name}`).forEach((e) => e.classList.remove(name));
    ids.forEach((id) =>
      this.pieces(id).forEach((e) => (around ? e.closest(around) : e)?.classList.add(name)),
    );
  }

  /** Amène une note sous les yeux. */
  private reveal(id: string | null, behavior: ScrollBehavior): void {
    const first = id === null ? undefined : this.pieces(id)[0];
    const view = first?.closest('.scroll');
    if (first && view) {
      const [box, frame] = [first.getBoundingClientRect(), view.getBoundingClientRect()];
      if (box.top < frame.top + 40 || box.bottom > frame.bottom - 40) {
        centre(view, first, behavior);
      }
    }
  }

  /** Signe tout proche du clic : une blanche est creuse, et un soupir bien fin. */
  private nearest({ clientX, clientY }: MouseEvent): Element | null {
    let [best, least]: [Element | null, number] = [null, CLOSE];
    for (const sign of this.sheet().nativeElement.querySelectorAll(SIGNS)) {
      const box = (sign.querySelector('.notehead') ?? sign).getBoundingClientRect();
      const distance = Math.hypot(
        Math.max(box.left - clientX, 0, clientX - box.right),
        Math.max(box.top - clientY, 0, clientY - box.bottom),
      );
      if (distance < least) {
        [best, least] = [sign, distance];
      }
    }
    return best;
  }

  protected pick(event: MouseEvent): void {
    // Le clavier agit ensuite sur la partition, et non sur le dernier réglage touché.
    this.sheet().nativeElement.closest<HTMLElement>('.scroll')?.focus({ preventScroll: true });
    const id = ((event.target as Element).closest(SIGNS) ?? this.nearest(event))?.id ?? null;
    const mode = event.shiftKey ? 'range' : event.ctrlKey || event.metaKey ? 'toggle' : 'one';
    this.picked.emit({ id, mode });
  }
}
