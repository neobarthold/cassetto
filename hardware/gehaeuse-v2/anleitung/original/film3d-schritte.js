/* Filme für das Originalgehäuse: zusätzliche Körper und das Drehbuch. Regeln wie in ../film3d-schritte.js.
   Hier steht das Gerät richtig herum, die Öffnung ist oben. Pi und HAT werden auf dem umgedrehten Display montiert. */
window.cassettoKoerper = ({T, vec, add, mul, shape, plain, rod, slab, wire, on, parts, model, data}) => {
  const ROT = '#cf4a35', SCHWARZ = '#3b3b3d', Y = [0, 1, 0], RAUS = [0, -1, 0], Z = [0, 0, 1], KUPFER = '#d08a3c';
  const cut = {thin: true}, ader = [['plus', ROT, 1], ['minus', SCHWARZ, -1]];
  const quader = (p, [w, d, h]) => new T.BoxGeometry(w, d, h).translate(...p);
  const [bx, by, bz] = data.buchse;

  // Eingebaute Kabel, das Display dabei n × 9 mm angehoben
  for (let n = 0; n <= 12; n++) {
    const k = model.kabel(vec(0, -Math.sin(Math.PI / 12), Math.cos(Math.PI / 12)).multiplyScalar(9 * n)), of = (rows, i) => rows.filter((_, j) => (rows.length > 2 ? Math.floor(j / 3) : j) === i).map(r => r[0]);
    ader.forEach(([name, color], i) => {
      shape('innen' + name + n, plain(...of(k.strom, i)), {color, ...cut});
      shape('innenton' + name + n, plain(...of(k.ton, i)), {color, ...cut});
    });
  }

  // Auf dem Tisch: Displaykabel mit beiden Steckern, durchschneiden, verlöten
  shape('tisch', plain(slab([-150, -120, -4], [150, 90, 0])), {color: '#dcdcd7'});
  shape('klein', plain(quader([-90, 0, 2.6], [9, 7.4, 4.4]), quader([-96, 0, 2.6], [4, 5.4, 3])), {color: '#ffffff'});
  shape('dreier', plain(quader([92, 0, 1.6], [14.5, 7.8, 2.6])), {color: '#5a5a5c'});
  for (const [name, color, s] of ader) {
    const z = 1.8, ganz = [[-85, s * 1.4, z], [-50, s * 3.4, z], [0, s * 2, z], [50, s * 3.4, z], [85, s * 2.54, z]];
    shape('ganz' + name, plain(wire(ganz, 1)), {color, ...cut});
    shape('halb' + name, plain(wire([ganz[0], ganz[1], [-14, s * 3, z]], 1), wire([[14, s * 3, z], ganz[3], ganz[4]], 1)), {color, ...cut});
    shape('blank' + name, plain(wire([[-14, s * 3, z], [-6, s * 4, z]], .6), wire([[14, s * 3, z], [6, s * 4, z]], .6)), {color: KUPFER, ...cut});
    // Verbunden: Beide Hälften kommen von oben, die Buchse von unten
    const x = 13 * s, hoch = s > 0 ? 4.4 : 1.8;
    shape('knoten' + name, plain(
      wire([ganz[0], [-54, s * 3 + 4, z], [x - 26, 30, hoch], [x - 5, 36, hoch], [x - .8, 24, 2.4], [x - .7, 12, 2]], 1),
      wire([[x + .7, 12, 2], [x + .8, 24, 2.4], [x + 5, 36, hoch], [x + 26, 30, hoch], [54, s * 3 + 4, z], ganz[4]], 1)), {color, ...cut});
    shape('jackfrei' + name, plain(wire([[s * 1.2, -58, 6], [s * 3, -46, 3], [x, -28, z], [x, -9, z]], 1)), {color, ...cut});
    shape('jackblank' + name, plain(wire([[x, -9, z], [x, -1, z]], .6)), {color: KUPFER, ...cut});
    shape('jack' + name, plain(wire([[s * 1.2, -58, 6], [s * 3, -46, 3], [x, -26, z], [x, 0, 2]], 1)), {color, ...cut});
    shape('kern' + name, plain(rod([x, 0, 2], Y, .9, 13)), {color: KUPFER, ...cut});
    shape('loet' + name, plain(rod([x, 0, 2], Y, 1.5, 12, 1.5)), {color: '#c9ccd0'});
    shape('schlauch' + name, plain(rod([x, -2, 2], Y, 2.3, 17)), {color: s > 0 ? '#e58a7a' : '#6b6b6e'});
  }
  // Seitenschneider, Spitze im Ursprung, Griffe nach +Z
  shape('zange', plain(...[-1, 1].flatMap(s => [
    new T.BoxGeometry(3, 4, 16).translate(0, 0, 8).rotateY(s * .16).translate(s * 1.4, 0, 0),
    new T.CylinderGeometry(3, 3.4, 60, 16).rotateX(Math.PI / 2).translate(0, 0, 30).rotateY(s * .2).translate(s * 1, 0, 16)]),
    rod([0, -4, 15], Y, 4, 8)), {color: '#77776f'});

  shape('stift2', plain(rod([0, 0, 0], Z, .35, 6, 1.7), rod([0, 0, 6], Z, 1.7, 42)), {color: '#77776f'});   // zweite Messspitze

  // Kabel, das von außen durch die Bohrung gefädelt wird. weg: so weit steckt die Buchse noch draußen.
  const innen = new T.CatmullRomCurve3([[bx, by - 23, bz], [bx, 62, 11], [40, 46, 26], [30, 44, 60], [26, 62, 96], [30, 86, 112]].map(p => vec(...p)), false, 'catmullrom', .5), lang = innen.getLength();
  const bahn = s => s <= 0 ? [bx, by - 23 - s, bz] : innen.getPointAt(Math.min(1, s / lang)).toArray();
  const LANG = lang - 8;
  for (let n = 0; n <= 12; n++) {
    const weg = (1 - n / 12) * 168, punkt = (s, d) => add(bahn(s - weg), [d, 0, 0]);
    for (const [name, color, s] of ader) shape('faden' + name + n, plain(wire(Array.from({length: 26}, (_, i) => punkt(i / 25 * LANG, s * 1.2)), .95)), {color, ...cut});
    const box = (s, w, d, l) => { const a = vec(...bahn(s - weg - l / 2)), b = vec(...bahn(s - weg + l / 2)), g = new T.BoxGeometry(w, d, l); g.applyQuaternion(new T.Quaternion().setFromUnitVectors(vec(0, 0, 1), b.clone().sub(a).normalize())); return g.translate(...a.add(b).multiplyScalar(.5).toArray()); };
    shape('fadenstecker' + n, plain(box(LANG - 16, 7.4, 4.4, 8), box(LANG, 7.8, 2.6, 13)), {color: '#ffffff'});
  }
  shape('klebering', plain(new T.TorusGeometry(6.3, 1.5, 12, 48).rotateX(Math.PI / 2).translate(bx, by - 2.4, bz)), {});
  shape('usbstecker', plain(rod([bx, by + 2.4, bz], Y, 5, 22), slab([bx - 4.2, by - 5, bz - 1.2], [bx + 4.2, by + 2.6, bz + 1.2]), wire([[bx, by + 24, bz], [bx, by + 44, bz - 1], [bx + 8, by + 80, bz - 6], [bx + 26, by + 120, bz - 8]], 2)), {});

  // Zweite Lautsprecherbox und das gemeinsame Kabel auf dem Tisch
  shape('box2', parts.ton.group.children.map(m => [m.geometry, 1]), {});
  shape('weisserstecker', plain(quader([104, 0, 2.6], [8, 10.4, 5])), {color: '#ffffff'});
  for (const [name, color, s] of ader) {
    for (const [key, y, d] of [['a', 34, 3], ['b', -34, -3]]) {
      const end = [100, d + s * 1.2, 2.4], start = [44, y + s * 1.2 - Math.sign(y) * 18, 4], mid = [78, y * .5 + s * 1.2, 1.6];
      shape('tonkabel' + key + name, plain(wire([start, [58, y * .55 + s * 1.2, 2], mid, end], .9)), {color, ...cut});
      if (key === 'a') {
        shape('tonab' + name, plain(wire([start, [58, y * .55 + s * 1.2, 2], [70, y * .62 + s * 1.6, 1.6], [82, y * .62 + s * 3, 1.6]], .9)), {color, ...cut});
        shape('tonblank' + name, plain(wire([[82, y * .62 + s * 3, 1.6], [87, y * .62 + s * 3.4, 1.6]], .5)), {color: KUPFER, ...cut});
        shape('tonrest' + name, plain(wire([[92, 8 + s * 1.2, 1.6], end], .9)), {color, ...cut});
      }
    }
    // Von der eingeklebten Box nach oben aus der Schale
    shape('tonfrei' + name, plain(wire([[-44, 19 + s, 46], [-46, 28 + s, 60], [-56, 36 + s, 82], [-74, 40 + s, 90], [-90, 42 + s, 80], [-94, 43 + s, 56]], .9)), {color, ...cut});
  }
  const [px, py, pz] = data.ton;
  [[-px, pz - 18.5], [px, pz - 18.5], [-px, pz + 18.5], [px, pz + 18.5]].forEach(([x, z], i) => shape('punkt' + i, plain(new T.SphereGeometry(3.6, 20, 12).scale(1, .7, 1).translate(x, py + .4, z)), {}));

  // Anschließen auf dem umgedrehten Display. on rechnet in den Koordinaten des Displays.
  const hat = model.body.children.find(o => o.userData.kind === 'hat').matrixWorld, auf = (x, y, z) => vec(x, y, z).applyMatrix4(hat).toArray();
  const lokal = (m, w, d, h, x, y, z) => new T.BoxGeometry(w, d, h).translate(x, y, z).applyMatrix4(m);
  const lcd = model.body.children.find(o => o.userData.kind === 'glas' && o.children.length).matrixWorld;
  shape('steckerj', plain(lokal(lcd, 6.4, 7, 3.2, -21.5, 28, 8.4)), {});
  shape('steckerg', plain(lokal(hat, 7.8, 2.6, 13.5, 10.91, 53.77, 8.6)), {});
  for (const [name, color, s] of ader) {
    const pin = s > 0 ? 8.37 : 13.45, pol = 32.2 + (s > 0 ? -1.5 : -.5) * 3.5;
    shape('jweg' + name, plain(wire([on(-21.5 + s * 1.3, 31, 8.4), on(-21.5 + s * 1.3, 42, 9), on(-18 + s * 1.3, 62, 4), on(-10 + s * 1.3, 96, 2)], .95)), {color, ...cut});
    shape('gweg' + name, plain(wire([auf(pin, 53.77, 15), auf(pin, 54.5, 22), auf(pin + 1, 66, 25), auf(pin + 5, 82, 10), auf(pin + 12, 112, -14)], .95)), {color, ...cut});
    shape('tweg' + name, plain(wire([auf(pol, 27.6, 3), auf(pol, 22, 4), auf(pol + 3, 10, 6), auf(pol + 18, -6, 0), auf(pol + 52, -20, -16)], .9)), {color, ...cut});
  }
};

