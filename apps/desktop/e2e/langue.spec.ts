import AxeBuilder from '@axe-core/playwright';
import { Page, expect, test } from '@playwright/test';
import { en } from '../src/app/core/i18n/en';
import { fr } from '../src/app/core/i18n/fr';
import { calls, fakeEngine, openScore, openSong } from './engine';

const note = (page: Page, index: number) => page.locator('g.note').nth(index).locator('.notehead');
const language = (page: Page) => page.getByRole('combobox', { name: /^(Langue|Language)$/ });

/** Textes d'un dictionnaire, sans ceux qui attendent une valeur. */
const leaves = (words: object): string[] =>
  Object.values(words).flatMap((value: unknown) =>
    typeof value === 'string' ? [value] : typeof value === 'object' && value ? leaves(value) : [],
  );
const ENGLISH = new Set(leaves(en));
const FRENCH = new Set(leaves(fr).filter((text) => !ENGLISH.has(text)));
/** Noms propres aux essais : ils gardent leur langue. */
const TITLES = /Au clair de la lune|Traditionnel|Marche des étoiles|1re Trompette|Modèle P|Français/g;

/** Tout ce qui se lit ou s'entend à l'écran, infobulles et étiquettes comprises. */
const texts = (page: Page) =>
  page.evaluate(() => {
    const found: string[] = [];
    const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
    while (walker.nextNode()) {
      if (!walker.currentNode.parentElement?.closest('script, style, svg')) {
        found.push(walker.currentNode.textContent ?? '');
      }
    }
    for (const element of document.querySelectorAll('*')) {
      for (const name of ['aria-label', 'title', 'placeholder', 'alt', 'label']) {
        found.push(element.getAttribute(name) ?? '');
      }
    }
    return found.map((text) => text.replace(/\s+/g, ' ').trim()).filter(Boolean);
  });

