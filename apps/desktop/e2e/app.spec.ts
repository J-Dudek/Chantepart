import AxeBuilder from '@axe-core/playwright';
import { Page, expect, test } from '@playwright/test';
import { calls, fakeEngine, openSong } from './engine';

const note = (page: Page, index: number) => page.locator('g.note').nth(index).locator('.notehead');
const current = (page: Page) => page.locator('footer .current');

test('installe les modèles au premier morceau, pas avant', async ({ page }) => {
  await fakeEngine(page, { missing: true });
  await page.getByRole('button', { name: 'Choisir un morceau' }).click();
  await expect(page.getByText('Modèle A')).toBeVisible();
  await page.getByRole('button', { name: 'Télécharger' }).click();
  await expect(page.getByRole('button', { name: /morceau complet/ })).toBeVisible();
});

test('montre la progression et permet d’annuler', async ({ page }) => {
  await fakeEngine(page, { hold: true });
  await page.getByRole('button', { name: 'Choisir un morceau' }).click();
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
  await page.evaluate(() => window.fire('dropped', { names: ['virus.exe'], kind: 'unsupported' }));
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
  await page.getByRole('combobox', { name: 'Durée' }).selectOption({ label: 'blanche' });
  await expect(current(page)).toHaveText('do 3, blanche, mesure 1');
  await expect(page.locator('dl')).toContainText('Notes21');
  await page.keyboard.press('Control+z');
  await page.keyboard.press('Control+z');
  await expect(page.getByRole('button', { name: 'Annuler' })).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Rétablir' })).toBeEnabled();
});

test('garde les corrections en changeant de niveau, de tempo et d’instrument', async ({ page }) => {
  await openSong(page);
  await note(page, 0).click();
  await page.keyboard.press('Delete');
  await expect(page.locator('dl')).toContainText('Notes21');
  await page.getByRole('radio', { name: 'Expert' }).check();
  await page.getByRole('button', { name: 'Tempo ×2' }).click();
  await page.getByLabel('Instrument', { exact: true }).selectOption('flute');
  await expect.poll(async () => (await calls(page, 'arrange')).length).toBe(4);
  const last = (await calls(page, 'arrange')).at(-1)!.args;
  expect(last['options']).toMatchObject({ instrument: 'flute', level: 'expert', rhythm: { tempo: 240 } });
  expect(last['patches']).toHaveLength(1);
  await expect(page.getByRole('dialog')).toBeHidden();
  // Tout retirer se rattrape.
  await page.getByRole('button', { name: 'Retirer mes corrections' }).click();
  await expect(page.locator('dl')).toContainText('Notes22');
  await page.keyboard.press('Control+z');
  await expect(page.locator('dl')).toContainText('Notes21');
});

test('choisit et corrige plusieurs notes', async ({ page }) => {
  await openSong(page);
  await note(page, 0).click();
  await note(page, 3).click({ modifiers: ['Shift'] });
  await expect(current(page)).toHaveText('4 notes, mesure 1');
  await expect(page.locator('g.note.selected')).toHaveCount(4);
  await note(page, 1).click({ modifiers: ['ControlOrMeta'] });
  await expect(current(page)).toHaveText('3 notes, mesure 1');
  await page.keyboard.press('Shift+ArrowUp');
  const pitches = async () =>
    ((await calls(page, 'amend')).at(-1)!.args['notes'] as { pitch: number }[])
      .slice(0, 5)
      .map((n) => n.pitch);
  await expect.poll(async () => (await calls(page, 'amend')).length).toBe(1);
  expect(await pitches()).toEqual([72, 60, 72, 74, 64]);
  await page.keyboard.press('Control+a');
  await expect(current(page)).toHaveText('22 notes, mesures 1 à 8');
  await page.keyboard.press('Delete');
  await expect(page.locator('dl')).toContainText('Notes0');
  await page.keyboard.press('Control+z');
  await expect(page.locator('dl')).toContainText('Notes22');
});

test('des corrections rapides s’enchaînent sans se perdre', async ({ page }) => {
  await openSong(page);
  await note(page, 0).click();
  for (let i = 0; i < 6; i++) {
    await page.keyboard.press('ArrowUp');
  }
  await expect(current(page)).toHaveText('fa♯ 3, noire, mesure 1');
  await page.keyboard.press('Alt+ArrowRight');
  await page.keyboard.press('Alt+ArrowRight');
  await expect.poll(async () => (await calls(page, 'amend')).length).toBe(8);
  const last = (await calls(page, 'amend')).at(-1)!.args['notes'] as { start: number }[];
  expect(last[0]!.start).toBe(6);
});

