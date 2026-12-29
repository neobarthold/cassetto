/* Cassetto · alle Teile als 3D-Körper, für das Modell auf der Titelseite und die Montagefilme. Gehäuse,
   Rahmen und Leitungen sind die Netze aus b_druck.py. Pi, Display, HAT, Akkuplatine und Lautsprecher
   zeichnet diese Datei nach den Maßzeichnungen der Hersteller, in den Koordinaten des CAD-Modells
   (X rechts, Y hinten, Z oben, mm). */
window.cassettoTeile = (data, shine) => {
  'use strict';
  const T = window.THREE, rad = Math.PI / 180;
  const vec = (...v) => new T.Vector3(...v);

  // ---------------------------------------------------------------- Bausteine
  const body = new T.Group();
  const [W, D, H] = data.size;
  body.position.set(0, -D / 2, -H / 2);
  const mats = new Map();
  function paint(color, rough = .6, metal = 0, more) {
    const key = [color, rough, metal, JSON.stringify(more || 0)].join();
    if (!mats.has(key)) mats.set(key, new T.MeshStandardMaterial({color: '#' + color, roughness: rough, metalness: metal, envMapIntensity: .5, ...more}));
    return mats.get(key);
  }
  const BLACK = paint('1d1e22', .55), STEEL = paint('c9ced4', .32, .85), GOLD = paint('dba748', .35, .8), TIN = paint('b9bec5', .42, .7),
    CHIP = paint('26272b', .5), WHITE = paint('f2efe6', .6), TAN = paint('b39877', .7), COPPER = paint('b8733c', .4, .7);
  function add(group, geometry, material, x = 0, y = 0, z = 0) {
    const mesh = new T.Mesh(geometry, material);
    mesh.position.set(x, y, z);
    mesh.castShadow = mesh.receiveShadow = true;
    group.add(mesh);
    return mesh;
  }
  // Quader, Unterkante auf z
  const box = (g, [w, d, h], m, x, y, z = 0) => add(g, new T.BoxGeometry(w, d, h), m, x, y, z + h / 2);
  function tube(g, r, h, m, x, y, z = 0, axis = 'z', r2 = r, n = 28) {
    const geo = new T.CylinderGeometry(r2, r, h, n);
    if (axis === 'z') geo.rotateX(Math.PI / 2);
    if (axis === 'x') geo.rotateZ(-Math.PI / 2);
    return add(g, geo, m, x, y, axis === 'z' ? z + h / 2 : z);
  }
  function many(g, geometry, material, places) {
    const mesh = new T.InstancedMesh(geometry, material, places.length), m = new T.Matrix4();
    places.forEach((p, i) => mesh.setMatrixAt(i, m.makeTranslation(...p)));
    mesh.castShadow = true;
    g.add(mesh);
  }
  function outline(w, h, r, holes = []) {
    const s = new T.Shape(), x = w / 2, y = h / 2;
    s.moveTo(-x + r, -y).lineTo(x - r, -y).absarc(x - r, -y + r, r, -Math.PI / 2, 0).lineTo(x, y - r).absarc(x - r, y - r, r, 0, Math.PI / 2)
      .lineTo(-x + r, y).absarc(-x + r, y - r, r, Math.PI / 2, Math.PI).lineTo(-x, -y + r).absarc(-x + r, -y + r, r, Math.PI, 1.5 * Math.PI);
    for (const [hx, hy, hr] of holes) s.holes.push(new T.Path().absarc(hx, hy, hr, 0, Math.PI * 2, true));
    return s;
  }
  function plate(g, w, h, t, r, m, x, y, z, holes) {
    return add(g, new T.ExtrudeGeometry(outline(w, h, r, holes), {depth: t, bevelEnabled: false, curveSegments: 10}), m, x, y, z);
  }
  function sheet(w, h, scale, draw) {
    const c = document.createElement('canvas');
    c.width = Math.round(w * scale);
    c.height = Math.round(h * scale);
    const q = c.getContext('2d');
    q.scale(scale, scale);
    draw(q);
    const tex = new T.CanvasTexture(c);
    tex.colorSpace = T.SRGBColorSpace;
    tex.anisotropy = shine;
    return tex;
  }
  // Leiterplatte mit Lötstopplack, Leiterbahnen und Bestückungsdruck. Ursprung unten links, Bestückung nach +Z.
  function board(g, w, h, t, r, color, holes, print, ring = 3.1) {
    const dark = new T.Color('#' + color).multiplyScalar(.62), light = new T.Color('#' + color).lerp(new T.Color('#fff'), .14);
    plate(g, w, h, t, r, paint(color, .5), w / 2, h / 2, -t, holes.map(([x, y, q]) => [x - w / 2, y - h / 2, q]));
    let seed = w * 7 + h;
    const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
    const map = sheet(w, h, 14, q => {
      q.fillStyle = '#' + color;
      q.fillRect(0, 0, w, h);
      q.lineCap = 'round';
      for (let i = 0; i < w * h / 26; i++) {
        let x = rnd() * w, y = rnd() * h;
        q.strokeStyle = '#' + (rnd() > .35 ? light : dark).getHexString();
        q.lineWidth = .16 + rnd() * .16;
        q.beginPath();
        q.moveTo(x, y);
        for (let j = 0; j < 3; j++) {
          const a = Math.floor(rnd() * 8) * Math.PI / 4, n = 2 + rnd() * 9;
          q.lineTo(x += Math.cos(a) * n, y += Math.sin(a) * n);
        }
        q.stroke();
        q.fillStyle = '#c9b27a';
        q.beginPath();
        q.arc(x, y, .22, 0, 7);
        q.fill();
      }
      q.translate(0, h);
      q.scale(1, -1);
      for (const [x, y, hole] of holes) {
        q.fillStyle = '#d8c28a';
        q.beginPath();
        q.arc(x, y, ring, 0, 7);
        q.fill();
        q.fillStyle = '#777';
        q.beginPath();
        q.arc(x, y, hole, 0, 7);
        q.fill();
      }
      q.fillStyle = q.strokeStyle = '#eef0ec';
      q.lineWidth = .18;
      const text = (s, x, y, size, turn = 0) => {
        q.save();
        q.translate(x, y);
        q.rotate(turn * rad);
        q.scale(1, -1);
        q.font = '700 ' + size + 'px Arial, Helvetica, sans-serif';
        q.textAlign = 'center';
        q.textBaseline = 'middle';
        q.fillText(s, 0, 0);
        q.restore();
      };
      if (print) print(q, text, (x, y, a, b) => q.strokeRect(x - a / 2, y - b / 2, a, b));
    });
    const face = new T.ShapeGeometry(outline(w, h, r, holes.map(([x, y, q]) => [x - w / 2, y - h / 2, q])), 10), uv = face.attributes.uv;
    for (let i = 0; i < uv.count; i++) uv.setXY(i, uv.getX(i) / w + .5, uv.getY(i) / h + .5);
    add(g, face, new T.MeshStandardMaterial({map, roughness: .42, envMapIntensity: .7}), w / 2, h / 2, .02).castShadow = false;
  }
  function chip(g, x, y, w, d, h, legs = '', material = CHIP) {
    box(g, [w, d, h - .1], material, x, y, .1);
    tube(g, .3, .03, paint('55585e', .8), x - w / 2 + .8, y + d / 2 - .8, h, 'z', .3, 12);
    const rows = [];
    for (const side of legs) {
      const along = side === 'n' || side === 's' ? w : d, n = Math.max(2, Math.floor(along / 1.27));
      for (let i = 0; i < n; i++) {
        const q = (i - (n - 1) / 2) * along / n;
        rows.push(side === 'n' ? [x + q, y + d / 2 + .5, .25] : side === 's' ? [x + q, y - d / 2 - .5, .25] : side === 'w' ? [x - w / 2 - .5, y + q, .25] : [x + w / 2 + .5, y + q, .25]);
      }
    }
    if (rows.length) many(g, new T.BoxGeometry(legs.includes('n') && !legs.includes('e') ? .42 : 1, legs.includes('n') && !legs.includes('e') ? 1 : .42, .4), TIN, rows);
  }
  // Kleine Bauteile: brauner Körper zwischen zwei verzinnten Enden
  function passives(g, list) {
    for (const [x, y, w = 1.6, d = .8, tone = TAN] of list) {
      const long = w > d;
      box(g, [w, d, Math.min(w, d) * .85], TIN, x, y, 0);
      box(g, [long ? w * .56 : w + .04, long ? d + .04 : d * .56, Math.min(w, d) * .85 + .04], tone, x, y, 0);
    }
  }
  function pins(g, nx, ny, x, y, z, length, pitch = 2.54) {
    const at = [];
    for (let i = 0; i < nx; i++) for (let j = 0; j < ny; j++) at.push([x + (i - (nx - 1) / 2) * pitch, y + (j - (ny - 1) / 2) * pitch, z + length / 2]);
    many(g, new T.BoxGeometry(.64, .64, length), GOLD, at);
  }
  // Rahmen: eigene Gruppe je Bauteil, damit die Explosion sie einzeln bewegen kann
  function part(kind, number, title, matrix) {
    const g = new T.Group();
    if (matrix) g.applyMatrix4(matrix);
    g.userData = {kind, number, title};
    body.add(g);
    return g;
  }
  const basis = (o, x, y, z) => new T.Matrix4().makeBasis(vec(...x), vec(...y), vec(...z)).setPosition(...o);
  const C = Math.cos(15 * rad), S = Math.sin(15 * rad);
  const AKKU = !!data.usv;                      // sonst das Originalgehäuse von Emiel Janson
  const MID = data.mid, F = data.front;             // Glasmitte auf der Schräge, Vorderkante
  const slope = (x, s, q) => vec(x, s * C + q * S, F + s * S - q * C); // q zählt ab der Schräge nach innen
  const inward = vec(0, S, -C);

  // ---------------------------------------------------------------- Netze aus dem CAD-Modell
  const PARTS = {
    'schale': ['05', 'Originalgehäuse'],
    '01-schale': ['D01', 'Schale'], '02-deckel': ['D02', 'Deckel'], '03-displayrahmen': ['D03', 'Displayrahmen'], '04-akkuschlitten': ['D04', 'Akkuschlitten'],
    '05-fassung': ['D05', 'Fassung'], '06-riegel': ['D06', 'Riegel'], '07-steckring': ['D07', 'Steckring'], '08-griff': ['D08', 'Griff'],
    '09-boxhalter': ['D09', 'Boxhalter'], 'Moosgummi Box': ['37', 'Moosgummi'], '10-sockel': ['D10', 'Lichtsockel'], '12-streuscheibe': ['D12', 'Streuscheibe'], '11-schalter': ['D11', 'Schaltschieber'],
    'EDAC MPF': ['06', 'Magnetbuchse'], 'Kontakt 5V': ['06', 'Magnetbuchse'], 'Kontakt GND': ['06', 'Magnetbuchse'], 'EDAC MPM': ['27', 'Magnetstecker'],
    'Glas': ['02', 'Touch Display 2'], 'Streifen': ['09', 'LED-Streifen SK9822'],
    'C-Winkel': ['31', 'USB-C-Winkelstecker'], 'A-Winkel': ['32', 'USB-A-Winkelstecker'], 'Silikonauflage': ['37', 'Silikonauflage'],
    'Anschlussleitung': ['07', 'Netzteilkabel'], 'Leitung Stand': ['07', 'Netzteilkabel'],
  };
  const FINISH = {glas: [.08, .1], kabel: [.7, 0], kabel2: [.7, 0], leitung: [.6, 0], padboden: [.85, 0], pads: [.85, 0]};
  // Diese Teile zeichnet die Datei unten genauer.
  const REPLACED = new Set(['Pi 3B', 'USB und RJ45', 'GPIO', 'WM8960', 'Steckadapter', 'Touch Display 2', 'Pi-Gewindestuetze', 'Lautsprecherbox', 'Membran', 'UPS HAT D', 'PMMA',
    'M2.5 USV', 'M2.5 oben', '21700-1', '21700-2', 'Zellhalter', 'Pogo', 'USB-C IN', 'H1 OUT', 'OFF ON', 'Schalterhebel', 'BOOT', 'IIS2DULPX', 'SHT45', 'DS3231',
    'Sperrplatine', 'TPS25947 Reserve', 'SK9822']);
  const bytes = (str, Type) => new Type(Uint8Array.from(atob(str), ch => ch.charCodeAt(0)).buffer);
  for (const [name, color, cad, p, f] of data.meshes) {
    if (REPLACED.has(name)) continue;
    const geo = new T.BufferGeometry();
    geo.setAttribute('position', new T.BufferAttribute(Float32Array.from(bytes(p, Int16Array), v => v / 100), 3));
    geo.setIndex(new T.BufferAttribute(bytes(f, Uint16Array), 1));
    geo.computeVertexNormals();
    const screw = name.startsWith('Kopf'), metal = screw || /Kontakt|stift|Loet/.test(name);
    const [rough, shiny] = metal ? [.32, .85] : FINISH[cad] || [.68, 0];
    const tone = name === 'Glas' ? '0c0d12' : metal && !screw && color === 'ffb546' ? 'dba748' : color;
    const mesh = add(body, geo, paint(tone, rough, shiny));
    let kind = cad;
    if (name === 'Kopf M2,5 D') kind = 'schlittenschraube';
    if (name === 'Kopf M2,5 Rahmen') kind = 'rahmenschraube';
    if (name === 'Kopf M2 Riegel') kind = 'riegelschraube';
    if (name === '07-steckring') kind = 'steckring';
    if (name === '08-griff') kind = 'griff';
    if (name === 'Kopf M2') kind = 'griffschraube';
    if (name === 'C-Winkel' || name === 'A-Winkel') kind = 'winkel';
    if (cad === 'glasrahmen') kind = 'auflage';
    if (name === '09-boxhalter') kind = 'boxhalter';
    if (name === 'Moosgummi Box') kind = 'boxstreifen';
    const [number, title] = PARTS[name] || (screw ? ['35', 'Schraube'] : name.startsWith('Pad') ? ['36', 'Gummifuß'] : cad === 'leitung' ? ['', name.split(' ')[0]] : cad === 'stecker' ? ['27', 'Magnetstecker'] : cad === 'kontakt' ? ['06', 'Magnetbuchse'] : ['', name]);
    mesh.userData = {kind, number, title};
    // Im CAD-Modell gibt es nur die Schraubenköpfe, Schäfte ergänzen.
    const axis = {'Kopf M3 Deckel': vec(0, 0, 1), 'Kopf M2,5 Schlitten': vec(0, 0, 1), 'Kopf M2,5 Rahmen': vec(0, 0, 1), 'Kopf M2,5 D': vec(0, -1, 0), 'Kopf M2,5 Sockel': vec(0, -1, 0), 'Kopf M2,5 Box': vec(0, -1, 0)}[name];
    if (axis) {
      geo.computeBoundingBox();
      const length = {'Kopf M2,5 Schlitten': 10, 'Kopf M2,5 Sockel': 12}[name] || 8, r = name === 'Kopf M3 Deckel' ? 1.5 : 1.25;
      const shaft = new T.Mesh(new T.CylinderGeometry(r, r, length, 16), STEEL);
      shaft.quaternion.setFromUnitVectors(vec(0, 1, 0), axis);
      shaft.position.copy(geo.boundingBox.getCenter(vec())).addScaledVector(axis, length / 2);
      shaft.castShadow = true;
      mesh.add(shaft);
    }
  }
  // ---------------------------------------------------------------- Display (Touch Display 2, Maßbild S. 4)
  const GLASS = data.glass + .7;                 // Rückseite der Scheibe unter der Schräge
  const lcd = part('glas', '02', 'Touch Display 2', basis(slope(0, MID, GLASS).toArray(), [1, 0, 0], [0, -C, -S], [0, S, -C]));
  // Lokal: x nach rechts, y zur Vorderkante, z nach innen
  const sheetMetal = paint('b4b9bf', .38, .75);
  if (!AKKU) plate(lcd, 143.4, 91.46, .7, 5, paint('0c0d12', .08, .1), 0, 0, -.7);
  plate(lcd, 122.74, 72.96, 6.42, 1.5, sheetMetal, 2.5, 0, 0);
  plate(lcd, 92.87, 32.6, 1.6, 2, paint('c3c8cd', .36, .75), 13.6, 0, 6.42);
  for (const x of [-51.85, 51.85]) for (const y of [-25.5, 25.5]) {
    box(lcd, x < 0 ? [5.6, 17, 3] : [17, 5.6, 3], sheetMetal, x, y, 6.42);
    tube(lcd, 1.3, .1, BLACK, x, y, 9.42);
  }
  for (const x of [-37.79, 20.21]) for (const y of [-24.5, 24.5]) {
    tube(lcd, 2.5, 8.5, STEEL, x, y, 6.42);
    tube(lcd, 1.25, .1, BLACK, x, y, 14.93);
  }
  box(lcd, [6.5, 24, 2.6], WHITE, -36, 0, 6.42);
  box(lcd, [2, 22, 3.1], BLACK, -38.6, 0, 6.42);
  box(lcd, [7, 9.5, 3.4], WHITE, -21.5, 21.5, 6.42);
  box(lcd, [14, 13, .5], paint('8d8f45', .5), -21.5, 20, 6.42);
  const glow = new T.MeshBasicMaterial({color: 0xffffff, toneMapped: false});
  const view = add(lcd, new T.PlaneGeometry(110.4, 62.1), glow, 0, 0, -.76);
  view.rotation.set(Math.PI, 0, 0);
  view.castShadow = view.receiveShadow = false;

  // Flexband vom Display zum Pi
  const ribbon = part('leitung', '02', 'Displaykabel', lcd.matrix);
  {
    const path = new T.CatmullRomCurve3([[-35, 8.6], [-41, 9], [-46.4, 11], [-48.6, 16], [-47, 21], [-42, 23.4], [-37.4, 22.4], [-37, 20.4]].map(([x, z]) => vec(x, 0, z)));
    const pts = path.getPoints(48), pos = [], idx = [];
    pts.forEach((p, i) => {
      pos.push(p.x, -8, p.z, p.x, 8, p.z);
      if (i) idx.push(2 * i - 2, 2 * i - 1, 2 * i, 2 * i, 2 * i - 1, 2 * i + 1);
    });
    const geo = new T.BufferGeometry();
    geo.setAttribute('position', new T.Float32BufferAttribute(pos, 3));
    geo.setIndex(idx);
    geo.computeVertexNormals();
    add(ribbon, geo, paint('c9793a', .45, 0, {side: 2}));
  }

  // ---------------------------------------------------------------- Raspberry Pi 3 Model B
  const PI0 = data.glass + .7 + 14.92;
  const onSlope = (u, q) => basis(slope(-41.3 + u, MID + 28, q).toArray(), [1, 0, 0], [0, -C, -S], [0, S, -C]);
  const piHoles = [[3.5, 3.5, 1.35], [61.5, 3.5, 1.35], [3.5, 52.5, 1.35], [61.5, 52.5, 1.35]];
  const pi = part('pi', '01', 'Raspberry Pi 3 Model B', onSlope(0, PI0 + 1.6));
  {
    board(pi, 85, 56, 1.6, 3, '1f6b3f', piHoles, (q, text, rect) => {
      text('Raspberry Pi 3 Model B V1.2', 33, 46.7, 2.1);
      text('GPIO', 61.5, 46.8, 1.7);
      text('DISPLAY', 8, 28, 1.7, 90);
      text('CAMERA', 49.6, 12, 1.7, 90);
      text('PWR IN', 10.6, 8.6, 1.5);
      text('HDMI', 32, 13.2, 1.5);
      text('Made in the UK', 71, 21, 1.2);
      rect(25.6, 32.5, 15.6, 15.6);
      rect(57, 33, 11, 11);
    }, 3.1);
    box(pi, [50.8, 5.08, 2.5], BLACK, 32.5, 52.5);
    pins(pi, 20, 2, 32.5, 52.5, 0, 8.6);
    for (const y of [29, 47]) {
      box(pi, [17.4, 13.2, 15.6], STEEL, 78.1, y, .4);
      box(pi, [.8, 14.4, 16.4], STEEL, 86.6, y, 0);
      for (const z of [4.4, 11.8]) {
        box(pi, [.3, 11.8, 5.2], paint('101114', .8), 86.95, y, z - 2.4);
        box(pi, [.4, 10.6, 1.7], paint('e9e6dc', .6), 87, y, z - .2);
      }
    }
    box(pi, [21.2, 15.9, 13.4], STEEL, 76.6, 10.25, .1);
    box(pi, [.3, 12, 8.4], paint('101114', .8), 87.15, 10.25, 1.6);
    box(pi, [.3, 6, 2.6], paint('101114', .8), 87.15, 10.25, 9.8);
    box(pi, [.4, 1.7, 1.7], paint('57b04a', .5), 87.2, 5, 11.2);
    box(pi, [.4, 1.7, 1.7], paint('e0a63a', .5), 87.2, 15.5, 11.2);
    box(pi, [7.6, 5.7, 2.7], STEEL, 10.6, 2.1);
    box(pi, [6.6, .2, 1.8], BLACK, 10.6, -.8, .5);
    box(pi, [15, 11.6, 5.6], STEEL, 32, 4.6);
    box(pi, [13.6, .2, 4], BLACK, 32, -1.25, .8);
    box(pi, [7, 12.5, 5.8], BLACK, 53.5, 6.2);
    tube(pi, 3, 2.6, BLACK, 53.5, -1.2, 2.9, 'y');
    for (const [x, y] of [[3.9, 28], [45, 11.6]]) {
      box(pi, [2.6, 22.2, 4.6], WHITE, x, y);
      box(pi, [1.5, 22.6, 1.4], paint('3a332c', .6), x - .3, y, 4.5);
    }
    chip(pi, 25.6, 32.5, 14, 14, 1.25);
    chip(pi, 57, 33, 9, 9, .95, 'nsew');
    chip(pi, 14, 13.6, 5, 5, .9);
    chip(pi, 20.4, 16.6, 3, 3, .9);
    box(pi, [4.6, 4.6, 2], paint('6e7075', .7), 14, 20.6);
    box(pi, [3.2, 3.2, 1.6], paint('6e7075', .7), 21.6, 11.6);
    box(pi, [3.6, 2.2, 1], paint('3c6e35', .6), 18.6, 3.4);
    box(pi, [3.2, 1.6, 1.2], WHITE, 3.4, 43.6);
    box(pi, [5, 3.2, 1.2], STEEL, 57, 43.4);
    box(pi, [1.6, .8, .6], paint('d8453a', .4), 1.6, 8.6);
    box(pi, [1.6, .8, .6], paint('54c25a', .4), 1.6, 12.2);
    passives(pi, [[35, 28], [35, 30.4], [35, 32.8], [35, 35.2], [35, 37.6], [16, 28], [16, 30.4], [16, 35], [16, 37.4], [22, 42.6], [25, 42.6], [28, 42.6], [31, 42.6],
      [22, 22.6], [25, 22.6], [28, 22.6], [31, 22.6], [50, 27], [50, 29.4], [50, 36], [64, 29], [64, 32], [64, 35], [40, 20], [40, 22.4], [40, 24.8], [54, 24], [57, 24], [60, 24],
      [66, 21, .8, 1.6], [68.4, 38, .8, 1.6], [9.6, 34], [9.6, 36.4], [9.6, 39], [38.6, 42], [42, 42], [42, 36, 3.2, 1.6], [42, 32, 3.2, 1.6]]);
    box(pi, [14, 12, 1.5], STEEL, 7.4, 28, -3.1);
    box(pi, [15, 11, .8], BLACK, 5, 28, -2.9);
  }

  // ---------------------------------------------------------------- Audio-HAT
  const hat = part('hat', '03', 'Waveshare WM8960 Audio HAT', onSlope(0, PI0 + 15.2));
  {
    // 65 × 30 mm wie ein Pi Zero. hat rechnet weiter in den Koordinaten des Pi, die Platine beginnt dort bei y = 26.
    const h = new T.Group();
    h.position.set(0, 26, 0);
    h.updateMatrix();
    hat.add(h);
    board(h, 65, 30, 1.6, 3, '1b3f7d', [[3.5, 3.5, 1.35], [61.5, 3.5, 1.35], [3.5, 26.5, 1.35], [61.5, 26.5, 1.35]], (q, text) => {
      text('WM8960 Audio HAT', 41, 21.6, 1.9);
      text('RP RN LN LP', 14.5, 8.6, 1.3);
      text('RP RN LN LP', 32.2, 9.7, 1.3);
      text('EARPHONE', 49.4, 6, 1.3, 90);
      text('BUTTON', 16.5, 21.2, 1.3);
    });
    box(h, [50.8, 5.08, 8.5], BLACK, 32.5, 26.5, -10.1);
    pins(h, 20, 2, 32.5, 26.5, 0, 8.4);
    chip(h, 37.8, 15.7, 5, 5, .9, 'nsew');
    // J1: weiße Buchse mit vier Kontakten
    box(h, [12, 1.2, 5.4], WHITE, 14.5, 7);
    box(h, [12, 7.6, 1], WHITE, 14.5, 3.8);
    for (const x of [9, 20]) box(h, [1, 7.6, 5.4], WHITE, x, 3.8);
    pins(h, 4, 1, 14.5, 4.4, .8, 2.4, 2);
    // Grüne Schraubklemme mit vier Polen
    const green = paint('57b95a', .5);
    box(h, [14, 6.6, 8.6], green, 32.2, 4.4);
    for (let i = 0; i < 4; i++) {
      const x = 32.2 + (i - 1.5) * 3.5;
      tube(h, 1.35, .1, BLACK, x, 4.6, 8.6);
      tube(h, 1.05, .12, STEEL, x, 4.6, 8.6);
      box(h, [2.3, .1, 3], BLACK, x, 1.08, .8);
      box(h, [1.9, .12, .9], STEEL, x, 1.08, 2.7);
    }
    box(h, [6.4, 11.4, 5], BLACK, 55, 6.4);
    tube(h, 2.5, 2.4, BLACK, 55, -.4, 2.5, 'y');
    box(h, [6, 6, 3.4], paint('8b9096', .5, .4), 16.5, 15.9);
    tube(h, 1.7, 1.8, BLACK, 16.5, 15.9, 3.4);
    for (const x of [4.6, 61]) { box(h, [3, 3.8, 1], GOLD, x, 11.6); tube(h, .4, .05, BLACK, x, 11.6, 1); }
    box(h, [3.2, 2.5, .9], GOLD, 42, 20.4);
    box(h, [2.9, 1.6, 1.1], CHIP, 25.4, 15.2);
    passives(h, [[8.6, 12.4, .8, 1.6], [8.6, 14.8, .8, 1.6], [22.6, 17.4], [22.6, 14.8], [28.6, 13.2, .8, 1.6], [30.6, 13.2, .8, 1.6], [32.6, 13.2, .8, 1.6], [44.4, 12, 1.6, 3.2], [44.4, 16, .8, 1.6], [46.4, 16, .8, 1.6],
      [48.4, 16, .8, 1.6], [57.6, 17, .8, 1.6], [59.4, 17, .8, 1.6], [55.8, 17, .8, 1.6], [35.4, 20.6, .8, 1.6], [33.6, 20.6, .8, 1.6], [31.8, 20.6, .8, 1.6]]);
  }

  if (!AKKU) return original();

  // Letztes Stück des Boxkabels: von der Kante des Stapels am vorderen Rand des HAT entlang zu LP (außen) und LN
  {
    hat.updateMatrix();
    const ader = part('leitung', '', 'Tonleitung zu den Klemmen'), an = (x, y, z) => vec(x, y, z).applyMatrix4(hat.matrix);
    for (const [pole, d] of [[37.45, .7], [33.95, -.7]]) {
      const weg = [vec(-50, 40, 37.5 + d), vec(-46.5, 39.6, 37.5 + d), an(4, 22.2 + d, 5), an(pole - 9, 21.6 + d, 4), an(pole, 23.4, 3), an(pole, 27.4, 3)];
      add(ader, new T.TubeGeometry(new T.CatmullRomCurve3(weg, false, 'catmullrom', .4), 80, .7, 10), paint('2c2c33', .6));
    }
  }

  // ---------------------------------------------------------------- Adapter auf Lochraster (70 × 30 mm)
  const adapter = part('adapter', '15', 'Adapter auf Lochraster', basis(slope(-44, MID + 2, PI0 + 27.5).toArray(), [1, 0, 0], [0, -C, -S], [0, S, -C]));
  // Lokal: 70 mm entlang x, 30 mm Richtung Vorderkante, die Leiste sitzt über dem GPIO bei y = 26,5. Raster 2,54 ab Pin 2
  // bei (11,07 / 27,77). Dieselben Plätze zeichnet _lochraster() in schritte.py. Unter der Buchse bleiben 2,2 mm für die Klemmen.
  {
    const holes = [];
    for (let i = 0; i < 24; i++) for (let j = 0; j < 10; j++) holes.push([5.99 + i * 2.54, 4.91 + j * 2.54]);
    board(adapter, 70, 30, 1.6, 1, 'b98a4a', [[2.6, 2.6, 1.1], [67.4, 2.6, 1.1], [2.6, 27.4, 1.1], [67.4, 27.4, 1.1]], q => {
      q.fillStyle = '#b98a4a';
      q.fillRect(0, 0, 70, 30);
      for (const [x, y] of holes) {
        q.fillStyle = '#d9a35e';
        q.beginPath();
        q.arc(x, y, .92, 0, 7);
        q.fill();
        q.fillStyle = '#4b3517';
        q.beginPath();
        q.arc(x, y, .45, 0, 7);
        q.fill();
      }
    }, 1.6);
    box(adapter, [50.8, 5.08, 8.5], BLACK, 35.2, 26.5, -10.1);
    chip(adapter, 18.69, 16.34, 19, 6.4, 3.6);
    // DIP-14: zwei Reihen mit je sieben Beinen im Raster 2,54
    many(adapter, new T.BoxGeometry(.5, .3, 2.2), TIN, [12.53, 20.15].flatMap(y => [...Array(7)].map((_, i) => [11.07 + 2.54 * i, y, 1.1])));
    // Elko 470 µF, 10 × 16 mm: liegt, stehend wäre er zu hoch
    tube(adapter, 5, 16, paint('2b3b63', .5), 54.5, 16.34, 5, 'x');
    tube(adapter, 4.3, 16.1, paint('c4c8ce', .4, .6), 54.5, 16.34, 5, 'x');
    // Zwei Sicherungen mit Halter: 2 A träge für den ganzen Abzweig, 500 mA flink für das Licht
    for (const x of [26.5, 54]) {
      box(adapter, [22, 6, 4.4], paint('2f3136', .7), x, 5.6);
      tube(adapter, 2.4, 19, paint('dfe7ea', .15, .1), x, 5.6, 4.8, 'x');
      for (const u of [-8.4, 8.4]) tube(adapter, 2.7, 4, STEEL, x + u, 5.6, 4.8, 'x');
    }
    for (const [x, y, tone] of [[36.47, 12.53, 'd9c29a'], [36.47, 15.07, 'd9c29a'], [36.47, 17.61, '9ec5dc'], [36.47, 20.15, '9ec5dc']]) {
      tube(adapter, 1.05, 6, paint(tone, .6), x, y, 1.2, 'x');
      tube(adapter, .3, 10.16, STEEL, x, y, 1.2, 'x', .3, 8);
    }
    box(adapter, [2, 3.6, 4], paint('d58a35', .6), 29.6, 16.34);
    // Displaystrom: drei Plätze, der mittlere Stift fehlt
    for (const x of [5.99, 8.53, 11.07]) box(adapter, [2.5, 2.5, 2.5], BLACK, x, 4.91);
    pins(adapter, 2, 1, 8.53, 4.91, 0, 8.4, 5.08);
    for (const [x, tone] of [[67.5, 'c23b32'], [69, '1f2024']]) {
      const wire = new T.CatmullRomCurve3([vec(x, 22, 0), vec(x, 21, 3.4), vec(x - 1, 15, 4.6), vec(x - 2, 7, 3), vec(x - 2, 3.4, 0)]);
      add(adapter, new T.TubeGeometry(wire, 20, .8, 10), paint(tone, .5));
    }
  }

  // ---------------------------------------------------------------- Lautsprecherbox aus dem HAT-Set
  // 100 × 45 × 21 mm. Lokal: x quer, y nach oben, z nach hinten. Ebene z = 0 ist die Vorderseite der vier Ohren.
  function lautsprecherbox(px, py, pz) {
    const g = part('ton', '03', 'Lautsprecherbox aus dem HAT-Set', basis([0, py, pz], [-1, 0, 0], [0, 0, 1], [0, 1, 0]));
    g.userData.tag = 'ton';                      // der HAT hat dieselbe Teilenummer
    const BOX = paint('232428', .6), cross = new T.Shape(), a = 50, b = 22.5, n = 9;
    [[-a + n, -b], [a - n, -b], [a - n, -b + n], [a, -b + n], [a, b - n], [a - n, b - n], [a - n, b], [-a + n, b], [-a + n, b - n], [-a, b - n], [-a, -b + n], [-a + n, -b + n]]
      .forEach(([x, y], i) => i ? cross.lineTo(x, y) : cross.moveTo(x, y));
    const body8 = (depth, z) => add(g, new T.ExtrudeGeometry(cross, {depth, bevelEnabled: false}), BOX, 0, 0, z);
    body8(11.4, -11.4);
    plate(g, 100, 45, 2.6, 4, BOX, 0, 0, 0, [-px, px].flatMap(x => [-18.5, 18.5].map(y => [x, y, 2])));
    body8(7, 2.6);
    for (const [x, tone] of [[-21, '3a3c42'], [21, '8b9097']]) {
      tube(g, 17.6, .1, paint('101114', .9), x, 0, -11.5);
      add(g, new T.TorusGeometry(14.4, 2, 12, 48).scale(1, 1, AKKU ? .4 : 1), paint('17181b', .85), x, 0, -11.4);
      tube(g, 11.6, .5, paint(tone, .35, .3), x, 0, -11.9);
    }
  }
  if (AKKU) lautsprecherbox(...data.ton);

  // ---------------------------------------------------------------- Lichtsockel: 22 LEDs, jede einzeln ansteuerbar
  const LEDS = data.leds.length, ledSpot = data.leds.map(v => vec(...v));
  const strip = part('led', '09', 'LED-Streifen SK9822');
  const chips = new T.InstancedMesh(new T.BoxGeometry(5, 1.5, 5), WHITE, LEDS);
  const eyes = new T.InstancedMesh(new T.CylinderGeometry(1.9, 1.9, .1, 20), new T.MeshBasicMaterial({color: 0xffffff, toneMapped: false}), LEDS);
  const halo = new T.InstancedMesh(new T.PlaneGeometry(15, 15).rotateX(-Math.PI / 2), new T.MeshBasicMaterial({map: sheet(1, 1, 64, q => {
    const g = q.createRadialGradient(.5, .5, 0, .5, .5, .5);
    [[0, '#fff'], [.25, '#999'], [.6, '#2a2a2a'], [1, '#000']].forEach(c => g.addColorStop(...c));
    q.fillStyle = g;
    q.fillRect(0, 0, 1, 1);
  }), blending: T.AdditiveBlending, transparent: true, depthWrite: false, toneMapped: false}), LEDS);
  const contacts = new T.InstancedMesh(new T.BoxGeometry(1.3, .06, 1.5), COPPER, LEDS * 4);
  ledSpot.forEach((v, i) => {
    const m = new T.Matrix4(), up = Math.abs(v.x) > 58;   // seitlich läuft der Streifen senkrecht
    chips.setMatrixAt(i, m.makeTranslation(v.x, v.y + .75, v.z));
    eyes.setMatrixAt(i, m.makeTranslation(v.x, v.y + 1.52, v.z));
    halo.setMatrixAt(i, m.makeTranslation(v.x, v.y + 1.7 + i * .004, v.z));
    eyes.setColorAt(i, new T.Color(0xf7e39a));
    halo.setColorAt(i, new T.Color(0));
    for (let n = 0; n < 4; n++) {
      const across = -3.9 + n * 2.6, along = 3.47;
      contacts.setMatrixAt(i * 4 + n, m.makeTranslation(v.x + (up ? across : along), v.y + .03, v.z + (up ? along : across)));
    }
  });
  halo.visible = false;
  strip.add(chips, eyes, contacts, halo);

  // ---------------------------------------------------------------- Sensoren und Schutz
  const flat = (kind, no, title, x, y, z) => part(kind, no, title, basis([x, y, z], [1, 0, 0], [0, -1, 0], [0, 0, -1])); // Bestückung zur Öffnung
  const tilt = flat('lage', '08', 'Lagesensor IIS2DULPX', -62.5, 0, 0);
  const place = (g, name) => { // Lage aus dem CAD-Netz übernehmen
    const [, , , p] = data.meshes.find(m => m[0] === name), xyz = bytes(p, Int16Array), b = new T.Box3();
    for (let i = 0; i < xyz.length; i += 3) b.expandByPoint(vec(xyz[i] / 100, xyz[i + 1] / 100, xyz[i + 2] / 100));
    return b;
  };
  {
    const b = place(tilt, 'IIS2DULPX');
    tilt.position.set(b.min.x, b.max.y, b.min.z);
    board(tilt, 22, 22, 1.6, 2.5, '5b2f7d', [[3, 19, 1.6], [19, 19, 1.6]], (q, text) => { text('IIS2DULPX', 11, 15.4, 1.9); text('soldered', 11, 3, 1.7); }, 2.3);
    chip(tilt, 11, 10.6, 2.6, 2.6, .9);
    for (const x of [3, 19]) box(tilt, [4.4, 6, 2.9], WHITE, x, 9);
    passives(tilt, [[8, 7], [8, 9], [14, 7], [14, 9], [14, 12]]);
  }
  const wall = (no, title, name) => {
    const b = place(null, name), g = part('sensor', no, title, basis([b.min.x + 2.6, b.min.y, b.min.z], [0, 1, 0], [0, 0, 1], [1, 0, 0]));
    return g;
  };
  const climate = wall('23', 'Klimasensor SHT45', 'SHT45');
  board(climate, 25.5, 17.8, 1.6, 1.4, '1c1f26', [[2.6, 2.6, 1.2], [22.9, 2.6, 1.2], [2.6, 15.2, 1.2], [22.9, 15.2, 1.2]], (q, text) => { text('SHT45', 12.8, 14.6, 2.2); text('adafruit', 12.8, 2.6, 1.7); }, 1.9);
  box(climate, [2, 2, .9], WHITE, 12.8, 9);
  for (const x of [3.4, 22.1]) box(climate, [4.4, 6, 2.9], WHITE, x, 8.9);
  passives(climate, [[9, 7], [9, 10], [16.4, 7], [16.4, 10]]);
  const clock = wall('24', 'Uhr DS3231', 'DS3231');
  board(clock, 25.4, 17.8, 1.6, 1.4, '1c1f26', [[2.6, 2.6, 1.2], [22.8, 15.2, 1.2]], (q, text) => text('DS3231', 12.7, 2, 1.7), 1.9);
  tube(clock, 7.6, 2.4, BLACK, 12.7, 9.4);
  tube(clock, 6.25, 2, STEEL, 12.7, 9.4, 1.4);
  box(clock, [15, 3.4, .4], STEEL, 12.7, 9.4, 3.4);
  for (const x of [2.8, 22.6]) box(clock, [4.2, 6, 2.9], WHITE, x, 8.9);
  {
    const b = place(null, 'Sperrplatine'), g = flat('schutz', '30', 'Schutzschaltung TPS25947', b.min.x, b.max.y, b.min.z);
    const w = b.max.x - b.min.x, h = b.max.y - b.min.y;
    board(g, w, h, 1.6, 1, '1f6b3f', [[w / 2 - 7.5, h - 3, 1.5], [w / 2 + 7.5, h - 3, 1.5]], (q, text) => { text('TPS25947', w / 2, h - 7.6, 2); text('IN', 4, 5.6, 1.6); text('OUT', w - 4, 5.6, 1.6); }, 2.4);
    chip(g, w / 2, h / 2, 3, 3, .9, 'nsew');
    passives(g, [[5, 14], [5, 17], [5, 20], [w - 5, 14], [w - 5, 17], [w - 5, 20], [w / 2, h / 2 - 5, 3.2, 1.6], [w / 2, h / 2 + 4.4]]);
    for (const x of [4, w - 4]) for (const y of [2.6]) box(g, [4, 3, .3], GOLD, x, y);
  }

  // ---------------------------------------------------------------- Akkuplatine UPS HAT (D), Lage der Bauteile aus dem Hersteller-STEP
  const DM = basis(data.usv, [-1, 0, 0], [0, 0, -1], [0, -1, 0]);
  const upsHoles = [[23.5, 3.5, 1.4], [81.5, 3.5, 1.4], [23.5, 52.5, 1.4], [81.5, 52.5, 1.4]];
  const shiftU = new T.Matrix4().makeTranslation(-85, 0, 0);
  const ups = part('ups', '28', 'Waveshare UPS HAT (D)', DM.clone().multiply(shiftU));
  const U = u => u + 85;
  board(ups, 85, 56, 1.6, 3, '17467f', upsHoles, (q, text, rect) => {
    text('UPS HAT (D)', 46, 4.4, 3.4);
    text('Waveshare', 33, 11.6, 2.2);
    text('WARNING', 10, 11, 1.9);
    text('BOOT', 11.6, 49.6, 2);
    text('5V IN', 35.4, 46.6, 1.7);
    text('5V OUT', 52.2, 42.6, 1.7);
    text('ON', 62.4, 48.6, 1.7);
    text('OFF', 77.6, 48.6, 1.7);
    text('Charge', 80.6, 42, 1.6, 90);
    for (const [x, y] of [[53.2, 11.8], [51.1, 36.6]]) rect(x, y, 9, 9);
  }, 2.9);
  for (const [x, y] of [[53.2, 11.8], [51.1, 36.6]]) {
    box(ups, [7, 6.6, 2.8], paint('a4a7ab', .55, .3), x, y);
    box(ups, [8, 3, .4], TIN, x, y);
  }
  for (const [x, y] of [[-70.57, 38], [-70.57, 28.2], [-70.57, 18.4], [-58.8, 38], [-58.6, 18.4], [-58.8, 28.2], [-10.7, 44.4], [-19.8, 44.4], [-18.75, 35.8]]) chip(ups, U(x), y, 4, 4.9, 1.6, 'ew');
  chip(ups, U(-46.6), 23.7, 4.4, 6.5, 1.05, 'ew');
  chip(ups, U(-34), 28.6, 4, 4, .9, 'nsew');
  chip(ups, U(-23.6), 12.4, 4, 4, .9, 'nsew');
  for (const [x, y] of [[-48.1, 17], [-47.5, 37.9], [-47.5, 31.2]]) chip(ups, U(x), y, 1.6, 2.9, 1.1, 'ew');
  for (const y of [24.99, 33.86]) { box(ups, [3.2, 4.7, 1], CHIP, U(-10.7), y); box(ups, [3.24, 2.6, 1.05], paint('6e4a2c', .7), U(-10.7), y); }
  for (const y of [25.4, 29.4]) box(ups, [6.3, 3.2, .7], paint('1c1d20', .4), U(-21.6), y);
  passives(ups, [[U(-26), 38, 3, 1.6], [U(-26), 35.6, 3, 1.6], [U(-26), 33.2, 3, 1.6], [U(-39.4), 13, 1.6, 3], [U(-37), 13, 1.6, 3], [U(-19), 15.4, 1.6, 3], [U(-44), 41.4], [U(-47), 41.4], [U(-50), 41.4],
    [U(-43), 36], [U(-43), 33], [U(-43), 30], [U(-52), 17], [U(-44), 16], [U(-41), 18], [U(-38), 22], [U(-38), 24.4], [U(-35), 22], [U(-32), 22], [U(-29), 22], [U(-38), 32], [U(-29), 30], [U(-29), 27.6],
    [U(-28), 17.6], [U(-25), 17.6], [U(-22), 17.6], [U(-19), 19.4], [U(-16), 19.4], [U(-13), 19.4], [U(-79), 6.6], [U(-79), 9]]);
  for (const [x, y] of [[-75, 6], [-75, 8.6]]) box(ups, [1.8, 1.8, .8], WHITE, U(x), y);
  box(ups, [2.4, 1.5, .9], WHITE, U(-2.6), 44);
  for (const x of [-18, -15.3, -12.6, -9.9]) { tube(ups, 1, 6.4, GOLD, U(x), 3.6, 0); tube(ups, .62, 4.1, GOLD, U(x), 3.6, 6.4, 'z', .5); }
  box(ups, [5.4, 2.6, 2.6], BLACK, U(-13.95), 3.6);
  const shell = new T.ExtrudeGeometry(outline(8.94, 3.2, 1.5), {depth: 7.3, bevelEnabled: false, curveSegments: 10}).rotateX(Math.PI / 2);
  add(ups, shell, STEEL, U(-49.56), 56.1, 1.64);
  box(ups, [7.2, .1, 1.9], BLACK, U(-49.56), 56.14, .7);
  box(ups, [14.4, 10.2, 6.5], STEEL, U(-32.77), 50.3, .1);
  box(ups, [12.4, .1, 4.6], BLACK, U(-32.77), 55.45, 1);
  box(ups, [11, .3, 1.7], WHITE, U(-32.77), 55.5, 3.2);
  box(ups, [13, 5.6, 5.4], STEEL, U(-15.49), 53.06, .2);
  box(ups, [3, 6.6, 2.4], BLACK, U(-13.99), 59.16, 2.2);
  box(ups, [6, 5, 3.5], BLACK, U(-73.4), 54.5);
  box(ups, [3, 1.2, 1.6], BLACK, U(-73.4), 57.3, 1);
  // Zellhalter, Bügel und Kontakte auf der Rückseite
  const holder = paint('202125', .6);
  for (const u of [-81, -4]) box(ups, [6, 44.4, 21.4], holder, U(u), 28, -23.2);
  box(ups, [71, 44.4, 2], holder, U(-42.5), 28, -3.7);
  for (const v of [6.4, 27.4, 49]) box(ups, [71, 1.6, v === 27.4 ? 7 : 9], holder, U(-42.5), v + .6, v === 27.4 ? -10.6 : -12.6);
  for (const v of [17.3, 38.7]) for (const u of [-77.9, -7.1]) box(ups, [.5, 9, 15], STEEL, U(u), v, -20.4);

  const cells = part('zelle', '29', 'Akkuzellen BAK N21700CG-50', ups.matrix);
  for (const [v, flip] of [[17.3, 1], [38.7, -1]]) {
    const wrap = sheet(66, 70, 12, q => {
      q.fillStyle = '#e9a53b';
      q.fillRect(0, 0, 66, 70);
      q.fillStyle = '#3a2a12';
      q.translate(33, 35);
      q.rotate(-Math.PI / 2);
      q.textAlign = 'center';
      q.font = '700 5px Arial, Helvetica, sans-serif';
      for (const y of [-22, 0, 22]) { q.fillText('BAK  N21700CG-50', 0, y); q.fillText('3,6 V   5000 mAh', 0, y + 6); }
    });
    const tubeGeo = new T.CylinderGeometry(10.5, 10.5, 69, 48, 1, true).rotateZ(-Math.PI / 2 * flip);
    add(cells, tubeGeo, new T.MeshStandardMaterial({map: wrap, roughness: .38, envMapIntensity: .8}), U(-42.5), v, -13.2);
    tube(cells, 10.4, 69.4, paint('e9a53b', .4), U(-42.5), v, -13.2, 'x', 9.6);
    tube(cells, 9.4, 69.8, STEEL, U(-42.5), v, -13.2, 'x');
    tube(cells, 6, .5, STEEL, U(-42.5) + 35 * flip, v, -13.2, 'x');
  }
  const cover = part('pmma', '28', 'Schutzplatte der UPS', ups.matrix);
  plate(cover, 85, 56, 1.5, 3, new T.MeshPhysicalMaterial({color: 0xdfeef2, roughness: .08, metalness: 0, transparent: true, opacity: .34, envMapIntensity: 1.4}), 42.5, 28, -28.1, upsHoles.map(([x, y, r]) => [x - 42.5, y - 28, 1.5])).castShadow = false;
  const studs = part('ups', '28', 'Abstandhalter M2,5', ups.matrix);
  for (const [x, y] of upsHoles) {
    tube(studs, 2.6, 25, TIN, x, y, -26.6, 'z', 2.6, 6);
    tube(studs, 2.6, 9, TIN, x, y, 0, 'z', 2.6, 6);
    tube(studs, 1.2, .1, BLACK, x, y, 9);
  }

  return {body, W, D, H, inward, glow, view, LEDS, ledSpot, eyes, halo};

  // ---------------------------------------------------------------- Originalgehäuse: Buchse und Kabel
  function original() {
    // Die vier Ohren (92 × 37 mm) liegen auf den Haltepunkten der Schale.
    const [px, py, pz] = data.ton;
    lautsprecherbox(px, py, pz);
    // Einbaubuchse USB-C mit Bund außen
    const [bx, by, bz] = data.buchse, jack = part('kontakt', '06', 'USB-C-Buchse', basis([bx, by, bz], [-1, 0, 0], [0, 0, 1], [0, 1, 0]));
    tube(jack, 7, 2, BLACK, 0, 0, 0);
    tube(jack, 5.7, 19, paint('2b2c31', .6), 0, 0, -19);
    tube(jack, 4.4, 4, paint('2b2c31', .7), 0, 0, -23);
    plate(jack, 9.4, 3.6, .1, 1.7, STEEL, 0, 0, 2);
    plate(jack, 8.4, 2.7, .12, 1.3, paint('08080a', .8), 0, 0, 2.02);
    box(jack, [6.4, .7, .1], STEEL, 0, 0, 2.1);

    // Leitungen. weg verschiebt alles, was am Display hängt, damit der Film das Display anheben kann.
    const wire = (list, r) => new T.TubeGeometry(new T.CatmullRomCurve3(list.map(p => vec(...p)), false, 'catmullrom', .4), 80, r, 10);
    const at = (m, x, y, z, weg) => vec(x, y, z).applyMatrix4(m).add(weg).toArray();
    const PIN = {plus: 8.37, minus: 13.45}, reihe = 53.77, knoten = [18, 74, 7];
    function kabel(weg = vec()) {
      const out = {strom: [], ton: []}, up = weg.length() / 80;
      for (const [side, tone] of [[-1, 'c0392b'], [1, '1c1d21']]) {
        const d = side * 1.2, pin = side < 0 ? PIN.plus : PIN.minus, k = [knoten[0], knoten[1] + d, knoten[2] + up * 20];
        out.strom.push([wire([[bx + d, by - 22, bz], [bx + d, by - 28, bz - 2], [36, 78 + d, 6 + up * 4], k], 1), tone]);
        out.strom.push([wire([k, [4, 72 + d, 8 + up * 28], at(hat.matrix, 24, 62 + d, 18, weg), at(hat.matrix, pin, reihe, 20, weg), at(hat.matrix, pin, reihe, 11, weg)], .9), tone]);
        out.strom.push([wire([k, [-2, 76 + d, 10 + up * 28], at(lcd.matrix, -6 + d, 36, 34, weg), at(lcd.matrix, -18 + d, 32, 18, weg), at(lcd.matrix, -21.5 + d, 30, 9.6, weg), at(lcd.matrix, -21.5 + d, 25, 8.2, weg)], .9), tone]);
        const pole = 32.2 + (side < 0 ? 1.5 : .5) * 3.5;    // LP außen, LN daneben
        out.ton.push([wire([[-44 + d, py + 4, pz + 16], [-46 + d, py + 9, pz + 10 + up * 14], [-40 + d, py + 26, 8 + up * 18], at(hat.matrix, 26 + d, 14, 14, weg), at(hat.matrix, pole, 20, 7, weg), at(hat.matrix, pole, 27.4, 3, weg)], .8), tone]);
      }
      return out;
    }
    hat.updateMatrix();
    lcd.updateMatrix();
    const ruhe = kabel();
    for (const [name, title] of [['strom', 'Stromkabel'], ['ton', 'Tonkabel']]) {
      const g = part('leitung', '', title);
      for (const [geometry, tone] of ruhe[name]) add(g, geometry, paint(tone, .6));
    }
    // Stecker am Display (J1) und dreipoliger Stecker auf den Stiften 2, 4 und 6
    const plug = part('leitung', '02', 'Stecker auf Stift 2, 4 und 6', hat.matrix);
    box(plug, [7.8, 2.6, 9.6], BLACK, (PIN.plus + PIN.minus) / 2, reihe, 1.8);
    return {body, W, D, H, inward, glow, view, LEDS: 0, ledSpot: [], kabel, slope};
  }
};
