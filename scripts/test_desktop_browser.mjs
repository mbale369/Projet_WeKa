// Browser UI -> explicit test transport -> real Rust desktop service on fixtures.
// No downloaded browser, no personal profile, no sandbox weakening.
import { createRequire } from 'node:module';
import { homedir } from 'node:os';
import path from 'node:path';
import fs from 'node:fs';
import assert from 'node:assert/strict';
import { createHash, randomUUID } from 'node:crypto';
const require = createRequire(import.meta.url);
const { chromium } = require(path.join(homedir(), '.cache/codex-runtimes/codex-primary-runtime/dependencies/node/node_modules/playwright'));
const baseURL = process.env.WEKA_TEST_URL, token = process.env.WEKA_TEST_TOKEN, root = process.env.WEKA_TEST_ROOT;
assert(baseURL?.startsWith('http://127.0.0.1:') && root && token, 'Explicit isolated test configuration required');
const browser = await chromium.launch({ executablePath: '/usr/bin/google-chrome', headless: true, chromiumSandbox: true });
const results = [], errors = [], accessibility = [];
let activePage;
function luminance(value) {
  let rgb;
  if (value.startsWith('#')) { let hex = value.slice(1); if (hex.length === 3) hex = hex.split('').map((c) => c + c).join(''); rgb = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255); }
  else { const values = value.match(/[\d.]+/g).map(Number); rgb = value.startsWith('color(') ? values.slice(0, 3) : values.slice(0, 3).map((v) => v / 255); }
  const linear = rgb.map((v) => v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
  return .2126 * linear[0] + .7152 * linear[1] + .0722 * linear[2];
}
function contrast(a, b) { const x = luminance(a), y = luminance(b); return (Math.max(x, y) + .05) / (Math.min(x, y) + .05); }
async function setup(context) {
  await context.addInitScript(({ token }) => {
    Object.defineProperty(globalThis, 'isTauri', { value: true });
    window.__TAURI_INTERNALS__ = { invoke: async (command, args) => {
      if (command !== 'desktop_call') throw new Error('Unapproved test command');
      const response = await fetch('/_rpc', { method: 'POST', headers: { 'Content-Type': 'application/json', 'X-WeKa-Test': token }, body: JSON.stringify(args.request) });
      const payload = await response.json();
      if (!payload.ok) throw payload.error;
      return payload.data;
    } };
  }, { token });
}
async function ready(page) { await page.getByRole('button', { name: 'Projet Atlas', exact: true }).waitFor(); await page.getByRole('button', { name: 'Actualiser', exact: true }).waitFor({ state: 'visible' }); await page.waitForFunction(() => !document.querySelector('.task-status')); }
async function nav(page, name) {
  const button = page.getByRole('button', { name, exact: true });
  if (!await button.isVisible()) await page.getByRole('button', { name: 'Navigation', exact: true }).click();
  await button.click();
}
try {
  for (const width of [480, 768, 1024, 1100, 1366]) {
    const height = width === 480 ? 640 : width >= 1100 ? 750 : 900;
    const context = await browser.newContext({ viewport: { width, height }, deviceScaleFactor: width === 1024 ? 2 : 1, reducedMotion: 'reduce', locale: 'fr-FR', colorScheme: 'light' });
    await setup(context);
    const page = await context.newPage(); activePage = page; page.setDefaultTimeout(10000); page.on('pageerror', (e) => errors.push(e.message)); page.on('console', (m) => { if (m.type() === 'error') errors.push(m.text()); });
    await page.goto(baseURL); await ready(page);
    await page.getByRole('button', { name: 'Vérifier tous les projets', exact: true }).click(); await page.waitForFunction(() => !document.querySelector('.task-status'));
    assert(await page.getByText('Recette sur données synthétiques — pas vos projets réels', { exact: true }).isVisible());
    if (width === 480) {
      // A new catalogue follows the computer, also when its mode changes while WeKa is open.
      const mode = () => page.evaluate(() => `${document.documentElement.lang}/${document.documentElement.dataset.theme}`);
      assert.equal(await mode(), 'fr/light');
      await page.emulateMedia({ colorScheme: 'dark' }); await page.waitForFunction(() => document.documentElement.dataset.theme === 'dark');
      results.push({ workflow: 'computer language and mode', observed: 'fr/light then dark without restart' });
    }
    for (const theme of ['dark', 'light']) {
      await nav(page, 'Réglages'); await page.getByRole('combobox', { name: 'Mode', exact: true }).selectOption(theme);
      await page.waitForFunction((theme) => document.documentElement.dataset.theme === theme && !document.querySelector('.task-status'), theme);
      await nav(page, 'Accueil');
      await page.evaluate(() => window.scrollTo(0, 0));
      await page.waitForFunction(() => window.scrollY === 0);
      assert(Math.abs((await page.locator('.topbar').boundingBox()).y) <= 1, 'Header must be at the viewport top');
      const bounds = await page.evaluate(() => ({ scroll: document.documentElement.scrollWidth, viewport: innerWidth, body: document.body.scrollWidth }));
      assert(bounds.scroll <= bounds.viewport + 1 && bounds.body <= bounds.viewport + 1, `Horizontal overflow at ${width}/${theme}`);
      assert(await page.getByRole('button', { name: 'Tout sauvegarder', exact: true }).isVisible());
      const colors = await page.evaluate(() => {
        const root = getComputedStyle(document.documentElement), button = getComputedStyle(document.querySelector('.button-primary')), input = document.querySelector('.search input');
        return { text: root.color, background: root.backgroundColor, muted: root.getPropertyValue('--text-muted').trim(), surface: root.getPropertyValue('--surface').trim(), buttonText: button.color, buttonBackground: button.backgroundColor, inputBackground: getComputedStyle(input).backgroundColor, inputBorder: getComputedStyle(input).borderTopColor, placeholder: getComputedStyle(input, '::placeholder').color };
      });
      const ratios = { text: contrast(colors.text, colors.background), muted: contrast(colors.muted, colors.surface), button: contrast(colors.buttonText, colors.buttonBackground), placeholder: contrast(colors.placeholder, colors.inputBackground), controlBorder: contrast(colors.inputBorder, colors.inputBackground) };
      assert(ratios.text >= 4.5 && ratios.muted >= 4.5 && ratios.button >= 4.5 && ratios.placeholder >= 4.5 && ratios.controlBorder >= 3, `Contrast thresholds not met at ${width}/${theme}: ${JSON.stringify(ratios)}`);
      const statuses = await page.evaluate(() => { const css = getComputedStyle(document.documentElement); return ['--success', '--warning', '--danger', '--titanium'].map((name) => [name, css.getPropertyValue(name).trim(), css.getPropertyValue('--surface-alt').trim()]); });
      for (const [name, color, surface] of statuses) assert(contrast(color, surface) >= 4.5, `Status contrast ${name}/${theme}: ${contrast(color, surface)}`);
      const blue = await page.evaluate(() => {
        // Titanium (#ADB8C1) is a grey: only clearly saturated blues are refused.
        const found = new Set();
        for (const el of document.querySelectorAll('*')) { const css = getComputedStyle(el); for (const key of ['color', 'backgroundColor', 'borderTopColor', 'fill', 'stroke', 'outlineColor']) {
          const [r, g, b, a = 1] = (css[key].match(/^rgba?\((.*)\)/)?.[1] ?? '').split(',').map(Number);
          if (a > 0 && b > r + 25 && b > g + 12) found.add(`${el.tagName}.${key}:${css[key]}`);
        } } return [...found];
      });
      assert.deepEqual(blue, [], `Blue remains at ${width}/${theme}`);
      await page.screenshot({ path: path.join(root, `overview-${width}-${theme}.png`), fullPage: true });
      await page.keyboard.press('Tab');
      const focusVisible = await page.evaluate(() => { const el = document.activeElement; return el instanceof HTMLElement && el.matches(':focus-visible') && parseFloat(getComputedStyle(el).outlineWidth) >= 2; });
      assert(focusVisible, 'Keyboard focus must remain visible');
      results.push({ width, height, theme, horizontalOverflow: false, essentialActions: 'visible', highDpi: width === 1024, contrast: ratios, focusVisible });
    }
    await nav(page, 'Réglages'); await page.getByRole('combobox', { name: 'Mode', exact: true }).selectOption('dark'); await page.waitForFunction(() => !document.querySelector('.task-status'));
    await context.close();
  }
  const context = await browser.newContext({ viewport: { width: 1366, height: 900 }, reducedMotion: 'reduce', locale: 'fr-FR' }); await setup(context);
  const page = await context.newPage(); activePage = page; page.setDefaultTimeout(10000); page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(baseURL); await ready(page);
  const dictionaries = Object.fromEntries(['fr', 'en'].map((lang) => [lang, JSON.parse(fs.readFileSync(path.resolve(`apps/desktop/src/i18n/${lang}.json`), 'utf8'))]));
  let current = dictionaries.fr;
  for (const language of ['en', 'fr']) {
    await nav(page, current.nav.settings);
    await page.getByRole('combobox', { name: current.language, exact: true }).selectOption(language);
    await page.waitForFunction((lang) => document.documentElement.lang === lang && !document.querySelector('.task-status'), language);
    current = dictionaries[language];
    // 683 logical pixels models reflow at 1366/200%; it is NOT browser/native zoom.
    for (const width of [480, 683]) {
      await page.setViewportSize({ width, height: 750 });
      for (const route of ['overview', 'projects', 'history', 'storage', 'mcp', 'settings']) {
        if (route === 'mcp') await nav(page, current.nav.settings);
        await nav(page, current.nav[route]);
        await page.waitForFunction(() => !document.querySelector('.task-status'));
        const observed = await page.evaluate(() => ({
          overflow: document.documentElement.scrollWidth > innerWidth + 1,
          unlabelled: [...document.querySelectorAll('main input,main select,main textarea')].filter((el) => !el.labels?.length && !el.getAttribute('aria-label') && !el.getAttribute('aria-labelledby')).length,
          motion: getComputedStyle(document.querySelector('main')).animationName,
        }));
        assert(!observed.overflow, `Reflow overflow: ${language}/${width}/${route}`);
        assert.equal(observed.unlabelled, 0, `Unlabelled controls: ${route}`);
        assert.equal(observed.motion, 'none');
        accessibility.push({ language, width, route, ...observed });
      }
      await nav(page, current.nav.projects);
      await page.getByRole('button', { name: current.add, exact: true }).click();
      await page.getByRole('dialog').waitFor();
      for (let step = 0; step < 9; step++) {
        await page.keyboard.press(step % 2 ? 'Shift+Tab' : 'Tab');
        assert(await page.evaluate(() => !!document.activeElement?.closest('[role=dialog]')), 'Dialog must retain keyboard focus');
      }
      await page.keyboard.press('Escape');
      await page.getByRole('dialog').waitFor({ state: 'hidden' });
      // Focus returns just after the dialog disappears; a loaded computer shows the gap.
      const opener = await page.getByRole('button', { name: current.add, exact: true }).elementHandle();
      await page.waitForFunction((el) => el === document.activeElement, opener, { timeout: 2000 }).catch(() => assert.fail('Dialog must restore opener focus'));
      await page.getByRole('link', { name: current.skipContent, exact: true }).focus();
      assert(await page.getByRole('link', { name: current.skipContent, exact: true }).isVisible());
      await page.keyboard.press('Enter');
      assert(await page.getByRole('main').evaluate((el) => el === document.activeElement));
    }
  }
  await page.setViewportSize({ width: 1366, height: 900 });
  await nav(page, 'Accueil');
  await page.getByRole('button', { name: 'Projet Atlas', exact: true }).click(); await page.getByRole('tab', { name: 'Changements', exact: true }).waitFor(); await page.waitForFunction(() => !document.querySelector('.task-status'));
  await page.getByRole('tab', { name: 'Changements', exact: true }).focus(); await page.keyboard.press('ArrowRight');
  assert.equal(await page.getByRole('tab', { name: 'Sauvegardes', exact: true }).getAttribute('aria-selected'), 'true');
  await page.keyboard.press('ArrowLeft');
  await page.getByRole('button', { name: /model.txt/ }).first().click(); await page.waitForFunction(() => !document.querySelector('.task-status'));
  assert((await page.locator('pre.diff').innerText()).includes('+version two'));
  await page.getByRole('tab', { name: 'Sauvegardes', exact: true }).click(); await page.getByRole('button', { name: 'Restaurer', exact: true }).first().click();
  await page.getByLabel('Dossier de destination neuf', { exact: true }).fill(path.join(root, 'restored-through-ui'));
  await page.getByRole('button', { name: 'Voir l’aperçu', exact: true }).click(); await page.getByRole('dialog').waitFor();
  assert(!fs.existsSync(path.join(root, 'restored-through-ui')));
  await page.locator('[data-confirm]').click(); await page.getByRole('dialog').waitFor({ state: 'hidden' });
  assert.equal(fs.readFileSync(path.join(root, 'restored-through-ui/model.txt'), 'utf8'), 'version one\n');
  await nav(page, 'Projets');
  const atlas = page.locator('.project-row').filter({ hasText: 'Projet Atlas' }); await atlas.getByRole('button', { name: 'Sauvegarder sur le disque', exact: true }).click();
   await page.getByRole('dialog').waitFor(); assert(await page.getByRole('heading', { name: 'Copier la version enregistrée sur le disque', exact: true }).isVisible());
  await page.locator('[data-confirm]').click(); await page.getByRole('dialog').waitFor({ state: 'hidden' });
  await page.getByRole('button', { name: 'Projet Atlas', exact: true }).click(); await page.waitForFunction(() => !document.querySelector('.task-status'));
  await page.getByRole('tab', { name: 'Sauvegardes', exact: true }).click(); assert.equal(await page.locator('.version-row').count(), 2);
  await nav(page, 'Disques'); await page.getByRole('button', { name: 'Créer un autre dossier de sauvegarde', exact: true }).click();
  await page.getByLabel('Nom du dossier de sauvegarde', { exact: true }).fill('ui-created-vault');
  await page.getByRole('button', { name: 'Voir l’aperçu', exact: true }).click(); await page.getByRole('dialog').waitFor();
  assert(!fs.existsSync(path.join(root, 'volume/ui-created-vault')));
  await page.locator('[data-confirm]').click(); await page.getByRole('dialog').waitFor({ state: 'hidden' });
  const initialVault = JSON.parse(fs.readFileSync(path.join(root, 'volume/test-vault/vault.json'), 'utf8'));
  const newVault = JSON.parse(fs.readFileSync(path.join(root, 'volume/ui-created-vault/vault.json'), 'utf8'));
  assert.notEqual(newVault.id, initialVault.id);
  await nav(page, 'Projets'); await page.getByRole('combobox', { name: 'Disque de sauvegarde', exact: true }).selectOption(newVault.id);
  const scopedAtlas = page.locator('.project-row').filter({ hasText: 'Projet Atlas' });
  assert(await scopedAtlas.getByText('Pas encore sur le disque', { exact: true }).isVisible());
  await scopedAtlas.getByRole('button', { name: 'Sauvegarder sur le disque', exact: true }).click(); await page.getByRole('dialog').waitFor();
  await page.getByRole('button', { name: 'Annuler', exact: true }).click(); await page.getByRole('dialog').waitFor({ state: 'hidden' });
  await page.waitForFunction(() => !document.querySelector('.task-status'));
  assert.equal(fs.readdirSync(path.join(root, 'volume/ui-created-vault/git')).length, 0);
  await page.getByRole('combobox', { name: 'Disque de sauvegarde', exact: true }).selectOption(initialVault.id);
  await page.getByRole('button', { name: 'Tout sauvegarder', exact: true }).click(); await page.getByRole('dialog').waitFor();
  await page.locator('[data-confirm]').click(); await page.getByRole('dialog').waitFor({ state: 'hidden' });
  await nav(page, 'Accueil'); await page.screenshot({ path: path.join(root, 'overview-1366-verified.png'), fullPage: true });
  await page.getByRole('button', { name: 'Projet Atlas', exact: true }).click(); await page.waitForFunction(() => !document.querySelector('.task-status'));
  await page.getByRole('tab', { name: 'Réglages', exact: true }).click(); await page.getByRole('button', { name: 'Retirer de la liste', exact: true }).click();
  await page.locator('[data-confirm]').click(); await page.getByRole('dialog').waitFor({ state: 'hidden' });
  await nav(page, 'Projets'); assert.equal(await page.getByRole('button', { name: 'Projet Atlas', exact: true }).count(), 0);
  assert.equal(fs.readFileSync(path.join(root, 'source-atlas/model.txt'), 'utf8'), 'version two\n');
  await nav(page, 'Sauvegardes'); assert.equal(await page.locator('.version-row').count(), 2);
  await nav(page, 'Projets'); await page.getByRole('button', { name: 'Ajouter un projet', exact: true }).click();
  await page.getByLabel('Nom', { exact: true }).fill('Projet Atlas'); await page.getByLabel('Dossier du projet', { exact: true }).fill(path.join(root, 'source-atlas'));
  await page.getByRole('button', { name: 'Enregistrer', exact: true }).click(); await page.getByRole('dialog').waitFor({ state: 'hidden' }); await page.getByRole('button', { name: 'Projet Atlas', exact: true }).waitFor();
  await nav(page, 'Réglages'); await page.getByRole('combobox', { name: 'Langue', exact: true }).selectOption('en'); await page.getByRole('heading', { name: 'Display and language', exact: true }).waitFor();
  assert.equal(await page.locator('html').getAttribute('lang'), 'en');
  await page.getByRole('combobox', { name: 'Language', exact: true }).selectOption('fr'); await page.getByRole('heading', { name: 'Affichage et langue', exact: true }).waitFor();
  await nav(page, 'Projets'); await page.getByRole('button', { name: 'Ajouter un projet', exact: true }).click();
  await page.keyboard.press('Tab'); const focus = await page.evaluate(() => { const el = document.activeElement; return el instanceof HTMLElement && !!el.closest('[role=dialog]'); }); assert(focus);
   await page.keyboard.press('Escape'); await page.getByRole('dialog').waitFor({ state: 'hidden' });
   await nav(page, 'Disques');
   const originalVaultCard = page.locator('section.card').filter({ hasText: path.join(root, 'volume/test-vault') });
   await originalVaultCard.getByText('Options avancées', { exact: true }).click();
   await originalVaultCard.getByRole('button', { name: 'Activer les copies chiffrées (Kopia)', exact: true }).click();
   await page.getByLabel('Mot de passe de récupération', { exact: true }).fill(`${randomUUID()}-${randomUUID()}`);
   await page.getByRole('checkbox', { name: 'J’ai conservé ce mot de passe hors de WeKa et compris le risque de perte.', exact: true }).check();
   await page.locator('[data-confirm]').click();
   await page.getByRole('dialog').waitFor({ state: 'hidden', timeout: 30000 });
   for (const mode of ['snapshot', 'hybrid']) {
     await nav(page, 'Projets');
     await page.getByRole('button', { name: 'Ajouter un projet', exact: true }).click();
     await page.getByLabel('Nom', { exact: true }).fill(`Smart ${mode}`);
     await page.getByLabel('Dossier du projet', { exact: true }).fill(path.join(root, `source-smart-${mode}`));
     await page.locator('.modal summary').click();
     await page.getByRole('combobox', { name: 'Type de sauvegarde', exact: true }).selectOption(mode);
     await page.getByLabel('Dossiers à laisser de côté — un chemin par ligne', { exact: true }).fill('cache');
     await page.getByRole('button', { name: 'Voir l’aperçu', exact: true }).click();
     await page.locator('[data-confirm]').click();
     await page.getByRole('dialog').waitFor({ state: 'hidden' });
     const row = page.locator('.project-row').filter({ hasText: `Smart ${mode}` });
     await row.getByRole('button', { name: 'Sauvegarder les fichiers', exact: true }).click();
     await page.locator('[data-confirm]').click();
     await page.getByRole('dialog').waitFor({ state: 'hidden', timeout: 30000 });
     await page.getByRole('button', { name: `Smart ${mode}`, exact: true }).click();
     await page.getByRole('tab', { name: 'Fichiers', exact: true }).click();
     if (mode === 'snapshot') assert.equal(await page.getByRole('button', { name: 'model.bin', exact: true }).count(), 0);
     await page.getByRole('tab', { name: 'Sauvegardes', exact: true }).click();
     await page.getByRole('button', { name: 'Vérifier l’intégrité', exact: true }).click();
     await page.locator('[data-confirm]').click();
     await page.getByRole('dialog').waitFor({ state: 'hidden', timeout: 30000 });
     await page.getByRole('button', { name: 'Restaurer', exact: true }).click();
     const target = path.join(root, `restored-smart-${mode}`);
     await page.getByLabel('Dossier de destination neuf', { exact: true }).fill(target);
     await page.getByRole('button', { name: 'Voir l’aperçu', exact: true }).click();
     assert(!fs.existsSync(target));
     await page.locator('[data-confirm]').click();
     await page.getByRole('dialog').waitFor({ state: 'hidden', timeout: 30000 });
     assert.deepEqual(fs.readFileSync(path.join(target, 'model.bin')), fs.readFileSync(path.join(root, `source-smart-${mode}/model.bin`)));
     assert(!fs.existsSync(path.join(target, 'cache')));
     if (mode === 'hybrid') assert(fs.statSync(path.join(target, '.git')).isDirectory());
     results.push({ workflow: `Smart ${mode}`, service: 'real Rust and Kopia; memory secrets', restore: 'byte-exact', exclusion: 'cache absent', integrity: 'confirmed via UI' });
   }
  await nav(page, 'Projets');
  await page.getByRole('button', { name: 'Ajouter un projet', exact: true }).click();
  await page.getByLabel('Nom', { exact: true }).fill('Dossier simple');
  const plain = path.join(root, 'dossier-simple'); fs.mkdirSync(plain); fs.writeFileSync(path.join(plain, 'README.md'), 'Bonjour WeKa\n');
  await page.getByLabel('Dossier du projet', { exact: true }).fill(plain);
  await page.getByRole('button', { name: 'Enregistrer', exact: true }).click();
  await page.getByRole('heading', { name: 'Commencer à suivre ce dossier', exact: true }).waitFor();
  assert(!fs.existsSync(path.join(plain, '.git')), 'Preview must not create a repository');
  await page.locator('[data-confirm]').click(); await page.getByRole('dialog').waitFor({ state: 'hidden' });
  fs.writeFileSync(path.join(plain, 'README.md'), 'Bonjour à tous\n');
  const simple = page.locator('.project-row').filter({ hasText: 'Dossier simple' });
  await simple.getByRole('button', { name: 'Vérifier', exact: true }).click();
  await simple.getByRole('button', { name: 'Enregistrer une version', exact: true }).click();
  await page.getByLabel('Qu’avez-vous changé ?', { exact: true }).fill('Accueil corrigé');
  await page.getByRole('button', { name: 'Voir l’aperçu', exact: true }).click();
  await page.locator('[data-confirm]').click(); await page.getByRole('dialog').waitFor({ state: 'hidden' });
  await page.getByText('Version enregistrée et copiée sur le disque.', { exact: true }).waitFor();
  await page.getByRole('button', { name: 'Dossier simple', exact: true }).click(); await page.waitForFunction(() => !document.querySelector('.task-status'));
  await page.getByRole('tab', { name: 'Fichiers', exact: true }).click();
  assert((await page.locator('pre.diff').innerText()).includes('Bonjour à tous'), 'README must be shown');
  await page.getByRole('tab', { name: 'Historique', exact: true }).click(); assert.equal(await page.locator('.commits li').count(), 2);
  await page.locator('.commits button').first().click(); await page.locator('pre.diff').waitFor();
  assert((await page.locator('pre.diff').innerText()).includes('+Bonjour à tous'));
  await page.screenshot({ path: path.join(root, 'history-1366.png'), fullPage: true });
  await nav(page, 'Disques'); assert.equal(await page.getByText('Signature valide', { exact: true }).count(), 2);
  await page.screenshot({ path: path.join(root, 'disks-1366.png'), fullPage: true });
  for (const theme of ['light', 'dark']) {
    await nav(page, 'Réglages'); await page.getByRole('combobox', { name: 'Mode', exact: true }).selectOption(theme);
    await page.waitForFunction((theme) => document.documentElement.dataset.theme === theme && !document.querySelector('.task-status'), theme);
    for (const [name, file] of [['Réglages', 'settings'], ['Projets', 'projects'], ['Sauvegardes', 'backups'], ['Disques', 'disks'], ['Accueil', 'home']]) {
      await nav(page, name); await page.screenshot({ path: path.join(root, `screen-${file}-${theme}.png`) });
    }
  }
  await page.getByRole('button', { name: 'Ajouter un projet', exact: true }).click();
  assert.equal(await page.evaluate(() => document.activeElement?.id), 'form-path', 'The first field must be ready to type');
  await page.screenshot({ path: path.join(root, 'screen-add-dark.png') });
  await page.keyboard.press('Escape'); await page.getByRole('dialog').waitFor({ state: 'hidden' });
  await nav(page, 'Accueil');
  fs.renameSync(path.join(root, 'volume'), path.join(root, 'volume-unplugged'));
  await page.getByText('Disque débranché.', { exact: true }).waitFor(); await page.getByRole('heading', { name: 'Disque non branché', exact: true }).waitFor();
  fs.renameSync(path.join(root, 'volume-unplugged'), path.join(root, 'volume'));
  await page.getByText('Disque branché : il a été détecté automatiquement.', { exact: true }).waitFor(); await page.getByRole('heading', { name: 'Disque reconnu et branché', exact: true }).waitFor();
  results.push({ workflow: 'plain folder to local repository', history: 'two versions shown', signature: 'valid', diskDetection: 'simulated unplug and replug, no click' });
  results.push({ workflow: 'real Rust service', diff: 'verified', restore: 'byte-exact', sync: 'two versions', syncAll: 'real service', vaultCreation: 'confirmed in UI', vaultScopedStatus: true, cancelledPreviewWrites: false, archive: 'files and history preserved', reactivation: true, languages: ['fr', 'en'], keyboardModal: 'contained and Escape closes', tabsArrowKeys: true });
  await context.close();
  const documentation = await browser.newContext({ viewport: { width: 480, height: 800 }, reducedMotion: 'reduce' });
  try {
    const doc = await documentation.newPage();
    await doc.goto(`file://${path.resolve('docs/architecture/release-readiness.html')}`);
    await doc.getByRole('heading', { name: "Préparer une candidate n'est pas la déclarer prête", exact: true }).waitFor();
    assert(await doc.evaluate(() => document.documentElement.scrollWidth <= innerWidth + 1));
    await doc.screenshot({ path: path.join(root, 'release-readiness-480.png'), fullPage: true });
  } finally { await documentation.close(); }
  const disconnected = await browser.newContext({ viewport: { width: 480, height: 800 }, locale: 'fr-FR' }); const offline = await disconnected.newPage(); await offline.goto(baseURL);
  await offline.getByText('Le moteur de WeKa ne répond pas.', { exact: true }).waitFor(); assert.equal(await offline.locator('.project-row').count(), 0); await disconnected.close();
  assert.deepEqual(errors, [], 'Browser runtime/console errors');
  const sha256 = (file) => createHash('sha256').update(fs.readFileSync(file)).digest('hex');
  const evidence = Object.fromEntries(['target/debug/weka-desktop-fixture', 'scripts/test_desktop_browser.mjs', 'docs/architecture/release-readiness.html', ...fs.readdirSync('apps/desktop/dist/assets').map((file) => `apps/desktop/dist/assets/${file}`)].map((file) => [file, sha256(file)]));
  fs.writeFileSync(path.join(root, 'browser-result.json'), JSON.stringify({ status: 'PASS', surface: 'Chromium with explicit fixture transport to real Rust; not native WebKit E2E', results, accessibility, evidence, documentation: '480px render and no horizontal overflow; local HTML', zoomLimit: '683px reflow model only; browser/native 200% zoom NOT VERIFIED', screenReader: 'NOT VERIFIED', consoleErrors: errors, disconnectedBackend: 'explicit refusal', sandbox: 'enabled' }, null, 2));
   console.log(`PASS: ${results.filter((r) => r.width).length} responsive/theme cases + Git/Snapshot/Hybrid real Rust workflows, disconnected backend, languages and keyboard; Chrome closed`);
} catch (error) {
  if (activePage && !activePage.isClosed()) {
    await activePage.screenshot({ path: path.join(root, 'failure.png'), fullPage: true });
    console.error('Visible fixture page at failure:', (await activePage.locator('body').innerText()).slice(0, 5000));
  }
  fs.writeFileSync(path.join(root, 'browser-result.json'), JSON.stringify({ status: 'FAIL', results, consoleErrors: errors, error: String(error) }, null, 2));
  throw error;
} finally { await browser.close(); }
