/* Nachtlicht · Körper und Drehbuch der Filme. Regeln wie in ../../gehaeuse-v2/anleitung/film3d-schritte.js:
   je Aufgabe ein Abschnitt, in derselben Reihenfolge wie in schritte.py. Koordinaten wie in netze.js:
   X rechts, Y oben, Z ins Zimmer. Verriegeln dreht die Haube von vorn gesehen im Uhrzeigersinn. */
window.nachtlichtKoerper = ({T, shape, plain, rod, slab, screwset}) => {
  const N = window.nachtlichtNetze(), {m, S} = N, bunt = {thin: true}, Z = [0, 0, 1], RUECK = [0, 0, -1];
  const netze = l => l.map(([g, ton]) => [g, ton]);
  // Gedrucktes und Netzteil
  shape('traeger', plain(N.cad('traeger')), {cap: '#a4a49e'});
  shape('boden', plain(N.cad('boden')), {cap: '#a4a49e'});
  shape('haube', plain(N.cad('haube')), {cap: '#8f8f8a'});
  shape('probefuss', plain(N.cad('probe-fuss')), {cap: '#a4a49e'});
  shape('probehaube', plain(N.cad('probe-haube')), {cap: '#8f8f8a'});
  shape('probekuppe', plain(N.cad('probe-kuppe')), {cap: '#8f8f8a'});
  shape('attrappe', plain(N.cad('attrappe')), {cap: '#8f8f8a'});
  shape('netzteil', plain(N.cad('netzteil')), {color: '#9a97a2', cap: '#7b7883', tone: 1});
  // Elektronik
  for (const n of N.REIHE) shape('led' + n, netze(S[n].g), {tone: 1});
  shape('funk', netze(N.funk), {tone: 1}); shape('treiber', netze(N.treiber), {tone: 1}); shape('elko', netze(N.elko), {tone: 3});
  shape('stecker', netze(N.stecker), {}); shape('kabel', netze(N.kabel), {color: '#77777a', ...bunt}); shape('sicherung', netze(N.sicherung), {color: '#e0b03a'});
  shape('fuehler', netze(N.fuehler), {color: '#e39a35'}); shape('fuehlerr', netze(N.fuehlerR), {color: '#d9c39a'});
  for (const [n, l] of Object.entries(N.adern)) l.forEach(([g, , c], i) => shape('a' + n + i, plain(g), {color: c, ...bunt}));
  for (const [n, l] of Object.entries(N.bruecken)) l.forEach(([g, , c], i) => shape('b' + n + i, plain(g), {color: c, ...bunt}));
  // Steckdose, Druckbett
  const d = N.dose();
  shape('rahmen', netze(d.rahmen), {color: '#f1ede2', cap: '#c9c4b6'}); shape('dose', netze(d.dose), {color: '#f1ede2', cap: '#c9c4b6'});
  shape('bett', plain(slab([-66, -62, -4], [66, 62, -.05])), {color: '#d2d2cd'});
  shape('bettbreit', plain(slab([-84, -58, -4], [110, 58, -.05])), {color: '#d2d2cd'});
  // Pfeile vor der Kugel, zeigen die Drehrichtung von vorn
  for (const [n, um, ende, d] of [['rechts', 58, 58, 1], ['links', 58, 122, -1]]) {
    const w = ende * Math.PI / 180, r = 33;
    shape('pfeil' + n, plain(new T.TorusGeometry(r, 1.5, 10, 40, 64 * Math.PI / 180).rotateZ(um * Math.PI / 180).translate(0, 0, 74), rod([r * Math.cos(w), r * Math.sin(w), 74], [d * Math.sin(w), -d * Math.cos(w), 0], 4.6, 10, .1)), {color: '#2b2b2b', cap: '#2b2b2b'});
  }
  // Muttern sitzen von hinten im Träger, die Schrauben kommen von hinten
  [...m.schrauben, m.schloss].forEach(([x, y], i) => shape('mutter' + i, plain(rod([x, y, m.trag_z + .05], Z, 2.3, 5.7), rod([x, y, m.trag_z], Z, 1.5, .1)), {color: '#d9d9d5'}));
  screwset('bodenschrauben', [0, 3, 1, 2].map(i => [...m.schrauben[i], m.boden_z]), Z, 8, {r: 1.5, head: 2.9, flat: true});
  // Gewindestift in der fünften Mutter: gezeichnet in der verriegelten Lage. Dazu ein Sechskantschlüssel
  shape('riegel', plain(N.cad('gewindestift')), {color: '#d9d9d5', cap: '#77776f'});
  shape('inbus', plain(rod([0, 0, 0], Z, .85, 34), rod([0, -.8, 33.6], [0, 1, 0], .85, 15)), {color: '#77776f'});
  screwset('probeschraube', [[...m.schrauben[3], m.trag_z - 3]], Z, 8, {r: 1.5, head: 2.9, flat: true});
  // Moosgummi innen auf den Stegen vorn, weißes Band über dem Stecker
  shape('moos', plain(slab([-m.HB + 1, -m.HH + 2, m.STEG - 1.5], [m.HB - 1, 3.4, m.STEG - .02]), slab([-m.HB + 1, m.usb_y + 6.6, m.STEG - 1.5], [m.HB - 1, m.HH - 2, m.STEG - .02])), {color: '#a9a9a4', tone: 2});
  shape('band', plain(slab([-8.4, N.uy - 4.8, N.zb + 3.2], [m.knick_l - 7.6, N.uy + 4.8, N.zb + m.stecker_t + .4])), {color: '#ffffff', tone: 0});
};

