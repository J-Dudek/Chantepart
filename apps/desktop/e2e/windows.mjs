// Pilote la vraie application Windows : ouvre une chanson et attend sa partition.
// node e2e/windows.mjs Chantepart.exe chanson.wav capture.png
import { chromium } from '@playwright/test';
import { spawn } from 'node:child_process';
import { resolve } from 'node:path';

const [program, song, screenshot] = process.argv.slice(2).map((p) => resolve(p));
const app = spawn(program, [song], {
  env: { ...process.env, WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: '--remote-debugging-port=9222' },
  stdio: 'inherit',
});
const closed = new Promise((_, reject) =>
  app.once('exit', (code) => reject(new Error(`L'application s'est fermée (code ${code}).`))),
);
closed.catch(() => undefined);

async function connect() {
  for (let attempt = 0; attempt < 60; attempt++) {
    try {
      return await chromium.connectOverCDP('http://127.0.0.1:9222');
    } catch {
      await new Promise((r) => setTimeout(r, 1000));
    }
  }
  throw new Error('La fenêtre ne répond pas.');
}

async function scenario() {
  const browser = await connect();
  const page = browser.contexts()[0].pages()[0];
  try {
    await page.getByRole('button', { name: /chanson complète/ }).click({ timeout: 30_000 });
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
