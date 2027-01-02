// Installe Chantepart sous Windows, l'ouvre, le fait se mettre à jour lui-même, puis le désinstalle.
// node e2e/installation.mjs setup.exe
//   sans mise à jour ;
// node e2e/installation.mjs ancienne-setup.exe dossier-de-la-suivante capture.png
//   l'ancienne version est compilée avec la fonction « pilotage » (voir scripts/essai-maj.sh).
import { chromium } from '@playwright/test';
import { execFileSync, spawn } from 'node:child_process';
import { createReadStream, existsSync, readFileSync, statSync } from 'node:fs';
import { createServer } from 'node:http';
import { basename, join, resolve } from 'node:path';

const [setup, folder, screenshot] = process.argv.slice(2).map((p) => resolve(p));
const home = join(process.env['LOCALAPPDATA'], 'Chantepart');
const program = join(home, 'chantepart.exe');

const wait = (seconds) => new Promise((r) => setTimeout(r, seconds * 1000));

async function until(what, seconds, test) {
  for (let i = 0; i < seconds; i++) {
    if (await test()) {
      return;
    }
    await wait(1);
  }
  throw new Error(`${what} : rien après ${seconds} s.`);
}

/** Valeur du registre de l'utilisateur, ou une chaîne vide. */
function registry(key, name) {
  try {
    const query = ['query', `HKCU\\Software\\${key}`, ...(name ? ['/v', name] : ['/ve'])];
    return execFileSync('reg', query, { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] })
      .split(/\r?\n/)
      .map((line) => /REG_SZ\s+(.*)$/.exec(line)?.[1])
      .find((value) => value !== undefined)
      .trim();
  } catch {
    return '';
  }
}
const installed = () =>
  registry('Microsoft\\Windows\\CurrentVersion\\Uninstall\\Chantepart', 'DisplayVersion');
const running = () =>
  execFileSync('tasklist', ['/FI', 'IMAGENAME eq chantepart.exe'], { encoding: 'utf8' }).includes(
    'chantepart',
  );

/** Clique sur « Mettre à jour » dans l'application. */
async function update() {
  let page;
  await until('La fenêtre ne répond pas', 60, async () => {
    // Le navigateur répond avant que la page de l'application existe.
    const browser = await chromium.connectOverCDP('http://127.0.0.1:9222').catch(() => undefined);
    page = browser?.contexts()[0]?.pages()[0];
    if (!page) {
      await browser?.close();
    }
    return page !== undefined;
  });
  const button = page.getByRole('button', { name: /^(Mettre à jour|Update)$/ });
  await button.waitFor({ timeout: 30_000 });
  await page.screenshot({ path: screenshot });
  console.log(await page.locator('#release').textContent());
  await button.click();
}

const server = createServer((request, response) => {
  const file = join(folder, basename(new URL(request.url, 'http://localhost').pathname));
  if (existsSync(file)) {
    response.writeHead(200, { 'content-length': statSync(file).size });
    createReadStream(file).pipe(response);
  } else {
    response.writeHead(404).end();
  }
}).listen(8787, '127.0.0.1');

try {
  execFileSync(setup, ['/S']);
  await until('Installation', 60, () => existsSync(program) && installed() !== '');
  console.log(`Version installée : ${installed()}.`);
  const kind = registry('Classes\\.chantepart');
  if (!registry(`Classes\\${kind}\\shell\\open\\command`).includes('chantepart.exe')) {
    throw new Error(`Les projets ne s'ouvrent pas avec l'application (${kind}).`);
  }

  spawn(program, { detached: true, stdio: 'ignore' }).unref();
  if (folder) {
    const wanted = JSON.parse(readFileSync(join(folder, 'versions.json'), 'utf8')).version;
    await update();
    await until('Mise à jour', 180, () => installed() === wanted);
    console.log(`Mise à jour installée : ${installed()}.`);
  }
  await until('Ouverture', 60, running);
  await wait(10);
  if (!running()) {
    throw new Error("L'application s'est fermée.");
  }
  console.log('Application ouverte.');

  execFileSync('taskkill', ['/F', '/T', '/IM', 'chantepart.exe'], { stdio: 'ignore' });
  await wait(2);
  execFileSync(join(home, 'uninstall.exe'), ['/S']);
  await until('Désinstallation', 60, () => !existsSync(program) && installed() === '');
  console.log('Désinstallé.');
  process.exit(0);
} catch (error) {
  console.error(error);
  process.exit(1);
} finally {
  server.close();
}
