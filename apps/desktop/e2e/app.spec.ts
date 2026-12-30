import AxeBuilder from '@axe-core/playwright';
import { Page, expect, test } from '@playwright/test';
import { calls, fakeEngine, openSong } from './engine';

const note = (page: Page, index: number) => page.locator('g.note').nth(index).locator('.notehead');
const current = (page: Page) => page.locator('footer .current');

test('installe les modèles puis arrive à l’accueil', async ({ page }) => {
  await fakeEngine(page, { missing: true });
  await expect(page.getByText('Modèle A')).toBeVisible();
  await page.getByRole('button', { name: 'Télécharger les modèles' }).click();
  await expect(page.getByRole('heading', { name: 'Chantepart' })).toBeVisible();
});

test('montre la progression et permet d’annuler', async ({ page }) => {
  await fakeEngine(page, { hold: true });
  await page.getByRole('button', { name: 'Choisir un fichier' }).click();
  await page.getByRole('button', { name: /morceau complet/ }).click();
  await page.evaluate(() => window.fire('progress', { stage: 'separate', ratio: 0.42 }));
  await expect(page.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '42');
  await page.getByRole('button', { name: 'Annuler' }).click();
  await expect(page.getByRole('button', { name: /morceau complet/ })).toBeVisible();
  await expect(page.getByRole('alert')).toBeEmpty();
});

test('refuse un fichier déposé qui n’est pas un morceau', async ({ page }) => {
  await fakeEngine(page);
  await expect(page.getByRole('heading', { name: 'Chantepart' })).toBeVisible();
  await page.evaluate(() => window.fire('dropped', { name: 'virus.exe', kind: 'unsupported' }));
  await expect(page.getByRole('alert')).toContainText('virus.exe');
});

test('corrige une note à la souris et au clavier, puis annule', async ({ page }) => {
  await openSong(page);
  await note(page, 0).click();
  await expect(current(page)).toHaveText('do 3, noire, mesure 1');
  await page.keyboard.press('ArrowUp');
  await expect(current(page)).toHaveText('do♯ 3, noire, mesure 1');
  await page.keyboard.press('ArrowRight');
  await expect(current(page)).toHaveText('do 3, noire, mesure 1');
  await page.getByRole('combobox', { name: 'Durée' }).selectOption({ label: 'Blanche' });
  await expect(current(page)).toHaveText('do 3, blanche, mesure 1');
  const last = (await calls(page, 'engrave')).at(-1)!.args['score'] as { notes: { pitch: number }[] };
  expect(last.notes).toHaveLength(21);
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Control+z');
  await expect(page.getByRole('button', { name: 'Annuler' })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Rétablir' })).toBeEnabled();
});

test('garde les corrections de chaque niveau', async ({ page }) => {
  await openSong(page);
  await note(page, 0).click();
  await page.keyboard.press('Delete');
  await expect(page.locator('dl')).toContainText('Notes21');
  await page.getByRole('radio', { name: 'Expert' }).check();
  await expect(page.locator('dl')).toContainText('Notes22');
  await page.getByRole('radio', { name: 'Débutant' }).check();
  await expect(page.locator('dl')).toContainText('Notes21');
});

test('les flèches agissent sur la note, pas sur le dernier réglage touché', async ({ page }) => {
  await openSong(page);
  await page.getByRole('radio', { name: 'Expert' }).check();
  await note(page, 0).click();
  await page.keyboard.press('ArrowUp');
  await expect(page.getByRole('radio', { name: 'Expert' })).toBeChecked();
  await expect(current(page)).toHaveText('do♯ 3, noire, mesure 1');
});

test('demande avant d’effacer des corrections', async ({ page }) => {
  await openSong(page);
  await note(page, 0).click();
  await page.keyboard.press('ArrowUp');
  const before = (await calls(page, 'arrange')).length;
  await page.getByRole('button', { name: 'Tempo ×2' }).click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('efface vos corrections');
  await dialog.getByRole('button', { name: 'Annuler' }).click();
  await expect(dialog).toBeHidden();
  expect(await calls(page, 'arrange')).toHaveLength(before);
  await page.getByRole('button', { name: 'Tempo ×2' }).click();
  await dialog.getByRole('button', { name: 'Réécrire' }).click();
  await expect.poll(async () => (await calls(page, 'arrange')).length).toBe(before + 1);
  const options = (await calls(page, 'arrange')).at(-1)!.args['options'];
  expect(options).toMatchObject({ rhythm: { tempo: 240 } });
});

test('propose d’écrire les passages rappés autrement', async ({ page }) => {
  await openSong(page, { rap: true });
  await page.getByLabel('Passages parlés').selectOption({ label: 'En silence' });
  await expect.poll(async () => (await calls(page, 'arrange')).length).toBe(2);
  expect((await calls(page, 'arrange'))[1]!.args['options']).toMatchObject({ spoken: 'rest' });
});

test('suit les instruments à la place de la voix', async ({ page }) => {
  await openSong(page, { rap: true });
  await page.getByLabel('Mélodie suivie').selectOption({ label: 'Les instruments' });
  await expect.poll(async () => (await calls(page, 'arrange')).length).toBe(2);
  expect((await calls(page, 'arrange'))[1]!.args['options']).toMatchObject({ follow: 'instruments' });
  await expect(page.getByLabel('Passages parlés')).toBeHidden();
});

test('exporte des pages gravées au bon format', async ({ page }) => {
  await openSong(page);
  await page.getByRole('button', { name: 'Exporter' }).click();
  await page.getByRole('button', { name: 'PDF, page A5' }).click();
  await expect(page.getByRole('status')).toContainText('est prêt');
  const [call] = await calls(page, 'export_score');
  expect(call!.args['format']).toBe('pdfA5');
  const pages = call!.args['pages'] as string[];
  expect(pages).toHaveLength(1);
  expect(pages[0]).toContain('viewBox="0 0 1480 2100"');
});

test('enregistre, et prévient avant de quitter sans enregistrer', async ({ page }) => {
  await openSong(page);
  await page.getByRole('button', { name: 'Accueil' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Annuler' }).click();
  await page.keyboard.press('Control+s');
  await expect(page.getByRole('status')).toContainText('Projet enregistré');
  await page.getByRole('button', { name: 'Accueil' }).click();
  await expect(page.getByRole('heading', { name: 'Chantepart' })).toBeVisible();
});

test('joue la partition en suivant les notes', async ({ page }) => {
  await openSong(page);
  await page.getByRole('button', { name: 'Écouter' }).click();
  await expect(page.locator('g.note.playing')).toHaveCount(1);
  await page.getByRole('button', { name: 'Arrêter' }).click();
  await expect(page.locator('g.note.playing')).toHaveCount(0);
});

test('un titre piégé reste du texte', async ({ page }) => {
  await openSong(page);
  await page.getByRole('textbox', { name: 'Titre' }).fill('<img src=x onerror="window.pwned=1">');
  await page.getByRole('textbox', { name: 'Titre' }).blur();
  await page.waitForTimeout(300);
  expect(await page.evaluate(() => 'pwned' in window)).toBe(false);
});

for (const scheme of ['light', 'dark'] as const) {
  test(`respecte les règles d’accessibilité (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    await openSong(page);
    await note(page, 0).click();
    const { violations } = await new AxeBuilder({ page }).analyze();
    expect(violations.map((v) => `${v.id} : ${v.nodes.map((n) => n.target).join(', ')}`)).toEqual([]);
  });
}
