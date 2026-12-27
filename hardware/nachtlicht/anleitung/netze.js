/* Nachtlicht · alle Körper für Film und 3D-Modell. Gedrucktes und Netzteil kommen aus nachtlicht.py (modell.js),
   Elektronik, Leitungen und Steckdose sind hier vereinfacht nachgebaut.
   Maße in mm: X rechts, Y oben, Z ins Zimmer, Ursprung in der Kugelachse auf der Vorderfläche der Steckdose. */
window.nachtlichtNetze = () => {
  'use strict';
  const T = window.THREE, D = window.nachtlichtTeile, m = window.nachtlichtMasse, V = (...v) => new T.Vector3(...v);
  const roh = (b, A) => new A(Uint8Array.from(atob(b), c => c.charCodeAt(0)).buffer);
  // CAD-Netz mit Normalen: flache Winkel glatt, Kanten scharf
  function cad(n) {
    let g = new T.BufferGeometry();
    g.setAttribute('position', new T.BufferAttribute(Float32Array.from(roh(D[n].p, Int16Array), v => v / 100), 3));
    g.setIndex(new T.BufferAttribute(roh(D[n].i, Uint16Array), 1));
    g = g.toNonIndexed(); g.computeVertexNormals();
    const p = g.attributes.position, N = g.attributes.normal, H = new Map(), F = N.array.slice(), v = (i, a) => F[3 * i + a];
    for (let i = 0; i < p.count; i++) { const k = [p.getX(i), p.getY(i), p.getZ(i)].map(x => Math.round(x * 50)).join(); H.has(k) ? H.get(k).push(i) : H.set(k, [i]); }
    for (const L of H.values()) for (const i of L) {
      let s = [0, 0, 0];
      for (const j of L) if (v(i, 0) * v(j, 0) + v(i, 1) * v(j, 1) + v(i, 2) * v(j, 2) > .86) s = s.map((x, a) => x + v(j, a));
      const l = Math.hypot(...s) || 1; N.setXYZ(i, s[0] / l, s[1] / l, s[2] / l);
    }
    return g;
  }
  const quader = (lo, hi) => new T.BoxGeometry(...[0, 1, 2].map(i => Math.abs(hi[i] - lo[i]))).translate(...[0, 1, 2].map(i => (lo[i] + hi[i]) / 2));
  const stab = (p, achse, r, h, r2 = r, n = 32) => new T.CylinderGeometry(r2, r, h, n).rotateX(Math.PI / 2).translate(0, 0, h / 2).applyQuaternion(new T.Quaternion().setFromUnitVectors(V(0, 0, 1), V(...achse).normalize())).translate(...p);
  const draht = (punkte, r = .6, n = 48) => new T.TubeGeometry(new T.CatmullRomCurve3(punkte.map(p => V(...p)), false, 'catmullrom', .4), n, r, 10);

  // ---------------------------------------------------------------- LED-Streifen
  // mitte auf der Klebefläche, n weg vom Träger, a in Richtung der Daten
  function streifen(mitte, n, a, zahl) {
    const N = V(...n), A = V(...a), B = V().crossVectors(N, A), M = new T.Matrix4().makeBasis(A, B, N).setPosition(...mitte), L = zahl * m.P;
    const g = [[quader([-L / 2, -6, 0], [L / 2, 6, .4]), 1, '#f4f2ea']];
    for (let i = 0; i < zahl; i++) {
      const x = (i + .5 - zahl / 2) * m.P;
      g.push([quader([x - 2.5, -2.5, .4], [x + 2.5, 2.5, 2]), .97, '#fdfcf6'], [stab([x, 0, 2], [0, 0, 1], 1.8, .06), .8, '#ffd27a']);
    }
    for (const x of [-L / 2 + .7, L / 2 - .7]) for (const y of [-4.2, -1.4, 1.4, 4.2]) g.push([quader([x - .7, y - .8, .4], [x + .7, y + .8, .5]), .82, '#d99a4e']);
    for (const [q] of g) q.applyMatrix4(M);
    const pad = (ende, i) => V(ende * (L / 2 - .7), [-4.2, -1.4, 1.4, 4.2][i], .5).applyMatrix4(M).toArray();
    return {g, pad, mitte, n, a, L, zahl};
  }
  // Reihenfolge der Daten: rechts unten beginnt die Kette, direkt neben der Treiberplatine
  const t = m.band_t, S = {
    rechts: streifen([m.AB - t, 0, m.band_z], [1, 0, 0], [0, 1, 0], 6),
    oben: streifen([0, m.AH - t, m.band_z], [0, 1, 0], [-1, 0, 0], 3),
    links: streifen([-m.AB + t, 0, m.band_z], [-1, 0, 0], [0, -1, 0], 6),
    unten: streifen([0, -m.AH + t, m.band_unten], [0, -1, 0], [1, 0, 0], 3),
    vorn: streifen([0, -8, m.VORN], [0, 0, 1], [-1, 0, 0], 4),
    vornoben: streifen([0, m.vornoben + 6, m.VORN], [0, 0, 1], [1, 0, 0], 3),
  };
  const REIHE = ['rechts', 'oben', 'links', 'unten', 'vorn', 'vornoben'];

  // ---------------------------------------------------------------- Funkplatine XIAO ESP32-C6, 21 × 17,8 mm
  // Platine liegt unter der Hülse, USB-C zeigt nach vorn, Bauteile nach unten
  const y0 = -m.AH - m.funk_luft, funk = [
    [quader([-8.9, y0 - 1.6, m.FL], [8.9, y0, m.FL + 21]), .72, '#2c6e4a'],
    [quader([-4.5, y0 - 4.8, m.FL + 14.6], [4.5, y0 - 1.6, m.FL + 22]), 1, '#c9ced3'],
    [quader([-5.6, y0 - 3.4, m.FL + 2.4], [5.6, y0 - 1.6, m.FL + 12.4]), .93, '#d8dcdf'],
    ...[-1, 1].flatMap(s => [0, 1, 2, 3, 4, 5, 6].map(i => [quader([s * 7.3, y0 - 1.75, m.FL + 1.9 + i * 2.54], [s * 8.8, y0 + .1, m.FL + 3.6 + i * 2.54]), .86, '#e0b35c'])),
  ];
  // Treiberplatine: 10 × 5 Löcher, liegt flach auf dem Flansch. Reihe A an der Hülse, Spalte 1 unten.
  // Lochplan wie auf der Seite „Treiberplatine löten“: loch('E', 4) ist E4
  const xr = m.AB + 1.1, zp = m.FL + 3.1, loch = (reihe, spalte) => [xr + 1.42 + 2.54 * 'ABCDE'.indexOf(reihe), -11.43 + 2.54 * (spalte - 1), zp], treiber = [
    [quader([xr, -13, zp - 1.6], [xr + 13, 13, zp]), .8, '#3c8f63'],
    [quader([xr + 2, -8.4, zp + .5], [xr + 8.4, 10.9, zp + 4]), .5, '#3a3a3d'],
    [stab([xr + 5.2, -7.4, zp + 4], [0, 0, 1], .8, .05), .9, '#8d8d90'],
    ...['A', 'D'].flatMap(r => [3, 4, 5, 6, 7, 8, 9].map(c => { const [x, y] = loch(r, c); return [quader([x - .5, y - .35, zp - .8], [x + .5, y + .35, zp + 2.4]), .95, '#c9ced3']; })),
    ...[4, 5, 7, 8].map(c => { const [x, y] = loch('E', c); return [stab([x, y, zp + .6], [0, 0, 1], 1.15, 6), .95, '#d9c39a']; }),
    // Schottky-Diode steht in B1, der Ring zeigt nach oben: dort geht die rote Ader zur Funkplatine weg
    [stab([...loch('B', 1).slice(0, 2), zp + .6], [0, 0, 1], 1.35, 5.2), .95, '#3a3a3d'], [stab([...loch('B', 1).slice(0, 2), zp + 4.5], [0, 0, 1], 1.42, .8), 1, '#e8e8e4'],
    [quader([loch('C', 1)[0] - 1, -12.6, zp + .8], [loch('D', 1)[0] + 1, -10.3, zp + 5]), .95, '#d99a4e'],
  ];
  const xl = -m.AB - .5, elko = [[stab([xl - 4.2, -6, m.FL + 5.2], [0, 1, 0], 4, 12), .62, '#3d5f9e'], [stab([xl - 4.2, 6, m.FL + 5.2], [0, 1, 0], 3.2, .1), 1, '#d5d8dc'],
    [quader([xl - 8.3, -6.05, m.FL + 4.1], [xl - 7.6, 6.05, m.FL + 6.3]), 1, '#f4f2ea']];  // heller Streifen = Minus, auf der Seite der schwarzen Ader

  // ---------------------------------------------------------------- USB-Winkelstecker und Leitungen
  const zb = m.platte_t + m.laenge, uy = m.usb_y, sb = m.stecker_b / 2, zk = zb + m.knick_z, kl = m.knick_l - m.stecker_b, xk = sb + kl;
  const stecker = [
    [quader([-6, uy - 2.25, zb - 11.7], [6, uy + 2.25, zb]), 1, '#c9ced3'],
    [quader([-sb, uy - m.stecker_h / 2, zb], [sb, uy + m.stecker_h / 2, zb + m.stecker_t]), .6, '#4a4a50'],
    // Knickschutz mit drei Rillen, geht rechts aus dem Kopf
    ...[0, 1, 2, 3].map(i => [stab([sb + i * kl / 4, uy, zk], [1, 0, 0], m.knick_d / 2, kl / 4 - .6), .55, '#4a4a50']),
    [stab([sb, uy, zk], [1, 0, 0], m.knick_d / 2 - 1, kl), .5, '#3e3e44'],
  ];
  const ROT = '#cf4a35', SCHWARZ = '#3b3b3d', GELB = '#e2b53c', BLAU = '#3f6fc4', GRUEN = '#4f9d69';
  // Vom USB-Kabel bleiben 4,5 cm, 2,5 davon mit Mantel. Dann kommt die Schmelzsicherung in die rote Ader, unter Schrumpfschlauch
  const kabel = [[draht([[xk - 1, uy, zk], [xk + 1.6, uy, zk - .2], [xk + 5.2, uy, zk - 2.3], [xk + 7.3, uy, zk - 6.4], [xk + 6.6, uy, zk - 12.5], [xk + 4.6, uy, 50]], m.kabel_d / 2, 60), .6, '#4a4a50']];
  // Körper 7 mm, dazu beidseits 5 mm bis zur Lötstelle: unter dem Schrumpfschlauch 16 mm lang
  const sicherung = [[stab([18.7, uy - 1.2, 33.6], [0, 0, 1], 1.9, 16), .95, '#e0b03a']];
  // Temperaturfühler: flache Perle im Fenster der linken Wand, liegt am Netzteil an. Polyimidband drückt sie an.
  // Der Widerstand 10 kΩ sitzt an der Funkplatine zwischen D0 und D1
  const fx = -m.breite / 2, fuehler = [[quader([fx, -1.7, 39.6], [fx - 1.2, 1.7, 43]), .8, '#4b4a52'], [quader([fx - 1.2, -3.6, 38.6], [fx - 1.45, 3.6, 43.4]), 1, '#d9932f'], [quader([-m.AB - .3, -7, 36.6], [-m.AB - .05, 7, 45.4]), 1, '#d9932f']],
    fuehlerR = [[stab([-10.4, y0 - 2.6, m.FL + 13.4], [0, 0, 1], 1.15, 5), .95, '#d9c39a']];
  const pad = i => S.rechts.pad(-1, i), ende = i => S.links.pad(1, i), xiao = (i, s = 1) => [s * 8, y0 - 1.9, m.FL + 2.75 + 2.54 * i], E = [xl - 4.2, -6.6, m.FL + 5.2];
  const ader = (c, ...p) => [draht(p, .5, 70), 1, c], an = (r, c, h = .4) => { const [x, y] = loch(r, c); return [x, y, zp + h]; };
  // Leitungen in Gruppen: Strom vom USB-Kabel, Funkplatine, Zuleitung der LEDs, Elko am Ende des linken Streifens
  const adern = {
    strom: [
      ader(ROT, [18.7, uy - 1.2, 33.8], [19.2, uy + 1.5, 32.9], [19.6, 18.5, 32.8], [19.7, 22.8, 29], [19.4, 22.8, 20], [xr - .1, 15, 15], [xr - .1, -6, 14.6], [xr - .1, -9.6, 13.6], an('A', 1)),
      ader(SCHWARZ, [20.8, uy + .9, 50.4], [20, uy + 3, 45], [19.8, uy + 6, 37.5], [21, 23.8, 31], [21, 24.2, 20], [xr + 8, 18.6, 13.4], an('E', 10)),
    ],
    funk: [
      ader(ROT, xiao(6), [12.4, y0 - 1.2, 24.6], [18, -25.4, 20], [20.6, -17.5, 18.2], an('B', 1, 6.6)),
      ader(SCHWARZ, xiao(5), [12, y0 - 1.5, 21.4], [19, -26, 16.4], [25.4, -19.4, 13.4], [30.6, -12.6, 12.4], an('E', 2)),
      ader(GELB, xiao(3), [12, y0 - 1.5, 17], [20, -27, 13.6], [27.4, -20.4, 12.2], [32, -11, 12.2], [31.4, -5.4, 12.2], an('E', 4)),
      ader(BLAU, xiao(1), [12, y0 - 1.5, 12.4], [20, -27.6, 10.8], [27.8, -21, 10.6], [32, -10, 11], [31.8, 1, 11.4], an('E', 7)),
    ],
    led: [
      ader(ROT, an('A', 2), [18.9, -9.6, 17], [18.7, -16, 20.4], [17.6, -22, 21.8], pad(0)),
      ader(GELB, an('E', 5, 6.8), [28, -8, 19.4], [24.4, -16, 22.4], [18.6, -22.8, 24.6], pad(1)),
      ader(BLAU, an('E', 8, 6.8), [29.4, -2, 20.6], [25.6, -15.6, 25.2], [19, -23.6, 27.4], pad(2)),
      ader(SCHWARZ, an('E', 1), [28.6, -14.4, 15.6], [26.6, -18.4, 22], [20, -24.6, 30], pad(3)),
    ],
    // Platz 0 ist auf jedem Streifen +5 V, Platz 3 ist GND. Am Elko liegt der helle Streifen an Schwarz
    elko: [
      ader(ROT, [E[0] + 1.2, E[1] + .6, E[2]], [E[0] + 1.2, E[1] - 5.5, E[2]], [-19.3, -20.5, 16.4], [-17.7, -22.6, 21.2], ende(0)),
      ader(SCHWARZ, [E[0] - 1.2, E[1] + .6, E[2]], [E[0] - 1.2, E[1] - 6.5, E[2] + .3], [-22.4, -20.8, 19.5], [-18.6, -23.4, 29], ende(3)),
    ],
    fuehler: [
      ader(GRUEN, [fx - .8, -1.5, 41.8], [-m.AB - 1, -2.6, 41.4], [-m.AB - 2.6, -9, 39], [-m.AB - 3.4, -21, 34], [-13.6, y0 - .6, 29.4], xiao(6, -1)),
      ader(GRUEN, [fx - .8, -1.5, 40.6], [-m.AB - 1, -2.6, 40.2], [-m.AB - 2.8, -9, 36.6], [-m.AB - 3.8, -21, 31.6], [-14.6, y0 - .4, 25], xiao(4, -1)),
    ],
  };
  // Vier Adern von Streifen zu Streifen, dicht um die runden Kanten der Hülse. Sie kreuzen sich nie: Platz 0 bis 3 liegt überall in derselben Richtung
  const farben = [ROT, GELB, BLAU, SCHWARZ];
  function bruecke(von, nach, ueber) {
    return farben.map((c, i) => { const a = S[von].pad(1, i), b = S[nach].pad(-1, i), k = ueber.map(f => f(i - 1.5)); return [draht([a, ...k, b], .45), 1, c]; });
  }
  const B = m.AB, H = m.AH, F = m.VORN, zz = m.band_z, zu = m.band_unten, K = 3.9, o = .65;  // K Eckradius der Hülse, o Abstand der Ader
  const um = (sx, sy, grad, z) => { const w = grad * Math.PI / 180; return [sx * (B - K + (K + o) * Math.cos(w)), sy * (H - K + (K + o) * Math.sin(w)), z]; };
  const kante = x => -(H - K + Math.sqrt(Math.max(0, (K + o) ** 2 - Math.max(0, x - B + K) ** 2)));  // Unterseite der Hülse bei x
  const bx = d => 14.25 - d * 1.1, bruecken = {
    rechts: bruecke('rechts', 'oben', [d => um(1, 1, 20, zz + d * 2.8), d => um(1, 1, 70, zz + d * 2.8)]),
    oben: bruecke('oben', 'links', [d => um(-1, 1, 70, zz + d * 2.8), d => um(-1, 1, 20, zz + d * 2.8)]),
    links: bruecke('links', 'unten', [d => um(-1, -1, 20, zz + .33 * (zu - zz) + d * 2.8), d => um(-1, -1, 70, zz + .67 * (zu - zz) + d * 2.8)]),
    unten: bruecke('unten', 'vorn', [d => [bx(d) - 3, kante(bx(d) - 3), zu + 1.6 + d * 2.9], d => [bx(d), kante(bx(d)), zu + 5 + d * 3], d => [bx(d), kante(bx(d)) + .1, F - .6], d => [bx(d), kante(bx(d)) + 1.6, F + .9], d => [bx(d), -11 - d * 2.8, F + 1]]),
    vorn: bruecke('vorn', 'vornoben', [d => [-14.7 - d, -5 - d * 2.8, F + 1], d => [-14.7 - d, m.vornoben + 3 + d * 2.8, F + 1]]),
  };

  // ---------------------------------------------------------------- Steckdose im Zweifachrahmen
  function dose() {
    const y = m.stift_y, rahmen = new T.Shape(), innen = new T.Path(), r = (p, x, yy, w, h, e) => { p.moveTo(x + e, yy); p.lineTo(x + w - e, yy); p.quadraticCurveTo(x + w, yy, x + w, yy + e); p.lineTo(x + w, yy + h - e); p.quadraticCurveTo(x + w, yy + h, x + w - e, yy + h); p.lineTo(x + e, yy + h); p.quadraticCurveTo(x, yy + h, x, yy + h - e); p.lineTo(x, yy + e); p.quadraticCurveTo(x, yy, x + e, yy); };
    r(rahmen, -40.3, y - 40.4, 80.7, 151.8, 5);
    r(innen, -27.6, y - 27.6, 55.2, 55.2, 1); rahmen.holes.push(innen);
    const oben = new T.Path(); r(oben, -27.6, y + 43.4, 55.2, 55.2, 1); rahmen.holes.push(oben);
    const platte = new T.Shape(), loch = new T.Path(); r(platte, -27.4, y - 27.4, 54.8, 54.8, 1); loch.absarc(0, y, 19.6, 0, Math.PI * 2, true); platte.holes.push(loch);
    const topf = new T.Shape(), hohl = new T.Path(); topf.absarc(0, y, 21, 0, Math.PI * 2); hohl.absarc(0, y, 19.6, 0, Math.PI * 2, true); topf.holes.push(hohl);
    const zug = (s, von, bis) => new T.ExtrudeGeometry(s, {depth: bis - von, bevelEnabled: false, curveSegments: 48}).translate(0, 0, von);
    return {
      rahmen: [[zug(rahmen, -10, 1.4), 1, '#efe7d6'], [quader([-27.2, y + 43.8, -8], [27.2, y + 98.2, 1.4]), 1, '#f5efe1']],
      dose: [[zug(platte, -10, 0), 1, '#f5efe1'], [zug(topf, -18, 0), .93, '#e9e1cf'], [stab([0, y, -19], [0, 0, 1], 21, 1), .86, '#ddd4c1'], [stab([-9.5, y, -18.2], [0, 0, 1], 2.6, .4), .3, '#222'], [stab([9.5, y, -18.2], [0, 0, 1], 2.6, .4), .3, '#222'],
        [quader([-3, y + 16.6, -16], [3, y + 19.4, -3]), .8, '#b9bec4'], [quader([-3, y - 19.4, -16], [3, y - 16.6, -3]), .8, '#b9bec4']],
    };
  }
  return {T, m, V, D, cad, quader, stab, draht, S, REIHE, funk, treiber, elko, stecker, kabel, sicherung, fuehler, fuehlerR, adern, bruecken, dose, farben, zb, uy,
    FARBEN: {traeger: '#e9dcc0', boden: '#c9a7e0', haube: '#f6f2e8', netzteil: '#34303c'}};
};