window.cassettoFilme = (P, g) => {
  'use strict';
  const {add, mul, ease, part, INNEN} = g, Z = [0, 0, 1], RAUF = [0, 0, -1], RAUS = mul(INNEN, -1);
  const still = [0, 0, 0, 0], ein = (from, a = .05, b = .75) => [[a, from], [b, still]];
  const paar = (...names) => names.map(n => n + 'plus ' + n + 'minus').join(' ');
  const stapel = 'display pi karte pischrauben band8 hat', satz = stapel + ' steckerj steckerg', kabel = n => ['innenplus', 'innenminus', 'innentonplus', 'innentonminus'].map(k => k + n).join(' ');
  const hebe = n => [...mul(RAUS, 9 * n), 0];
  // Stapel und Kabel zusammen: Höhe in Stufen von 9 mm, die Kabel springen auf die nächste Stufe
  const heben = (n, f) => { const k = Math.round(n); f.setze(satz, mul(RAUS, 9 * n)); f.zeig(kabel(k)); f.neu(kabel(k), false); };
  const tisch = {von: [-.12, -.85, 1.25], oben: Z, mit: [0, -8, 0], r: 92};
  const buchse = f => { const m = f.drehen([24, 12.4, 0], Z, Math.PI); m.elements[14] -= 3.3; return m; };       // Buchse liegt auf dem Tisch
  const offen = {von: [-.5, .85, 1.25], oben: Z, mit: [0, 50, 34], r: 92};
  const hinten = {von: [.55, 1, .42], oben: Z, mit: [30, 92, 26], r: 62};
  const kopf = (more = {}) => ({von: [-.55, -.85, -.95], oben: RAUF, mit: [0, 50, 48], r: 88, ...more});
  const lage = (f, y) => { const m = f.drehen([0, 14.75, 30.3], [1, 0, 0], -Math.PI / 2); m.elements[12] -= 6; m.elements[13] += y - 14.75; m.elements[14] += 9.7 - 30.3; return m; };
  const faden = (x, f, ab = 0, bis = 12) => { const n = Math.round(ab + (bis - ab) * x); f.zeig(paar('faden').split(' ').map(k => k + n).concat('fadenstecker' + n)); f.neu('fadenstecker' + n, false); return n; };
  const pinne = (x, z = 8) => g.hat(x, 53.77, z);

  return {
  ueberblick: [
    {s: 5, neu: 'schale', blick: {von: [-.65, -1, .75], oben: Z, mit: [0, 52, 40], r: 100, schwenk: 26}, marken: [{t: 'oben offen', an: [10, 60, 62], zu: [.06, -.3], ab: .1}, {t: 'Gitter', an: [-40, 0, 28], zu: [-.08, .26], ab: .2}]},
    {s: 6, da: 'schale ' + kabel(0).split(' ').slice(0, 2).join(' '), neu: 'buchse', blick: {von: [.25, -.75, 1.5], oben: Z, mit: [4, 60, 30], r: 84}, bewegt: [{was: 'buchse', k: ein([0, 50, 0, 0])}],
      marken: [{t: 'USB-C-Buchse', am: 'buchse', an: [48, 84, 14], zu: [.12, -.2]}, {t: 'zum Display und zum Pi', an: [6, 74, 9], zu: [-.2, -.16], ab: .5}]},
    {s: 6, da: 'schale buchse', neu: 'ton', blick: offen, bewegt: [{was: 'ton', k: [[.05, [0, 34, 80, 0]], [.4, [0, 22, 0, 0]], [.75, still]]}],
      marken: [{t: 'Lautsprecherbox', am: 'ton', an: [20, 24, 40], zu: [.14, -.2]}]},
    {s: 7, da: 'schale buchse ton', blick: {von: [-.6, -1, .62], oben: Z, mit: [0, 48, 56], r: 118, schwenk: 16}, dazu(x, f) { heben(11 - 5 * ease(part(x, .05, .7)), f); f.neu(satz); },
      marken: [{t: 'Display', am: 'display', an: g.slope(-40, 60, 1), zu: [-.02, -.18]}, {t: 'Pi und Audio-HAT', am: 'hat', an: g.hat(4, 56, 1), zu: [-.2, .1]}]},
  ],
  stromkabel: [
    {s: 6, still: .46, da: 'tisch klein dreier', blick: tisch,
      dazu(x, f) {
        const ab = x > .5, q = 5 * ease(part(x, .5, .75));
        f.zeig(ab ? paar('halb') : paar('ganz'));
        if (x < .85) f.halte('zange', [0, 0, 2 + 26 * (1 - ease(part(x, .08, .4))) + 40 * ease(part(x, .56, .85))], [.12, -.35, 1]);
      },
      marken: [{t: 'zum Display', an: [-92, 0, 5], zu: [.02, -.2]}, {t: 'zum Pi, dreipolig', an: [94, 0, 4], zu: [-.03, -.2]}, {t: 'hier trennen', an: [0, 0, 3], zu: [-.02, .24], bis: .5}]},
    {s: 8, da: 'tisch klein dreier ' + paar('halb', 'blank', 'jackfrei', 'jackblank'), neu: paar('schlauch'), blick: tisch,
      dazu(x, f) {
        f.setze('buchse', buchse(f)); f.neu('buchse', false);
        ['plus', 'minus'].forEach((n, i) => f.setze('schlauch' + n, [0, -24 + 36 * (1 - ease(part(x, .3 + i * .28, .56 + i * .28))), 0]));
      },
      marken: [{t: '8 mm blank', an: [-9, 4, 2], zu: [-.12, -.2], bis: .35}, {t: 'Buchse', an: [0, -76, 10], zu: [.16, .02]}, {t: 'Schrumpfschlauch', am: 'schlauchplus', an: [13, 6, 4], zu: [.2, .06], ab: .32}]},
    {s: 9, da: 'tisch klein dreier ' + paar('knoten', 'jack', 'kern'), blick: {...tisch, mit: [0, 0, 0], r: 66},
      dazu(x, f) {
        f.setze('buchse', buchse(f)); f.neu('buchse', false);
        f.setze(paar('schlauch'), [0, -24, 0]); f.neu(paar('schlauch'), false);
        ['plus', 'minus'].forEach((n, i) => { const q = part(x, .08 + i * .42, .46 + i * .42); if (q > .45) { f.zeig('loet' + n); f.neu('loet' + n); } if (q > 0 && q < 1) f.halte('kolben', add([13 * (i ? -1 : 1), 6, 3.4], mul([.55, .2, .8], 26 * (1 - Math.sin(q * Math.PI)))), [.55, .2, .8]); });
      },
      marken: [{t: '3 × Rot', an: [13, 12, 3], zu: [.16, -.24], ab: .1}, {t: '3 × Schwarz', an: [-13, 12, 3], zu: [-.16, -.24], ab: .5}]},
    {s: 7, da: 'tisch klein dreier ' + paar('knoten', 'jack', 'loet'), neu: paar('schlauch'), blick: {...tisch, mit: [0, 0, 0], r: 66},
      dazu(x, f) { f.setze('buchse', buchse(f)); f.neu('buchse', false); ['plus', 'minus'].forEach((n, i) => f.setze('schlauch' + n, [0, -24 * (1 - ease(part(x, .08 + i * .3, .4 + i * .3))), 0])); },
      marken: [{t: 'über die Lötstelle', am: 'schlauchplus', an: [13, 6, 4], zu: [.2, .1]}, {t: 'nichts Blankes mehr', an: [-13, 6, 4], zu: [-.18, .12], ab: .72}]},
    {s: 9, da: 'tisch klein dreier ' + paar('knoten', 'jack', 'schlauch'), blick: tisch,
      dazu(x, f) {
        f.setze('buchse', buchse(f)); f.neu('buchse', false);
        const s = x < .5 ? 1 : -1, q = part(x, x < .5 ? .05 : .52, x < .5 ? .2 : .66);
        [['stift', [-98, s * 1.4, 2.6], [-.5, s * .5, .7]], ['stift2', [99.4, s * 2.54, 1.8], [.45, s * .5, .7]]].forEach(([w, p, out]) => f.halte(w, add(p, mul(out, 20 * (1 - ease(q)))), out));
      },
      marken: [{t: 'Rot zu Rot', an: [92, 3, 3], zu: [-.1, -.24], ab: .15, bis: .5}, {t: 'Schwarz zu Schwarz', an: [92, -3, 3], zu: [-.08, .2], ab: .62}, {t: 'Mitte leer', an: [99.4, 0, 3], zu: [-.08, -.26], ab: .75}]},
  ],
  rueckwand: [
    {s: 8, da: 'schale', neu: 'buchse', blick: {...hinten, mit: [30, 116, 40], r: 96},
      dazu(x, f) { const n = faden(ease(part(x, .04, .92)), f, 0, 11); f.setze('buchse', [0, (1 - n / 12) * 168, 0]); f.neu('buchse'); },
      marken: [{t: 'Bohrung Ø 12 mm', an: [48, 103.8, 10.3], zu: [-.18, .1], bis: .4}, {t: 'beide Stecker zuerst', an: [26, 62, 92], zu: [.16, -.1], ab: .8}]},
    {s: 7, da: 'schale', neu: 'buchse klebering', blick: hinten,
      dazu(x, f) { const w = 14 * (1 - ease(part(x, .4, .85))); faden(1, f, 12, 12); f.setze('buchse', [0, w, 0]); f.setze('klebering', [0, w, 0]); f.zeig('klebering', x > .15); f.neu('buchse klebering'); },
      marken: [{t: 'Ring aus Heißkleber', am: 'klebering', an: [41.6, 101.4, 10.3], zu: [.24, -.2], ab: .18}, {t: 'Schlitz waagerecht', am: 'buchse', an: [48, 106, 10.3], zu: [-.2, .14], ab: .6}],
      lupe: {an: [48, 97, 10.3], n: [1, 0, 0], oben: Z, r: 14, t: 'Schnitt durch die Wand', ab: .5}},
    {s: 7, da: 'schale buchse', neu: 'usbstecker', blick: {...hinten, mit: [36, 112, 26], r: 78}, dazu(x, f) { faden(1, f, 12, 12); },
      bewegt: [{was: 'usbstecker', k: [[.04, [0, 46, 0, 0]], [.4, still], [.6, still], [.95, [0, 46, 0, 0]]]}],
      marken: [{t: 'dreht sich nicht, wackelt nicht', an: [48, 106, 14], zu: [-.12, -.3], ab: .35}]},
  ],
  ton: [
    {s: 7, da: 'tisch ' + paar('tonkabelb'), blick: {von: [-.1, -.75, 1.3], oben: Z, mit: [16, 0, 0], r: 92},
      dazu(x, f) {
        f.setze('ton', lage(f, 34)); f.neu('ton'); f.setze('box2', lage(f, -34)); f.neu('box2', false); f.zeig('weisserstecker');
        f.zeig(x > .5 ? paar('tonab', 'tonrest', x > .75 ? 'tonblank' : 'tonab') : paar('tonkabela'));
        if (x > .05 && x < .8) f.halte('zange', [89, 13, 2 + 30 * (1 - ease(part(x, .08, .42))) + 40 * ease(part(x, .56, .8))], [.2, .2, 1]);
      },
      marken: [{t: 'diese Box kommt hinein', an: [-20, 36, 20], zu: [-.04, -.18]}, {t: 'bleibt übrig', an: [-20, -34, 20], zu: [-.12, .18], ab: .3}, {t: '5 mm blank', an: [86, 21, 2], zu: [.02, -.2], ab: .8}]},
    {s: 8, da: 'schale buchse', neu: 'ton', blick: offen, bewegt: [{was: 'ton', k: [[.03, [0, 40, 86, 0]], [.4, [0, 24, 0, 0]], [.78, still]]}],
      marken: [{t: 'Membranen nach vorn', am: 'ton', an: [-20, 16, 53], zu: [-.08, -.2], bis: .6}, {t: 'Ohr auf Haltepunkt', an: [46, 17, 48.8], zu: [.04, -.26], ab: .75}],
      lupe: {an: [-46, 14, 30], n: [-1, 0, 0], oben: Z, r: 28, t: 'Schnitt: Box am Gitter', ab: .45}},
    {s: 8, still: .4, da: 'schale buchse', blick: offen, neu: 'ton',
      dazu(x, f) { for (let i = 0; i < 4; i++) { f.zeig('punkt' + i, x > .06 + i * .08); f.neu('punkt' + i); } if (x > .42) f.setze('ton', [0, 34 * (1 - ease(part(x, .64, .9))), 90 * (1 - ease(part(x, .42, .66)))]); else f.zeig('ton', false); },
      marken: [{t: '4 × Heißkleber', an: [46, 15, 48.8], zu: [.04, -.26], ab: .1}]},
    {s: 6, da: 'schale buchse ' + paar('tonfrei'), neu: 'ton', blick: {...offen, mit: [0, 50, 50], r: 104, schwenk: 24},
      dazu(x, f) { f.setze('ton', [Math.sin(Math.min(x, .4) * 90) * .5 * (x < .4 ? 1 : 0), 0, 0]); },
      marken: [{t: 'Kabel nach oben heraus', an: [-74, 40, 90], zu: [-.02, -.24], ab: .2}, {t: 'sitzt fest', an: [20, 26, 50], zu: [-.12, .3], ab: .4}]},
  ],
  dsi: [
    {s: 5, da: 'mattedisplay', neu: 'display', blick: kopf(), bewegt: [{was: 'display', k: ein([...mul(INNEN, 50), 0])}],
      marken: [{t: 'Glas nach unten', am: 'display', an: g.slope(-60, 8, 1.6), zu: [-.04, .22]}, {t: 'weiche Unterlage', an: g.slope(86, 0, 0), zu: [-.04, .14], ab: .3}]},
    {s: 6, da: 'mattedisplay display', neu: 'band0', blick: kopf({von: [-.75, -.35, -.95], mit: g.lcd(-30, 0, 14), r: 46}), bewegt: [{was: 'band0', k: ein([...add(mul(INNEN, 20), [-34, 0, 0]), 0], .05, .7)}],
      marken: [{t: '15 Kontakte an beiden Enden', am: 'band0', an: g.lcd(-43, 0, 26), zu: [.1, -.26]}, {t: 'Clip', an: g.lcd(-38, 10, 8.6), zu: [-.02, .24], ab: .3}]},
    {s: 5, da: 'mattedisplay display', neu: 'band0', blick: kopf({von: [-.75, -.35, -.95], mit: g.lcd(-30, 0, 14), r: 46, schwenk: 20}),
      dazu(x, f) { f.setze('band0', mul([-1, 0, 0], Math.max(0, Math.sin(part(x, .25, .75) * Math.PI * 3)) * .5)); },
      marken: [{t: 'Clip zu, Band hält', an: g.lcd(-38, 10, 8.6), zu: [-.02, .24], ab: .2}, {t: 'nicht knicken', an: g.lcd(-46, 0, 16), zu: [.24, -.08], ab: .5}]},
  ],
  pi: [
    {s: 5.5, da: 'pi', neu: 'karte', blick: {von: [-.75, -.5, -1], oben: RAUF, mit: g.pi(40, 28, 4), r: 56},
      dazu(x, f) { const a = g.pi(0, 0, 0), b = g.pi(-26 * (1 - ease(part(x, .1, .7))), 0, 0); f.setze('karte', b.map((v, i) => v - a[i])); },
      marken: [{t: 'microSD, unten am Pi', am: 'karte', an: g.pi(-1.5, 28, -2.5), zu: [-.24, .1]}]},
    {s: 7, da: 'mattedisplay display band0', neu: 'pi karte', blick: kopf(), bewegt: [{was: 'pi karte', k: ein([...mul(INNEN, 60), 0], .05, .8)}],
      marken: [{t: 'Stiftleiste', am: 'pi', an: g.pi(40, 53, 6), zu: [.1, .26]}, {t: 'Stromanschluss am Display', an: g.lcd(-21.5, 24, 10), zu: [-.2, .24], ab: .25}, {t: 'Band bleibt daneben', an: g.lcd(-43, 0, 30), zu: [-.14, -.14], ab: .6}]},
    {s: 11, da: 'mattedisplay display band0 pi karte', blick: kopf({von: [-.22, -.3, -1.2], mit: g.pi(42, 28, 6), r: 62}),
      dazu(x, f) { f.schrauben('pischrauben', x, {bis: .94, weg: 40}); },
      marken: [{t: '1', an: g.pi(3.5, 3.5, 3), zu: [-.06, -.06], ab: .22}, {t: '2 gegenüber', an: g.pi(61.5, 52.5, 3), zu: [.12, -.05], ab: .46}, {t: '3', an: g.pi(61.5, 3.5, 3), zu: [.08, -.06], ab: .68}, {t: '4', an: g.pi(3.5, 52.5, 3), zu: [-.08, .06], ab: .9}]},
    {s: 7, da: 'mattedisplay display pi karte pischrauben', blick: {von: [.35, .75, -.75], oben: RAUF, mit: g.pi(6, 28, 8), r: 34},
      dazu(x, f) { const n = 'band' + Math.round(8 * ease(part(x, .12, .72))); f.zeig(n); f.neu(n); },
      marken: [{t: 'Anschluss DISPLAY', an: g.pi(5, 18, 4), zu: [-.1, .24]}, {t: 'Kontakte zu USB und Ethernet', an: g.pi(4.6, 27, 8), zu: [-.14, -.26], ab: .74}, {t: 'verriegeln', an: g.pi(4, 39, 5), zu: [.2, .22], ab: .84}]},
  ],
  hat: [
    {s: 6, da: 'mattedisplay display pi karte pischrauben band8', neu: 'hat', blick: {von: [-.35, -1, -.6], oben: RAUF, mit: g.pi(38, 34, 18), r: 58}, bewegt: [{was: 'hat', k: [[.05, [...mul(INNEN, 46), 0]], [.7, [...mul(INNEN, 22), 0]]]}],
      fluchten: [[8.4, 51.2], [8.4, 53.8], [56.6, 51.2], [56.6, 53.8]].map(([x, y]) => ({am: 'hat', von: g.pi(x, y, 8), zu: g.hat(x, y, -9), ab: .15})),
      marken: [{t: 'Stift 1', an: g.pi(8.4, 51.2, 8), zu: [.2, .16], ab: .2}, {t: '40 Stifte', an: g.pi(40, 53.8, 6), zu: [-.06, .26], ab: .4}, {t: 'Audio-HAT', am: 'hat', an: g.hat(50, 36, 1), zu: [-.16, -.16]}]},
    {s: 6, da: 'mattedisplay display pi karte pischrauben band8', neu: 'hat', blick: {von: [-.35, -1, -.6], oben: RAUF, mit: g.pi(38, 34, 16), r: 56}, bewegt: [{was: 'hat', k: [[.06, [...mul(INNEN, 22), 0]], [.7, still]]}],
      marken: [{t: 'senkrecht drücken', am: 'hat', an: g.hat(28, 40, 2), zu: [-.1, -.24], bis: .75}],
      lupe: {an: g.pi(33.8, 40, 8), n: [1, 0, 0], oben: INNEN, r: 22, t: 'Schnitt durch die Leiste', ab: .2}},
    {s: 6, da: 'mattedisplay display pi karte pischrauben band8 hat', blick: {von: [-.15, -.8, -1], oben: RAUF, mit: g.hat(33, 44, 4), r: 38, schwenk: 30},
      dazu(x, f) { if (x > .15) f.kreis(g.hat(8.4, 52.5, 6), INNEN, 3.4); if (x > .3) f.kreis(g.hat(56.6, 52.5, 6), INNEN, 3.4); },
      marken: [{t: 'zwei Reihen mit je 20 Stiften frei', an: g.hat(32.5, 53, 7), zu: [0, .28], ab: .3}]},
  ],
  anschluss: [
    {s: 6, da: 'mattedisplay ' + stapel, neu: 'steckerj', blick: {von: [-.45, -1.1, -.75], oben: RAUF, mit: g.lcd(-16, 32, 14), r: 44},
      dazu(x, f) { const w = f.mul(g.lcd(0, 1, 0).map((v, i) => v - g.lcd(0, 0, 0)[i]), 22 * (1 - ease(part(x, .08, .75)))); f.setze('steckerj ' + paar('jweg'), w); f.neu(paar('jweg'), false); },
      marken: [{t: 'J1 am Display', an: g.lcd(-21.5, 22, 10), zu: [-.24, -.12]}, {t: 'kommt aus der Schale', an: g.lcd(-14, 72, 3), zu: [.24, .04]}]},
    {s: 9, still: .4, da: 'mattedisplay ' + stapel + ' steckerj ' + paar('jweg'), neu: 'steckerg', blick: {von: [-.42, -.85, -.95], oben: RAUF, mit: g.hat(16, 52, 8), r: 32},
      dazu(x, f) { const w = mul(INNEN, 20 * (1 - ease(part(x, .4, .85)))); f.setze('steckerg ' + paar('gweg'), w); f.neu(paar('gweg'), false); [8.37, 10.91, 13.45].forEach((p, i) => { if (x > .06 + i * .07 && x < .7) f.kreis(pinne(p, 6), INNEN, 1.7); }); },
      marken: [{t: '2 · Rot', an: pinne(8.37, 8), zu: [-.17, .2], ab: .06}, {t: '4 · leer', an: pinne(10.91, 8), zu: [.02, .3], ab: .13, bis: .7}, {t: '6 · Schwarz', an: pinne(13.45, 8), zu: [.22, .24], ab: .2}, {t: 'äußere Reihe am Rand', an: pinne(40, 6), zu: [.02, -.3], ab: .3}]},
    {s: 9, da: 'mattedisplay ' + stapel + ' steckerj steckerg ' + paar('jweg', 'gweg'), blick: {von: [.05, .75, -1], oben: RAUF, mit: g.hat(33, 32, 6), r: 32},
      dazu(x, f) {
        const lp = 32.2 - 5.25, w = f.mul(g.hat(0, -1, 0).map((v, i) => v - g.hat(0, 0, 0)[i]), 16 * (1 - ease(part(x, .04, .34))));
        f.setze(paar('tweg'), w); f.neu(paar('tweg'), false);
        [0, 3.5].forEach((d, i) => { const q = part(x, .38 + i * .28, .64 + i * .28); if (q > 0 && q < 1) f.halte('dreher', add(g.hat(lp + d, 30.6, 8.6), mul(INNEN, 18 * (1 - Math.min(1, 3 * Math.sin(q * Math.PI))))), INNEN, -q * 14); });
      },
      marken: [{t: 'LP · Rot', an: g.hat(26.95, 27, 5), zu: [-.22, .1], ab: .3}, {t: 'LN · Schwarz', an: g.hat(30.45, 27, 5), zu: [-.12, .24], ab: .34}, {t: 'RN und RP leer', an: g.hat(37.4, 27, 5), zu: [.2, .22], ab: .5}]},
    {s: 7, da: 'mattedisplay ' + stapel + ' steckerj steckerg ' + paar('jweg', 'gweg', 'tweg'), blick: kopf({von: [-.3, -.5, -1.1], mit: g.hat(30, 42, 4), r: 62, schwenk: 30}),
      dazu(x, f) { [[g.hat(10.9, 53.8, 16), 7], [g.lcd(-21.5, 28, 11), 6], [g.hat(28.7, 30.4, 9.4), 5]].forEach(([p, r], i) => { if (x > .1 + i * .2) f.kreis(p, INNEN, r); }); },
      marken: [{t: 'Stift 2, 4, 6', an: g.hat(10.9, 53.8, 16), zu: [-.2, -.02], ab: .1}, {t: 'J1 am Display', an: g.lcd(-21.5, 28, 11), zu: [-.16, .22], ab: .3}, {t: 'LP und LN', an: g.hat(28.7, 30.4, 9.4), zu: [.12, -.26], ab: .5}]},
  ],
  schliessen: [
    {s: 6, da: 'schale buchse ton', blick: {von: [-.7, -1, .55], oben: Z, mit: [0, 44, 66], r: 124}, dazu(x, f) { heben(12 - 2 * ease(part(x, .1, .8)), f); f.neu(satz); },
      marken: [{t: 'Glas nach oben', am: 'display', an: g.slope(-30, 60, 1), zu: [-.04, -.18]}, {t: 'Pi zeigt nach innen', am: 'pi', an: g.pi(80, 56, 12), zu: [.14, .14], ab: .3}]},
    {s: 6, da: 'schale buchse ton', blick: {von: [-.35, 1, .85], oben: Z, mit: [0, 50, 66], r: 112, schwenk: 18}, dazu(x, f) { heben(11, f); },
      marken: [{t: 'Rand bleibt frei', an: [40, 97, 85], zu: [-.1, .26], ab: .1}, {t: 'Kabel nach innen', an: [-14, 60, 100], zu: [.28, -.02], ab: .35}]},
    {s: 8, still: .6, da: 'schale buchse ton', blick: {von: [-.7, -1, .6], oben: Z, mit: [0, 50, 50], r: 108}, dazu(x, f) { heben(11 * (1 - ease(part(x, .06, .82))), f); f.neu(satz); },
      marken: [{t: 'gerade absenken', am: 'display', an: g.slope(-30, 70, 1), zu: [-.04, -.2], bis: .75}],
      lupe: {an: g.slope(30, 9, 5), n: [1, 0, 0], oben: Z, r: 16, t: 'Glas liegt im Rand', ab: .5}},
    {s: 7, da: 'schale buchse ton ' + stapel, neu: 'usbstecker', blick(x) { return x < .5 ? {von: [.6, 1, .55], oben: Z, mit: [10, 70, 40], r: 106} : {von: [-.6, -1, .8], oben: Z, mit: [0, 52, 42], r: 96}; },
      bewegt: [{was: 'usbstecker', k: [[.05, [0, 50, 0, 0]], [.4, still]]}], marken: [{t: 'bündig rundum', an: g.slope(-40, 12, .9), zu: [-.02, .3], ab: .7}]},
  ],
  };
};
