/* Standbilder aus den Filmen: für den Druck, für Geräte ohne WebGL und für den Knopf „Zeichnung“.
   Aufruf nach Änderungen am Film: anleitung_buendeln.py original, dieses Skript, dann noch einmal bündeln.
   node standbilder.cjs <Ordner von playwright-core> [Pfad zu Chrome] [original|nachtlicht]
   Gezeigt wird das Ende eines Abschnitts oder der Zeitpunkt in `still`. */
const {chromium} = require(process.argv[2] || 'playwright-core'), fs = require('fs'), path = require('path');
const lampe = process.argv[4] === 'nachtlicht', docs = path.resolve(__dirname, '../../../../docs');
const page = 'file://' + path.join(docs, lampe ? 'bauanleitung-nachtlicht' : 'bauanleitung', 'index.html'), out = lampe ? path.resolve(__dirname, '../../../nachtlicht/anleitung/bilder') : path.join(__dirname, 'bilder');
(async () => {
  const browser = await chromium.launch({executablePath: process.argv[3] || '/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', args: ['--use-angle=metal', '--enable-gpu', '--ignore-gpu-blocklist']});
  const p = await browser.newPage({viewport: {width: 1280, height: 900}, deviceScaleFactor: 2, reducedMotion: 'reduce'});
  p.on('pageerror', e => { throw e; });
  await p.goto(page + '#ueberblick');
  await p.addStyleTag({content: '.film-bild{position:fixed!important;inset:0 auto auto 0!important;width:640px!important;height:410px!important;aspect-ratio:auto!important;max-height:none!important;z-index:99;background:#fff}.film-kopf{visibility:hidden}'});
  await p.waitForFunction(() => document.querySelector('.film')?.film && document.querySelector('.film-wait').hidden);
  fs.mkdirSync(out, {recursive: true});
  const films = await p.evaluate(() => Object.entries(document.querySelector('.film').film.filme).map(([k, v]) => [k, v.length]));
  for (const f of fs.readdirSync(out)) fs.rmSync(path.join(out, f));
  let sum = 0;
  for (const [slug, n] of films) {
    await p.evaluate(s => byId(s) && visit(s), slug);
    await p.waitForTimeout(80);
    for (let i = 0; i < n; i++) {
      await p.evaluate(([s, i]) => { const f = document.querySelector('.film').film, step = f.filme[s][i]; f.lade(step, false); f.bild(step.still ?? 1, 0); }, [slug, i]);
      const png = (await p.locator('.film-bild').screenshot()).toString('base64');
      const webp = await p.evaluate(async ([src, w]) => {
        const img = new Image(); img.src = 'data:image/png;base64,' + src; await img.decode();
        const c = document.createElement('canvas'); c.width = w; c.height = w * 41 / 64; const g = c.getContext('2d'); g.imageSmoothingQuality = 'high'; g.drawImage(img, 0, 0, c.width, c.height);
        return c.toDataURL('image/webp', .8).split(',')[1];
      }, [png, slug === 'druckteile' ? 384 : 1280]);
      const bytes = Buffer.from(webp, 'base64'); sum += bytes.length;
      fs.writeFileSync(path.join(out, `${slug}-${i + 1}.webp`), bytes);
    }
  }
  console.log(films.map(([k, n]) => k + ' ' + n).join(', '), Math.round(sum / 1024) + ' KB');
  await browser.close();
})();
