import { TestBed } from '@angular/core/testing';
import { I18n } from './i18n/i18n';
import { Complaint, Messages, explain } from './messages';

describe('messages', () => {
  it('suit la langue, même une fois l’erreur affichée', () => {
    const [messages, i18n] = [TestBed.inject(Messages), TestBed.inject(I18n)];
    i18n.lang.set('fr');
    messages.fail({ fr: 'Projet illisible', en: 'Unreadable project', cancelled: false });
    expect(messages.error()).toBe('Projet illisible');
    i18n.lang.set('en');
    expect(messages.error()).toBe('Unreadable project');
    messages.fail(new Complaint((t) => t.messages.notEngraved));
    expect(messages.error()).toBe('The score could not be engraved.');
    messages.calm();
    expect(messages.error()).toBe('');
  });

  it('se tait quand l’utilisateur a renoncé', () => {
    expect(explain({ fr: 'Opération annulée.', en: 'Operation cancelled.', cancelled: true })).toBeNull();
  });
});
