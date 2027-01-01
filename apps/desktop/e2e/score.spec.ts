import AxeBuilder from '@axe-core/playwright';
import { Page, expect, test } from '@playwright/test';
import { calls, fakeEngine, openScore } from './engine';

const note = (page: Page, index: number) => page.locator('g.note').nth(index).locator('.notehead');
const current = (page: Page) => page.locator('footer .current');
/** Dernière copie de secours des parties. */
const kept = async (page: Page) =>
  (await calls(page, 'remember_parts')).at(-1)?.args['parts'] as { xml: string; label: string }[] | undefined;

test('réunit les pages d’une partition, dans l’ordre voulu', async ({ page }) => {
  await fakeEngine(page, { files: { kind: 'pages', names: ['1.jpg', '2.jpg', '3.jpg'] } });
  await page.getByRole('button', { name: 'Choisir une partition' }).click();
  await expect(page.getByRole('heading', { name: '3 fichiers à lire' })).toBeVisible();
  await page.getByRole('button', { name: 'Avancer 3.jpg' }).click();
  await page.getByRole('button', { name: 'Retirer 1.jpg' }).click();
  // Une page de plus vient à la suite.
  await page.evaluate(() =>
    window.fire('dropped', { kind: 'pages', names: ['1.jpg', '2.jpg', '3.jpg', '4.jpg'] }),
  );
  await expect(page.getByRole('listitem')).toHaveText([/3\.jpg/, /2\.jpg/, /4\.jpg/]);
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  await page.getByRole('button', { name: 'Lire la partition' }).click();
  await page.locator('g.note').first().waitFor();
  expect((await calls(page, 'open_picked'))[0]!.args['order']).toEqual([2, 1, 3]);
});

test('installe le moteur de lecture, puis lit la partition', async ({ page }) => {
  await fakeEngine(page, { noEngine: true, files: { kind: 'pages', names: ['marche.pdf'] } });
  await page.getByRole('button', { name: 'Choisir une partition' }).click();
  await page.getByRole('button', { name: 'Lire la partition' }).click();
  await expect(page.getByText('Audiveris', { exact: true })).toBeVisible();
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  await page.getByRole('button', { name: 'Télécharger' }).click();
  await expect(page.locator('g.note').first()).toBeVisible();
});

test('ouvre un MusicXML sans rien installer', async ({ page }) => {
  await fakeEngine(page, { noEngine: true, files: { kind: 'musicXml', names: ['marche.mxl'] } });
  await page.getByRole('button', { name: 'Choisir une partition' }).click();
  await expect(page.locator('g.note').first()).toBeVisible();
});

test('lit la partition donnée au lancement', async ({ page }) => {
  await fakeEngine(page, { atStart: true, files: { kind: 'pages', names: ['marche.pdf'] } });
  await expect(page.locator('g.note').first()).toBeVisible();
});

test('suit la lecture des pages', async ({ page }) => {
  await fakeEngine(page, { hold: true, files: { kind: 'pages', names: ['marche.pdf'] } });
  await page.getByRole('button', { name: 'Choisir une partition' }).click();
  await page.getByRole('button', { name: 'Lire la partition' }).click();
  await page.evaluate(() => window.fire('progress', { stage: 'read', ratio: 0.5 }));
  await expect(page.getByText('Étape 2 sur 4 : Lecture des notes')).toBeVisible();
  await page.getByRole('button', { name: 'Annuler' }).click();
  await expect(page.getByRole('button', { name: 'Lire la partition' })).toBeVisible();
});

test('montre la mesure fausse, à corriger à côté de l’original', async ({ page }) => {
  await openScore(page);
  await expect(page.locator('g.measure.wrong')).toHaveCount(1);
  await expect(page.getByRole('img', { name: 'Original, page 1' })).toBeVisible();
  await page.getByRole('button', { name: /Mesure 3/ }).click();
  await expect(current(page)).toHaveText('blanche · fa 4, mesure 3 (3,5 noires sur 4)');
  await expect(page.locator('app-original .mark')).toBeVisible();
  await page.keyboard.press('ArrowRight');
  await page.keyboard.press('ArrowRight');
  await expect(current(page)).toHaveText('croche · ré 4, mesure 3 (3,5 noires sur 4)');
  await page.keyboard.press('5');
  await expect(current(page)).toHaveText('noire · ré 4, mesure 3');
  await expect(page.locator('g.measure.wrong')).toHaveCount(0);
  await expect(page.getByText('Toutes les mesures ont la bonne durée.')).toBeVisible();
  await expect
    .poll(async () => (await kept(page))?.[0]?.xml)
    .toContain('<type>quarter</type></note></measure>');
  await page.keyboard.press('Control+z');
  await expect(page.locator('g.measure.wrong')).toHaveCount(1);
  await page.keyboard.press('Control+y');
  await expect(page.locator('g.measure.wrong')).toHaveCount(0);
});

