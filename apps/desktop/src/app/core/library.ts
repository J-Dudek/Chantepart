import { Injectable, computed, inject, signal } from '@angular/core';
import { Backend } from './backend';
import { Engraver } from './engraver';
import { I18n } from './i18n/i18n';
import { Messages } from './messages';
import type { Instrument, Paper, Part, Piece, Player, Shelf } from './model';
import { heading } from './sheet/desk';
import { LAYOUT, Layout } from './sheet/layout';
import { matching } from './voices';

/** Morceaux rangés, et ce qu'on en tire. */
@Injectable({ providedIn: 'root' })
export class Library {
  private readonly backend = inject(Backend);
  private readonly engraver = inject(Engraver);
  private readonly messages = inject(Messages);
  private readonly i18n = inject(I18n);

  readonly folder = signal('');
  readonly pieces = signal<readonly Piece[]>([]);
  /** Musicien qui se sert de l'application, s'il s'est présenté. */
  readonly player = signal<Player | null>(null);
  readonly instruments = signal<readonly Instrument[]>([]);

  readonly search = signal('');
  readonly paper = signal<Paper>(LAYOUT.paper);
  readonly found = computed(() => matching(this.pieces(), this.search()));
  /** Instruments, dans l'ordre où l'on range les parties. */
  readonly order = computed(() => this.instruments().map((i) => i.id));

  private fill({ folder, pieces }: Shelf): void {
    this.folder.set(folder);
    this.pieces.set(pieces);
  }

  async load(): Promise<void> {
    this.fill(await this.backend.openLibrary());
  }

  async chooseFolder(): Promise<void> {
    await this.messages.quietly(async () => {
      const shelf = await this.backend.chooseLibrary();
      if (shelf) {
        this.fill(shelf);
      }
    });
  }

  async setPlayer(player: Player | null): Promise<void> {
    this.player.set(player);
    await this.backend.setPlayer(player).catch((error: unknown) => this.messages.fail(error));
  }

  /** Nom d'un instrument ; celui de la partie s'il est inconnu. */
  name(id: string | null, fallback = ''): string {
    const instrument = this.instruments().find((i) => i.id === id);
    return instrument ? this.i18n.say(instrument.name) : fallback;
  }

  /** Range une partition, et l'annonce. */
  async shelve(title: string, keep: () => Promise<Shelf>): Promise<boolean> {
    let kept = false;
    await this.messages.quietly(async () => {
      this.fill(await keep());
      kept = true;
      this.messages.tell((t) => t.library.kept(title || t.untitled));
    });
    return kept;
  }

  async remove(piece: Piece): Promise<void> {
    const { library, untitled } = this.i18n.t();
    const go = await this.messages.ask({
      title: library.removePiece(piece.title || untitled),
      text: library.removePieceText,
      accept: library.remove,
    });
    if (go) {
      await this.messages.quietly(async () => this.fill(await this.backend.removePiece(piece.file)));
    }
  }

  /** Exporte des parties d'un morceau, désignées par leur rang : un fichier, ou un dossier. */
  async export(piece: Piece, ranks: readonly number[], format: 'pdf' | 'musicXml'): Promise<void> {
    await this.messages.quietly(async () => {
      const { parts, settings } = await this.backend.pieceParts(piece.file);
      const wanted = ranks.flatMap((rank) => parts[rank] ?? []);
      const outputs = [];
      for (const part of wanted) {
        outputs.push({ part, pages: format === 'pdf' ? await this.engrave(part, settings) : [] });
      }
      const name = await this.backend.exportScores(outputs, format, this.paper());
      if (name) {
        this.messages.tell(({ messages }) =>
          outputs.length > 1 ? messages.allReady(outputs.length, name) : messages.ready(name),
        );
      }
    });
  }

  private async engrave(part: Part, settings: unknown): Promise<string[]> {
    const layout = { ...LAYOUT, ...(settings as Partial<Layout> | null), paper: this.paper() };
    return (await this.engraver.pages(part.xml, heading(part), layout)).pages;
  }
}
