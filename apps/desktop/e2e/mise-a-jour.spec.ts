import AxeBuilder from '@axe-core/playwright';
import { expect, test } from '@playwright/test';
import { calls, fakeEngine } from './engine';

const NEWER = { version: '0.2.0', automatic: true };

test('annonce la nouvelle version et l’installe', async ({ page }) => {
  await fakeEngine(page, { release: NEWER });
  await expect(page.getByRole('heading', { name: 'La version 0.2.0 est disponible' })).toBeVisible();
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations.map((v) => v.id)).toEqual([]);
  await page.getByRole('button', { name: 'Mettre à jour' }).click();
  await page.evaluate(() => window.fire('progress', { stage: 'download', ratio: 0.3 }));
  await expect(page.getByRole('heading', { name: 'Téléchargement' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Annuler' })).toBeVisible();
  // Une fois l'installation commencée, elle ne s'arrête plus.
  await page.evaluate(() => window.fire('progress', { stage: 'install', ratio: 1 }));
  await expect(page.getByRole('heading', { name: 'Installation' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Annuler' })).toBeHidden();
});

test('se laisse interrompre, puis remettre à plus tard', async ({ page }) => {
  await fakeEngine(page, { release: NEWER });
  const title = page.getByRole('heading', { name: 'La version 0.2.0 est disponible' });
  await page.getByRole('button', { name: 'Mettre à jour' }).click();
  await page.getByRole('button', { name: 'Annuler' }).click();
  await expect(title).toBeVisible();
  await expect(page.getByRole('alert')).toBeEmpty();
  await page.getByRole('button', { name: 'Plus tard' }).click();
  await expect(title).toBeHidden();
});

test('envoie vers la page de téléchargement quand la version est portable', async ({ page }) => {
  await fakeEngine(page, { release: { ...NEWER, automatic: false } });
  await expect(page.getByText('donnees-chantepart')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Mettre à jour' })).toBeHidden();
  await page.getByRole('button', { name: 'Ouvrir la page de téléchargement' }).click();
  await expect.poll(async () => (await calls(page, 'open_downloads')).length).toBe(1);
});

test('ne dit rien d’une recherche qui échoue au lancement', async ({ page }) => {
  await fakeEngine(page, { release: 'panne' });
  await expect.poll(async () => (await calls(page, 'find_update')).length).toBe(1);
  await expect(page.getByRole('alert')).toBeEmpty();
  await page.getByRole('button', { name: 'Chercher une mise à jour' }).click();
  await expect(page.getByRole('alert')).toContainText('GitHub ne répond pas.');
});

test('ne cherche que si l’utilisateur le veut', async ({ page }) => {
  await fakeEngine(page, { noUpdates: true });
  const choice = page.getByRole('checkbox', { name: 'La chercher à chaque lancement' });
  await expect(choice).not.toBeChecked();
  expect(await calls(page, 'find_update')).toHaveLength(0);
  await page.getByRole('button', { name: 'Chercher une mise à jour' }).click();
  await expect(page.getByRole('status')).toContainText('Vous avez la dernière version.');
  await choice.check();
  await expect.poll(async () => (await calls(page, 'set_updates')).at(-1)?.args['enabled']).toBe(true);
});
