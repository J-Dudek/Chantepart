import { Injectable, signal } from '@angular/core';

export interface Question {
  title: string;
  text: string;
  accept: string;
  resolve: (answer: boolean) => void;
}

/** Le moteur rend ses erreurs en texte. */
export const message = (error: unknown): string =>
  typeof error === 'string' ? error : error instanceof Error ? error.message : String(error);

/** Ce que l'application dit et demande, quel que soit l'écran. */
@Injectable({ providedIn: 'root' })
export class Messages {
  readonly error = signal('');
  readonly info = signal('');
  readonly question = signal<Question | null>(null);
  /** Une action courte est en cours. */
  readonly busy = signal(false);

  answer(value: boolean): void {
    this.question()?.resolve(value);
    this.question.set(null);
  }

  ask(question: Omit<Question, 'resolve'>): Promise<boolean> {
    this.answer(false);
    return new Promise((resolve) => this.question.set({ ...question, resolve }));
  }

  fail(error: unknown): void {
    this.error.set(message(error));
  }

  /** Exécute une action courte, une seule à la fois. */
  async quietly(task: () => Promise<void>): Promise<void> {
    if (this.busy()) {
      return;
    }
    this.busy.set(true);
    this.error.set('');
    this.info.set('');
    try {
      await task();
    } catch (error) {
      this.fail(error);
    } finally {
      this.busy.set(false);
    }
  }
}
