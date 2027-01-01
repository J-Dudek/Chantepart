import { Injectable, computed, inject, signal } from '@angular/core';
import { I18n } from './i18n/i18n';
import type { Words } from './i18n/fr';
import type { Failure, Lang } from './model';

/** Message dit dans la langue du moment : il suit un changement de langue. */
export type Phrase = (words: Words, lang: Lang) => string;

export interface Question {
  title: string;
  text: string;
  accept: string;
  resolve: (answer: boolean) => void;
}

/** Erreur née dans l'interface, à expliquer à l'utilisateur. */
export class Complaint extends Error {
  constructor(readonly phrase: Phrase) {
    super('Complaint');
  }
}

const isFailure = (error: unknown): error is Failure =>
  typeof error === 'object' && error !== null && 'cancelled' in error && 'fr' in error && 'en' in error;

/** Ce qu'il y a à dire d'une erreur ; rien si l'utilisateur a lui-même renoncé. */
export function explain(error: unknown): Phrase | null {
  if (isFailure(error)) {
    return error.cancelled ? null : (_, lang) => error[lang];
  }
  if (error instanceof Complaint) {
    return error.phrase;
  }
  const text = error instanceof Error ? error.message : String(error);
  return () => text;
}

/** Ce que l'application dit et demande, quel que soit l'écran. */
@Injectable({ providedIn: 'root' })
export class Messages {
  private readonly i18n = inject(I18n);
  private readonly trouble = signal<Phrase | null>(null);
  private readonly news = signal<Phrase | null>(null);
  readonly error = computed(() => this.say(this.trouble()));
  readonly info = computed(() => this.say(this.news()));
  readonly question = signal<Question | null>(null);
  /** Une action courte est en cours. */
  readonly busy = signal(false);

  private say(phrase: Phrase | null): string {
    return phrase?.(this.i18n.t(), this.i18n.lang()) ?? '';
  }

  answer(value: boolean): void {
    this.question()?.resolve(value);
    this.question.set(null);
  }

  ask(question: Omit<Question, 'resolve'>): Promise<boolean> {
    this.answer(false);
    return new Promise((resolve) => this.question.set({ ...question, resolve }));
  }

  fail(error: unknown): void {
    this.trouble.set(explain(error));
  }

  complain(phrase: Phrase): void {
    this.trouble.set(phrase);
  }

  /** Annonce une réussite. */
  tell(phrase: Phrase): void {
    this.news.set(phrase);
  }

  /** Efface l'erreur affichée. */
  calm(): void {
    this.trouble.set(null);
  }

  /** Efface la dernière annonce. */
  hush(): void {
    this.news.set(null);
  }

  /** Exécute une action courte, une seule à la fois. */
  async quietly(task: () => Promise<void>): Promise<void> {
    if (this.busy()) {
      return;
    }
    this.busy.set(true);
    this.calm();
    this.hush();
    try {
      await task();
    } catch (error) {
      this.fail(error);
    } finally {
      this.busy.set(false);
    }
  }
}