test('corrige toutes les boucles d’un coup', async ({ page }) => {
  await openSong(page, { loop: true });
  await note(page, 0).click();
  await page.getByRole('button', { name: 'Toutes les boucles' }).click();
  await expect(page.locator('g.note.twin')).toHaveCount(2);
  await page.keyboard.press('ArrowUp');
  await expect.poll(async () => (await calls(page, 'amend')).length).toBe(1);
  const notes = (await calls(page, 'amend'))[0]!.args['notes'] as { pitch: number }[];
  expect([notes[0]!.pitch, notes[11]!.pitch, notes[1]!.pitch]).toEqual([61, 61, 60]);
  await page.getByRole('button', { name: 'Toutes les boucles' }).click();
  await note(page, 3).click();
  await page.keyboard.press('Delete');
  await note(page, 0).click();
  await note(page, 6).click({ modifiers: ['Shift'] });
  await page.getByRole('button', { name: 'Recopier' }).click();
  await expect(page.getByRole('status')).toContainText('recopié sur 1 autre boucle');
  await expect(page.locator('dl')).toContainText('Notes20');
});

test('écrit les paroles sous les notes', async ({ page }) => {
  await openSong(page);
  await page.getByRole('button', { name: 'Chercher les paroles' }).click();
  await expect(page.getByRole('dialog')).toContainText('490 Mo');
  await page.getByRole('dialog').getByRole('button', { name: 'Télécharger' }).click();
  await expect(page.getByRole('switch', { name: 'Paroles' })).toBeChecked();
  await note(page, 0).click();
  const field = page.getByRole('textbox', { name: 'Parole' });
  await field.fill('Au');
  await field.press('Enter');
  await field.fill('clai-');
  await field.press('Enter');
  await expect.poll(async () => (await calls(page, 'amend')).length).toBe(2);
  await page.keyboard.press('Tab');
  const notes = (await calls(page, 'amend')).at(-1)!.args['notes'] as { lyric?: string }[];
  expect(notes.slice(0, 3).map((n) => n.lyric ?? '')).toEqual(['Au', 'clai-', '']);
  await expect(field).toHaveValue('');
});

test('règle les mesures ternaires, les accords et les reprises', async ({ page }) => {
  await openSong(page);
  await page.getByLabel('Mesure', { exact: true }).selectOption('6/8');
  await expect.poll(async () => (await calls(page, 'arrange')).length).toBe(2);
  expect((await calls(page, 'arrange'))[1]!.args['options']).toMatchObject({
    rhythm: { meter: 2, compound: true },
  });
  await page.getByText('Barres de reprise').click();
  await page.getByLabel('Accords').selectOption({ label: 'Pour piano ou guitare' });
  await expect
    .poll(async () => (await calls(page, 'engrave')).at(-1)!.args['view'])
    .toEqual({ chords: 'concert', repeats: true, lyrics: true });
  expect(await calls(page, 'arrange')).toHaveLength(2);
  // Le bas de la colonne se fait voir sans entraîner toute la fenêtre.
  await page.getByRole('button', { name: 'Reculer la barre' }).scrollIntoViewIfNeeded();
  await expect(page.getByRole('button', { name: 'Exporter' })).toBeInViewport();
  expect(await page.evaluate(() => document.querySelector('app-root')!.scrollTop)).toBe(0);
});

