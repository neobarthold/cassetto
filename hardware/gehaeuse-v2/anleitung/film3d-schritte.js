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
  const s3 = s2 + ' ton boxstreifen boxhalter tonschrauben', s4 = s3 + ' sockel led scheibe sockelschrauben';
  const s5 = s4 + ' pi karte pischrauben band8 strom', s6 = s4 + ' pi karte pischrauben band8 hat adapter', s7 = s6 + ' lage schutz armlinks armrechts';
  const akku = 'ups zelle platte schlitten schlittenschrauben', s8 = s7 + ' hebel laschenschrauben ' + akku;
  const s9 = s8 + ' kabel tonkabel ledkabel h1 usbc', [lx, ly, lz] = P.hebel, NULL = P.schieber_null;
  const ab9 = s9.replace(' h1', ' h16') + ' usba';           // USB-A gezogen
  const inschale = 'streifen0 streifen4', imhalter = 'streifen1 streifen2 streifen3';   // Moosgummi der Box
  const offen = ab9.replace(' h16', '').replace(' ledkabel', '').replace(' tonkabel', '').replace(' adapter', '') + ' hebel';   // zum Tausch der Box, Adapter ab
  const weg = offen.replace(' kabel', '') + ' boxfrei';     // Kabel zur Seite gelegt, im Bild ausgeblendet
  const leer = offen.replace(' kabel', '').replace(' tonschrauben', '').replace(' ton boxstreifen boxhalter', '') + ' ' + inschale;
  const still = [0, 0, 0, 0], ein = (from, a = .05, b = .75) => [[a, from], [b, still]];
  const zehn = [...P.laschen.map(p => [p, Z]), ...P.arme.map(p => [p, Z]), ...P.rahmen.map(p => [p, Z]), ...P.gitter.map(p => [p, NACHVORN])];
  const tiefen = [10, 10, 6.5, 6.5, 6.5, 6.5, 5.5, 5.5, 7.5, 7.5];   // bis zum Grund der gedruckten Löcher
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
      dazu(x, f) { f.reihe('bohrer', zehn.slice(0, 1), x, {ab: .02, bis: .3, tief: 10, kreis: 4}); f.reihe('bohrer', zehn.slice(1), x, {ab: .3, tief: tiefen.slice(1), kreis: 4}); },
      marken: [{t: 'Bohrer 2,05 mm', an: add(P.laschen[0], [0, 0, -14]), zu: [.18, .02], ab: .1, bis: .28}, {t: 'Schienen 10 mm', an: P.laschen[1], zu: [.04, .2], ab: .3, bis: .38},
        {t: 'Arme 6,5 mm', an: P.arme[2], zu: [-.04, -.22], ab: .38, bis: .68}, {t: 'Displayrahmen 5,5 mm', an: P.rahmen[0], zu: [-.1, .2], ab: .69, bis: .84}, {t: 'Boxhalter 7,5 mm', an: P.gitter[1], zu: [.02, -.26], ab: .84}],
      lupe: {an: add(P.laschen[0], [0, 0, 3]), n: [-1, 0, 0], r: 16, t: 'Schnitt: nicht durchbohren', ab: .04, bis: .28}},
    {s: 15, da: 'matte schale ' + muttern, blick: {von: [-.12, .5, -1], oben: [0, 1, 0], mit: [0, 72, 43], r: 98},
      dazu(x, f) { f.reihe('gewinde', zehn, x, {tief: tiefen, kreis: 4}); },
      marken: [{t: 'dieselben 10 Löcher', an: P.arme[2], zu: [-.04, -.24]}, {t: 'Gewindebohrer M2,5', an: add(P.laschen[0], [0, 0, -14]), zu: [.2, .02], ab: .02, bis: .08}]},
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
      marken: [{t: 'beide Kabel durch die Öffnung', an: g.lcd(-46, 25, 44), zu: [.1, -.14], ab: .02, bis: .5}, {t: 'Rahmen D03', am: 'rahmen', an: g.mitte('rahmen').map((v, i) => i ? v : 74), zu: [.02, -.16], bis: .55}, {t: 'Schraubohren hinten', am: 'rahmen', an: P.rahmen[0], zu: [.0, .3], ab: .64}, {t: 'Stromkabel', an: g.lcd(-38, 29.6, 8.6), zu: [-.34, .3], ab: .64}],
      lupe: {an: g.slope(0, 9, g.glas + 4), n: [1, 0, 0], r: 13, t: 'berührt nur den Glasrand', ab: .62}},
  ],
  display: [
    {s: 6, da: 'matte ' + s1, blick: vorn({von: [-.4, -.75, -1.25], mit: [0, 66, 43], r: 104}), neu: '',
      dazu(x, f) { const a = x * 11, p = g.slope(Math.sin(a * .7) * 58, 52 + Math.cos(a) * 44, 3.5); f.setze('lappen', p); f.neu('lappen'); },
      marken: [{t: 'staubfrei wischen', am: 'lappen', an: [0, 0, 0], zu: [.2, -.18]}, {t: 'weiche Unterlage', an: [70, -16, 86], zu: [-.1, .1]}]},
    {s: 8, da: 'matte ' + s1, neu: bild + ' band0 strom', blick: vorn({von: [-.75, -.75, -.95], mit: [0, 66, 30], r: 116}),
      bewegt: [{was: bild + ' band0 strom', weg: 'Display im Rahmen', out: 60, k: [[.03, -1], [.4, 0], [.95, g.stufe('Display im Rahmen', 10)]]}],
      marken: [{t: 'hintere Kante zuerst', am: 'rahmen', an: P.rahmen[0], zu: [.06, -.2], ab: .02, bis: .5}, {t: 'dann die Kante am Gitter', am: 'rahmen', an: g.slope(-50, 0, 2), zu: [-.06, .22], ab: .56}],
      lupe: {an: [0, 66, 36], n: [1, 0, 0], r: 66, t: 'Schnitt, rechts das Gitter', ab: .3}},
    {s: 8, da: 'matte ' + s1, neu: bild + ' band0 strom', blick: vorn({von: [-.75, -.75, -.95], mit: [0, 66, 40], r: 108}),
      bewegt: [{was: bild + ' band0 strom', weg: 'Display im Rahmen', k: [[.05, g.stufe('Display im Rahmen', 10)], [.85, 1]]}],
      marken: [{t: 'nach vorn zum Gitter', am: 'rahmen', an: g.slope(-50, 0, 2), zu: [-.06, .22], bis: .5}, {t: 'dann hinten absenken', am: 'rahmen', an: g.slope(56, 100, 5), zu: [.0, -.24], ab: .54}],
      lupe: {an: [0, 19, 52], n: [1, 0, 0], r: 24, t: 'unter den Keil schieben', ab: .02}},
    {s: 9, da: 'matte ' + s1 + ' ' + bild + ' band0 strom', blick: vorn({von: [-.35, -.75, -1.3], mit: [0, 72, 43], r: 98}),
      dazu(x, f) { f.schrauben('rahmenschrauben', x, {ab: .04, bis: .9, weg: 60}); },
      marken: [{t: '2 × M2,5 × 8', an: add(P.rahmen[0], [0, 0, -4]), zu: [.18, .1], ab: .3}, {t: 'nur leicht anziehen', an: add(P.rahmen[1], [0, 0, -4]), zu: [-.16, -.18], ab: .74}]},
  ],
  ton: [
    {s: 7, da: 'boxstecker', neu: 'ton', blick: {von: [-.4, -1, -.62], oben: RAUF, mit: [-30, 12, 28], r: 78},
      dazu(x, f) {
        f.zeig(x > .5 ? 'boxkurz boxrest' : 'boxganz');
        if (x > .72) { f.zeig('boxblank'); f.neu('boxblank'); }
        if (x > .05 && x < .8) f.halte('zange', add([-93, 9, 29], mul([.15, -.55, -.8], 30 * (1 - ease(part(x, .08, .42))) + 40 * ease(part(x, .56, .8)))), [.15, -.55, -.8]);
      },
      marken: [{t: 'eine Box aus dem HAT-Set', an: [20, 4.5, 14], zu: [.02, -.26]}, {t: 'weißer Stecker', an: [-113, 7, 28], zu: [-.06, .26], bis: .45}, {t: '5 mm blank', an: [-89, 9, 30], zu: [.02, .26], ab: .76}]},
    {s: 8, da: 'boxhalter', neu: imhalter, blick: {von: [-.55, -1, .75], oben: Z, mit: [0, 14, 22], r: 74, schwenk: 16},
      bewegt: [{was: 'streifen1', k: ein([0, -40, 0, 0], .04, .4)}, {was: 'streifen2 streifen3', k: ein([0, -40, 0, 0], .36, .72)}],
      marken: [{t: 'Boxhalter D09', an: [58, 12, 33], zu: [.03, -.24]}, {t: '2 hinten', am: 'streifen1', an: [-45, 26, 24], zu: [-.04, -.24], ab: .3}, {t: 'je 1 an den Seiten', am: 'streifen3', an: [51, 14, 18], zu: [.02, .26], ab: .62}]},
    {s: 9, da: s2 + ' band0', neu: inschale, blick: vorn({von: [-.3, 1, -.95], mit: [0, 14, 34], r: 78}),
      bewegt: [{was: 'streifen0', k: ein([0, 30, 0, 0], .04, .36)}, {was: 'streifen4', k: ein([0, 0, -44, 0], .4, .76)}],
      marken: [{t: '2 ans Gitter, zwischen Reihe 3 und 4', am: 'streifen0', an: [44, 4, 22], zu: [-.12, -.3], ab: .24}, {t: '2 unter die Leisten', am: 'streifen4', an: [-22, 6, 51], zu: [-.06, .28], ab: .62}],
      lupe: {an: [-22, 10, 42], n: [-1, 0, 0], r: 19, t: 'Schnitt durch eine Leiste', ab: .74}},
    {s: 9, da: 'boxhalter ' + imhalter, neu: 'ton boxkurz boxblank', blick: {von: [-.4, -1, -.62], oben: RAUF, mit: [-6, 4, 28], r: 78},
      dazu(x, f) {
        // erst hinein, dann mit der offenen Seite nach unten drehen und schütteln
        const w = -52 * (1 - ease(part(x, .05, .46))), lage = f.drehen([0, 16, 28], [1, 0, 0], -Math.PI / 2 * ease(part(x, .52, .7)));
        if (x > .72 && x < .94) lage.elements[14] += 3 * Math.sin((x - .72) / .22 * Math.PI * 6);
        f.setze('boxhalter ' + imhalter, lage);
        f.setze('ton boxkurz boxblank', x < .5 ? [0, w, 0] : lage);
      },
      marken: [{t: 'klemmt ohne Kleber', an: [-50.8, 14, 24], zu: [-.1, -.24], ab: .36, bis: .5}, {t: 'schütteln: Box bleibt drin', an: [0, 12, 44], zu: [.1, .3], ab: .7}]},
    {s: 6, da: s2 + ' band0 ' + inschale, neu: 'strom', blick: vorn({von: [-.3, .75, -1.05], mit: [-14, 34, 48], r: 72}),
      marken: [{t: 'Stromkabel vom Display', am: 'strom', an: [-30, 23.6, 56], zu: [.22, .24]}, {t: 'hier kommt die Ecke der Box hin', am: 'strom', an: [-45.5, 26.4, 45], zu: [.06, -.3], ab: .3}]},
    {s: 9, da: s2 + ' band0 strom ' + inschale, neu: 'ton boxhalter boxfrei streifen1', blick: vorn({von: [-.55, 1, -.95], mit: [0, 55, 36], r: 104}),
      bewegt: [{was: 'ton boxhalter boxfrei streifen1', weg: 'Lautsprecherbox', k: [[.03, -.8], [.35, 0], [.92, 1]]}],
      marken: [{t: 'Boden des Halters nach oben', am: 'boxhalter', an: [20, 20, 3.4], zu: [.02, -.2], ab: .3, bis: .7}, {t: 'zum Schluss schräg nach vorn', am: 'boxhalter', an: [-55, 13, 33], zu: [.0, .26], ab: .74}],
      lupe: {an: [-44.4, 20, 28], n: [-1, 0, 0], r: 31, t: 'Schnitt: links das Gitter', ab: .3}},
    {s: 7, da: s2 + ' ton boxstreifen boxhalter boxfrei band0 strom', blick: vorn({von: [-.12, 1, -.8], mit: [0, 30, 34], r: 84}),
      dazu(x, f) { f.schrauben('tonschrauben', x, {bis: .92, weg: 40, tool: 'kurz'}); },
      marken: [{t: '2 × M2,5 × 8', an: add(P.gitter[0], [0, 4.5, 0]), zu: [.04, .24], ab: .3}]},
    {s: 6, da: s2 + ' boxhalter tonschrauben band0 streifen1 ' + inschale, neu: 'ton boxfrei strom', blick: vorn({von: [-.55, 1, -.9], mit: [0, 35, 32], r: 92, schwenk: 26}),
      marken: [{t: 'nichts klappert', an: [30, 28, 24], zu: [-.02, .3], ab: .3}, {t: 'Kabel liegen frei', am: 'boxfrei', an: [-56, 56, 3], zu: [.02, -.2], ab: .15}],
      lupe: {an: [-22, 14, 30], n: [-1, 0, 0], r: 28, t: 'Membran bleibt frei', ab: .06}},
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
      masse: [{t: 'Modell: 16 mm', von: [-70.5, 35, 9], bis: [-54.5, 35, 9], zu: [0, .1], ab: .15}],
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
    {s: 5, da: 'deckel', neu: 'schalter', blick: {von: [-.35, -.9, 1.05], oben: Z, mit: [-44, ly, 5], r: 30}, bewegt: [{was: 'schalter', k: [[.05, [8, 0, 0, 0]], [.6, [-.8, 0, 0, 0]], [.76, [-.8, 0, 0, 0]], [.9, still]]}],
      marken: [{t: 'am Anschlag = 0', an: [-57.2, ly - 6, 5.3], zu: [-.1, -.2], ab: .55, bis: .76}, {t: 'losgelassen rückt er zur Mitte', an: [-57.2, ly - 6, 5.3], zu: [-.02, -.24], ab: .8}, {t: 'Gabel', am: 'schalter', an: [NULL + 3, ly - 3.5, 16], zu: [.16, -.12]}]},
    {s: 7, da: s9 + ' usba', blick: vorn({von: [-.3, -.8, -1.1], mit: [lx + 10, 104, 20], r: 44}),
      dazu(x, f) { f.setze('hebel', [3 * (1 - ease(part(x, .58, .8))), 0, 0]); f.neu('hebel'); },
      marken: [{t: '1 · erst herunterfahren, Netz ab', an: [lx + 3, ly, lz], zu: [.1, -.3], bis: .5}, {t: '2 · Hebel zur Ecke = OFF', am: 'hebel', an: [lx, ly, lz], zu: [.1, -.3], ab: .52}]},
    {s: 5, da: s9.replace(' h1', '') + ' hebel', neu: 'usba', blick: vorn({von: [-.3, -.8, -1.1], mit: [lx + 14, 104, 14], r: 50}), bewegt: [{was: 'usba', k: [[.1, still], [.75, gezogen]]}], dazu(x, f) { f.zeig(h1(ease(part(x, .1, .75)))); },
      marken: [{t: 'USB-A-Stecker ziehen', am: 'usba', an: g.mitte('usba'), zu: [.18, -.16]}]},
    {s: 7.5, da: s9.replace(' h1', '') + ' hebel', neu: 'deckel schalter', blick: vorn({mit: [0, 73, 22], r: 118}), bewegt: [{was: 'deckel schalter', weg: 'Deckel mit Schaltschieber', out: 60, k: [[.03, -.8], [.7, 1]]}],
      marken: [{t: 'noch keine Schrauben', an: P.eckdome[0].map((v, i) => i < 2 ? v : 0), zu: [-.02, .22], ab: .72}],
      lupe: {an: [lx + 1.5, ly, 11], n: [0, -1, 0], r: 15, t: 'Gabel greift um den Hebel', ab: .4}},
    {s: 10, da: s9.replace(' h1', '') + ' deckel', neu: 'schalter hebel', blick: {von: [-.15, .4, -1], oben: [0, 1, 0], mit: [-30, 100, 6], r: 48},
      dazu(x, f) {
        // Der Stift schiebt erst das Spiel der Gabel weg, dann geht der Hebel mit
        const sl = x < .48 ? 3.5 * ease(part(x, .14, .3)) : 3.5 - 4 * ease(part(x, .48, .64)), he = x < .48 ? Math.max(0, sl - .5) : Math.min(3, sl + .5), up = 70 * ease(part(x, .84, 1)), pen = 22 * (1 - ease(part(x, 0, .12))) + 40 * ease(part(x, .7, .8));
        f.setze('hebel', [he, 0, 0]); f.setze('schalter', [sl, 0, -up]); f.setze('deckel', [0, 0, -up]);
        if (pen < 40) f.halte('stift', [NULL - .6 + sl, ly + 1, 2.6 - pen], [.12, .1, -1]);
      },
      marken: [{t: 'hörbar einrasten: I', an: [P.fenster[1] + 5, ly + 3, 0], zu: [.16, -.2], ab: .28, bis: .48}, {t: 'und zurück auf 0', an: [P.fenster[0] - 5, ly + 3, 0], zu: [-.02, -.26], ab: .6, bis: .82}],
      lupe: {an: [lx + 1.5, ly, 11], n: [0, -1, 0], r: 15, t: 'Schnitt: Hebel geht mit', ab: .04, bis: .78}},
  ],
  deckel: [
    {s: 7, da: 'deckel schalter', neu: 'moos', blick: {von: [-.35, -.9, 1.05], oben: Z, mit: [0, 70, 3], r: 100}, bewegt: [{was: 'moos', k: ein([0, 0, 40, 0])}],
      marken: [{t: 'Moosgummi 2 × 1 mm, bündig am Rand', am: 'moos', an: [-75.4, 90, 4], zu: [.02, -.24]}, {t: 'hier frei: harte Auflage', an: [75.4, 50, 3], zu: [-.06, .3], ab: .72}, {t: 'hier frei', an: [30, 4.3, 3], zu: [.02, .2], ab: .72}, {t: 'Kerbe', an: [-61, 4, 1], zu: [-.02, .16], ab: .72}]},
    {s: 6, da: ab9 + ' deckel moos', neu: 'hebel schalter', blick: vorn({von: [-.4, -.9, -1], mit: [-10, 78, 8], r: 100}), bewegt: [{was: 'deckel schalter moos', k: [[0, [0, 0, -34, 0]], [1, [0, 0, -26, 0]]]}], dazu(x, f) { f.setze('usba', gezogen); },
      lupe: {an: [lx + 1.5, ly, -4], n: [0, -1, 0], r: 25, t: 'oben Schieber 0, unten Hebel OFF', ab: .1},
      marken: [{t: 'Schieber auf 0', am: 'schalter', an: [NULL, ly, .5], zu: [-.14, -.18]}]},
    {s: 5, da: s9.replace(' h1', '') + ' hebel', neu: 'usba', blick: vorn({von: [-.3, -.8, -1.1], mit: [lx + 14, 104, 14], r: 50}), bewegt: [{was: 'usba', k: [[.08, gezogen], [.7, still]]}], dazu(x, f) { f.zeig(h1(1 - ease(part(x, .08, .7)))); },
      marken: [{t: 'USB-A-Stecker einstecken', am: 'usba', an: g.mitte('usba'), zu: [.18, -.16]}]},
    {s: 7.5, da: s9 + ' usba hebel moos', neu: 'deckel schalter', blick: vorn({mit: [0, 73, 24], r: 116}), bewegt: [{was: 'deckel schalter moos', weg: 'Deckel mit Schaltschieber', out: 60, k: [[.03, -.8], [.78, 1]]}],
      marken: [{t: 'Aussparung zur Magnetnische', am: 'deckel', an: [58, 106, 2], zu: [-.12, -.24]}, {t: 'liegt bündig auf', an: [-20, 1, 2], zu: [-.05, .3], ab: .8}]},
    {s: 12, da: s4 + ' deckel schalter', blick: vorn({von: [-.45, -.75, -1.25], r: 104}),
      dazu(x, f) { f.schrauben('deckelschrauben', x, {bis: .94, weg: 55}); },
      marken: [{t: '1', an: P.eckdome[0].map((v, i) => i < 2 ? v : 0), zu: [-.04, .1], ab: .22}, {t: '2', an: P.eckdome[3].map((v, i) => i < 2 ? v : 0), zu: [.05, -.1], ab: .46}, {t: '3', an: P.eckdome[1].map((v, i) => i < 2 ? v : 0), zu: [.05, .1], ab: .7}, {t: '4', an: P.eckdome[2].map((v, i) => i < 2 ? v : 0), zu: [-.05, -.1], ab: .93}]},
    {s: 8, da: s4 + ' deckel schalter deckelschrauben', neu: 'padsboden', blick: {von: [-.08, .25, -1], oben: [0, 1, 0], mit: [0, 73, 0], r: 100}, bewegt: [{was: 'padsboden', k: ein([0, 0, -40, 0], .04, .45)}],
      masse: [{t: '62', von: [-62, 118, -.5], bis: [0, 118, -.5], zu: [0, -.045], ab: .5}, {t: '30', von: [0, 118, -.5], bis: [30, 118, -.5], zu: [0, -.045], ab: .58}, {t: '12', von: [30, 0, -.5], bis: [30, 12, -.5], zu: [.05, 0], ab: .68}, {t: '135', von: [-54, 0, -.5], bis: [-54, 135, -.5], zu: [-.06, .1], ab: .76}]},
    {s: 7, da: s4 + ' deckel schalter deckelschrauben padsboden', neu: 'padshinten', blick: hinten({von: [-.45, 1, -.6], mit: [0, 110, 43], r: 106, schwenk: 20}), bewegt: [{was: 'padshinten', k: ein([0, 44, 0, 0], .05, .6)}],
      marken: [{t: '4 auf die erhöhten Ecken', am: 'padshinten', an: [-66.4, 160, 76.9], zu: [.12, .22]}, {t: 'fester Sitz', an: [66, 160, 77], zu: [-.05, .2], ab: .7}]},
  ],
  boxtausch: [
    {s: 8, da: ab9 + ' moos', neu: 'deckel schalter', blick: vorn({mit: [0, 73, 24], r: 116}), bewegt: [{was: 'deckel schalter moos', weg: 'Deckel mit Schaltschieber', out: 60, k: [[0, 1], [.3, 1], [.94, -.8]]}],
      dazu(x, f) { f.zeig('h16', false); f.zeig('h1 hebel'); f.setze('usba', still.slice(0, 3)); },
      marken: [{t: 'erst Schieber auf 0', am: 'schalter', an: [NULL, ly, .5], zu: [-.14, -.18], ab: .02, bis: .3}, {t: 'Deckel gerade abheben', am: 'deckel', an: [-40, 60, 0], zu: [-.05, -.2], ab: .34}]},
    {s: 6, da: s9.replace(' h1', '') + ' hebel', neu: 'usba', blick: vorn({von: [-.3, -.8, -1.1], mit: [lx + 14, 104, 14], r: 50}), bewegt: [{was: 'usba', k: [[0, still], [.3, still], [.75, gezogen]]}], dazu(x, f) { f.zeig(h1(ease(part(x, .3, .75)))); },
      marken: [{t: '1 · Hebel steht auf OFF', am: 'hebel', an: [lx, ly, lz], zu: [.1, -.3], ab: .02, bis: .28}, {t: '2 · USB-A ziehen, 0 V messen', am: 'usba', an: g.mitte('usba'), zu: [.18, -.16], ab: .3}]},
    {s: 8, da: offen + ' tonkabel', neu: 'adapter', blick: vorn({von: [.1, 1, -.95], mit: g.hat(26, 34, 8), r: 44}), bewegt: [{was: 'adapter', k: [[.06, still], [.5, [...mul(INNEN, 42), 0]]]}],
      dazu(x, f) { f.setze('usba', gezogen); f.zeig('adapter', x < .56); f.neu('tonkabel', x > .56); },
      marken: [{t: 'Steckadapter abziehen', am: 'adapter', an: g.mitte('adapter'), zu: [.2, .16], bis: .5}, {t: 'LP und LN', an: g.hat(35.7, 30.6, 8.7), zu: [.12, .22], ab: .6}]},
    {s: 6, da: offen + ' boxfrei', neu: 'kabel', blick: vorn({von: [-.12, 1, -.9], mit: [0, 44, 24], r: 92}),
      dazu(x, f) { f.setze('usba', gezogen); f.zeig('kabel', x < .5); for (const p of P.gitter) f.kreis(add(p, [0, 4.5, 0]), NACHVORN, 8); },
      marken: [{t: 'Kabel zur Seite, ab hier ausgeblendet', an: add(P.gitter[1], [0, 4.5, 0]), zu: [-.3, .24], ab: .5}, {t: 'beide Schrauben frei', an: add(P.gitter[0], [0, 4.5, 0]), zu: [.06, .28], ab: .56}]},
    {s: 13, da: weg, blick: vorn({von: [-.4, .9, -1.15], mit: [0, 44, 20], r: 104}),
      dazu(x, f) { f.setze('usba', gezogen); f.zeig('tonschrauben0 tonschrauben1', false); f.schrauben('tonschrauben', x, {bis: .96, tool: 'kurz', raus: true, wege: ['Schraubendreher links', 'Schraubendreher rechts']}); f.neu('tonschrauben0 tonschrauben1'); },
      marken: [{t: 'gerade lösen, dann schräg heraus', an: add(P.gitter[0], [0, 4.5, 0]), zu: [.06, .28], ab: .06}]},
    {s: 9, da: leer, neu: 'ton boxhalter ' + imhalter, blick: vorn({von: [-.55, 1, -.95], mit: [0, 55, 14], r: 126}), dazu(x, f) { f.setze('usba', gezogen); },
      bewegt: [{was: 'ton boxhalter ' + imhalter, weg: 'Lautsprecherbox', k: [[.06, 1], [.7, 0], [.95, -.2]]}],
      marken: [{t: '1,5 mm zurück, schräg hoch bis 2,5 mm', am: 'boxhalter', an: [55, 13, 33], zu: [-.02, .28], ab: .06, bis: .5}, {t: 'alles andere bleibt drin', an: [0, 60, 20], zu: [.2, .2], ab: .66}]},
    {s: 7, da: 'boxhalter ' + imhalter, neu: 'ton boxkurz boxblank', blick: {von: [-.4, -1, -.62], oben: RAUF, mit: [-6, 4, 28], r: 74}, bewegt: [{was: 'ton boxkurz boxblank', k: ein([0, -52, 0, 0], .05, .7)}],
      marken: [{t: 'Moosgummi bleibt im Halter', am: 'streifen2', an: [-51, 14, 20], zu: [.0, -.3], ab: .05, bis: .6}, {t: 'neue Box', am: 'ton', an: [20, 4.5, 14], zu: [.02, -.26], ab: .1}]},
    {s: 14, da: leer, neu: 'ton boxhalter ' + imhalter, blick: vorn({von: [-.55, 1, -.95], mit: [0, 50, 18], r: 118}),
      bewegt: [{was: 'ton boxhalter ' + imhalter, weg: 'Lautsprecherbox', k: [[.03, -.2], [.12, 0], [.46, 1]]}],
      dazu(x, f) { f.setze('usba', gezogen); if (x > .48) f.schrauben('tonschrauben', x, {ab: .48, bis: .97, weg: 26, tool: 'kurz', wege: ['Schraubendreher links', 'Schraubendreher rechts']}); },
      marken: [{t: 'derselbe Weg zurück', am: 'boxhalter', an: [55, 13, 33], zu: [-.02, .28], ab: .06, bis: .4}, {t: '2 × M2,5 × 8', an: add(P.gitter[0], [0, 4.5, 0]), zu: [.04, .24], ab: .5}]},
    {s: 8, da: offen, neu: 'tonkabel adapter', blick: vorn({von: [.1, 1, -.95], mit: g.hat(26, 34, 8), r: 44}), bewegt: [{was: 'adapter', k: [[.5, [...mul(INNEN, 42), 0]], [.92, still]]}],
      dazu(x, f) { f.setze('usba', gezogen); f.zeig('adapter', x > .46); },
      marken: [{t: 'Rot an LP, Schwarz an LN', an: g.hat(35.7, 30.6, 8.7), zu: [.12, .22], ab: .06, bis: .44}, {t: 'Pin 1 auf Pin 1', am: 'adapter', an: g.hat(8.37, 51.23, 12.3), zu: [.2, .16], ab: .5}]},
    {s: 5, da: s9.replace(' h1', '') + ' hebel', neu: 'usba', blick: vorn({von: [-.3, -.8, -1.1], mit: [lx + 14, 104, 14], r: 50}), bewegt: [{was: 'usba', k: [[.08, gezogen], [.7, still]]}], dazu(x, f) { f.zeig(h1(1 - ease(part(x, .08, .7)))); },
      marken: [{t: 'erst USB-A, dann ON', am: 'usba', an: g.mitte('usba'), zu: [.18, -.16]}]},
  ],
  };
};