window.cassettoFilme = (P, g) => {
  'use strict';
  const {add, mul, ease, part} = g, N = window.nachtlichtNetze(), {m, S} = N, UP = [0, 1, 0], Z = [0, 0, 1], NZ = [0, 0, -1], rad = Math.PI / 180;
  const vorn = (more = {}) => ({von: [.75, .35, 1], oben: UP, mit: [0, 0, 32], r: 60, ...more});
  const hinten = (more = {}) => ({von: [-.55, .4, -1], oben: UP, mit: [0, 0, 26], r: 58, ...more});
  const flach = (more = {}) => ({von: [-.5, -1, .75], oben: Z, mit: [0, 0, 30], r: 86, ...more});
  const reihe = (n, zahl) => Array.from({length: zahl}, (_, i) => n + i).join(' ');
  const leds = N.REIHE.map(n => 'led' + n).join(' '), brueck = n => reihe('b' + n, 4), bruecken = Object.keys(N.bruecken).map(brueck).join(' ');
  const muttern = reihe('mutter', 5), fuehl = 'fuehler fuehlerr afuehler0 afuehler1', innen = 'afunk0 afunk1 afunk2 afunk3 aled0 aled1 aled2 aled3 aelko0 aelko1 ' + fuehl, strom = 'stecker kabel sicherung astrom0 astrom1';
  const technik = `${leds} ${bruecken} funk treiber elko ${innen}`, kern = `traeger ${muttern} ${technik}`;
  const fuss = `${kern} netzteil boden bodenschrauben ${strom} band`;
  const ein = (von, a = .06, b = .75) => [[a, von], [b, [0, 0, 0]]];
  // Haube um die Kugelachse gedreht und nach vorn versetzt
  const haube = (f, teil, z, grad) => { const M = f.drehen([0, 0, 0], Z, grad * rad); M.elements[14] += z; f.setze(teil, M); };
  const auf = m.dreh, [sx, sy] = m.schloss, B = m.AB, H = m.AH, y0 = -H - m.funk_luft;
  // Riegel: q = 0 ganz im Fuß, q = 1 in der Tasche der Haube. Von hinten gesehen links herum heraus
  const riegel = (f, q, schluessel) => {
    const z = (m.stift_auf - m.stift_zu) * (1 - q), w = -q * 28, M = f.drehen([sx, sy, 0], Z, w); M.elements[14] += z; f.setze('riegel', M); f.neu('riegel', !!schluessel);
    if (schluessel) f.halte('inbus', [sx, sy, m.stift_zu + z + 1.6 - schluessel.weg], NZ, w); if (schluessel) f.neu('inbus', false);
  };

  return {
  ueberblick: [
    {s: 6, neu: 'netzteil', blick: vorn({mit: [0, 0, 22], r: 54, schwenk: 26}), marken: [{t: 'USB-A, 5 V', an: [0, 10, 59], zu: [-.2, -.2], ab: .1}, {t: '230 V nur hier drin', an: [14, -14, 34], zu: [.2, .16], ab: .3}]},
    {s: 7, da: 'netzteil', neu: 'traeger boden', blick: vorn({von: [1, .4, .6], mit: [0, 0, 26], r: 84}), bewegt: [{was: 'traeger', k: ein([0, 0, 74])}, {was: 'boden', k: ein([0, 0, -52], .2, .85)}],
      marken: [{t: 'Träger', am: 'traeger', an: [B, 10, 50], zu: [.1, -.26]}, {t: 'Boden', am: 'boden', an: [10, -31, 3], zu: [.06, .16]}]},
    {s: 7, da: 'traeger boden netzteil', neu: technik + ' ' + strom, blick: vorn({schwenk: 40}), marken: [{t: '25 LEDs', an: [B, 8, 26], zu: [.22, -.12]}, {t: 'Elektronik hinter dem Lichtband', an: [26, -4, 13], zu: [.16, .22], ab: .3}]},
    {s: 7, da: fuss, neu: 'haube', blick: vorn({mit: [0, 0, 44], r: 92}), dazu(x, f) { const q = part(x, .05, .6), w = part(x, .64, .9); haube(f, 'haube', 84 * (1 - ease(q)), auf * (1 - ease(w))); f.neu('haube'); if (x > .62) f.zeig('pfeilrechts'); },
      marken: [{t: 'Haube', am: 'haube', an: [-20, 30, 66], zu: [-.18, -.12]}, {t: 'aufsetzen und drehen', an: [18, 28, 74], zu: [.2, -.16], ab: .62}]},
  ],
  steckdose: [
    {s: 6, neu: 'dose', da: 'rahmen', blick: vorn({mit: [0, 20, -4], r: 72, schwenk: 24}), marken: [{t: 'sitzt fest, keine dunklen Stellen', an: [20, 2, 0], zu: [.1, .28], ab: .1}, {t: 'Schutzkontakte gerade', an: [0, 26, -4], zu: [-.26, -.14], ab: .35}]},
    {s: 6, da: 'rahmen dose', blick: {von: [.12, .1, 1], oben: UP, mit: [0, 9, -8], r: 34}, dazu(x, f) { for (const s of [-1, 1]) if (x > .15) f.kreis([s * 9.5, 9, -17], Z, 4.2); }, marken: [{t: 'Kinderschutz in beiden Löchern', an: [9.5, 9, -17], zu: [.12, .34], ab: .2}]},
    {s: 7, da: 'rahmen dose', blick: {von: [0, .02, 1], oben: UP, mit: [0, 20, 0], r: 84}, masse: [{von: [0, 9, 2], bis: [0, 50, 2], t: '41 mm', zu: [.09, 0], ab: .1}, {von: [0, 9, 2], bis: [0, -50, 2], t: '59 mm', zu: [.09, 0], ab: .3}, {von: [0, 9, 2], bis: [50, 9, 2], t: '50 mm', zu: [.03, .05], ab: .5}],
      dazu(x, f) { if (x > .1) f.kreis([0, 9, 1], Z, 2.4); }},
    {s: 6, da: 'rahmen dose', neu: 'haube', blick: {von: [1, .3, .5], oben: UP, mit: [0, 16, 26], r: 92}, masse: [{von: [0, -51, 0], bis: [0, -51, 82], t: '82 mm', zu: [0, .07], ab: .2}], marken: [{t: 'nichts hängt davor', an: [10, 20, 78], zu: [.18, -.2], ab: .4}]},
  ],
  netzteil: [
    {s: 7, neu: 'netzteil', blick: {von: [.35, -.2, 1], oben: UP, mit: [0, 0, 40], r: 46}, masse: [{von: [-14, -26, 59], bis: [14, -26, 59], t: 'Breite', zu: [0, .07], ab: .1}, {von: [16.5, -24, 59], bis: [16.5, 24, 59], t: 'Höhe', zu: [.09, 0], ab: .4}]},
    {s: 6, neu: 'netzteil', blick: {von: [1, .35, .3], oben: UP, mit: [0, 0, 18], r: 56}, masse: [{von: [14, -26, 4.4], bis: [14, -26, 59.4], t: 'Länge ohne Stecker', zu: [0, .08], ab: .1}]},
    {s: 7, neu: 'netzteil', blick: {von: [1, .3, -.25], oben: UP, mit: [4, 8, 4], r: 34}, masse: [{von: [15.7, 25.6, 0], bis: [15.7, 25.6, 4.4], t: 'Dicke der Platte', zu: [.02, -.1], ab: .15}], marken: [{t: 'Platte', an: [15.6, 10, 2.2], zu: [.16, .16], ab: .3}]},
    {s: 7, da: 'dose', neu: 'rahmen', blick: {von: [1, .35, .5], oben: UP, mit: [20, 9, 0], r: 60}, marken: [{t: 'Rahmen steht vor', an: [40, 6, 1.4], zu: [.02, .28], ab: .15}],
      lupe: {an: [27, 9, 0], n: [0, 1, 0], oben: Z, r: 9, t: 'Schnitt von oben: Überstand', ab: .3}},
    {s: 7, da: 'netzteil', neu: 'stecker', blick: {von: [.5, .75, .7], oben: UP, mit: [2, 8, 58], r: 40}, bewegt: [{was: 'stecker', k: ein([0, 0, 26], .05, .45)}],
      masse: [{von: [-9.4, 14.6, 59.4], bis: [-9.4, 14.6, 74.4], t: '15 mm', zu: [-.08, 0], ab: .5}, {von: [-9.4, 6, 74.6], bis: [-9.4, 14, 74.6], t: '8 mm', zu: [-.08, .04], ab: .62}, {von: [-8, 4.6, 74.6], bis: [16, 4.6, 74.6], t: '24 mm mit Knickschutz', zu: [0, .09], ab: .74}]},
  ],
  passprobe: [
    {s: 6, da: 'bettbreit', blick: flach({mit: [12, 0, 0], r: 96}), dazu(x, f) { f.setze('probefuss', [-32, 0, -m.trag_z]); f.setze('probehaube', [54, 0, -m.hinten]); f.neu('probefuss probehaube'); }, marken: [{t: 'Probe Fuß', an: [-32, -30, 5], zu: [-.08, .24]}, {t: 'Probe Haube', an: [54, -36, 8], zu: [.02, .22], ab: .2}]},
    {s: 9, da: 'probefuss ' + muttern, blick: hinten({von: [-.8, .45, -1], mit: [0, 0, 0], r: 74}), dazu(x, f) { f.setze('netzteil', [0, 0, -62 * (1 - ease(part(x, .04, .42)))]); f.neu('netzteil', x < .46); if (x > .46) { f.setze('boden', [0, 0, -46 * (1 - ease(part(x, .48, .66)))]); f.neu('boden', x < .7); } if (x > .68) f.schrauben('bodenschrauben', x, {ab: .68, bis: .98, weg: 30}); },
      marken: [{t: 'von Hand, ohne Kraft', am: 'netzteil', an: [-14, 6, 30], zu: [-.12, -.26], bis: .4}, {t: 'der echte Boden', am: 'boden', an: [-24, -16, 2], zu: [-.12, .24], ab: .5}]},
    {s: 8, da: 'probefuss boden netzteil bodenschrauben ' + muttern, neu: 'probehaube', blick: vorn({mit: [0, 0, 14], r: 70}), dazu(x, f) { haube(f, 'probehaube', 44 * (1 - ease(part(x, .05, .45))), auf * (1 - ease(part(x, .55, .85)))); f.neu('probehaube'); riegel(f, 0); },
      marken: [{t: 'gerade aufsetzen', am: 'probehaube', an: [-34, 26, 10], zu: [-.08, -.2], bis: .5}, {t: 'nach rechts bis zum Anschlag', an: [30, 28, 12], zu: [.1, -.22], ab: .55}]},
    {s: 7, da: 'probefuss boden netzteil bodenschrauben probehaube ' + muttern, blick: hinten({von: [.35, .3, -1], mit: [-10, 0, 2], r: 54}), dazu(x, f) { riegel(f, ease(part(x, .25, .85)), {weg: 22 * (1 - ease(part(x, .02, .2)))}); }, marken: [{t: 'Schlüssel passt durch das Loch', an: [sx, sy, 0], zu: [.14, .26], ab: .2}],
      lupe: {an: [sx, sy, 7], n: [0, 1, 0], oben: NZ, r: 12, t: 'Schnitt von oben', ab: .3}},
  ],
  drucken: [
    {s: 5, neu: 'traeger', blick: flach({r: 74, schwenk: 26}), dazu(x, f) { f.setze('bett', [0, 0, m.trag_z]); f.neu('bett', false); }, marken: [{t: '01-traeger', an: [0, -26, 40], zu: [-.26, -.1]}, {t: 'Platte unten', an: [20, -30, 5], zu: [.2, .12], ab: .2}]},
    {s: 5, neu: 'boden', blick: flach({mit: [0, 0, 4], r: 62, schwenk: 26}), dazu(x, f) { f.setze('bett', [0, 0, m.boden_z]); f.neu('bett', false); }, marken: [{t: '02-boden', an: [-24, -20, 4.5], zu: [-.12, .24]}]},
    {s: 5, neu: 'haube', blick: flach({mit: [0, 0, 36], r: 78, schwenk: 26}), dazu(x, f) { f.setze('bett', [0, 0, m.hinten]); f.neu('bett', false); }, marken: [{t: '03-haube-kugel', an: [-30, -30, 57], zu: [-.18, -.14]}, {t: 'Öffnung unten', an: [26, -26, 3], zu: [.2, .1], ab: .2}, {t: 'feine Schichten', an: [0, 0, 82], zu: [.22, -.06], ab: .4}],
      lupe: {an: [0, 0, 40], n: [1, 0, 0], oben: Z, r: 50, t: 'Schnitt: innen hohl', ab: .5}},
  ],
  muttern: [
    {s: 6, da: 'traeger', blick: hinten({von: [-.3, .3, -1], mit: [0, 0, 6], r: 50}), dazu(x, f) { [...m.schrauben, m.schloss].forEach(([a, b], i) => { if (x > .1 + i * .1) f.kreis([a, b, m.trag_z - .3], NZ, 3.6); }); },
      marken: [{t: 'vier Ecken', an: [m.schrauben[3][0], m.schrauben[3][1], 4], zu: [-.2, -.1], ab: .4}, {t: 'eine am Rand', an: [sx, sy, 4], zu: [.12, .28], ab: .55}]},
    {s: 10, still: .29, da: 'traeger', blick: {von: [-.7, .5, -1], oben: UP, mit: [0, 0, 0], r: 60}, dazu(x, f) {
      [...m.schrauben, m.schloss].forEach(([a, b], i) => { const q = part(x, .04 + i * .18, .2 + i * .18), t = ease(q * 1.6); if (q <= 0) return; f.setze('mutter' + i, [0, 0, -9 * (1 - Math.min(1, t))]); f.neu('mutter' + i, q < 1); if (q < 1) f.halte('kolben', [a, b, m.trag_z - 9 * (1 - Math.min(1, t)) - 14 * Math.max(0, q * 2.6 - 1.6)], NZ); });
    }, marken: [{t: '220 bis 230 °C', an: x => { const [a, b] = [...m.schrauben, m.schloss][Math.min(4, Math.max(0, Math.floor((x - .04) / .18)))]; return [a, b, -14]; }, zu: [-.16, -.2], bis: .93}]},
    {s: 7, da: 'traeger ' + muttern, blick: {von: [-.7, .5, -1], oben: UP, mit: [0, 0, 4], r: 52}, dazu(x, f) { f.schrauben('probeschraube', x, {bis: .6, weg: 30}); }, marken: [{t: 'Schraube lässt sich eindrehen', an: [m.schrauben[3][0], m.schrauben[3][1], 0], zu: [-.1, -.24], ab: .5}],
      lupe: {an: [m.schrauben[3][0], m.schrauben[3][1], 7], n: [-1, 0, 0], oben: UP, r: 10, t: 'Schnitt: Mutter bündig', ab: .4}},
    {s: 7, da: 'traeger ' + muttern, blick: {von: [.35, .3, -1], oben: UP, mit: [-12, 0, 2], r: 46}, dazu(x, f) { const q = ease(part(x, .06, .8)); const M = f.drehen([sx, sy, 0], Z, q * 40); M.elements[14] += m.stift_auf - m.stift_zu - 16 * (1 - q); f.setze('riegel', M); f.neu('riegel'); f.halte('inbus', [sx, sy, m.stift_auf + 1.6 - 16 * (1 - q)], NZ, q * 40); f.neu('inbus', false); }, marken: [{t: 'Gewindestift bis zum Grund', an: [sx, sy, 2], zu: [.16, .26], ab: .3}],
      lupe: {an: [sx, sy, 7], n: [0, 1, 0], oben: NZ, r: 12, t: 'Schnitt: steht nicht vor', ab: .7}},
  ],
  leds: [
    {s: 7, da: 'traeger ' + muttern, neu: 'ledrechts', blick: {von: [1, .3, .75], oben: UP, mit: [8, 0, 32], r: 48}, bewegt: [{was: 'ledrechts', k: ein([34, 0, 0], .05, .55)}], marken: [{t: 'Anfang der Kette unten', an: [B, -20.8, 26], zu: [.14, .24], ab: .3}, {t: '6 LEDs', an: [B, 8, 26], zu: [.2, -.2], ab: .5}]},
    {s: 9, da: 'traeger ledrechts ' + muttern, blick: {von: [-.7, .75, .9], oben: UP, mit: [-4, 6, 30], r: 48}, dazu(x, f) { const a = ease(part(x, .04, .34)), b = ease(part(x, .46, .8)); f.setze('ledoben', [0, 34 * (1 - a), 0]); f.neu('ledoben'); if (x > .34) { f.zeig(brueck('rechts')); f.neu(brueck('rechts')); } if (x > .44) { f.setze('ledlinks', [-34 * (1 - b), 0, 0]); f.neu('ledlinks'); } if (x > .8) { f.zeig(brueck('oben')); f.neu(brueck('oben')); } },
      marken: [{t: '3 oben', am: 'ledoben', an: [0, H + 1, 26], zu: [.16, -.2]}, {t: '6 links, nach unten', an: [-B - 1, -6, 26], zu: [-.24, .12], ab: .55}]},
    {s: 7, da: `traeger ledlinks ledoben ledrechts ${brueck('rechts')} ${brueck('oben')} ${muttern}`, neu: 'ledunten', blick: {von: [-.7, -.95, .8], oben: UP, mit: [-2, -6, 34], r: 46}, bewegt: [{was: 'ledunten', k: ein([0, -34, 0], .05, .55)}], dazu(x, f) { if (x > .6) { f.zeig(brueck('links')); f.neu(brueck('links')); } },
      marken: [{t: '3 unten, weiter vorn', am: 'ledunten', an: [0, -H - 2, 38], zu: [.2, .2]}]},
    {s: 9, da: `traeger ledlinks ledoben ledrechts ledunten ${brueck('links')} ${brueck('oben')} ${brueck('rechts')} ${muttern}`, blick: vorn({von: [.45, .2, 1], mit: [0, 0, 44], r: 44}), dazu(x, f) { const a = ease(part(x, .04, .34)), b = ease(part(x, .5, .8)); f.setze('ledvorn', [0, 0, 34 * (1 - a)]); f.neu('ledvorn'); if (x > .36) { f.zeig(brueck('unten')); f.neu(brueck('unten')); } if (x > .48) { f.setze('ledvornoben', [0, 0, 34 * (1 - b)]); f.neu('ledvornoben'); } if (x > .82) { f.zeig(brueck('vorn')); f.neu(brueck('vorn')); } },
      marken: [{t: '4 vorn', am: 'ledvorn', an: [-8, -10, 64], zu: [-.2, .2]}, {t: 'Öffnung bleibt frei', an: [0, 10, 62], zu: [.26, .02], ab: .4}, {t: '3 vorn oben', an: [8, 22, 65], zu: [.18, -.16], ab: .7}]},
  ],
  einbau: [
    {s: 7, da: `traeger ${muttern} ${leds} ${bruecken}`, neu: 'funk', blick: {von: [.6, -1, .75], oben: UP, mit: [0, -10, 26], r: 58}, bewegt: [{was: 'funk', k: ein([0, -8, 40], .05, .7)}], marken: [{t: 'USB-C zeigt nach vorn', am: 'funk', an: [0, y0 - 3, 29.5], zu: [.24, .1]}, {t: 'zwischen die zwei Ecken', an: [-9, y0 - 2, 9], zu: [-.2, .14], ab: .4}]},
    {s: 8, da: `traeger ${muttern} ${leds} ${bruecken} funk`, neu: 'treiber', blick: {von: [1, .1, .8], oben: UP, mit: [14, -4, 20], r: 42}, bewegt: [{was: 'treiber', k: ein([16, 0, 34], .05, .6)}], dazu(x, f) { const n = reihe('afunk', 4) + ' ' + reihe('aled', 4); if (x > .64) { f.zeig(n); f.neu(n); } }, marken: [{t: 'flach auf die Platte', am: 'treiber', an: [30, 4, 11], zu: [.12, -.26]}, {t: 'kurze Wege nach unten', an: [24, -19, 17], zu: [.14, .22], ab: .66}]},
    {s: 7, da: `traeger ${muttern} ${leds} ${bruecken} funk treiber ${reihe('afunk', 4)} ${reihe('aled', 4)}`, neu: 'elko', blick: {von: [-1, -.35, .7], oben: UP, mit: [-8, -4, 22], r: 48}, bewegt: [{was: 'elko', k: ein([-26, 0, 10], .05, .55)}], dazu(x, f) { if (x > .6) { f.zeig('aelko0 aelko1'); f.neu('aelko0 aelko1'); } },
      marken: [{t: 'Elko links', am: 'elko', an: [-21, 4, 13], zu: [-.12, -.24]}, {t: 'an die Kontakte des linken Streifens', an: [-B - 1, -20.4, 24], zu: [-.02, .26], ab: .62}]},
    {s: 7, da: `traeger ${muttern} ${leds} ${bruecken} funk treiber elko ${reihe('afunk', 4)} ${reihe('aled', 4)} aelko0 aelko1`, neu: fuehl, blick: {von: [-1, -.1, .75], oben: UP, mit: [-10, -4, 34], r: 40}, bewegt: [{was: fuehl, k: ein([-24, 0, 8], .05, .6)}], marken: [{t: 'Fühler ins Fenster', an: [-B - 1, 0, 41], zu: [-.1, -.28], ab: .2}, {t: 'Klebeband darüber', an: [-B - .4, 5, 44], zu: [.24, -.2], ab: .62}]},
  ],
  boden: [
    {s: 6, da: kern, neu: 'moos', blick: hinten({von: [-.25, .3, -1], mit: [0, 0, 20], r: 50}), bewegt: [{was: 'moos', k: ein([0, 0, -60], .05, .65)}], marken: [{t: 'die Öffnung bleibt frei', an: [0, 10, 61], zu: [-.28, -.1], ab: .5}],
      lupe: {an: [0, 0, 44], n: [1, 0, 0], oben: UP, r: 32, t: 'Schnitt: vorn auf den Stegen', ab: .5}},
    {s: 8, da: kern + ' moos', neu: 'netzteil', blick: hinten({von: [-.9, .45, -1], mit: [0, 0, 6], r: 76}), bewegt: [{was: 'netzteil', k: ein([0, 0, -72], .05, .8)}], marken: [{t: 'USB-Buchse voran', am: 'netzteil', an: [0, 24, 40], zu: [-.06, -.2], bis: .7}, {t: 'Fühler jetzt andrücken', an: [-m.AB, 0, 41], zu: [-.12, .26], ab: .82}]},
    {s: 6, da: kern + ' moos netzteil', neu: 'boden', blick: hinten({von: [-.7, .4, -1], mit: [0, 0, 6], r: 66}), bewegt: [{was: 'boden', k: ein([0, 0, -44], .05, .75)}], marken: [{t: 'fädelt über den Stecker', am: 'boden', an: [-24, -16, 2], zu: [-.16, .2]}]},
    {s: 11, da: kern + ' moos netzteil boden', blick: hinten({von: [-.45, .35, -1], mit: [0, 0, 2], r: 58}), dazu(x, f) { f.schrauben('bodenschrauben', x, {bis: .94, weg: 34}); }, marken: [{t: 'über Kreuz', an: [m.schrauben[0][0], m.schrauben[0][1], 2], zu: [.2, .2], ab: .5}]},
  ],
  stecker: [
    {s: 7, da: `${kern} netzteil boden bodenschrauben`, neu: 'stecker kabel sicherung', blick: vorn({von: [.9, .4, 1], mit: [6, 6, 46], r: 48}), bewegt: [{was: 'stecker kabel sicherung', k: ein([0, 0, 34], .05, .7)}], dazu(x, f) { if (x > .7) { f.zeig('astrom0 astrom1'); f.neu('astrom0 astrom1'); } }, marken: [{t: 'bis zum Anschlag', am: 'stecker', an: [0, 13, 73], zu: [-.2, -.2]}]},
    {s: 7, da: `${kern} netzteil boden bodenschrauben stecker kabel`, neu: 'sicherung astrom0 astrom1', blick: {von: [1, .3, .45], oben: UP, mit: [12, 6, 36], r: 40, schwenk: 20}, marken: [{t: 'Sicherung in der roten Ader', an: [B + 4, 10, 43], zu: [.12, .28], ab: .1}, {t: 'über die Ecke nach hinten', an: [20, 23, 26], zu: [.1, -.24], ab: .35}]},
    {s: 6, da: `${kern} netzteil boden bodenschrauben ${strom}`, neu: 'band', blick: vorn({von: [.35, .25, 1], mit: [0, 4, 56], r: 40}), bewegt: [{was: 'band', k: ein([0, 0, 24], .05, .6)}], marken: [{t: 'weißes Band', am: 'band', an: [-4, 10, 75], zu: [-.24, -.16]}]},
  ],
  kontrolle: [
    {s: 8, da: `${kern} netzteil boden bodenschrauben ${strom} band`, blick: vorn({schwenk: 150, mit: [0, 0, 30]}), marken: [{t: 'nichts Blankes, nichts lose', an: [0, 0, 62], zu: [-.1, .34], ab: .1}]},
    {s: 7, da: fuss, blick: {von: [.15, .1, 1], oben: UP, mit: [0, 0, 40], r: 56}, dazu(x, f) { [242, 2, 122].forEach((w, i) => { if (x > .1 + i * .15) f.kreis([34.5 * Math.sin(w * rad), 34.5 * Math.cos(w * rad), 7], Z, 4.4); }); }, marken: [{t: 'drei Lücken am Rand bleiben frei', an: [34.5 * Math.sin(122 * rad), 34.5 * Math.cos(122 * rad), 7], zu: [.08, .16], ab: .4}]},
    {s: 7, da: fuss, blick: hinten({von: [-.35, .25, -1], mit: [0, 0, 0], r: 56}), dazu(x, f) { m.schrauben.forEach(([a, b], i) => { if (x > .1 + i * .1) f.kreis([a, b, 1.8], NZ, 4.2); }); }, marken: [{t: 'vier Schrauben fest', an: [m.schrauben[3][0], m.schrauben[3][1], 1], zu: [-.18, -.12], ab: .45}, {t: 'Netzteil wackelt nicht', an: [0, 3, -17], zu: [.22, .28], ab: .55}]},
  ],
  haube: [
    {s: 7, da: fuss, neu: 'haube', blick: vorn({mit: [0, 0, 46], r: 94}), dazu(x, f) { haube(f, 'haube', 88 - 70 * ease(part(x, .1, .8)), auf); f.neu('haube'); }, marken: [{t: 'gerade von vorn', am: 'haube', an: [-20, 30, 66], zu: [-.18, -.12]}]},
    {s: 6, da: fuss, neu: 'haube', blick: {von: [-.75, .3, -1], oben: UP, mit: [0, 0, 24], r: 70}, dazu(x, f) { haube(f, 'haube', 18 * (1 - ease(part(x, .08, .7))), auf); f.neu('haube'); }, marken: [{t: 'drei Nasen in drei Lücken', an: [-20, 27, 4], zu: [-.16, -.2], ab: .3}, {t: 'liegt rundum an', an: [28, -22, 4], zu: [.14, .2], ab: .72}]},
    {s: 6, da: fuss, neu: 'haube', blick: {von: [.1, .15, 1], oben: UP, mit: [0, 0, 30], r: 64}, dazu(x, f) { haube(f, 'haube', 0, auf * (1 - ease(part(x, .2, .75)))); f.neu('haube'); f.zeig('pfeilrechts'); }, marken: [{t: '28° nach rechts, bis zum Anschlag', an: [17, 28, 74], zu: [.2, -.2], ab: .3}]},
    {s: 8, da: fuss + ' haube', blick: hinten({von: [.25, .2, -1], mit: [-8, 0, 0], r: 62}), dazu(x, f) { riegel(f, ease(part(x, .25, .85)), {weg: 24 * (1 - ease(part(x, .02, .2)))}); }, marken: [{t: 'links herum, bis es ansteht', an: [sx, sy, 1], zu: [.14, .26], ab: .1}],
      lupe: {an: [sx, sy, 7], n: [0, 1, 0], oben: NZ, r: 12, t: 'Schnitt von oben: Stift in der Tasche', ab: .3}},
  ],
  einschalten: [
    {s: 6, da: fuss + ' haube riegel', blick: hinten({von: [-.6, .35, -1], mit: [0, 0, 10], r: 68, schwenk: 30}), marken: [{t: 'Riegel zu', an: [sx, sy, 1], zu: [.1, .28], ab: .1}, {t: '„OBEN“ zeigt nach oben', an: [0, -12, 1.8], zu: [-.3, .3], ab: .3}]},
    {s: 8, still: .5, da: 'rahmen dose', neu: fuss + ' haube riegel', blick: {von: [1, .35, .6], oben: UP, mit: [0, 16, 20], r: 96}, bewegt: [{was: fuss + ' haube riegel', k: ein([0, 0, 58], .1, .75)}], marken: [{t: 'gerade einstecken', am: 'haube', an: [20, 20, 73], zu: [.12, -.2], bis: .8}]},
    {s: 6, da: 'rahmen dose', neu: 'haube', blick: {von: [.4, .15, 1], oben: UP, mit: [0, 16, 20], r: 90}, marken: [{t: 'Aus, Rot, Grün, Warmweiß', an: [10, 4, 81], zu: [.2, .22], ab: .1}]},
    {s: 6, da: 'rahmen dose', neu: 'haube', blick: {von: [1, .2, .35], oben: UP, mit: [0, 16, 20], r: 90}, marken: [{t: 'kein Summen, kein Geruch', an: [20, -30, 40], zu: [.16, .18], ab: .1}, {t: 'berührt den Rahmen nicht', an: [30, 0, 3], zu: [-.05, -.34], ab: .35}]},
  ],
  wechseln: [
    {s: 6, da: 'rahmen dose', neu: fuss + ' haube riegel', blick: {von: [1, .35, .6], oben: UP, mit: [0, 16, 20], r: 96}, bewegt: [{was: fuss + ' haube riegel', k: [[.1, [0, 0, 0]], [.75, [0, 0, 58]]]}], marken: [{t: 'zuerst ausstecken', am: 'haube', an: [20, 20, 73], zu: [.12, -.2], ab: .15}]},
    {s: 7, da: fuss + ' haube', blick: hinten({von: [.25, .2, -1], mit: [-8, 0, 0], r: 62}), dazu(x, f) { riegel(f, 1 - ease(part(x, .25, .85)), {weg: 24 * (1 - ease(part(x, .02, .2)))}); }, marken: [{t: 'rechts herum, bis es ansteht', an: [sx, sy, 1], zu: [.14, .26], ab: .1}],
      lupe: {an: [sx, sy, 7], n: [0, 1, 0], oben: NZ, r: 12, t: 'Schnitt von oben: Stift ganz im Fuß', ab: .3}},
    {s: 8, da: fuss, neu: 'haube', blick: vorn({mit: [0, 0, 46], r: 94}), dazu(x, f) { haube(f, 'haube', 84 * ease(part(x, .45, .9)), auf * ease(part(x, .08, .38))); f.neu('haube'); if (x < .44) f.zeig('pfeillinks'); }, marken: [{t: '28° nach links, dann abziehen', am: 'haube', an: [-20, 30, 66], zu: [-.12, -.12], ab: .1}]},
    {s: 12, da: fuss, neu: 'haube', blick(x) { return x < .66 ? vorn({mit: [0, 0, 46], r: 94}) : hinten({von: [.25, .2, -1], mit: [-8, 0, 0], r: 62}); }, dazu(x, f) { haube(f, 'haube', 84 * (1 - ease(part(x, .04, .36))), auf * (1 - ease(part(x, .42, .6)))); f.neu('haube'); if (x > .4 && x < .64) f.zeig('pfeilrechts'); if (x > .66) riegel(f, ease(part(x, .74, .95)), {weg: 24 * (1 - ease(part(x, .66, .74)))}); else riegel(f, 0); },
      marken: [{t: 'nach rechts bis zum Anschlag', an: [17, 28, 74], zu: [.16, -.2], ab: .4, bis: .64}, {t: 'Riegel links herum zu', an: [sx, sy, 1], zu: [.12, .26], ab: .7}]},
  ],
  // Keine Seite, sondern die Bilder für die Teileliste: jedes Druckteil so, wie es auf dem Bett liegt
  druckteile: [
    {s: 1, da: 'traeger', blick: flach({mit: [0, 0, 29], r: 46})},
    {s: 1, da: 'boden', blick: flach({mit: [0, 0, 3.4], r: 34})},
    {s: 1, da: 'haube', blick: flach({mit: [0, 0, 36], r: 56})},
    {s: 1, da: 'probefuss', blick: flach({mit: [0, 0, 6], r: 37})},
    {s: 1, da: 'probehaube', blick: flach({mit: [0, 0, 7], r: 45})},
    {s: 1, da: 'probekuppe', blick: flach({mit: [0, 0, 67], r: 38})},
    {s: 1, da: '', neu: '', blick: flach({von: [-.6, -1, .6], mit: [0, 0, 32], r: 46}), dazu(x, f) { const M = f.drehen([0, 0, 0], [1, 0, 0], Math.PI); M.elements[14] += m.platte_t + m.laenge; f.setze('attrappe', M); f.neu('attrappe', false); }},
  ],
  };
};