/** Aucun texte français ne reste à l'écran, et il reste accessible. */
async function inEnglish(page: Page) {
  const left = (await texts(page)).filter((text) => {
    const own = text.replace(TITLES, '');
    return FRENCH.has(own) || /[éèêàâçùûîôœ«»]/i.test(own);
  });
  expect(left).toEqual([]);
  const { violations } = await new AxeBuilder({ page }).analyze();
  expect(violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.target).join(', ')}`)).toEqual([]);
}

test('change de langue aussitôt, et la retient', async ({ page }) => {
  await fakeEngine(page);
  await expect(page.getByRole('heading', { name: 'Depuis un morceau' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'fr');
  await language(page).selectOption('English');
  await expect(page.getByRole('heading', { name: 'From a song' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('lang', 'en');
  expect((await calls(page, 'set_language')).map((c) => c.args['lang'])).toEqual(['en']);
  await page.reload();
  await expect(page.getByRole('heading', { name: 'From a song' })).toBeVisible();
  await language(page).selectOption('Français');
  await expect(page.getByRole('heading', { name: 'Depuis un morceau' })).toBeVisible();
});

test('change de langue en plein travail, sans rien perdre', async ({ page }) => {
  await openSong(page);
  await note(page, 0).click();
  await page.keyboard.press('ArrowUp');
  const current = page.locator('footer .current');
  await expect(current).toHaveText('do♯ 3, noire, mesure 1');
  const engraved = (await calls(page, 'engrave')).length;
  await language(page).selectOption('English');
  await expect(current).toHaveText('C♯4, quarter note, measure 1');
  await expect(page.locator('dl')).toContainText('C major');
  // L'en-tête de la partition change aussi de langue.
  await expect.poll(async () => (await calls(page, 'engrave')).length).toBe(engraved + 1);
  await expect(page.getByRole('button', { name: 'Undo' })).toBeEnabled();
});

test('une erreur affichée suit la langue', async ({ page }) => {
  await fakeEngine(page);
  await expect(page.getByRole('heading', { name: 'Chantepart' })).toBeVisible();
  await page.evaluate(() => window.fire('dropped', { names: ['virus.exe'], kind: 'unsupported' }));
  await expect(page.getByRole('alert')).toContainText('n’est ni un morceau');
  await language(page).selectOption('English');
  await expect(page.getByRole('alert')).toContainText('“virus.exe” is not a song');
});

test.describe('sur un ordinateur en anglais', () => {
  test.use({ locale: 'en-US', contextOptions: { reducedMotion: 'reduce' } });

  test('accueil', async ({ page }) => {
    await fakeEngine(page, { interrupted: '', release: { version: '0.2.0', automatic: true } });
    await expect(page.getByRole('heading', { name: 'Version 0.2.0 is available' })).toBeVisible();
    await expect(page.getByRole('heading', { name: 'Resume “Untitled”?' })).toBeVisible();
    await inEnglish(page);
  });

  test('premier lancement', async ({ page }) => {
    await fakeEngine(page, { noEngine: true, files: { kind: 'pages', names: ['a.jpg', 'b.jpg'] } });
    await page.getByRole('button', { name: 'Choose a score' }).click();
    await expect(page.getByRole('heading', { name: '2 files to read' })).toBeVisible();
    await inEnglish(page);
    await page.getByRole('button', { name: 'Read the score' }).click();
    await expect(page.getByText('Reads printed music')).toBeVisible();
    await page.getByText('Are downloads blocked').click();
    await inEnglish(page);
  });

  test('micro, analyse et paroles', async ({ page }) => {
    await fakeEngine(page, { hold: true });
    await page.getByRole('button', { name: 'Sing into the microphone' }).click();
    await expect(page.getByRole('heading', { name: 'Recording' })).toBeVisible();
    await inEnglish(page);
    await page.getByRole('button', { name: 'Cancel the recording' }).click();
    await page.getByRole('button', { name: 'Choose a song' }).click();
    await inEnglish(page);
    await page.getByRole('button', { name: /A full song/ }).click();
    await expect(page.getByText('Getting ready…')).toBeVisible();
    await page.evaluate(() => window.fire('progress', { stage: 'separate', ratio: 0.42 }));
    await expect(page.getByText('Step 2 of 5: Separating the voice')).toBeVisible();
    await expect(page.getByText('42%')).toBeVisible();
    await inEnglish(page);
  });

  test('partition d’un morceau', async ({ page }) => {
    await openSong(page, { loop: true, rap: true });
    await inEnglish(page);
    await note(page, 0).click();
    await page.keyboard.press('Shift+ArrowRight');
    await expect(page.locator('footer .current')).toHaveText('2 notes, measure 1');
    await inEnglish(page);
    await page.keyboard.press('ArrowUp');
    await expect(page.getByRole('button', { name: 'Remove my corrections' })).toBeVisible();
    await page.getByRole('button', { name: 'Export' }).click();
    await page.getByRole('button', { name: /Several instruments/ }).click();
    await expect(page.getByRole('checkbox', { name: 'French horn in F' })).toBeVisible();
    await inEnglish(page);
    await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();
    await page.getByRole('button', { name: 'Find the lyrics' }).click();
    await expect(page.getByRole('dialog')).toContainText('490 MB');
    await inEnglish(page);
    await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();
    await page.getByRole('button', { name: 'Home' }).click();
    await expect(page.getByRole('dialog')).toContainText('Leave this song without saving?');
    await inEnglish(page);
  });

  test('partition importée', async ({ page }) => {
    await openScore(page);
    await expect(page.getByText('3.5 quarter notes instead of 4')).toBeVisible();
    await inEnglish(page);
    await note(page, 7).click();
    await expect(page.locator('footer .current')).toHaveText(
      'quarter note · E5, measure 3 (3.5 quarter notes out of 4)',
    );
    await page.getByRole('button', { name: 'Measure 3 ▾' }).click();
    await inEnglish(page);
    await page.keyboard.press('Escape');
    await page.getByRole('button', { name: 'Transpose or simplify…' }).click();
    await page.getByRole('radio', { name: 'Beginner' }).check();
    await inEnglish(page);
    await page.getByRole('dialog').getByRole('button', { name: 'Cancel' }).click();
    await page.getByText('Page layout').click();
    await expect(page.locator('.tools [role=status]')).toHaveText('1 page, 9 mm staves');
    await inEnglish(page);
    await page.keyboard.press('Control+s');
    await expect(page.getByText('Project saved.')).toBeVisible();
  });
});

test('la bibliothèque en anglais', async ({ page }) => {
  await fakeEngine(page, {
    library: [
      {
        file: 'Marche.chantepart',
        title: 'Marche des étoiles',
        composer: '',
        arranger: '',
        parts: [{ label: '1re Trompette', instrument: 'trompette-sib', desk: 1, percussion: false }],
      },
    ],
    player: { instrument: 'trompette-sib', desk: 1 },
  });
  await language(page).selectOption('English');
  await page.getByRole('button', { name: 'Open the library' }).click();
  await page.locator('summary').click();
  await inEnglish(page);
});
