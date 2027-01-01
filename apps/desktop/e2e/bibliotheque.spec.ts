import AxeBuilder from '@axe-core/playwright';
import { Page, expect, test } from '@playwright/test';
import type { Piece, Voice } from '../src/app/core/model';
import { calls, fakeEngine, openScore, openSong } from './engine';

const voice = (label: string, instrument: string | null, desk: number | null = null): Voice => ({
  label,
  instrument,
  desk,
  percussion: instrument === null,
});
const PIECES: Piece[] = [
  {
    file: 'Beau Rivage.chantepart',
    title: 'Beau Rivage',
    composer: 'Antoine Bellefeuille',
    arranger: 'Lou Marchal',
    parts: [
      voice('Trompette', 'trompette-sib'),
      voice('Clarinette 1', 'clarinette-sib', 1),
      voice('Clarinette 2', 'clarinette-sib', 2),
      voice('Batterie', null),
    ],
  },
  {
    file: 'Été.chantepart',
    title: 'Été indien',
    composer: 'J. Martin',
    arranger: '',
    parts: [voice('Clarinette', 'clarinette-sib')],
  },
  {
    file: 'Marche.chantepart',
    title: 'Marche des étoiles',
    composer: '',
    arranger: '',
    parts: [voice('Trompette', 'trompette-sib')],
  },
];
const CLARINET = { instrument: 'clarinette-sib', desk: 2 };

async function openLibrary(page: Page, options: Parameters<typeof fakeEngine>[1] = {}) {
  await fakeEngine(page, { library: PIECES, ...options });
  await page.getByRole('button', { name: 'Ouvrir la bibliothèque' }).click();
  await expect(page.getByRole('heading', { name: 'Bibliothèque', level: 1 })).toBeVisible();
}

async function accessible(page: Page) {
  // Une boîte de dialogue qui apparaît est d'abord transparente.
  await page.evaluate(() => Promise.all(document.getAnimations().map((a) => a.finished)));
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(', ')}`)).toEqual([]);
}

test('retrouve un morceau et exporte ses voix', async ({ page }) => {
  await openLibrary(page, { player: CLARINET });
  await page.getByLabel('Chercher un titre ou un auteur').fill('ete');
  await expect(page.locator('.pieces > li')).toHaveCount(1);
  await page.getByLabel('Chercher un titre ou un auteur').fill('marchal');
  await page.getByText('Beau Rivage').click();
  // Les parties du musicien passent devant.
  await expect(page.locator('.group h3').first()).toContainText('Votre instrument');
  await expect(page.locator('.own')).toHaveText('Clarinette 2');
  await accessible(page);

  await page.getByLabel('Format des PDF').selectOption('Lyre');
  await page.getByRole('button', { name: 'Les 2 voix en PDF' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'prêtes' })).toBeVisible();
  const [voices] = await calls(page, 'export_scores');
  expect(voices!.args['paper']).toBe('Lyre');
  const outputs = voices!.args['outputs'] as { part: Voice; pages: string[] }[];
  expect(outputs.map((o) => o.part.label)).toEqual(['Clarinette 1', 'Clarinette 2']);
  expect(outputs.every((o) => o.pages[0]?.includes('<svg'))).toBe(true);

  await page.getByRole('button', { name: 'Batterie en MusicXML' }).click();
  await expect.poll(async () => (await calls(page, 'export_scores')).length).toBe(2);
});

test('ouvre un morceau, puis revient à la bibliothèque', async ({ page }) => {
  await openLibrary(page);
  await page.getByText('Marche des étoiles').click();
  await page.getByRole('button', { name: 'Ouvrir', exact: true }).click();
  await page.locator('g.note').first().waitFor();
  // Il y est déjà rangé : il s'enregistre à sa place.
  await expect(page.getByRole('button', { name: 'Ranger…' })).toBeHidden();
  await page.getByRole('button', { name: '← Bibliothèque' }).click();
  await expect(page.getByRole('heading', { name: 'Bibliothèque', level: 1 })).toBeVisible();
});

test('retire un morceau, après confirmation', async ({ page }) => {
  await openLibrary(page);
  await page.getByText('Été indien').click();
  const remove = page.getByRole('button', { name: 'Retirer de la bibliothèque' });
  await remove.click();
  await page.getByRole('button', { name: 'Annuler' }).click();
  await expect(page.getByText('Morceaux (3)')).toBeVisible();
  await remove.click();
  await page.getByRole('dialog').getByRole('button', { name: 'Retirer' }).click();
  await expect(page.getByText('Morceaux (2)')).toBeVisible();
});

test('range une partition, seule ou avec un morceau connu', async ({ page }) => {
  await openScore(page);
  await page.getByRole('button', { name: 'Ranger…' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog.getByLabel('Où')).toHaveValue('');
  await accessible(page);
  await dialog.getByRole('button', { name: 'Ranger' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'est dans la bibliothèque' })).toBeVisible();
  await expect(page.getByText('Non enregistré')).toBeHidden();
  await expect(page.getByRole('button', { name: 'Ranger…' })).toBeHidden();
  expect((await calls(page, 'shelve_parts'))[0]!.args['into']).toBeNull();
});

test('propose le morceau du même titre', async ({ page }) => {
  await fakeEngine(page, { library: PIECES, files: { kind: 'musicXml', names: ['marche.musicxml'] } });
  await page.getByRole('button', { name: 'Choisir une partition' }).click();
  await page.locator('g.note').first().waitFor();
  await page.getByRole('button', { name: 'Ranger…' }).click();
  await expect(page.getByLabel('Où')).toHaveValue('Marche.chantepart');
});

test('range la partition d’un morceau enregistré', async ({ page }) => {
  await openSong(page);
  await page.getByRole('button', { name: 'Ranger…' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Ranger' }).click();
  await expect.poll(async () => (await calls(page, 'shelve_song')).length).toBe(1);
  await expect(page.getByRole('dialog')).toBeHidden();
});

test('change de dossier', async ({ page }) => {
  await openLibrary(page);
  await expect(page.getByText('/documents/Chantepart')).toBeVisible();
  await page.getByRole('button', { name: 'Changer de dossier…' }).click();
  await expect(page.getByText('/reseau/Fanfare')).toBeVisible();
});

test('remplace une partie corrigée ailleurs', async ({ page }) => {
  await openScore(page);
  const notes = await page.locator('g.note').count();
  await page.getByRole('button', { name: 'Remplacer par un MusicXML corrigé…' }).click();
  await expect(page.getByRole('status').filter({ hasText: 'a été remplacée' })).toBeVisible();
  await expect.poll(async () => page.locator('g.note').count()).not.toBe(notes);
  await expect(page.getByRole('textbox', { name: 'Titre' })).toHaveValue('Marche des étoiles');
  await page.keyboard.press('Control+z');
  await expect.poll(async () => page.locator('g.note').count()).toBe(notes);
});
