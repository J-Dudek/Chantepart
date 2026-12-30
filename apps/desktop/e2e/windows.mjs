// Pilote l'application Windows (compilée avec la fonction « pilotage ») : ouvre une chanson
// et attend sa partition.
// node e2e/windows.mjs Chantepart.exe chanson.wav capture.png
import { chromium } from '@playwright/test';
import { spawn } from 'node:child_process';
import { resolve } from 'node:path';

const [program, song, screenshot] = process.argv.slice(2).map((p) => resolve(p));
const app = spawn(program, [song], { stdio: 'inherit' });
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

async function scenario() {
  const browser = await connect();
  const page = browser.contexts()[0].pages()[0];
  try {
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
    const failure = await page.getByRole('alert').textContent();
    if (failure?.trim()) {
      throw new Error(failure);
    }
    console.log('Correction, accords et reprises en place.');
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
