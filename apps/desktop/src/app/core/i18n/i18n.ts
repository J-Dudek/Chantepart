import { Injectable, computed, effect, signal } from '@angular/core';
import type { Lang, Text } from '../model';
import { en } from './en';
import { type Words, fr } from './fr';

/** Langues proposées, chacune sous son propre nom. */
export const LANGUAGES: readonly { id: Lang; name: string }[] = [
  { id: 'fr', name: 'Français' },
  { id: 'en', name: 'English' },
];

const WORDS: Readonly<Record<Lang, Words>> = { fr, en };

/** Langue de l'interface. Un changement se voit aussitôt, sans rien recharger. */
@Injectable({ providedIn: 'root' })
export class I18n {
  /** Celle du système, jusqu'à ce que le moteur dise laquelle a été choisie. */
  readonly lang = signal<Lang>(/^fr\b/i.test(navigator.language) ? 'fr' : 'en');
  readonly t = computed(() => WORDS[this.lang()]);

  constructor() {
    effect(() => (document.documentElement.lang = this.lang()));
  }

  /** Texte venu du moteur, qui le donne dans chaque langue. */
  say(text: Text): string {
    return text[this.lang()];
  }

  /** Nombre avec la virgule ou le point de la langue. */
  number(value: number, digits = 2): string {
    return value.toLocaleString(this.lang(), { maximumFractionDigits: digits });
  }
}