test('corrige hauteur, altération, notes et silences', async ({ page }) => {
  await openScore(page);
  await note(page, 0).click();
  await page.keyboard.press('ArrowUp');
  await expect(current(page)).toHaveText('noire · ré 4, mesure 1');
  await page.keyboard.press('Control+ArrowDown');
  await page.getByRole('button', { name: 'dièse' }).click();
  await expect(current(page)).toHaveText('noire · ré dièse 3, mesure 1');
  await page.keyboard.press('Delete');
  await expect(current(page)).toHaveText('soupir, mesure 1');
  await page.getByRole('button', { name: 'Note', exact: true }).click();
  await expect(current(page)).toContainText('mesure 1 (5 noires sur 4)');
  await page.keyboard.press('Delete');
  await page.getByRole('button', { name: 'Retirer', exact: true }).click();
  await expect(page.locator('g.measure.wrong')).toHaveCount(1);
});

test('change l’armure et les mesures', async ({ page }) => {
  await openScore(page);
  await note(page, 1).click();
  await expect(current(page)).toHaveText('noire · fa 4, mesure 1');
  await page.getByRole('button', { name: 'Mesure 1 ▾' }).click();
  await page.getByLabel('Armure à partir d’ici').selectOption({ label: '1 dièse' });
  await expect(current(page)).toHaveText('noire · fa dièse 4, mesure 1');
  await expect(page.locator('g.keySig').first()).toBeAttached();
  await page.getByRole('button', { name: 'Ajouter une mesure après' }).click();
  await expect(current(page)).toHaveText('pause, mesure 2');
  await page.getByRole('button', { name: 'Retirer cette mesure' }).click();
  await expect(current(page)).toHaveText('noire · la 3, mesure 2');
});

test('compte les mesures de silence', async ({ page }) => {
  await openScore(page);
  await page.locator('g.mRest').first().click();
  await expect(current(page)).toHaveText('pause, mesure 4');
  await page.getByRole('button', { name: 'Mesure 4 ▾' }).click();
  await page.getByLabel('Mesures de silence à compter').fill('8');
  await page.getByLabel('Mesures de silence à compter').press('Enter');
  await expect(page.locator('g.mRest')).toHaveCount(8);
});

test('fait une version pour un autre instrument et un autre niveau', async ({ page }) => {
  await openScore(page);
  await page.getByRole('button', { name: 'Transposer ou simplifier…' }).click();
  await page.getByLabel('Pour', { exact: true }).selectOption('saxophone-alto');
  await page.getByRole('radio', { name: 'Débutant' }).check();
  await page.getByRole('button', { name: 'Créer' }).click();
  await expect(page.getByLabel('Nom de la partie')).toHaveValue('saxophone-alto, beginner');
  expect((await calls(page, 'version'))[0]!.args['wish']).toEqual({
    instrument: 'saxophone-alto',
    level: 'beginner',
    octave: 0,
    keepKey: true,
  });
  const parts = page.getByRole('navigation', { name: 'Choisir une partie' }).getByRole('button');
  await expect(parts).toHaveCount(3);
  await page.getByRole('button', { name: 'Retirer cette partie' }).click();
  await expect(parts).toHaveCount(2);
});

test('demande l’instrument d’une partie qui ne le dit pas', async ({ page }) => {
  await openScore(page);
  await page.getByRole('button', { name: 'Tuba' }).click();
  await expect(page.getByRole('button', { name: 'Transposer ou simplifier…' })).toBeDisabled();
  await page.getByLabel('Écrite pour').selectOption('tuba');
  await expect(page.getByRole('button', { name: 'Transposer ou simplifier…' })).toBeEnabled();
});

test('le titre corrigé vaut pour toutes les parties', async ({ page }) => {
  await openScore(page);
  await page.getByRole('textbox', { name: 'Titre' }).fill('Marche <des> comètes');
  await page.getByRole('textbox', { name: 'Titre' }).blur();
  await page.getByRole('button', { name: 'Tuba' }).click();
  await expect(page.getByRole('textbox', { name: 'Titre' })).toHaveValue('Marche <des> comètes');
});

