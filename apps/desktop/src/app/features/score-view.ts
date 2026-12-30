import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  effect,
  inject,
  input,
  signal,
  viewChild,
} from '@angular/core';
import { Engraver } from '../core/engraver';
import { Player } from '../core/player';
import { Store } from '../core/store';

/** Partition gravée, cliquable, avec suivi de lecture. */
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
    .sheet ::ng-deep g.note {
      cursor: pointer;
    }
    .sheet ::ng-deep g.note:hover {
      color: #2c7a4b;
      fill: #2c7a4b;
    }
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
  `,
})
export class ScoreView {
  readonly zoom = input(1);

  private readonly store = inject(Store);
  private readonly player = inject(Player);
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
      const [xml, width, zoom] = [this.store.engraving().xml, this.width(), this.zoom()];
      if (xml && width > 100) {
        void this.draw(xml, width, zoom);
      }
    });
    effect(() => {
      this.drawn();
      const { selection, targets, cursor } = this.store;
      this.mark('twin', targets());
      this.mark('selected', selection());
      this.reveal(cursor());
    });
    effect(() => {
      this.drawn();
      const note = this.player.note();
      this.mark('playing', note === null ? [] : [note]);
      this.reveal(note);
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
      parsed.setAttribute('aria-label', 'Partition');
      this.sheet().nativeElement.replaceChildren(document.importNode(parsed, true));
      this.drawn.update((n) => n + 1);
    } catch (error) {
      this.store.error.set(error instanceof Error ? error.message : String(error));
    } finally {
      if (turn === this.turn) {
        this.rendering.set(false);
      }
    }
  }

  /** Dessins d'une note : plusieurs quand elle est tenue par-dessus une barre. */
  private pieces(id: number): NodeListOf<Element> {
    // Un passage répété n'est écrit qu'une fois.
    const written = this.store.engraving().passes[id] ?? id;
    return this.sheet().nativeElement.querySelectorAll(`g.note[id^="n${written}-"]`);
  }

  private mark(name: string, ids: readonly number[]): void {
    const { nativeElement } = this.sheet();
    nativeElement.querySelectorAll(`.${name}`).forEach((e) => e.classList.remove(name));
    ids.forEach((id) => this.pieces(id).forEach((e) => e.classList.add(name)));
  }

  /** Amène une note sous les yeux. */
  private reveal(id: number | null): void {
    const first = id === null ? undefined : this.pieces(id)[0];
    if (first) {
      const box = first.getBoundingClientRect();
      const view = first.closest('.scroll')?.getBoundingClientRect();
      if (view && (box.top < view.top + 40 || box.bottom > view.bottom - 40)) {
        const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
        first.scrollIntoView({ block: 'center', behavior: calm ? 'auto' : 'smooth' });
      }
    }
  }

  protected pick(event: MouseEvent): void {
    // Le clavier agit ensuite sur la partition, et non sur le dernier réglage touché.
    this.sheet().nativeElement.closest<HTMLElement>('.scroll')?.focus({ preventScroll: true });
    const note = (event.target as Element).closest('g.note');
    const id = note && /^n(\d+)-/.exec(note.id)?.[1];
    const mode = event.shiftKey ? 'range' : event.ctrlKey || event.metaKey ? 'toggle' : 'one';
    // Un clic à côté, touche enfoncée, ne fait pas perdre une longue sélection.
    if (id || mode === 'one') {
      this.store.select(id ? Number(id) : null, mode);
    }
  }
}
