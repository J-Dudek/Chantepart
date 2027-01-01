import { Page, expect, test } from '@playwright/test';
import { fakeEngine, openScore, openSong } from './engine';

/** Le menu du haut et la barre du bas touchent les bords de la fenêtre, et rien n'en sort. */
async function framed(page: Page) {
  const found = await page.evaluate(() => {
    const box = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();
    const top = document.querySelector('header.top')!;
    return {
      top: box('header.top').top,
      bottom: box('footer').bottom - innerHeight,
      cut: top.scrollWidth - top.clientWidth,
      moved: [scrollX, scrollY, document.querySelector('app-root')!.scrollTop],
    };
  });
  expect(found).toEqual({ top: 0, bottom: 0, cut: 0, moved: [0, 0, 0] });
}

const SIZES = [
  { width: 820, height: 600 },
  { width: 1240, height: 744 },
];
for (const size of SIZES) {
  test(`le menu d’une partition reste en place (${size.width} × ${size.height})`, async ({ page }) => {
    await page.setViewportSize(size);
    await openScore(page);
    await framed(page);
    await page.locator('g.measure').nth(2).locator('g.note').last().click({ force: true });
    await expect(page.locator('app-original .mark')).toBeVisible();
    await framed(page);
    for (const name of ['Agrandir l’original', 'Agrandir l’original', 'Réduire l’original']) {
      await page.getByRole('button', { name }).click();
      await framed(page);
    }
    // La mesure choisie reste sous les yeux, sans vide au bord de la page.
    const places = await page.evaluate(() => {
      const box = (selector: string) => document.querySelector(selector)!.getBoundingClientRect();
      const [view, mark, paper] = [box('app-original .view'), box('.mark'), box('app-original .page')];
      return {
        seen: mark.left >= view.left && mark.right <= view.right && mark.bottom <= view.bottom,
        filled: paper.left <= view.left + 20 && paper.right >= view.right - 20,
      };
    });
    expect(places).toEqual({ seen: true, filled: true });
    await page.keyboard.press('Control+ArrowUp');
    await expect(page.getByText('Non enregistré')).toBeVisible();
    await framed(page);
    await page.getByText('Mise en page', { exact: true }).click();
    await page.locator('app-page-view svg').first().waitFor();
    await framed(page);
    await page.getByRole('button', { name: 'Exporter', exact: true }).click();
    await expect(page.getByRole('button', { name: /^PDF/ }).first()).toBeInViewport();
  });

  test(`le menu d’un morceau reste en place (${size.width} × ${size.height})`, async ({ page }) => {
    await page.setViewportSize(size);
    await openSong(page);
    await page.locator('g.note').last().click({ force: true });
    await framed(page);
  });
}

test('le menu tient en anglais dans la plus petite fenêtre', async ({ page }) => {
  await page.setViewportSize(SIZES[0]!);
  await fakeEngine(page, { files: { kind: 'musicXml', names: ['marche.musicxml'] } });
  await page.getByRole('combobox').first().selectOption('English');
  await page.getByRole('button', { name: 'Choose a score' }).click();
  await page.locator('g.note').first().click({ force: true });
  await page.keyboard.press('Control+ArrowUp');
  await expect(page.getByText('Not saved')).toBeVisible();
  await framed(page);
});

test('le défilement de l’accueil ne suit pas sur l’écran suivant', async ({ page }) => {
  await page.setViewportSize(SIZES[0]!);
  await openScore(page, async () => {
    await page.mouse.move(400, 300);
    await page.mouse.wheel(0, 2000);
    await expect
      .poll(() => page.evaluate(() => document.querySelector('app-home')!.scrollTop))
      .toBeGreaterThan(0);
    // L'écran défile, pas ce qui contient tous les écrans : WebKit y gardait le décalage.
    expect(await page.evaluate(() => document.querySelector('app-root')!.scrollTop)).toBe(0);
  });
  await framed(page);
});
