import { Injectable, inject, signal } from '@angular/core';
import { Backend } from './backend';
import { Messages } from './messages';
import { Release } from './model';

/** Recherche des nouvelles versions de l'application. */
@Injectable({ providedIn: 'root' })
export class Updates {
  private readonly backend = inject(Backend);
  private readonly messages = inject(Messages);

  /** Nouvelle version à proposer. */
  readonly release = signal<Release | null>(null);
  /** La chercher à chaque lancement. */
  readonly atLaunch = signal(true);
  readonly looking = signal(false);

  /** Au lancement : sans connexion, ou sans nouveauté, rien ne s'affiche. */
  async start(atLaunch: boolean): Promise<void> {
    this.atLaunch.set(atLaunch);
    if (atLaunch) {
      this.release.set(await this.backend.findUpdate().catch(() => null));
    }
  }

  /** À la demande : le résultat est toujours dit. */
  async look(): Promise<void> {
    this.messages.calm();
    this.looking.set(true);
    try {
      const release = await this.backend.findUpdate();
      this.release.set(release);
      if (!release) {
        this.messages.tell((t) => t.updates.latest);
      }
    } catch (error) {
      this.messages.fail(error);
    } finally {
      this.looking.set(false);
    }
  }

  async remember(atLaunch: boolean): Promise<void> {
    this.atLaunch.set(atLaunch);
    try {
      await this.backend.setUpdates(atLaunch);
    } catch (error) {
      this.messages.fail(error);
    }
  }

  async openDownloads(): Promise<void> {
    try {
      await this.backend.openDownloads();
    } catch (error) {
      this.messages.fail(error);
    }
  }

  /** Reparlera de cette version au prochain lancement. */
  later(): void {
    this.release.set(null);
  }
}