test('met en page et exporte en PDF', async ({ page }) => {
  await openScore(page);
  await page.getByText('Mise en page').click();
  const sheets = page.locator('app-page-view > svg');
  await expect(sheets).toHaveCount(1);
  await expect(sheets).toContainText('Marche des étoiles');
  // Trois mesures de silence n'en font qu'une.
  await expect(sheets.locator('g.multiRest')).toHaveCount(1);
  await expect(page.locator('.tools [role=status]')).toHaveText('1 page, portées de 9 mm');
  await page.getByLabel('Papier').selectOption('Letter');
  await expect(sheets).toHaveAttribute('viewBox', '0 0 2159 2794');
  await page.getByLabel('Papier').selectOption('Lyre');
  await expect(sheets).toHaveAttribute('viewBox', '0 0 2100 1480');
  await page.getByLabel('Mesures par ligne').selectOption('2');
  await page.getByLabel('Portées').selectOption('8');
  await expect(page.locator('.tools [role=status]')).toContainText('portées de 8 mm');
  await page.getByRole('button', { name: 'Tout sur une page' }).click();
  await expect(page.getByLabel('Mesures par ligne')).toBeHidden();
  await page.getByRole('button', { name: 'Exporter' }).click();
  await page.getByRole('button', { name: 'PDF, A5 couché, pour lyre' }).first().click();
  await expect(page.getByRole('status').filter({ hasText: 'est prêt' })).toBeVisible();
  const [call] = await calls(page, 'export_scores');
  expect(call!.args).toMatchObject({ format: 'pdf', paper: 'Lyre' });
  const [output] = call!.args['outputs'] as { pages: string[] }[];
  expect(output!.pages[0]).toContain('1re Trompette');
});

test('exporte toutes les parties dans un dossier', async ({ page }) => {
  await openScore(page);
  await page.getByRole('button', { name: 'Exporter' }).click();
  await page.getByRole('button', { name: 'Les 2 parties en PDF, page A5' }).click();
  await expect(page.getByRole('status').filter({ hasText: '2 partitions' })).toBeVisible();
  const outputs = (await calls(page, 'export_scores'))[0]!.args['outputs'] as { pages: string[] }[];
  expect(outputs.map((o) => o.pages.length)).toEqual([1, 1]);
});

test('joue la partie depuis la note choisie', async ({ page }) => {
  await openScore(page);
  // Une blanche est creuse : le clic tombe sur la portée, et vaut pour la note.
  const box = (await note(page, 2).boundingBox())!;
  await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
  await expect(current(page)).toHaveText('blanche · sol 3, mesure 1');
  await page.keyboard.press('Space');
  await expect(page.locator('g.note.playing')).toHaveCount(1);
  await expect(page.locator('footer .time')).toHaveText('0:02');
  await page.getByRole('button', { name: 'Arrêter' }).click();
  await expect(page.locator('g.note.playing')).toHaveCount(0);
});

test('enregistre, et prévient avant de quitter', async ({ page }) => {
  await openScore(page);
  await page.getByRole('button', { name: 'Accueil' }).click();
  await expect(page.getByRole('dialog')).toContainText('Quitter cette partition');
  await page.getByRole('dialog').getByRole('button', { name: 'Annuler' }).click();
  await page.keyboard.press('Control+s');
  await expect(page.getByText('Projet enregistré.')).toBeVisible();
  await page.getByRole('button', { name: 'Accueil' }).click();
  await expect(page.getByRole('heading', { name: 'Depuis une partition' })).toBeVisible();
});

for (const scheme of ['light', 'dark'] as const) {
  test(`respecte les règles d’accessibilité (${scheme})`, async ({ page }) => {
    await page.emulateMedia({ colorScheme: scheme, reducedMotion: 'reduce' });
    const check = async () => {
      const { violations } = await new AxeBuilder({ page }).analyze();
      expect(violations.map((v) => `${v.id} : ${v.nodes.map((n) => n.target).join(', ')}`)).toEqual([]);
    };
    await openScore(page);
    await note(page, 7).click();
    await check();
    await page.getByRole('button', { name: 'Mesure 3 ▾' }).click();
    await check();
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Transposer ou simplifier…' }).click();
    await check();
    await page.getByRole('dialog').getByRole('button', { name: 'Annuler' }).click();
    await page.getByText('Mise en page').click();
    await expect(page.locator('app-page-view > svg')).toHaveCount(1);
    await check();
  });
}
