/* Drehbuch der Montageseiten: je Aufgabe ein Abschnitt, in derselben Reihenfolge wie in schritte.py.
   s Dauer in Sekunden · da graue Teile · neu orange Teile · bewegt Wege, k = [[Zeit 0…1, Wert], …]
   Wert ist eine Verschiebung [x, y, z, Winkel] oder die Stelle auf einem geprüften Weg (weg).
   marken Beschriftung, zu = Versatz der Schrift als Anteil des Bildes · masse Maßlinien · lupe Schnitt, n zeigt zum Betrachter. */
window.cassettoFilme = (P, g) => {
  'use strict';
  const {add, mul, ease, part, AUS, EIN, QUER, INNEN} = g, M = P.buchse, Z = [0, 0, 1], NACHVORN = [0, -1, 0];
  const RAUF = [0, 0, -1];                                   // Gerät steht kopfüber, Öffnung oben
  const vorn = (more = {}) => ({von: [-.55, -.85, -1.15], oben: RAUF, mit: [0, 73, 43], r: 104, ...more});
  const hinten = (more = {}) => ({von: [-.5, .95, -1.2], oben: RAUF, mit: [0, 73, 43], r: 104, ...more});
  const muttern = 'mutter0 mutter1 mutter2 mutter3', magnet = 'fassung buchse riegel riegelschrauben';
  const s1 = 'schale ' + muttern + ' ' + magnet, bild = 'rahmen auflage display', s2 = s1 + ' ' + bild + ' rahmenschrauben';
  const s3 = s2 + ' tonlinks tonrechts ringlinks ringrechts tonschrauben', s4 = s3 + ' sockel led scheibe sockelschrauben';
  const s5 = s4 + ' pi karte pischrauben band8 strom', s6 = s4 + ' pi karte pischrauben band8 hat adapter', s7 = s6 + ' lage schutz armlinks armrechts';
  const akku = 'ups zelle platte schlitten schlittenschrauben', s8 = s7 + ' hebel laschenschrauben ' + akku;
  const s9 = s8 + ' kabel tonkabel ledkabel h1 usbc', [lx, ly, lz] = P.hebel, NULL = P.schieber_null;
  const ab9 = s9.replace(' h1', ' h16') + ' usba';           // USB-A gezogen
  const still = [0, 0, 0, 0], ein = (from, a = .05, b = .75) => [[a, from], [b, still]];
  const zwoelf = [...P.laschen.map(p => [p, Z]), ...P.arme.map(p => [p, Z]), ...P.rahmen.map(p => [p, Z]), ...P.gitter.map(p => [p, NACHVORN])];
  const tiefen = [10, 10, 6.5, 6.5, 6.5, 6.5, 5.5, 5.5, 7.5, 7.5, 7.5, 7.5];   // bis zum Grund der gedruckten Löcher
  const riegelloch = [[-8, -10.4], [8, -10.4], [8, 10.4], [-8, 10.4]].map(([x, y]) => add(M, [x, 0, 0], mul(QUER, y), mul(EIN, 5)));
  const gezogen = [0, -4, -22, 0];
  const h1 = n => 'h1' + (Math.round(6 * n) || '');      // Kabel am USB-A-Stecker, 0 gesteckt, 1 gezogen
  const bandan = n => 'band' + Math.round(8 * ease(n));

  return {
  einsaetze: [
    {s: 4.5, da: 'matte', neu: 'schale', blick: vorn({r: 122, mit: [0, 73, 38], schwenk: 14}), bewegt: [{was: 'schale', k: ein([0, 0, -46, 0])}],
      marken: [{t: 'Öffnung oben', an: [10, 60, 4], zu: [.05, -.3], ab: .6}, {t: 'weiche Unterlage', an: [70, -16, 86], zu: [-.1, .1], ab: .1}]},
    {s: 12, da: 'matte schale', blick: vorn({von: [-.4, -.8, -1.3], r: 100}),
      dazu(x, f) {
        P.eckdome.forEach((p, i) => {
          const q = part(x, i * .24, i * .24 + .23), away = q < .3 ? -30 * (1 - ease(q / .3)) : q < .8 ? -5 * (1 - ease((q - .3) / .5)) : 0;
          const up = q < .3 ? -30 * (1 - ease(q / .3)) - 5 * ease(q / .3) : away;
          if (q > 0) f.setze('mutter' + i, [0, 0, up]);
          f.neu('mutter' + i);
          if (q > 0 && q < 1) f.halte('kolben', add(p, [0, 0, up - 34 * ease(part(q, .84, 1))]), RAUF);
          else if (!q) f.kreis(add(p, [0, 0, -.4]), Z, 4.6);
        });
      },
      marken: [{t: 'M3-Mutter', an: P.eckdome[0], zu: [.03, .13], ab: .24}, {t: 'Lötkolben', an: add(P.eckdome[0], [0, 0, -30]), zu: [-.13, -.03], ab: .08, bis: .2}],
      lupe: {an: add(P.eckdome[0], [0, 0, 4]), n: [0, -1, 0], r: 11, t: 'Schnitt: gerade und bündig', ab: .04, bis: .3}},
    {s: 15, da: 'matte schale ' + muttern, blick: {von: [-.12, .5, -1], oben: [0, 1, 0], mit: [0, 72, 43], r: 98},
      dazu(x, f) { f.reihe('bohrer', zwoelf.slice(0, 1), x, {ab: .02, bis: .3, tief: 10, kreis: 4}); f.reihe('bohrer', zwoelf.slice(1), x, {ab: .3, tief: tiefen.slice(1), kreis: 4}); },
      marken: [{t: 'Bohrer 2,05 mm', an: add(P.laschen[0], [0, 0, -14]), zu: [.18, .02], ab: .1, bis: .28}, {t: 'Schienen 10 mm', an: P.laschen[1], zu: [.04, .2], ab: .3, bis: .37},
        {t: 'Arme 6,5 mm', an: P.arme[2], zu: [-.04, -.22], ab: .37, bis: .62}, {t: 'Displayrahmen 5,5 mm', an: P.rahmen[0], zu: [-.1, .2], ab: .62, bis: .74}, {t: 'Lautsprecher 7,5 mm', an: P.gitter[2], zu: [.02, -.26], ab: .74}],
      lupe: {an: add(P.laschen[0], [0, 0, 3]), n: [-1, 0, 0], r: 16, t: 'Schnitt: nicht durchbohren', ab: .04, bis: .28}},
    {s: 15, da: 'matte schale ' + muttern, blick: {von: [-.12, .5, -1], oben: [0, 1, 0], mit: [0, 72, 43], r: 98},
      dazu(x, f) { f.reihe('gewinde', zwoelf, x, {tief: tiefen, kreis: 4}); },
      marken: [{t: 'dieselben 12 Löcher', an: P.arme[2], zu: [-.04, -.24]}, {t: 'Gewindebohrer M2,5', an: add(P.laschen[0], [0, 0, -14]), zu: [.2, .02], ab: .02, bis: .08}]},
    {s: 16, da: 'schale', blick: {von: [.45, 1, .35], oben: Z, mit: [-8, 147, 42], r: 82},
      dazu(x, f) { const vier = P.sockel.map(p => [p, NACHVORN]); f.reihe('bohrer', vier, x, {bis: .46, tief: 9, kreis: 0}); f.reihe('gewinde', vier, x, {ab: .48, bis: .95, tief: 9, kreis: 4.4}); },
      marken: [{t: 'bleibt glatt', an: P.lichtloch, zu: [-.02, -.24]}, {t: '1 · Bohrer 2,05 mm', an: P.sockel[1], zu: [.1, .2], ab: .02, bis: .46}, {t: '2 · Gewinde M2,5', an: P.sockel[1], zu: [.1, .2], ab: .48}],
      lupe: {an: add(P.sockel[3], [0, -3, 0]), n: [1, 0, 0], oben: Z, r: 15, t: 'höchstens 9 mm tief', ab: .24, bis: .46}},
    {s: 11, blick: {von: add(EIN, [-.35, 0, 0]), oben: QUER, mit: add(M, [-21, 0, 0]), r: 36}, neu: '',
      dazu(x, f) {
        const go = [-46, 0, 0], loch = g.griffloch.map(p => add(p, go));
        f.setze('fassung', [0, 0, 0]); f.setze('griff', go); f.neu('fassung griff', false);
        f.reihe('gewinde', [...riegelloch, ...loch].map(p => [p, AUS]), x, {bis: .96, tief: 5, hoch: 14, kreis: 2.2});
      },
      marken: [{t: 'Fassung D05 · 4 Löcher', an: add(M, [0, 0, 0], mul(QUER, -12)), zu: [.02, .2]}, {t: 'Griff D08 · 2 Löcher', an: add(M, [-46, 0, 0], mul(QUER, -7)), zu: [0, .24]}]},
    {s: 7, da: 'schale ' + muttern, neu: 'schlitten', blick: vorn({mit: [0, 73, 16], r: 122}), bewegt: [{was: 'schlitten', k: [[.04, [0, 0, -72, 0]], [.42, still], [.56, still], [.95, [0, 0, -72, 0]]]}],
      marken: [{t: 'Akkuschlitten D04', am: 'schlitten', an: [10, 142, 14], zu: [.1, -.12]}, {t: 'zwei Schienen', an: [34, 137, 14], zu: [-.16, .3], ab: .75}, {t: 'leicht laufend', am: 'schlitten', an: [-60, 142, 40], zu: [.14, .12], ab: .3, bis: .72}]},
    {s: 7, da: 'schale ' + muttern, neu: 'deckel', blick: vorn({mit: [0, 73, 22], r: 118}), bewegt: [{was: 'deckel', weg: 'Deckel mit Schaltschieber', out: 60, k: [[.04, -.6], [.45, 1], [.62, 1], [.96, -.6]]}],
      marken: [{t: 'Deckel D02', am: 'deckel', an: [-50, 130, 1], zu: [-.02, -.2]}, {t: 'rundum bündig', an: [-20, 1, 2], zu: [-.05, .3], ab: .45, bis: .64}]},
  ],
  magnet: [
    {s: 9, da: 'buchse', neu: 'litzeplus litzeminus', blick: {von: [.45, -1, .75], oben: Z, mit: add(M, mul(EIN, 9), [0, 0, 2]), r: 22},
      dazu(x, f) {
        [['litzeplus', -1], ['litzeminus', 1]].forEach(([name, side], i) => {
          const q = part(x, i * .46, i * .46 + .46);
          if (q <= 0) return f.zeig(name, false);
          f.setze(name, add(mul(EIN, 16 * (1 - ease(q / .35))), [side * 10 * (1 - ease(q / .35)), 0, 0]));
          if (q > .3 && q < 1) f.halte('kolben', add(g.pin(side), [side * (1.6 + 16 * (1 - ease(part(q, .3, .5)) + ease(part(q, .8, 1)))), 0, 0]), [side * .8, -.45, .5]);
        });
      },
      marken: [{t: 'Magnetbuchse MPF, Rückseite', an: add(M, [6, 0, 0], mul(EIN, 3), mul(QUER, -2)), zu: [-.14, .26]}, {t: 'mindestens 100 mm lang', an: add(g.pin(-1), [-17, -4, 8], mul(EIN, 19)), zu: [.12, -.14], ab: .2}, {t: 'kurz, wenig Hitze', an: g.pin(1), zu: [.2, .16], ab: .62}]},
    {s: 6, da: 'buchse litzeminus', neu: 'litzeplus', blick: {von: [.45, -1, .75], oben: Z, mit: add(M, mul(EIN, 9), [0, 0, 2]), r: 22},
      dazu(x, f) { for (const name of ['huelleplus', 'huelleminus']) { const q = part(x, .3, .75); f.neu(name); if (q > 0) f.setze(name, mul(EIN, 5 * (1 - ease(q)))); } },
      marken: [{t: '+ selbst festlegen', an: add(g.pin(-1), [-9, -2, 4], mul(EIN, 18)), zu: [.02, -.2]}, {t: 'isolieren', an: add(g.pin(1), mul(EIN, 5)), zu: [.2, .12], ab: .7}]},
    {s: 7, da: 'fassung', neu: 'buchse aderplus huelleplus aderminus huelleminus', blick: {von: [.75, -1, .8], oben: Z, mit: add(M, mul(EIN, 11)), r: 38},
      bewegt: [{was: 'buchse aderplus huelleplus aderminus huelleminus', k: ein([...mul(EIN, 26), 0], .06, .6)}],
      marken: [{t: 'Fassung D05', an: add(M, [-11, 0, 0], mul(QUER, -12)), zu: [-.12, .14]}, {t: 'Kleber nur auf den Flansch', an: add(M, [6, 0, 0], mul(EIN, 1), mul(QUER, -3)), zu: [.12, .24], ab: .66}],
      lupe: {an: M, n: [1, 0, 0], oben: Z, r: 14, t: 'Kontakte bleiben frei', ab: .3}},
    {s: 8, da: 'schale', neu: 'fassung buchse aderplus huelleplus aderminus huelleminus', blick: {von: [.5, 1, -.95], oben: Z, mit: add(M, mul(AUS, 14), [-6, 0, 0]), r: 50},
      bewegt: [{was: 'fassung buchse aderplus huelleplus aderminus huelleminus', k: ein([...mul(AUS, 64), 0], .05, .8)}],
      marken: [{t: 'Adern zuerst', am: 'fassung', an: add(M, mul(EIN, 40)), zu: [-.16, -.12], bis: .45}, {t: 'Nische', an: add(M, [-14, 0, 12]), zu: [-.16, -.1], ab: .5}],
      lupe: {an: M, n: [1, 0, 0], oben: Z, r: 26, t: 'Schnitt: innen links, außen rechts', ab: .25}},
    {s: 7, da: 'schale fassung buchse aderplus huelleplus aderminus huelleminus', neu: 'riegel', blick: {von: [-.55, -1, 1.2], oben: Z, mit: add(M, mul(EIN, 8)), r: 36},
      bewegt: [{was: 'riegel', k: ein([...mul(EIN, 32), 0], .05, .75)}],
      marken: [{t: 'Riegel D06', am: 'riegel', an: add(M, [-10, 0, 0], mul(EIN, 9), mul(QUER, 9)), zu: [-.14, -.12]}],
      lupe: {an: M, n: [1, 0, 0], oben: Z, r: 26, t: 'Schnitt: Riegel von innen', ab: .3}},
    {s: 11, da: 'schale fassung buchse riegel aderplus huelleplus aderminus huelleminus', blick: {von: [-.55, -1, 1.2], oben: Z, mit: add(M, mul(EIN, 10)), r: 36},
      dazu(x, f) { f.schrauben('riegelschrauben', x, {bis: .94, weg: 34}); },
      marken: [{t: '4 × M2 × 8', an: add(M, [-8, 0, 0], mul(QUER, -10.4), mul(EIN, 10)), zu: [-.14, .16], ab: .2}],
      lupe: {an: add(M, [-8, 0, 0]), n: [-1, 0, 0], oben: Z, r: 20, t: 'Köpfe höchstens Ø 4,1 mm', ab: .2}},
    {s: 6, da: 'schale riegel riegelschrauben', neu: 'fassung buchse', blick: {von: [.05, 1, -.85], oben: Z, mit: add(M, mul(AUS, 2)), r: 32, schwenk: 40},
      marken: [{t: 'Kontakte bündig', an: M, zu: [.2, -.16], ab: .1}, {t: 'außen keine Schraube', an: add(M, [-10, 0, 0], mul(QUER, 8)), zu: [-.2, -.14], ab: .3}]},
  ],
  rahmen: [
    {s: 6.5, da: 'rahmen', neu: 'auflage', blick: {von: [-.5, -.8, 1], oben: Z, mit: [0, 52, 62], r: 94, schwenk: 12}, bewegt: [{was: 'auflage', k: ein([...mul(INNEN, -46), 0], .05, .7)}],
      marken: [{t: 'Rahmen D03', an: g.mitte('rahmen').map((v, i) => i ? v : -72), zu: [-.02, -.24]}, {t: 'keine Falten, keine Überlappung', am: 'auflage', an: g.slope(30, 4, g.glas), zu: [.05, .2], ab: .72}],
      lupe: {an: g.slope(0, 5, g.glas + 3), n: [1, 0, 0], oben: Z, r: 8, dz: .5, t: 'Auflage 0,35 mm', ab: .6}},
    {s: 5.5, da: 'mattedisplay', neu: 'display band0 strom', blick: {von: [-.55, -.85, -.95], oben: RAUF, mit: [0, 52, 56], r: 100}, bewegt: [{was: 'display band0 strom', k: ein([...mul(INNEN, 56), 0])}],
      marken: [{t: 'Glas nach unten', am: 'display', an: g.slope(-60, 2, g.glas), zu: [-.02, .2]}, {t: 'weiche Unterlage', an: g.slope(86, 0, g.glas - 1), zu: [-.02, .15], ab: .3}]},
    {s: 8, da: 'mattedisplay display', neu: 'rahmen auflage band0 strom', blick: {von: [-.55, -.85, -.95], oben: RAUF, mit: [0, 52, 48], r: 104}, bewegt: [{was: 'rahmen auflage', k: ein([...mul(INNEN, 74), 0], .05, .72)}],
      marken: [{t: 'beide Kabel durch die Öffnung', an: g.lcd(-13, 32, 42), zu: [.16, -.12], ab: .02, bis: .5}, {t: 'Rahmen D03', am: 'rahmen', an: g.mitte('rahmen').map((v, i) => i ? v : 74), zu: [.02, -.16], bis: .55}, {t: 'Schraubohren hinten', am: 'rahmen', an: [-67.5, 99.2, 77.6], zu: [.0, .3], ab: .64}, {t: 'Stromkabel', an: [-12.5, 31, 22], zu: [-.2, .34], ab: .64}],
      lupe: {an: g.slope(0, 9, g.glas + 4), n: [1, 0, 0], r: 13, t: 'berührt nur den Glasrand', ab: .62}},
  ],
  display: [
    {s: 6, da: 'matte ' + s1, blick: vorn({von: [-.4, -.75, -1.25], mit: [0, 66, 43], r: 104}), neu: '',
      dazu(x, f) { const a = x * 11, p = g.slope(Math.sin(a * .7) * 58, 52 + Math.cos(a) * 44, 3.5); f.setze('lappen', p); f.neu('lappen'); },
      marken: [{t: 'staubfrei wischen', am: 'lappen', an: [0, 0, 0], zu: [.2, -.18]}, {t: 'weiche Unterlage', an: [70, -16, 86], zu: [-.1, .1]}]},
    {s: 8, da: 'matte ' + s1, neu: bild + ' band0 strom', blick: vorn({von: [-.75, -.75, -.95], mit: [0, 66, 30], r: 116}),
      bewegt: [{was: bild + ' band0 strom', weg: 'Display im Rahmen', out: 60, k: [[.03, -1], [.4, 0], [.95, g.stufe('Display im Rahmen', 10)]]}],
      marken: [{t: 'Vorderkante zuerst', am: 'rahmen', an: g.slope(-50, 0, 2), zu: [-.06, .22], bis: .55}],
      lupe: {an: [0, 30, 46], n: [1, 0, 0], r: 40, t: 'Schnitt von der Seite', ab: .4}},
    {s: 8, da: 'matte ' + s1, neu: bild + ' band0 strom', blick: vorn({von: [-.75, -.75, -.95], mit: [0, 66, 40], r: 108}),
      bewegt: [{was: bild + ' band0 strom', weg: 'Display im Rahmen', k: [[.05, g.stufe('Display im Rahmen', 10)], [.85, 1]]}],
      marken: [{t: 'hinten absenken', am: 'rahmen', an: g.slope(56, 100, 5), zu: [.0, -.24], ab: .15}],
      lupe: {an: [0, 19, 52], n: [1, 0, 0], r: 24, t: 'unter den Keil schieben', ab: .02}},
    {s: 9, da: 'matte ' + s1 + ' ' + bild + ' band0 strom', blick: vorn({von: [-.35, -.75, -1.3], mit: [0, 72, 43], r: 98}),
      dazu(x, f) { f.schrauben('rahmenschrauben', x, {ab: .04, bis: .9, weg: 60}); },
      marken: [{t: '2 × M2,5 × 8', an: [-67.5, 99.2, 73], zu: [.18, .1], ab: .3}, {t: 'nur leicht anziehen', an: [67.5, 99.2, 73], zu: [-.16, -.18], ab: .74}]},
  ],
  ton: [
    {s: 11, da: 'tonlinks tonrechts', neu: 'tonadernlinks tonadernrechts', blick: {von: [-.45, 1, -.75], oben: RAUF, mit: [0, 24, 36], r: 66},
      dazu(x, f) {
        [['tonadernlinks', -46], ['tonadernrechts', 46]].forEach(([name, cx], i) => {
          const q = part(x, i * .46, i * .46 + .46);
          if (q <= 0) return f.zeig(name, false);
          f.setze(name, [0, 24 * (1 - ease(q / .25)), 0]);
          for (const [k, a] of [[-2.6, .25], [2.6, .6]]) { const r = part(q, a, a + .35); if (r > 0 && r < 1) f.halte('kolben', add([cx + k, 11.4, g.tonstift], mul([k < 0 ? -1 : 1, .35, .55], 14 * (1 - Math.min(1, 2.2 * Math.sin(r * Math.PI))))), [k < 0 ? -1 : 1, .35, .55]); }
        });
      },
      marken: [{t: 'links', an: [-46, 23, 24], zu: [.02, -.3], ab: .3}, {t: 'rechts', an: [46, 23, 24], zu: [-.02, -.22], ab: .72}]},
    {s: 6, da: 'tonlinks tonrechts tonadernlinks tonadernrechts', neu: 'randlinks randrechts', blick: {von: [-.45, 1, -.75], oben: RAUF, mit: [0, 24, 36], r: 66},
      bewegt: [{was: 'randlinks', k: ein([0, 34, 0, 0], .04, .45)}, {was: 'randrechts', k: ein([0, 34, 0, 0], .45, .86)}],
      marken: [{t: 'weicher Streifen auf den Rand', an: [-46, 6, 8.4], zu: [.12, -.18], ab: .3}]},
    {s: 9, da: s2 + ' band0 strom', neu: 'tonlinks randlinks tonadernlinks tonrechts randrechts tonadernrechts', blick: vorn({von: [-.55, 1, -.95], mit: [0, 55, 36], r: 104}),
      bewegt: [{was: 'tonlinks randlinks tonadernlinks', weg: 'Lautsprecher links', k: [[.02, -.7], [.46, 1]]}, {was: 'tonrechts randrechts tonadernrechts', weg: 'Lautsprecher rechts', k: [[.48, -.7], [.94, 1]]}],
      marken: [{t: 'Membran zum Gitter', am: 'tonlinks', an: [-46, 4, 27], zu: [.02, .24], ab: .3}],
      lupe: {an: [-46, 22, 28], n: [-1, 0, 0], r: 30, t: 'Schnitt: links das Gitter', ab: .2, bis: .5}},
    {s: 7, da: s2 + ' tonlinks randlinks tonadernlinks tonrechts randrechts tonadernrechts band0 strom', neu: 'ringlinks ringrechts', blick: vorn({von: [-.55, 1, -.95], mit: [0, 45, 36], r: 92}),
      bewegt: [{was: 'ringlinks', k: [[.02, [0, 32, -66, 0]], [.26, [0, 32, 0, 0]], [.44, still]]}, {was: 'ringrechts', k: [[.44, [0, 32, -66, 0]], [.7, [0, 32, 0, 0]], [.88, still]]}],
      marken: [{t: 'Tonring D09', am: 'ringlinks', an: [-62, 13, 24], zu: [-.02, .22], ab: .1}],
      lupe: {an: [-46, 9, 44], n: [-1, 0, 0], r: 13, t: 'drückt nur auf den Rand', ab: .4}},
    {s: 11, da: s2 + ' tonlinks randlinks tonadernlinks tonrechts randrechts tonadernrechts ringlinks ringrechts band0 strom', blick: vorn({von: [-.4, 1, -.95], mit: [0, 35, 36], r: 88}),
      dazu(x, f) { f.schrauben('tonschrauben', x, {bis: .94, weg: 40, tool: 'kurz'}); },
      marken: [{t: '4 × M2,5 × 8', an: [-69.5, 15, 31], zu: [.04, .24], ab: .2}]},
    {s: 7, da: s2 + ' ringlinks ringrechts tonschrauben band0 strom', neu: 'tonlinks tonrechts', blick: vorn({von: [-.55, 1, -.9], mit: [0, 35, 36], r: 88, schwenk: 26}),
      marken: [{t: 'nichts klappert', an: [46, 22, 27], zu: [-.02, .24], ab: .3}],
      lupe: {an: [46, 14, 28], n: [-1, 0, 0], r: 25, t: 'Membran bleibt frei', ab: .06}},
  ],
  lichteinbau: [
    {s: 6, da: 'sockel', neu: 'klebeband', blick: {von: [.4, 1, .75], oben: Z, mit: [0, 152, 56], r: 78}, bewegt: [{was: 'klebeband', k: ein([0, 34, 0, 0])}],
      marken: [{t: 'Lichtsockel D10', an: [-40, 157, 62], zu: [.02, .26]}, {t: 'weißes Klebeband', am: 'klebeband', an: [20, 148, 73], zu: [.02, -.2]}]},
    {s: 8, da: 'sockel klebeband', neu: 'led lichtadern', blick: {von: [.4, 1, .75], oben: Z, mit: [0, 150, 56], r: 80}, bewegt: [{was: 'lichtadern led', k: ein([0, 40, 0, 0], .04, .62)}],
      marken: [{t: 'Anfang am Loch', an: P.lichtloch, zu: [-.1, .28], ab: .6}, {t: 'LEDs zeigen heraus', am: 'led', an: [0, 150, 73], zu: [0, -.22]}, {t: 'Adern durchs Loch', an: [62.6, 116, 48.9], zu: [-.2, .05], ab: .3, bis: .6}]},
    {s: 8, da: 'sockel led lichtadern', neu: 'scheibe kleber', blick: {von: [.4, 1, .75], oben: Z, mit: [0, 152, 56], r: 78},
      dazu(x, f) { f.zeig('kleber', x > .12); f.setze('scheibe', [0, 38 * (1 - ease(part(x, .34, .8))), 0]); f.neu('scheibe kleber'); },
      marken: [{t: '4 kleine Klebepunkte', an: [68, 153.6, 78.4], zu: [-.1, -.13], ab: .14, bis: .5}, {t: 'Streuscheibe D12', am: 'scheibe', an: [-40, 154, 74], zu: [-.02, -.2], ab: .4}],
      lupe: {an: [0, 152.5, 73], n: [1, 0, 0], oben: Z, r: 10, t: 'Luft über den LEDs', ab: .6}},
    {s: 7, da: s3 + ' band0 strom', neu: 'sockel led scheibe lichtadern', blick: {von: [.75, 1, .55], oben: Z, mit: [0, 118, 44], r: 112},
      bewegt: [{was: 'sockel led scheibe lichtadern', k: [[.04, [0, 78, 0, 0]], [.55, [0, 34, 0, 0]], [.95, still]]}],
      marken: [{t: 'Adern zuerst', am: 'lichtadern', an: [62.6, 116, 48.9], zu: [.06, .26], bis: .55}, {t: 'Aussparung zur Magnetnische', an: add(M, [8, 10, 0]), zu: [-.14, .2], ab: .6}]},
    {s: 11, da: s3 + ' sockel led scheibe band0 strom', blick: {von: [.35, 1, .3], oben: Z, mit: [-8, 147, 44], r: 88},
      dazu(x, f) { f.schrauben('sockelschrauben', x, {bis: .94, weg: 60}); },
      marken: [{t: '4 × M2,5 × 12', an: add(P.sockel[1], [0, 6, 0]), zu: [.16, -.24], ab: .3}, {t: 'nur leicht anziehen', an: add(P.sockel[2], [0, 6, 0]), zu: [.06, .16], ab: .76}]},
    {s: 7, da: s4 + ' band0 strom', neu: 'schlitten', blick: vorn({mit: [0, 73, 20], r: 118}), bewegt: [{was: 'schlitten', k: [[.04, [0, 0, -78, 0]], [.45, still], [.6, still], [.95, [0, 0, -78, 0]]]}],
      marken: [{t: 'gleitet frei', am: 'schlitten', an: [10, 142, 14], zu: [.1, -.12]}, {t: 'Nische bleibt offen', an: add(M, [10, 0, -10]), zu: [.02, .22], ab: .3}]},
  ],
  pi: [
    {s: 5.5, da: 'pi', neu: 'karte', blick: {von: [-.75, -.5, -1], oben: RAUF, mit: g.pi(40, 28, 4), r: 56},
      dazu(x, f) { const a = g.pi(0, 0, 0), b = g.pi(-26 * (1 - ease(part(x, .1, .7))), 0, 0); f.setze('karte', b.map((v, i) => v - a[i])); },
      marken: [{t: 'microSD, unten am Pi', am: 'karte', an: g.pi(-1.5, 28, -2.5), zu: [-.24, .1]}]},
    {s: 8, da: s4 + ' band0 strom', neu: 'pi karte', blick: vorn({von: [-.7, -.8, -1.05], mit: [0, 73, 30], r: 112}), bewegt: [{was: 'pi karte', weg: 'Pi mit HAT und Adapter', out: 70, k: [[.03, -1], [.38, 0], [.92, 1]]}],
      marken: [{t: 'ohne HAT', am: 'pi', an: g.pi(40, 28, 2), zu: [.2, -.18], bis: .5}, {t: 'Band bleibt daneben', an: g.lcd(-43, 0, 30), zu: [-.16, .02], ab: .6}],
      lupe: {an: [-37.8 + 20.5, 60, 50], n: [1, 0, 0], r: 44, t: 'Schnitt: vier Stützen', ab: .45}},
    {s: 11, da: s4 + ' band0 strom pi karte', blick: vorn({von: [-.22, -.1, -1.2], mit: [2, 58, 43], r: 70}),
      dazu(x, f) { f.schrauben('pischrauben', x, {bis: .94, weg: 40}); },
      marken: [{t: '1', an: g.pi(3.5, 3.5, 3), zu: [-.06, -.06], ab: .22}, {t: '2 gegenüber', an: g.pi(61.5, 52.5, 3), zu: [.12, -.05], ab: .46}, {t: '3', an: g.pi(61.5, 3.5, 3), zu: [.08, -.06], ab: .68}, {t: '4', an: g.pi(3.5, 52.5, 3), zu: [-.08, .06], ab: .9}]},
    {s: 7, da: 'display rahmen pi karte pischrauben', blick: {von: [.35, .75, -.75], oben: RAUF, mit: g.pi(6, 28, 8), r: 34},
      dazu(x, f) { const n = bandan(part(x, .12, .72)); f.zeig(n); f.neu(n); },
      marken: [{t: 'Anschluss DISPLAY', an: g.pi(5, 18, 4), zu: [-.1, .24]}, {t: 'Kontakte zu USB und Ethernet', an: g.pi(4.6, 27, 8), zu: [-.14, -.26], ab: .74}, {t: 'verriegeln', an: g.pi(4, 39, 5), zu: [.2, .22], ab: .84}]},
  ],
  hat: [
    {s: 6, da: 'display rahmen pi karte pischrauben band8', neu: 'hat', blick: {von: [-.35, -1, -.5], oben: RAUF, mit: g.pi(38, 34, 20), r: 58}, bewegt: [{was: 'hat', k: [[.05, [...mul(INNEN, 46), 0]], [.7, [...mul(INNEN, 22), 0]]]}],
      fluchten: [[8.4, 51.2], [8.4, 53.8], [56.6, 51.2], [56.6, 53.8]].map(([x, y]) => ({am: 'hat', von: g.pi(x, y, 8), zu: g.hat(x, y, -9), ab: .15})),
      marken: [{t: 'Pin 1', an: g.pi(8.4, 51.2, 8), zu: [.14, .16], ab: .2}, {t: '40 Pins', an: g.pi(40, 53.8, 6), zu: [-.05, .26], ab: .4}, {t: 'Audio-HAT', am: 'hat', an: g.hat(50, 34, 1), zu: [-.16, -.14]}]},
    {s: 6, da: 'display rahmen pi karte pischrauben band8', neu: 'hat', blick: {von: [-.35, -1, -.5], oben: RAUF, mit: g.pi(38, 34, 16), r: 56}, bewegt: [{was: 'hat', k: [[.06, [...mul(INNEN, 22), 0]], [.7, still]]}],
      marken: [{t: 'senkrecht drücken', am: 'hat', an: g.hat(32, 30, 2), zu: [-.1, -.22], bis: .75}],
      lupe: {an: g.pi(33.8, 40, 8), n: [1, 0, 0], r: 22, t: 'Schnitt durch die Leiste', ab: .2}},
    {s: 6, da: 'display rahmen pi karte pischrauben band8 hat', blick: {von: [-.15, -.8, -1], oben: RAUF, mit: g.hat(33, 40, 4), r: 38, schwenk: 30},
      dazu(x, f) { if (x > .15) f.kreis(g.hat(8.4, 52.5, 6), INNEN, 3.4); if (x > .3) f.kreis(g.hat(56.6, 52.5, 6), INNEN, 3.4); },
      marken: [{t: 'zwei Reihen mit je 20 Stiften frei', an: g.hat(32.5, 53, 7), zu: [0, .28], ab: .3}]},
    {s: 6, da: s5 + ' hat', blick: vorn({von: [-.4, -.7, -1.2], mit: [0, 62, 38], r: 84}),
      dazu(x, f) { [[3.5, 29.5], [61.5, 29.5], [3.5, 52.5], [61.5, 52.5]].forEach(([a, b], i) => { if (x > .15 + i * .12) f.kreis(g.hat(a, b, 1), INNEN, 4); }); f.setze('hat', f.drehen(g.hat(32, 52, -8), [1, 0, 0], Math.sin(Math.min(x, .5) * 50) * .012 * (x < .5 ? 1 : 0))); },
      marken: [{t: 'darf nicht wackeln', an: g.hat(61.5, 29.5, 1), zu: [.02, -.28], ab: .3}]},
  ],
  platinen: [
    {s: 5, neu: 'lage', blick: {von: [-.12, -.12, -1], oben: [0, 1, 0], mit: g.mitte('lage'), r: 19},
      masse: [{t: 'Modell: 16,5 mm', von: [-70.75, 35, 9], bis: [-54.25, 35, 9], zu: [0, .1], ab: .15}],
      marken: [{t: 'Lagesensor', an: [-62.5, 47, 10], zu: [.18, -.1]}]},
    {s: 10, da: s6, neu: 'lage', blick: vorn({von: [-.35, -.95, -1.15], mit: [-34, 44, 26], r: 62}), bewegt: [{was: 'lage', weg: 'Lagesensor', out: 30, k: [[.02, -1], [.34, 1]]}],
      dazu(x, f) { f.schrauben('armlinks', x, {ab: .38, bis: .95}); },
      marken: [{t: 'Bauteile zum Deckel', am: 'lage', an: [-62.5, 44, 9], zu: [.16, -.2], bis: .42}, {t: '2 × M2,5 × 6 mit Isolierscheiben', an: [-54.25, 35, 9], zu: [.1, .2], ab: .55}]},
    {s: 10, da: s6 + ' lage armlinks', neu: 'schutz', blick: vorn({von: [.35, -.95, -1.15], mit: [34, 44, 26], r: 62}), bewegt: [{was: 'schutz', weg: 'Schutzplatine', out: 30, k: [[.02, -1], [.34, 1]]}],
      dazu(x, f) { f.schrauben('armrechts', x, {ab: .38, bis: .95}); },
      marken: [{t: 'Schutz 2', am: 'schutz', an: [62, 50, 8], zu: [-.16, -.2], bis: .42}, {t: '2 × M2,5 × 6 mit Isolierscheiben', an: [54.5, 35, 9], zu: [-.08, .2], ab: .55}]},
    {s: 8, da: s7, neu: 'klima uhr', blick: vorn({von: [.8, .3, -1], mit: [-30, 88, 34], r: 84}),
      bewegt: [{was: 'klima', k: [[.03, [40, 0, -60, 0]], [.28, [26, 0, 0, 0]], [.46, still]]}, {was: 'uhr', k: [[.46, [40, 0, -60, 0]], [.72, [26, 0, 0, 0]], [.9, still]]}],
      marken: [{t: 'SHT45', am: 'klima', an: g.mitte('klima'), zu: [.12, -.18], ab: .1}, {t: 'Uhr DS3231', am: 'uhr', an: g.mitte('uhr'), zu: [.14, .2], ab: .55}]},
    {s: 5, da: 'uhr', blick: {von: [1, -.45, -.5], oben: RAUF, mit: g.mitte('uhr'), r: 24}, neu: '',
      dazu(x, f) { const c = g.mitte('uhr'); f.halte('knopfzelle', add(c, [6 + 16 * (1 - ease(part(x, .05, .4))), 0, 0]), [1, 0, 0]); f.neu('knopfzelle'); },
      kreuze: [{an: add(g.mitte('uhr'), [8, 0, 0]), r: .13, ab: .5}],
      marken: [{t: 'keine Knopfzelle', an: add(g.mitte('uhr'), [8, 9, 4]), zu: [.2, .2], ab: .5}]},
  ],
  schlitten: [
    {s: 5, da: 'ups zelle platte plattenschrauben', blick: {von: [-.35, -.75, -1], oben: RAUF, mit: [lx + 12, 112, 26], r: 34},
      dazu(x, f) { f.setze('hebel', [3 * (1 - ease(part(x, .3, .6))), 0, 0]); f.neu('hebel'); },
      marken: [{t: 'Hebel zur Ecke = OFF', am: 'hebel', an: [lx, ly - 1, lz], zu: [.08, -.26], ab: .55}, {t: 'USB-A', an: [-25.7, 101, 20], zu: [.14, .22]}]},
    {s: 11, da: 'ups hebel zelle', neu: 'platte', blick: {von: [-.75, 1, .42], oben: Z, mit: [-20, 126, 46], r: 70},
      dazu(x, f) { f.schrauben('plattenschrauben', x, {ab: .04, bis: .9, raus: true, weg: 60}); },
      marken: [{t: 'Schutzplatte festhalten', an: [-10, 140.5, 60], zu: [.2, -.24]}, {t: 'sie bleibt auf den Zellen', an: [-40, 140.5, 30], zu: [-.1, .24], ab: .5}]},
    {s: 5.5, da: 'ups hebel zelle platte', neu: 'schlitten', blick: {von: [-.75, 1, .42], oben: Z, mit: [-18, 132, 46], r: 80}, bewegt: [{was: 'schlitten', k: ein([0, 52, 0, 0])}],
      marken: [{t: 'Akkuschlitten D04', am: 'schlitten', an: [22, 143, 74], zu: [-.02, -.18]}]},
    {s: 11, da: 'ups hebel zelle platte schlitten', blick: {von: [-.75, 1, .42], oben: Z, mit: [-18, 138, 46], r: 76},
      dazu(x, f) { f.schrauben('schlittenschrauben', x, {bis: .92, weg: 55}); },
      marken: [{t: '4 × M2,5 × 8', an: [3, 143.5, 72.5], zu: [.02, -.22], ab: .2}],
      lupe: {an: [3, 139, 72.5], n: [1, 0, 0], oben: Z, r: 11, t: 'Kopf höchstens Ø 5,2 × 1,9 mm', ab: .2}},
    {s: 6, da: 'ups zelle platte', neu: 'schlitten schlittenschrauben hebel', blick: {von: [-.4, -.55, -1], oben: RAUF, mit: [-16, 124, 34], r: 66, schwenk: 24},
      marken: [{t: 'Schalter', an: [lx, ly, lz], zu: [.22, .2], ab: .1}, {t: 'USB-A', an: [-25.7, 103, 16], zu: [-.04, .4], ab: .2}, {t: 'USB-C', an: [-9, 108, 18], zu: [-.22, .1], ab: .3}, {t: 'zwei Laschen', an: P.laschen[1], zu: [.16, -.06], ab: .45}]},
    {s: 6, da: 'ups platte schlitten schlittenschrauben', neu: 'zelle hebel', blick: {von: [-.55, 1, -.75], oben: RAUF, mit: [-16, 124, 40], r: 66, schwenk: 40},
      marken: [{t: 'Zellen sitzen fest', an: [-20, 135, 58], zu: [.24, .2], ab: .2}, {t: 'Schalter bleibt OFF', am: 'hebel', an: [lx, ly, lz], zu: [-.02, -.2], ab: .4}]},
  ],
  akku: [
    {s: 8, da: s7, neu: akku + ' hebel', blick: vorn({von: [-.6, -.9, -1.1], mit: [0, 73, 14], r: 122}), bewegt: [{was: akku + ' hebel', weg: 'Akku im Schlitten', out: 40, k: [[.03, -1], [.3, 0], [.92, 1]]}],
      marken: [{t: 'gerade in beide Schienen', am: 'schlitten', an: [33, 141, 40], zu: [-.2, -.08], bis: .6}, {t: 'bis zum Anschlag', an: P.laschen[1], zu: [.02, -.24], ab: .85}]},
    {s: 8, da: s7 + ' hebel ' + akku, blick: vorn({von: [-.4, -.7, -1.25], mit: [-10, 112, 24], r: 78}),
      dazu(x, f) { f.schrauben('laschenschrauben', x, {ab: .02, bis: .9, weg: 50}); },
      marken: [{t: '2 × M2,5 × 10', an: P.laschen[0], zu: [.1, -.2], ab: .35}]},
    {s: 6, da: s7 + ' laschenschrauben schlitten schlittenschrauben zelle platte', neu: 'ups hebel', blick: vorn({von: [-.2, -.45, -1.2], mit: [-14, 112, 20], r: 66, schwenk: 16}),
      marken: [{t: 'Schalter', an: [lx, ly, lz], zu: [.2, .2], ab: .08}, {t: 'USB-A', an: [-25.7, 103, 16], zu: [.02, .34], ab: .2}, {t: 'USB-C', an: [-9, 108, 18], zu: [-.1, .3], ab: .32}, {t: 'BOOT', an: [15, 109, 17], zu: [-.18, .14], ab: .44}]},
    {s: 6, da: s8, neu: 'hat adapter', schnitt: {an: [-18, 0, 0], n: [1, 0, 0]}, blick: {von: [1, 0, 0], oben: RAUF, mit: [-18, 78, 43], r: 62},
      masse: [{t: 'hier bleibt Luft', von: g.luft[0], bis: g.luft[1], zu: [0, -.07], ab: .15}],
      marken: [{t: 'Steckadapter', an: g.mitte('adapter').map((v, i) => i ? v : -18), zu: [.02, -.3]}, {t: 'Akkuplatine', an: [-18, 110.8, 64], zu: [.14, .2]}]},
  ],
  schieber: [
    {s: 6.5, da: 'deckel', neu: 'schalter', blick: {von: [-.35, -.9, 1.05], oben: Z, mit: [-40, ly, 5], r: 36}, bewegt: [{was: 'schalter', k: [[.05, [40, 0, 0, 0]], [.85, [9, 0, 0, 0]]]}],
      marken: [{t: 'Schaltschieber D11', am: 'schalter', an: [NULL + 3, ly - 3, 15], zu: [-.02, -.2], bis: .5}, {t: 'Rippe passt in die Nut', an: [-46, ly + P.rippe, 4.1], zu: [-.04, -.28], ab: .54}, {t: 'Schienen', an: [-46, ly - 9.4, 5.5], zu: [-.1, .24]}]},
    {s: 6, da: 'deckel', neu: 'schalter', blick: {von: [-.35, -.9, 1.05], oben: Z, mit: [-40, ly, 5], r: 32}, bewegt: [{was: 'schalter', k: [[.02, [9, 0, 0, 0]], [.25, [1.5, 0, 0, 0]], [.48, [11, 0, 0, 0]], [.7, [1.5, 0, 0, 0]], [.95, [8, 0, 0, 0]]]}],
      marken: [{t: 'läuft leicht hin und her', am: 'schalter', an: [NULL + 3, ly - 3, 15], zu: [.12, -.18]}]},
    {s: 5, da: 'deckel', neu: 'schalter', blick: {von: [-.35, -.9, 1.05], oben: Z, mit: [-44, ly, 5], r: 30}, bewegt: [{was: 'schalter', k: [[.05, [8, 0, 0, 0]], [.6, still]]}],
      marken: [{t: 'am Anschlag = 0', an: [-57.2, ly - 6, 5.3], zu: [-.1, -.2], ab: .55}, {t: 'Gabel', am: 'schalter', an: [NULL + 3, ly - 3.5, 16], zu: [.16, -.12]}]},
    {s: 7, da: s9 + ' usba', blick: vorn({von: [-.3, -.8, -1.1], mit: [lx + 10, 104, 20], r: 44}),
      dazu(x, f) { f.setze('hebel', [3 * (1 - ease(part(x, .58, .8))), 0, 0]); f.neu('hebel'); },
      marken: [{t: '1 · in der App herunterfahren', an: [lx + 3, ly, lz], zu: [.1, -.3], bis: .5}, {t: '2 · Hebel zur Ecke = OFF', am: 'hebel', an: [lx, ly, lz], zu: [.1, -.3], ab: .52}]},
    {s: 5, da: s9.replace(' h1', '') + ' hebel', neu: 'usba', blick: vorn({von: [-.3, -.8, -1.1], mit: [lx + 14, 104, 14], r: 50}), bewegt: [{was: 'usba', k: [[.1, still], [.75, gezogen]]}], dazu(x, f) { f.zeig(h1(ease(part(x, .1, .75)))); },
      marken: [{t: 'USB-A-Stecker ziehen', am: 'usba', an: g.mitte('usba'), zu: [.18, -.16]}]},
    {s: 7.5, da: s9.replace(' h1', '') + ' hebel', neu: 'deckel schalter', blick: vorn({mit: [0, 73, 22], r: 118}), bewegt: [{was: 'deckel schalter', weg: 'Deckel mit Schaltschieber', out: 60, k: [[.03, -.8], [.7, 1]]}],
      marken: [{t: 'noch keine Schrauben', an: P.eckdome[0].map((v, i) => i < 2 ? v : 0), zu: [-.02, .22], ab: .72}],
      lupe: {an: [lx + 1.5, ly, 11], n: [0, -1, 0], r: 15, t: 'Gabel greift um den Hebel', ab: .4}},
    {s: 10, da: s9.replace(' h1', '') + ' deckel', neu: 'schalter hebel', blick: {von: [-.15, .4, -1], oben: [0, 1, 0], mit: [-30, 100, 6], r: 48},
      dazu(x, f) {
        const on = ease(part(x, .14, .3)) - ease(part(x, .48, .64)), up = 70 * ease(part(x, .84, 1)), pen = 22 * (1 - ease(part(x, 0, .12))) + 40 * ease(part(x, .7, .8));
        f.setze('hebel', [3 * on, 0, 0]); f.setze('schalter', [.8 + 3 * on - .8 * (1 - on), 0, -up]); f.setze('deckel', [0, 0, -up]);
        if (pen < 40) f.halte('stift', [NULL - .6 + 3 * on, ly + 1, 2.6 - pen], [.12, .1, -1]);
      },
      marken: [{t: 'hörbar einrasten: I', an: [P.fenster[1] + 5, ly + 3, 0], zu: [.16, -.2], ab: .28, bis: .48}, {t: 'und zurück auf 0', an: [P.fenster[0] - 5, ly + 3, 0], zu: [-.02, -.26], ab: .6, bis: .82}],
      lupe: {an: [lx + 1.5, ly, 11], n: [0, -1, 0], r: 15, t: 'Schnitt: Hebel geht mit', ab: .04, bis: .78}},
  ],
  deckel: [
    {s: 6, da: ab9 + ' hebel', neu: 'moos', blick: vorn({r: 108}), bewegt: [{was: 'moos', k: ein([0, 0, -44, 0])}], dazu(x, f) { f.setze('usba', gezogen); },
      marken: [{t: 'Moosgummi 2 × 1 mm', am: 'moos', an: [-75.4, 80, 2.4], zu: [.02, -.24]}, {t: 'harte Auflage frei', an: [-75.4, 50, 3], zu: [.02, .24], ab: .72}, {t: 'Dom frei', an: P.eckdome[1], zu: [.02, .18], ab: .72}]},
    {s: 6, da: ab9 + ' moos deckel', neu: 'hebel schalter', blick: vorn({von: [-.4, -.9, -1], mit: [-10, 78, 8], r: 100}), bewegt: [{was: 'deckel schalter', k: [[0, [0, 0, -34, 0]], [1, [0, 0, -26, 0]]]}], dazu(x, f) { f.setze('usba', gezogen); },
      lupe: {an: [lx + 1.5, ly, -4], n: [0, -1, 0], r: 25, t: 'oben Schieber 0, unten Hebel OFF', ab: .1},
      marken: [{t: 'Schieber auf 0', am: 'schalter', an: [NULL, ly, .5], zu: [-.14, -.18]}]},
    {s: 5, da: s9.replace(' h1', '') + ' hebel moos', neu: 'usba', blick: vorn({von: [-.3, -.8, -1.1], mit: [lx + 14, 104, 14], r: 50}), bewegt: [{was: 'usba', k: [[.08, gezogen], [.7, still]]}], dazu(x, f) { f.zeig(h1(1 - ease(part(x, .08, .7)))); },
      marken: [{t: 'USB-A-Stecker einstecken', am: 'usba', an: g.mitte('usba'), zu: [.18, -.16]}]},
    {s: 7.5, da: s9 + ' usba moos hebel', neu: 'deckel schalter', blick: vorn({mit: [0, 73, 24], r: 116}), bewegt: [{was: 'deckel schalter', weg: 'Deckel mit Schaltschieber', out: 60, k: [[.03, -.8], [.78, 1]]}],
      marken: [{t: 'Aussparung zur Magnetnische', am: 'deckel', an: [58, 106, 2], zu: [-.12, -.24]}, {t: 'liegt bündig auf', an: [-20, 1, 2], zu: [-.05, .3], ab: .8}]},
    {s: 12, da: s4 + ' deckel schalter', blick: vorn({von: [-.45, -.75, -1.25], r: 104}),
      dazu(x, f) { f.schrauben('deckelschrauben', x, {bis: .94, weg: 55}); },
      marken: [{t: '1', an: P.eckdome[0].map((v, i) => i < 2 ? v : 0), zu: [-.04, .1], ab: .22}, {t: '2', an: P.eckdome[3].map((v, i) => i < 2 ? v : 0), zu: [.05, -.1], ab: .46}, {t: '3', an: P.eckdome[1].map((v, i) => i < 2 ? v : 0), zu: [.05, .1], ab: .7}, {t: '4', an: P.eckdome[2].map((v, i) => i < 2 ? v : 0), zu: [-.05, -.1], ab: .93}]},
    {s: 8, da: s4 + ' deckel schalter deckelschrauben', neu: 'padsboden', blick: {von: [-.08, .25, -1], oben: [0, 1, 0], mit: [0, 73, 0], r: 100}, bewegt: [{was: 'padsboden', k: ein([0, 0, -40, 0], .04, .45)}],
      masse: [{t: '62', von: [-62, 118, -.5], bis: [0, 118, -.5], zu: [0, -.045], ab: .5}, {t: '30', von: [0, 118, -.5], bis: [30, 118, -.5], zu: [0, -.045], ab: .58}, {t: '12', von: [30, 0, -.5], bis: [30, 12, -.5], zu: [.05, 0], ab: .68}, {t: '135', von: [-54, 0, -.5], bis: [-54, 135, -.5], zu: [-.06, .1], ab: .76}]},
    {s: 7, da: s4 + ' deckel schalter deckelschrauben padsboden', neu: 'padshinten', blick: hinten({von: [-.45, 1, -.6], mit: [0, 110, 43], r: 106, schwenk: 20}), bewegt: [{was: 'padshinten', k: ein([0, 44, 0, 0], .05, .6)}],
      marken: [{t: '4 auf die erhöhten Ecken', am: 'padshinten', an: [-66.4, 160, 76.9], zu: [.12, .22]}, {t: 'fester Sitz', an: [66, 160, 77], zu: [-.05, .2], ab: .7}]},
  ],
  };
};
