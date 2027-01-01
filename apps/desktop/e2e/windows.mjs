// Pilote l'application Windows (compilée avec la fonction « pilotage ») : ouvre une chanson ou
// une partition imprimée, et s'en sert.
// node e2e/windows.mjs Chantepart.exe chanson.wav|partition.png capture.png
import { chromium } from '@playwright/test';
import { spawn } from 'node:child_process';
import { resolve } from 'node:path';

const [program, file, screenshot] = process.argv.slice(2).map((p) => resolve(p));
const app = spawn(program, [file], { stdio: 'inherit' });
const closed = new Promise((_, reject) =>
  app.once('exit', (code) => reject(new Error(`L'application s'est fermée (code ${code}).`))),
);
closed.catch(() => undefined);

async function connect() {
  let last;
  for (let attempt = 0; attempt < 60; attempt++) {
    try {
      return await chromium.connectOverCDP('http://127.0.0.1:9222');
    } catch (error) {
      last = error;
      await new Promise((r) => setTimeout(r, 1000));
    }
  }
  throw new Error('La fenêtre ne répond pas.', { cause: last });
}

async function check(page) {
  const failure = (await page.getByRole('alert').textContent())?.trim();
  if (failure) {
    throw new Error(failure);
  }
}

/** Du son à la partition. */
async function song(page) {
  await page.getByRole('button', { name: /morceau complet/ }).click({ timeout: 30_000 });
  await page.locator('g.note').first().waitFor({ timeout: 300_000 });
  const notes = await page.locator('g.note').count();
  const error = await page.getByRole('alert').textContent();
  console.log(`Partition affichée : ${notes} notes. ${error?.trim() ?? ''}`);
  if (notes < 10 || error?.trim()) {
    throw new Error('Partition incomplète.');
  }
  await page.getByRole('button', { name: 'Écouter' }).click();
  await page.locator('g.note.playing').first().waitFor({ timeout: 15_000 });
  console.log('Lecture en cours.');
  // Une correction traverse un changement d'instrument, reprises et accords affichés.
  await page.getByRole('button', { name: 'Arrêter' }).click();
  await page.locator('g.note .notehead').nth(2).click();
  await page.keyboard.press('ArrowUp');
  await page.getByRole('button', { name: 'Retirer mes corrections' }).waitFor({ timeout: 15_000 });
  await page.getByLabel('Instrument', { exact: true }).selectOption('saxophone-alto');
  await page.getByLabel('Accords').selectOption('instrument');
  await page.getByText('Barres de reprise').click();
  await page.locator('g.harm').first().waitFor({ timeout: 15_000 });
  await check(page);
  console.log('Correction, accords et reprises en place.');
}

/** Du papier à la partition, moteur de lecture téléchargé au passage. */
async function score(page) {
  await page.getByRole('button', { name: 'Télécharger' }).click({ timeout: 30_000 });
  await page.locator('g.note').first().waitFor({ timeout: 600_000 });
  const title = await page.getByRole('textbox', { name: 'Titre' }).inputValue();
  const notes = await page.locator('g.note').count();
  console.log(`« ${title} » : ${notes} notes.`);
  if (title !== 'Le Retour des hirondelles' || notes !== 71) {
    throw new Error('Partition mal lue.');
  }
  await page.getByRole('img', { name: 'Original, page 1' }).waitFor();
  await page.getByRole('button', { name: 'Écouter' }).click();
  await page.locator('g.note.playing').first().waitFor({ timeout: 15_000 });
  await page.getByRole('button', { name: 'Arrêter' }).click();
  await page.getByText('Mise en page').click();
  await page.locator('app-page-view g.multiRest').first().waitFor({ timeout: 15_000 });
  await check(page);
  console.log('Original, lecture et mise en page en place.');
}

async function scenario() {
  const browser = await connect();
  const page = browser.contexts()[0].pages()[0];
  try {
    // L'application suit la langue de Windows ; la suite de l'essai la veut en français.
    const language = page.getByRole('combobox', { name: /^(Langue|Language)$/ });
    await language.waitFor({ timeout: 30_000 });
    console.log(`Langue au lancement : ${await page.locator('html').getAttribute('lang')}.`);
    await language.selectOption('fr');
    await (/\.(wav|mp3)$/i.test(file) ? song(page) : score(page));
  } finally {
    await page.screenshot({ path: screenshot }).catch(() => undefined);
  }
}

try {
  await Promise.race([scenario(), closed]);
  app.removeAllListeners('exit');
  app.kill();
  process.exit(0);
} catch (error) {
  console.error(error);
  app.kill();
  process.exit(1);
}