test('exporte tous les pupitres dans le même ton', async ({ page }) => {
  await openSong(page);
  await page.getByRole('button', { name: 'Exporter' }).click();
  await page.getByRole('button', { name: /Plusieurs pupitres/ }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('checkbox', { name: 'Trombone', exact: true }).uncheck();
  await dialog.getByRole('button', { name: 'Exporter 5 PDF' }).click();
  await expect(page.getByRole('status')).toContainText('5 partitions sont prêtes dans « Fanfare »');
  await expect(dialog).toBeHidden();
  const [call] = await calls(page, 'export_parts');
  const parts = call!.args['parts'] as { score: { instrument: string }; pages: string[] }[];
  expect(new Set(parts.map((p) => p.score.instrument)).size).toBe(5);
  expect(parts[0]!.pages[0]).toContain('viewBox="0 0 1700 1198"');
  const options = (await calls(page, 'arrange')).slice(-5).map((c) => c.args['options']);
  expect(options.every((o) => (o as { shift: number }).shift === 2)).toBe(true);
});

test('enregistre au micro puis écrit la partition', async ({ page }) => {
  await fakeEngine(page);
  await page.getByRole('button', { name: 'Chanter au micro' }).click();
  await page.evaluate(() => window.fire('level', { seconds: 3.2, peak: 0.5 }));
  await expect(page.getByText('0:03')).toBeVisible();
  await expect(page.getByRole('meter')).toHaveAttribute('aria-valuenow', '88');
  await page.getByRole('button', { name: /Terminer/ }).click();
  await page.locator('g.note').first().waitFor();
  expect((await calls(page, 'open_picked'))[0]!.args).toEqual({ solo: true, order: [0] });
});

test('répète la sélection en boucle', async ({ page }) => {
  await openSong(page);
  await note(page, 0).click();
  await note(page, 1).click({ modifiers: ['Shift'] });
  await page.getByRole('checkbox', { name: 'Répéter la sélection' }).check();
  await page.getByRole('button', { name: 'Écouter' }).click();
  // Deux noires à 120 durent une seconde : au bout de trois, on y est toujours.
  await page.waitForTimeout(2600);
  await expect(page.getByRole('button', { name: 'Arrêter' })).toBeVisible();
  await expect(page.locator('footer .time')).toContainText('0:00 /');
});

test('les flèches agissent sur la note, pas sur le dernier réglage touché', async ({ page }) => {
  await openSong(page);
  await page.getByRole('radio', { name: 'Expert' }).check();
  await note(page, 0).click();
  await page.keyboard.press('ArrowUp');
  await expect(page.getByRole('radio', { name: 'Expert' })).toBeChecked();
  await expect(current(page)).toHaveText('do♯ 3, noire, mesure 1');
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

for (const [name, format, size] of [
  ['PDF, page A5', 'pdfA5', '1480 2100'],
  ['PDF, page Letter (États-Unis)', 'pdfLetter', '2159 2794'],
] as const) {
  test(`exporte des pages gravées au bon format : ${format}`, async ({ page }) => {
    await openSong(page);
    await page.getByRole('button', { name: 'Exporter' }).click();
    await page.getByRole('button', { name }).click();
    await expect(page.getByRole('status')).toContainText('est prêt');
    const [call] = await calls(page, 'export_score');
    expect(call!.args['format']).toBe(format);
    const pages = call!.args['pages'] as string[];
    expect(pages).toHaveLength(1);
    expect(pages[0]).toContain(`viewBox="0 0 ${size}"`);
  });
}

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
  // La réécoute ne redemande rien ; une autre vitesse, si.
  await page.getByRole('button', { name: 'Écouter' }).click();
  await page.getByRole('button', { name: 'Arrêter' }).click();
  expect(await calls(page, 'perform')).toHaveLength(1);
  await page.getByLabel('Vitesse').selectOption('0.5');
  await page.getByRole('button', { name: 'Écouter' }).click();
  await expect(page.getByRole('button', { name: 'Arrêter' })).toBeVisible();
  expect((await calls(page, 'perform')).map((c) => c.args['speed'])).toEqual([1, 0.5]);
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
    await openSong(page, { loop: true });
    await note(page, 0).click();
    const check = async () => {
      const { violations } = await new AxeBuilder({ page }).analyze();
      expect(violations.map((v) => `${v.id} : ${v.nodes.map((n) => n.target).join(', ')}`)).toEqual([]);
    };
    await check();
    await page.getByRole('button', { name: 'Exporter' }).click();
    await page.getByRole('button', { name: /Plusieurs pupitres/ }).click();
    await expect(page.getByRole('dialog')).toBeVisible();
    await check();
  });
}

test('retrouve l’analyse quand l’interface est rechargée', async ({ page }) => {
  await fakeEngine(page, { pending: true });
  await expect(page.getByRole('heading', { name: 'Partition de « Repris »' })).toBeAttached();
  await expect(page.locator('g.note').first()).toBeVisible();
});

test('propose de reprendre le travail interrompu', async ({ page }) => {
  await fakeEngine(page, { interrupted: 'Hier encore' });
  await expect(page.getByRole('heading', { name: 'Reprendre « Hier encore » ?' })).toBeVisible();
  expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([]);
  // Ouvrir autre chose demande confirmation.
  await page.getByRole('button', { name: 'Choisir un morceau' }).click();
  await expect(page.getByRole('dialog')).toContainText('Renoncer à « Hier encore » ?');
  await page.getByRole('dialog').getByRole('button', { name: 'Annuler' }).click();
  await page.getByRole('button', { name: 'Reprendre' }).click();
  await expect(page.getByLabel('Instrument', { exact: true })).toHaveValue('flute');
});

test('garde une copie de secours de chaque correction', async ({ page }) => {
  await openSong(page);
  await note(page, 0).click();
  await page.keyboard.press('Delete');
  await expect
    .poll(async () => (await calls(page, 'remember')).at(-1)?.args['draft'])
    .toMatchObject({ title: 'Au clair de la lune', patches: [{}] });
});
