import { ChangeDetectionStrategy, Component, inject } from '@angular/core';
import { I18n } from '../core/i18n/i18n';
import { Library } from '../core/library';
import { Messages } from '../core/messages';
import type { Paper, Piece, Voice } from '../core/model';
import { Store } from '../core/store';
import { VoiceGroup, groups, partFor } from '../core/voices';
import { Language } from './language';

const PAPERS: readonly Paper[] = ['A5', 'Lyre', 'A4', 'Letter'];
const DESKS = [1, 2, 3, 4];

/** Morceaux rangés, et les parties de chacun. */
@Component({
  selector: 'app-library',
  changeDetection: ChangeDetectionStrategy.OnPush,
  imports: [Language],
  templateUrl: './library.html',
  styleUrl: './library.css',
})
export class LibraryScreen {
  protected readonly store = inject(Store);
  protected readonly library = inject(Library);
  protected readonly messages = inject(Messages);
  protected readonly t = inject(I18n).t;
  protected readonly papers = PAPERS;
  protected readonly desks = DESKS;

  protected value(event: Event): string {
    return (event.target as HTMLInputElement | HTMLSelectElement).value;
  }

  protected playInstrument(instrument: string): void {
    void this.library.setPlayer(instrument ? { instrument, desk: null } : null);
  }

  protected playDesk(desk: string): void {
    const player = this.library.player();
    if (player) {
      void this.library.setPlayer({ ...player, desk: desk ? Number(desk) : null });
    }
  }

  protected groups(piece: Piece): VoiceGroup[] {
    return groups(piece.parts, this.library.order(), this.library.player());
  }

  protected authors({ composer, arranger }: Piece): string {
    return [composer, arranger && `arr. ${arranger}`].filter(Boolean).join(' · ');
  }

  protected isMine(piece: Piece, rank: number): boolean {
    const player = this.library.player();
    return !!player && partFor(piece.parts, player) === rank;
  }

  protected label(voice: Voice, rank: number): string {
    return voice.label || this.t().sheet.part(rank + 1);
  }

  protected ranks(group: VoiceGroup): number[] {
    return group.voices.map((v) => v.rank);
  }

  protected all(piece: Piece): number[] {
    return piece.parts.map((_, rank) => rank);
  }
}
