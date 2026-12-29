/* Cassetto · Montageschritte als Film. Neues ist orange, bereits Montiertes grau, eine Lupe zeigt Schnitte.
   Die Teile kommen aus modell3d-teile.js, Wege und Schraubpunkte aus punkte.json, die Abläufe aus
   film3d-schritte.js. Alles in den Koordinaten des CAD-Modells: X rechts, Y hinten, Z oben, mm. */
window.cassettoFilm = (data, box) => {
  'use strict';
  const T = window.THREE, rad = Math.PI / 180, P = data.punkte, AKKU = !!data.usv; // sonst das Originalgehäuse
  const vec = (...v) => new T.Vector3(...v), mul = (v, n) => v.map(c => c * n), add = (...l) => [0, 1, 2].map(i => l.reduce((s, v) => s + v[i], 0));
  const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x)), ease = x => { x = clamp(x); return x * x * (3 - 2 * x); };
  const part = (x, a, b) => clamp((x - a) / (b - a));
  const paint = c => new T.Color().setStyle(c, T.LinearSRGBColorSpace);   // Werte unverändert durchreichen
  const canvas = box.querySelector('.film-bild canvas'), lens = box.querySelector('.film-lupe canvas'), lensBox = lens.parentNode;
  const head = box.querySelector('.film-kopf'), lensName = box.querySelector('.film-lupe-name'), lines = box.querySelector('.film-linien'), names = box.querySelector('.film-marken');
  const R = new T.WebGLRenderer({canvas, antialias: false, preserveDrawingBuffer: true});
  R.outputColorSpace = T.LinearSRGBColorSpace;
  R.setPixelRatio(1);
  R.autoClear = false;
  const world = new T.Scene();

  // ---------------------------------------------------------------- Zeichenstil
  const ORANGE = ['#ff9f2e', '#ffd49a', '#d9801a', '#ffb85e'], GREY = '#f1f1ee';
  const clip = {value: new T.Vector4(0, 0, 0, 1e6)}, far0 = {value: 0};
  const VERT = `varying vec3 vN; varying vec3 vP; varying float vZ; uniform float far0;
    void main() { vec4 w = modelMatrix * vec4(position, 1.); vP = w.xyz; vec4 v = viewMatrix * w; vZ = -v.z - far0;
      vN = normalize(normalMatrix * normal); gl_Position = projectionMatrix * v; }`;
  const CLIP = 'uniform vec4 clip; uniform float cut; varying vec3 vP; bool gone() { return cut > .5 && dot(clip.xyz, vP) > clip.w; }';
  let count = 0;
  function style(color, cap) {
    const u = {c: {value: paint(color)}, cap: {value: paint(cap)}, id: {value: (++count * 7 % 23) / 23}, cut: {value: 0}, clip, far0, glass: {value: 0}, thin: {value: 0}};
    const make = fragmentShader => new T.ShaderMaterial({uniforms: u, vertexShader: VERT, fragmentShader, side: T.DoubleSide});
    return {u,
      face: make(CLIP + `uniform vec3 c, cap; uniform float glass; varying vec3 vN;
        void main() { if (gone()) discard;
          if (glass > .5 && mod(floor(gl_FragCoord.x) + floor(gl_FragCoord.y), 3.) > .5) discard;
          if (!gl_FrontFacing) { gl_FragColor = vec4(cut > .5 ? cap : c * .78, 1.); return; }
          float d = max(dot(normalize(vN), normalize(vec3(-.35, .75, .6))), 0.);
          gl_FragColor = vec4(c * (.8 + .24 * d), 1.); }`),
      edge: make(CLIP + `uniform float id, glass, thin; varying vec3 vN; varying float vZ;
        void main() { if (gone() || glass > .5) discard;
          if (!gl_FrontFacing && cut > .5) { gl_FragColor = vec4(id, 1., 0., -900. - id * 400.); return; }
          gl_FragColor = vec4(thin > .5 ? vec3(id, .5, 1.) : normalize(vN) * .5 + .5, vZ + id * 3.); }`)};
  }

  // ---------------------------------------------------------------- Teile
  const parts = {}, meshes = [];
  function shape(name, geometries, {color = GREY, cap, tone = 0, glass = false, thin = false} = {}) {
    const group = new T.Group(), looks = [];
    group.matrixAutoUpdate = false;
    group.visible = false;
    world.add(group);
    for (const [geometry, shade] of geometries) {
      const look = style(color, cap || color), mesh = new T.Mesh(geometry, look.face);
      look.u.glass.value = glass ? 1 : 0;
      look.u.thin.value = thin ? 1 : 0;
      mesh.frustumCulled = false;
      mesh.userData = {look};
      group.add(mesh);
      meshes.push(mesh);
      looks.push([look.u, shade]);
    }
    const bounds = new T.Box3();
    group.children.forEach(m => { m.geometry.computeBoundingBox(); bounds.union(m.geometry.boundingBox); });
    return parts[name] = {name, group, looks, tone, color, cap, bounds, center: bounds.getCenter(vec()), rest: new T.Matrix4()};
  }
  const colored = new Map();
  function dye(p, orange) {
    if (colored.get(p) === orange) return;
    colored.set(p, orange);
    for (const [u, shade] of p.looks) {
      u.c.value.copy(paint(orange ? ORANGE[p.tone] : p.color)).multiplyScalar(shade);
      u.cap.value.copy(paint(!orange && p.cap || (orange ? ORANGE[p.tone] : p.color)));
      if (orange || !p.cap) u.cap.value.multiplyScalar(.72);
    }
  }
  // Viele kleine Netze eines Bauteils zu höchstens drei zusammenfassen, je nach Helligkeit des Originals
  const model = window.cassettoTeile(data, 1);
  model.body.position.set(0, 0, 0);
  model.body.updateMatrixWorld(true);
  function bake(objects, only = () => true) {
    const bins = [[], [], []], own = new T.Matrix4(), turn = new T.Matrix3();
    for (const o of objects) o.traverse(m => {
      if (!m.isMesh || m === model.halo || m === model.view || !only(m)) return;
      const c = m.material.color.clone().convertLinearToSRGB(), light = .3 * c.r + .59 * c.g + .11 * c.b;
      const bin = bins[light > .6 ? 0 : light > .27 ? 1 : 2];
      for (let i = 0; i < (m.isInstancedMesh ? m.count : 1); i++) {
        const M = m.matrixWorld.clone();
        if (m.isInstancedMesh) { m.getMatrixAt(i, own); M.multiply(own); }
        bin.push([m.geometry, M]);
      }
    });
    return bins.map((bin, n) => [bin, [1, .93, .84][n]]).filter(([bin]) => bin.length).map(([bin, shade]) => {
      let points = 0, corners = 0;
      for (const [g] of bin) { points += g.attributes.position.count; corners += g.index ? g.index.count : g.attributes.position.count; }
      const pos = new Float32Array(points * 3), nor = new Float32Array(points * 3), idx = new Uint32Array(corners), v = vec();
      let p = 0, k = 0;
      for (const [g, M] of bin) {
        if (!g.attributes.normal) g.computeVertexNormals();
        const a = g.attributes.position, b = g.attributes.normal, flip = M.determinant() < 0, start = p, from = k;
        turn.getNormalMatrix(M);
        for (let i = 0; i < a.count; i++, p++) {
          v.fromBufferAttribute(a, i).applyMatrix4(M).toArray(pos, p * 3);
          v.fromBufferAttribute(b, i).applyMatrix3(turn).normalize().toArray(nor, p * 3);
        }
        const n = g.index ? g.index.count : a.count;
        for (let i = 0; i < n; i++) idx[k++] = start + (g.index ? g.index.getX(i) : i);
        if (flip) for (let i = from; i < k; i += 3) [idx[i], idx[i + 1]] = [idx[i + 1], idx[i]];
      }
      const geometry = new T.BufferGeometry();
      geometry.setAttribute('position', new T.BufferAttribute(pos, 3));
      geometry.setAttribute('normal', new T.BufferAttribute(nor, 3));
      geometry.setIndex(new T.BufferAttribute(idx, 1));
      return [geometry, shade];
    });
  }
  const kind = (k, number, title) => model.body.children.filter(o => o.userData.kind === k && (!number || o.userData.number === number) && (!title || o.userData.title === title));
  const size = (m, ...want) => { const q = m.geometry.parameters; return q && ['width', 'height', 'depth'].every((k, i) => Math.abs(q[k] - want[i]) < .01); };
  const boxseite = o => { const c = new T.Box3().setFromObject(o).getCenter(vec()), [, y, z] = data.ton; return c.z > z + 20 ? 4 : c.y < y - 10 ? 0 : c.y > y + 9 ? 1 : c.x < 0 ? 2 : 3; };
  const lever = m => size(m, 3, 6.6, 2.4), card = m => size(m, 15, 11, .8);
  for (const [name, objects, options, only] of AKKU ? [
    ['schale', kind('schale'), {cap: '#8f8f8a'}], ['deckel', kind('deckel'), {cap: '#a4a49e'}], ['schalter', kind('schalter')],
    ['rahmen', kind('rahmen')], ['auflage', kind('auflage'), {tone: 2, color: '#c9c9c5'}], ['display', kind('glas'), {tone: 1}], 
    ['pi', kind('pi'), {tone: 1}, m => !card(m)], ['karte', kind('pi'), {}, card], ['hat', kind('hat')], ['adapter', kind('adapter'), {tone: 1}],
    ['boxhalter', kind('boxhalter')], ['ton', kind('ton'), {tone: 3}], ['boxstreifen', kind('boxstreifen'), {tone: 2, color: '#c9c9c5'}],
    // dieselben acht Streifen einzeln: 0 am Gitter und 4 unter den Leisten in der Schale, 1 hinten, 2 links, 3 rechts im Halter
    ...['streifen0', 'streifen1', 'streifen2', 'streifen3', 'streifen4'].map((n, i) => [n, kind('boxstreifen').filter(o => boxseite(o) === i), {tone: 2, color: '#c9c9c5'}]),
    ['lage', kind('lage')], ['klima', kind('sensor', '23')], ['uhr', kind('sensor', '24'), {}, m => !(m.geometry.parameters && Math.abs(m.geometry.parameters.radiusTop - 6.25) < .01)], ['schutz', kind('schutz')],
    ['ups', kind('ups'), {tone: 1}, m => !lever(m)], ['hebel', kind('ups'), {}, lever], ['zelle', kind('zelle'), {tone: 3}], ['platte', kind('pmma'), {glass: true, color: '#cfe0e6'}],
    ['schlitten', kind('schlitten', 'D04')], ['sockel', kind('sockel'), {cap: '#a4a49e'}], ['scheibe', kind('scheibe'), {tone: 1}], ['led', kind('led'), {tone: 1}],
    ['padsboden', kind('padboden')], ['padshinten', kind('pads')], ['fassung', kind('fassung')], ['riegel', kind('riegel')], ['buchse', kind('kontakt'), {tone: 1}], ['griff', kind('griff')], ['griffschrauben', kind('griffschraube')],
    ['usbc', kind('winkel', '31')], ['usba', kind('winkel', '32')],
    ['kabel', kind('leitung').filter(o => o.userData.number !== '02' && !/Ton|LED|H1/.test(o.userData.title))], ['h1', kind('leitung').filter(o => /H1/.test(o.userData.title))],
    ['tonkabel', kind('leitung').filter(o => /Ton/.test(o.userData.title)), {thin: true}], ['ledkabel', kind('leitung').filter(o => /LED/.test(o.userData.title)), {thin: true}],
  ] : [
    ['schale', kind('schale'), {cap: '#8f8f8a'}], ['display', kind('glas'), {tone: 1}], ['pi', kind('pi'), {tone: 1}, m => !card(m)], ['karte', kind('pi'), {}, card],
    ['hat', kind('hat')], ['ton', kind('ton'), {tone: 3}], ['buchse', kind('kontakt')],
  ]) {
    if (!objects.length) throw new Error('Teil fehlt: ' + name);
    shape(name, bake(objects, only), options);
  }

  // ---------------------------------------------------------------- Zusätzliche Körper
  const AUS = [0, Math.SQRT1_2, -Math.SQRT1_2], EIN = mul(AUS, -1), QUER = [0, Math.SQRT1_2, Math.SQRT1_2]; // Achsen der Magnetbuchse
  const C15 = Math.cos(15 * rad), S15 = Math.sin(15 * rad), INNEN = [0, S15, -C15];                          // vom Display ins Gehäuse
  const point = (g, p, axis) => g.applyQuaternion(new T.Quaternion().setFromUnitVectors(vec(0, 0, 1), vec(...axis))).translate(...p);
  function rod(p, axis, r, h, r2 = r, n = 28) {
    const g = new T.CylinderGeometry(r2, r, h, n).rotateX(Math.PI / 2).translate(0, 0, h / 2);
    return point(g, p, axis);
  }
  const slab = (lo, hi) => new T.BoxGeometry(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]).translate((lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2, (lo[2] + hi[2]) / 2);
  const wire = (list, r = .85) => new T.TubeGeometry(new T.CatmullRomCurve3(list.map(p => vec(...p)), false, 'catmullrom', .3), 60, r, 12);
  const ring = (p, axis, r, t = .7) => point(new T.TorusGeometry(r, t, 10, 40), p, axis);
  const plain = (...list) => list.map(g => [g, 1]);

  // Schrauben: Sitzfläche des Kopfes, Richtung beim Eindrehen
  const screws = {};
  function screwset(name, seats, axis, length, {r = 1.25, head = 2.3, high = 1.6, flat = false} = {}) {
    screws[name] = seats.map((seat, i) => {
      const back = mul(axis, -1), key = name + i;
      const top = flat ? rod(add(seat, mul(axis, 0)), axis, head, 1.6, r) : rod(seat, back, head, high);
      const p = shape(key, plain(rod(seat, axis, r, length), top), {color: '#d9d9d5'});
      return {key, p, seat, axis, top: add(seat, mul(back, flat ? 0 : high))};
    });
  }
  const seatOn = (object, x, y) => vec(x, y, 0).applyMatrix4(object.matrixWorld).toArray(), minus = [0, -1, 0], plus = [0, 0, 1];
  screwset('pischrauben', [[3.5, 3.5], [61.5, 52.5], [61.5, 3.5], [3.5, 52.5]].map(([x, y]) => seatOn(kind('pi')[0], x, y)), mul(INNEN, -1), 6);
  const pin = side => add(P.buchse, [side * 1.4, 0, 0], mul(EIN, 6.4));
  if (AKKU) {
  screwset('deckelschrauben', [0, 3, 1, 2].map(i => P.eckdome[i]).map(([x, y]) => [x, y, .2]), plus, 8, {r: 1.5, head: 2.9, flat: true});
  screwset('rahmenschrauben', P.rahmen.map(([x, y, z]) => [x, y, z - 2.65]), plus, 8);
  screwset('laschenschrauben', P.laschen.map(([x, y]) => [x, y, 6.2]), plus, 10);
  screwset('armlinks', P.arme.slice(0, 2).map(([x, y]) => [x, y, 11]), plus, 6);
  screwset('armrechts', P.arme.slice(2).map(([x, y]) => [x, y, 10.9]), plus, 6);
  screwset('tonschrauben', P.gitter.map(([x, , z]) => [x, 13.3, z]), minus, 8);
  screwset('sockelschrauben', P.sockel.map(([x, y, z]) => [x, y + 4, z]), minus, 12);
  screwset('schlittenschrauben', [[3, 72.5], [-55, 23.5], [-55, 72.5], [3, 23.5]].map(([x, z]) => [x, 141.9, z]), minus, 8);
  screwset('plattenschrauben', [[3, 72.5], [-55, 23.5], [-55, 72.5], [3, 23.5]].map(([x, z]) => [x, 140.1, z]), minus, 6);
  screwset('riegelschrauben', [[-8, -10.4], [8, 10.4], [8, -10.4], [-8, 10.4]].map(([x, y]) => add(P.buchse, [x, 0, 0], mul(QUER, y), mul(EIN, 9.2))), AUS, 8, {r: 1, head: 1.9});

  // Einpressmuttern in den vier Eckdomen
  P.eckdome.forEach((p, i) => shape('mutter' + i, plain(rod(p, plus, 2.35, 5.7), rod(add(p, [0, 0, -.02]), plus, 1.5, .1)), {color: '#d9d9d5'}));
  // Litzen der Magnetbuchse: weit gebogen zum Löten, gerade zum Durchstecken
  for (const [side, name] of [[-1, 'plus'], [1, 'minus']]) {
    const a = pin(side), up = n => add(a, mul(EIN, n));
    shape('litze' + name, plain(wire([a, up(5), add(up(13), [side * 2.6, 0, 0]), add(up(18), [side * 9, -2, 4]), add(up(19), [side * 17, -4, 8])])), {tone: side < 0 ? 0 : 1, color: '#d5d5d0', thin: true});
    shape('ader' + name, plain(wire([a, up(12), add(up(26), [side * .6, 0, 0]), add(up(44), [side * 2, 0, 0])])), {tone: side < 0 ? 0 : 1, color: '#d5d5d0', thin: true});
    shape('huelle' + name, plain(rod(up(-.6), EIN, 1.35, 7)), {tone: 2, color: '#a9a9a4'});
  }
  }
  // Unterlagen
  shape('matte', plain(slab([-104, -22, AKKU ? data.size[2] : 86], [104, 172, 90 + (AKKU ? 2 : 0)])), {color: '#dcdcd7'});
  const slope = (x, s, q) => [x, s * C15 + q * S15, data.front + s * S15 - q * C15];
  shape('mattedisplay', [[new T.BoxGeometry(190, 132, 4).rotateX(15 * rad).translate(...slope(0, data.mid, data.glass - 2.2 - .7)), 1]], {color: '#dcdcd7'});
  // Displayband und Stromkabel, bevor der Pi sitzt. Lokale Lage wie im Displaymodell.
  const lcd = kind('glas').find(o => o.children.length).matrixWorld, on = (x, y, z) => vec(x, y, z).applyMatrix4(lcd).toArray();
  {
    const free = [[-35, 8.6], [-41, 9], [-45, 11.5], [-46, 16.5], [-45, 21.5], [-43.5, 26.5], [-42, 31], [-41.3, 33.2]];
    const home = [[-35, 8.6], [-41, 9], [-46.4, 11], [-48.6, 16], [-47, 21], [-42, 23.4], [-37.4, 22.4], [-37, 20.4]];
    for (let n = 0; n <= 8; n++) {
      const curve = new T.CatmullRomCurve3(free.map(([x, z], i) => vec(x + (home[i][0] - x) * n / 8, 0, z + (home[i][1] - z) * n / 8 + Math.sin(n / 8 * Math.PI) * i * .5))), pos = [], idx = [];
      curve.getPoints(40).forEach((p, i) => {
        pos.push(...on(p.x, -8, p.z), ...on(p.x, 8, p.z));
        if (i) idx.push(2 * i - 2, 2 * i - 1, 2 * i, 2 * i, 2 * i - 1, 2 * i + 1);
      });
      const g = new T.BufferGeometry();
      g.setAttribute('position', new T.Float32BufferAttribute(pos, 3));
      g.setIndex(idx);
      g.computeVertexNormals();
      shape('band' + n, plain(g), {tone: 2, color: '#d5d5d0', thin: true});
    }
    // Stromkabel des Displays: flach zur Seite und durch die ausgeklinkte Ecke der Box, vor dem Pi ist kein Platz
    if (AKKU) shape('strom', plain(...[-1.6, 1.6].map(d => wire([on(-21.5 + d, 24, 8.4), on(-21.5 + d, 27.5 + d * .6, 8.4), on(-25 + d * .5, 29.6 + d * .6, 8.4), on(-41 + d * .2, 29.6 + d * .6, 8.6), on(-45 - d * .4, 30 + d * .6, 11), on(-45.5, 30 + d * .6, 17), on(-45.5, 27 + d * .6, 26), on(-46, 25 + d * .6, 44)], .8))), {tone: 2, color: '#d5d5d0', thin: true});
  }
  shape('knopfzelle', plain(rod([0, 0, 0], plus, 10, 3.2)), {color: '#d9d9d5'});
  shape('lappen', plain(new T.BoxGeometry(34, 26, 7).translate(0, 0, 0)), {tone: 1});
  if (AKKU) {
  // Lautsprecherbox: Kabel auf dem Tisch mit weißem Stecker, gekürzt und abisoliert, später aus der Öffnung heraus
  {
    const [, oy, oz] = data.ton, ab = [-50, oy + 1.3, oz + 17.9], look = {tone: 2, color: '#d5d5d0', thin: true};
    const adern = list => plain(...[-1.1, 1.1].map(d => wire(list.map(([x, y, z]) => [x, y, z + d]), .9)));
    const tisch = [ab, [-58, oy, oz + 17], [-72, oy - 5, oz + 10], [-86, oy - 7, oz + 4]];
    shape('boxganz', adern([...tisch, [-98, oy - 7, oz + 2], [-110, oy - 7, oz + 2]]), look);
    shape('boxkurz', adern(tisch), look);
    shape('boxblank', plain(...[-1.1, 1.1].map(d => wire([[-86, oy - 7, oz + 4 + d], [-91, oy - 7, oz + 3 + d * 1.6]], .5))), {...look, tone: 0});
    shape('boxrest', adern([[-96, oy - 7, oz + 2], [-110, oy - 7, oz + 2]]), look);
    shape('boxstecker', plain(slab([-118, oy - 9.5, oz - 3], [-109, oy - 4.5, oz + 7])), {color: '#ffffff'});
    shape('boxfrei', adern([ab, [-51.5, 22, 46.5], [-48, 30, 43], [-48.5, 32, 33], [-48.5, 33.5, 20], [-48.5, 37, 6], [-47.5, 48, -8]]), look);
  }
  // Lichtsockel: Klebeband in der Rinne, Adern durch das Loch in der Rückwand, Klebepunkte
  shape('klebeband', plain(slab([-56.4, 148.2, 66.6], [56.4, 148.32, 79.6]), slab([56.5, 148.2, 50.8], [69.2, 148.32, 79.6]), slab([-69.2, 148.2, 50.8], [-56.5, 148.32, 79.6])), {color: '#ffffff'});
  { const [x, y, z] = P.lichtloch; shape('lichtadern', plain(...[[-.8, -.8], [.8, -.8], [-.8, .8], [.8, .8]].map(([a, b]) => wire([[x + a * 2.4, 148.7, z + 5], [x + a, 148.4, z + 1.4 + b], [x + a, 144, z + b], [x + a, y - 34, z + b]], .75))), {tone: 2, color: '#d5d5d0', thin: true}); }
  shape('kleber', plain(...[[-68, 48], [68, 48], [-68, 78.4], [68, 78.4]].map(([x, z]) => rod([x, 153.1, z], [0, 1, 0], 1.9, .5))), {tone: 2, color: '#bdbdb8'});
  // Moosgummi am Rand des Deckels, mit Lücken an den harten Auflagen, siehe deckel_1 in b_zeichnen.py
  shape('moos', plain(...[[-53, -35], [-25, 25], [35, 60]].map(([a, b]) => slab([a, 3.3, 3], [b, 5.3, 4])),
    ...[[-76.4, 16, 45], [-76.4, 55, 128], [74.4, 16, 45], [74.4, 55, 78]].map(([x, a, b]) => slab([x, a, 3], [x + 2, b, 4]))), {color: '#a9a9a4'});
  }
  // Werkzeug: Spitze im Ursprung, Griff in Richtung +Z
  const o = [0, 0, 0], z = n => [0, 0, n];
  shape('dreher', plain(rod(o, plus, 1.5, 70), rod(z(66), plus, 5, 7, 7), rod(z(73), plus, 7, 44, 8)), {color: '#77776f'});
  shape('kurz', plain(rod(o, plus, 1.5, 32), rod(z(30), plus, 5, 5, 8), rod(z(35), plus, 8, 34, 9)), {color: '#77776f'});
  shape('kolben', plain(rod(o, plus, .7, 9, 2.6), rod(z(9), plus, 2.6, 16), rod(z(25), plus, 4.8, 30, 5.4)), {color: '#77776f'});
  shape('bohrer', plain(rod(o, plus, 1.02, 26), rod(z(26), plus, 4.4, 8, 5.2), rod(z(34), plus, 5.2, 30)), {color: '#77776f'});
  shape('gewinde', plain(rod(o, plus, 1.25, 12), rod(z(12), plus, 1.8, 22), rod(z(34), plus, 4.4, 8, 5), rod(z(42), plus, 5, 26)), {color: '#77776f'});
  shape('stift', plain(rod(o, plus, .35, 6, 1.7), rod(z(6), plus, 1.7, 42)), {color: '#77776f'});
  // Seitenschneider, Griffe nach +Z
  shape('zange', plain(...[-1, 1].flatMap(s => [
    new T.BoxGeometry(3, 4, 16).translate(0, 0, 8).rotateY(s * .16).translate(s * 1.4, 0, 0),
    new T.CylinderGeometry(3, 3.4, 60, 16).rotateX(Math.PI / 2).translate(0, 0, 30).rotateY(s * .2).translate(s * 1, 0, 16)]),
    rod([0, -4, 15], [0, 1, 0], 4, 8)), {color: '#77776f'});
  // Ringe um Löcher und Stellen
  const rings = Array.from({length: 16}, (_, i) => shape('kreis' + i, plain(new T.TorusGeometry(1, .24, 10, 40)), {thin: true}));

  if (AKKU) {
  for (let n = 1; n <= 6; n++) {
    const from = parts.h1.group.children.map(m => m.geometry.clone()), v = vec(), end = vec(-25.7, 104, 14);
    for (const geo of from) {
      const q = geo.attributes.position;
      for (let i = 0; i < q.count; i++) { v.fromBufferAttribute(q, i); const w = 1 - ease(v.distanceTo(end) / 26); q.setXYZ(i, v.x, v.y - 4 * w * n / 6, v.z - 22 * w * n / 6); }
      geo.computeVertexNormals();
    }
    shape('h1' + n, plain(...from));
  }
  }
  // ---------------------------------------------------------------- Bewegen
  const M4 = () => new T.Matrix4(), shift = v => M4().makeTranslation(...v), UP = vec(0, 0, 1);
  const about = (p, axis, angle) => shift(p).multiply(M4().makeRotationAxis(vec(...axis), angle)).multiply(shift(mul(p, -1)));
  // Geprüfter Weg durch die Bodenöffnung. w von 0 bis 1, unter 0 kommt das Teil von weiter außen.
  const paths = Object.fromEntries(Object.entries(P.wege).map(([name, w]) => {
    const pts = w.punkte.map(([u, v, a]) => [u * w.raster, v * w.raster + .12, a]);
    const end = pts[pts.length - 1];
    if (end[0] || Math.abs(end[1] - .12) > .01 || end[2]) pts.push([0, .12, 0]);
    pts.push([0, 0, 0]);
    const len = [0];
    for (let i = 1; i < pts.length; i++) len.push(len[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1], (pts[i][2] - pts[i - 1][2]) * .9));
    return [name, {...w, pts, len, all: len[len.length - 1]}];
  }));
  function travel(name, w, out = 80) {
    const q = paths[name];
    if (!q) throw new Error('Weg fehlt: ' + name);
    const at = f => {
      const s = clamp(f) * q.all;
      let i = 1;
      while (i < q.len.length - 1 && q.len[i] < s) i++;
      const t = (s - q.len[i - 1]) / Math.max(1e-6, q.len[i] - q.len[i - 1]);
      return [0, 1, 2].map(k => q.pts[i - 1][k] + (q.pts[i][k] - q.pts[i - 1][k]) * t);
    };
    // Ecken zwischen den Stützpunkten runden, zum Ende hin genau
    let u = [0, 0, 0], sum = 0;
    for (let i = -8; i <= 8; i++) {
      const g = Math.exp(-i * i / 16), p = at(w + i / 8 * q.rund * Math.min(1, (1 - clamp(w)) * 12));
      sum += g;
      u = u.map((x, k) => x + p[k] * g);
    }
    const [a, b, turn] = u.map(x => x / sum), free = [0, 0, -Math.max(0, -w) * out];
    const d = add(q.drehpunkt, mul(q.laengs, a), mul(q.quer, b), free);
    return shift(d).multiply(M4().makeRotationX(turn * rad)).multiply(shift(mul(q.drehpunkt, -1)));
  }
  // Wert zwischen Stützpunkten: [[x, Wert], …], Wert ist Zahl oder Liste
  function between(keys, x) {
    if (x <= keys[0][0]) return keys[0][1];
    for (let i = 1; i < keys.length; i++) if (x <= keys[i][0]) {
      const [a, p] = keys[i - 1], [b, q] = keys[i], e = ease((x - a) / (b - a));
      return Array.isArray(p) ? p.map((v, k) => v + (q[k] - v) * e) : p + (q - p) * e;
    }
    return keys[keys.length - 1][1];
  }
  let ringAt = 0;
  const api = {
    P, AUS, EIN, QUER, INNEN, add, mul, ease, part, between, parts,
    zeig(names, on = true) { for (const n of list(names)) parts[n].group.visible = on; },
    setze(names, m) { for (const n of list(names)) { parts[n].group.matrix.copy(Array.isArray(m) ? shift(m) : m); parts[n].group.visible = true; } },
    neu(names, on = true) { for (const n of list(names)) dye(parts[n], on); },
    drehen: about,
    // Werkzeug mit der Spitze an p, out zeigt zum Griff
    halte(tool, p, out, spin = 0) {
      const q = new T.Quaternion().setFromUnitVectors(UP, vec(...out)).multiply(new T.Quaternion().setFromAxisAngle(UP, spin));
      parts[tool].group.matrix.compose(vec(...p), q, vec(1, 1, 1));
      parts[tool].group.visible = true;
    },
    kreis(p, axis, r, orange = true) {
      const it = rings[ringAt++ % rings.length];
      it.group.matrix.compose(vec(...p), new T.Quaternion().setFromUnitVectors(UP, vec(...axis)), vec(r, r, r));
      it.group.visible = true;
      dye(it, orange);
    },
    // Schrauben nacheinander eindrehen, mit raus=true herausdrehen. wege: geprüfter Weg je Schraube, sie klebt am Werkzeug.
    schrauben(name, x, {ab = 0, bis = 1, weg = 45, tool = 'dreher', raus = false, wege} = {}) {
      const all = screws[name], span = (bis - ab) / all.length;
      all.forEach((s, i) => {
        let f = part(x, ab + i * span, ab + (i + .96) * span);
        const busy = f > 0 && f < 1;
        if (raus) f = 1 - f;
        const frei = wege ? .55 : .4, come = ease(f / frei), turn = clamp((f - frei) / (1 - frei));
        const up = mul(s.axis, -(wege ? P.zurueck * (1 - turn) : weg * (1 - come) + 8 * (1 - turn)));
        const lean = wege ? travel(wege[i], 1.3 * come - .3, 60) : M4();
        s.p.group.visible = f > 0;
        s.p.group.matrix.copy(lean).multiply(shift(up)).multiply(about(s.seat, s.axis, turn * 14));
        if (busy && tool) {
          this.halte(tool, add(s.top, up), mul(s.axis, -1), -turn * 14);
          parts[tool].group.matrix.premultiply(lean);
        }
      });
    },
    // Werkzeug von Loch zu Loch, fertige Löcher bekommen einen Ring
    reihe(tool, holes, x, {ab = 0, bis = 1, tief = 6, hoch = 22, kreis = 3.4, vorher = true} = {}) {
      const span = (bis - ab) / holes.length;
      holes.forEach(([p, axis], i) => {
        const deep = Array.isArray(tief) ? tief[i] : tief;
        const f = part(x, ab + i * span, ab + (i + 1) * span), out = mul(axis, -1);
        if (kreis && (vorher || f > .5)) this.kreis(add(p, mul(out, .3)), out, kreis, f > .5);
        if (f > 0 && f < 1) {
          const depth = f < .3 ? -hoch * (1 - ease(f / .3)) : f < .6 ? deep * ease((f - .3) / .3) : f < .8 ? deep * (1 - ease((f - .6) / .2)) : -hoch * ease((f - .8) / .2);
          this.halte(tool, add(p, mul(axis, depth)), out, f * 22);
        }
      });
    },
  };
  const list = names => (Array.isArray(names) ? names : names.split(' ')).flatMap(n => screws[n] ? screws[n].map(s => s.key) : n ? [n] : []);

  // ---------------------------------------------------------------- Umriss: Sprünge in Tiefe und Richtung
  const target = () => ({a: null, b: null, w: 0, h: 0}), main = target(), small = target();
  const quad = new T.Scene(), flat = new T.OrthographicCamera(-1, 1, 1, -1, 0, 1);
  const post = new T.ShaderMaterial({uniforms: {a: {value: null}, b: {value: null}, px: {value: new T.Vector2()}, far: {value: new T.Vector2()}, dz: {value: 2.4}}, depthTest: false, depthWrite: false,
    vertexShader: 'varying vec2 u; void main() { u = uv; gl_Position = vec4(position.xy, 0., 1.); }',
    fragmentShader: `uniform sampler2D a, b; uniform vec2 px, far; uniform float dz; varying vec2 u;
      float edge(vec2 p) {
        float r = 0.; vec4 c = texture2D(b, p);
        for (int i = 0; i < 2; i++) {
          vec2 d = i == 0 ? vec2(far.x, 0.) : vec2(0., far.y); vec4 l = texture2D(b, p - d), q = texture2D(b, p + d);
          float jump = smoothstep(dz * .6, dz * 1.4, abs(l.a - q.a)) * smoothstep(.3, .9, abs(l.a + q.a - 2. * c.a));
          r = max(r, max(smoothstep(.16, .42, length(l.rgb - q.rgb)), jump));
        }
        return r;
      }
      void main() {
        vec3 c = vec3(0.); float s = 0.;
        for (int i = 0; i < 4; i++) { vec2 o = (vec2(float(i % 2), float(i / 2)) - .5) * px * .5; c += texture2D(a, u + o).rgb; s += edge(u + o); }
        gl_FragColor = vec4(mix(c * .25, vec3(.07), s * .25), 1.);
      }`});
  quad.add(new T.Mesh(new T.PlaneGeometry(2, 2), post));
  let fine = 2;
  function shoot(camera, to, w, h, line, dz) {
    const tw = Math.round(w * fine), th = Math.round(h * fine);
    if (to.w !== tw || to.h !== th) {
      for (const key of ['a', 'b']) {
        if (to[key]) to[key].dispose();
        to[key] = new T.WebGLRenderTarget(tw, th, {type: key === 'b' ? T.HalfFloatType : T.UnsignedByteType, minFilter: key === 'a' ? T.LinearFilter : T.NearestFilter, magFilter: key === 'a' ? T.LinearFilter : T.NearestFilter});
      }
      Object.assign(to, {w: tw, h: th});
    }
    for (const [key, look, background] of [['a', 'face', 0xffffff], ['b', 'edge', 0x808080]]) {
      for (const m of meshes) m.material = m.userData.look[look];
      R.setClearColor(background, 1);
      R.setRenderTarget(to[key]);
      R.clear();
      R.render(world, camera);
    }
    R.setRenderTarget(null);
    const u = post.uniforms;
    u.a.value = to.a.texture; u.b.value = to.b.texture; u.px.value.set(1 / w, 1 / h); u.dz.value = dz;
    const reach = Math.max(1, Math.round(line * fine * .5));   // ganze Bildpunkte
    u.far.value.set(reach / tw, reach / th);
    R.setViewport(0, 0, w, h);
    R.render(quad, flat);
  }

  // ---------------------------------------------------------------- Kamera
  const cam = new T.PerspectiveCamera(24, 1.56, 10, 4000), ortho = new T.OrthographicCamera(-1, 1, 1, -1, 1, 900);
  let look = null, drag = [0, 0];
  function aim({von, oben = [0, 0, -1], r = 100, mit = [0, 73, 43], schwenk = 0}, x, aspect) {
    const up = vec(...oben).normalize(), dir = vec(...von).normalize();
    const turned = dir.clone().applyAxisAngle(up, ((x - .5) * schwenk - drag[0]) * rad), side = vec().crossVectors(up, turned).normalize();
    const rise = Math.asin(clamp(turned.dot(up), -1, 1)) / rad, tip = clamp(rise + drag[1], Math.min(-80, rise), Math.max(80, rise)) - rise;
    turned.applyAxisAngle(side, -tip * rad);
    if (step.lupe) r *= 1.1;
    const half = cam.fov * rad / 2, wide = Math.atan(Math.tan(half) * aspect), dist = r / Math.sin(Math.min(half, wide));
    const at = M4().lookAt(turned, vec(), up);
    return {q: new T.Quaternion().setFromRotationMatrix(at), mit: vec(...mit), dist};
  }

  // ---------------------------------------------------------------- Beschriftung
  const NS = 'http://www.w3.org/2000/svg', tags = [];
  function tag(i) {
    if (!tags[i]) {
      const b = document.createElement('b'), g = document.createElementNS(NS, 'g');
      names.append(b);
      lines.append(g);
      tags[i] = {b, g, text: ''};
    }
    return tags[i];
  }
  const flatten = (p, w, h) => { const v = p.clone().project(cam); return [(v.x + 1) / 2 * w, (1 - v.y) / 2 * h]; };
  function label(step, x, w, h, shade) {
    let n = 0;
    const spot = m => { const v = vec(...(typeof m.an === 'function' ? m.an(x) : m.an)); return flatten(m.am ? v.applyMatrix4(parts[list(m.am)[0]].group.matrix) : v, w, h); };
    for (const m of step.marken || []) {
      if (x < (m.ab || 0) || x > (m.bis ?? 1)) continue;
      const {b, g, ...t} = tag(n), it = tags[n++];
      if (it.text !== m.t) { b.textContent = it.text = m.t; it.size = 0; }
      b.hidden = false;
      if (!it.size || it.for !== w) { it.size = [b.offsetWidth, b.offsetHeight]; it.for = w; }
      const [px, py] = spot(m), [bw, bh] = it.size, low = px + m.zu[0] * w - bw / 2 < head.offsetWidth + 6 ? head.offsetHeight + 2 : 4, cy = clamp(py + m.zu[1] * h, bh / 2 + low, h - bh / 2 - 4);
      const right = shade > .1 && cy < lensName.offsetTop + lensName.offsetHeight + bh / 2 ? lensBox.offsetLeft : w;   // nicht hinter die Lupe
      const cx = clamp(px + m.zu[0] * w, bw / 2 + 4, right - bw / 2 - 4);
      b.style.transform = `translate(${(cx - bw / 2).toFixed(1)}px,${(cy - bh / 2).toFixed(1)}px)`;
      // Linie beginnt am Rand der Schrift
      const dx = px - cx, dy = py - cy, cut = Math.min((bw / 2 + 3) / Math.max(1e-3, Math.abs(dx)), (bh / 2 + 1) / Math.max(1e-3, Math.abs(dy)));
      g.innerHTML = cut < 1 ? `<path d="M${(cx + dx * cut).toFixed(1)} ${(cy + dy * cut).toFixed(1)}L${px.toFixed(1)} ${py.toFixed(1)}"/><circle cx="${px.toFixed(1)}" cy="${py.toFixed(1)}" r="3"/>` : '';
    }
    for (const m of step.masse || []) {
      if (x < (m.ab || 0)) continue;
      const {b, g} = tag(n), it = tags[n++], [ax, ay] = flatten(vec(...m.von), w, h), [ex, ey] = flatten(vec(...m.bis), w, h);
      if (it.text !== m.t) { b.textContent = it.text = m.t; it.size = 0; }
      b.hidden = false;
      if (!it.size || it.for !== w) { it.size = [b.offsetWidth, b.offsetHeight]; it.for = w; }
      const [bw, bh] = it.size, [sx, sy] = m.zu || [0, -.05];
      b.style.transform = `translate(${((ax + ex) / 2 + sx * w - bw / 2).toFixed(1)}px,${((ay + ey) / 2 + sy * h - bh / 2).toFixed(1)}px)`;
      const L = Math.hypot(ex - ax, ey - ay) || 1, ux = (ex - ax) / L * 8, uy = (ey - ay) / L * 8;
      const tip = (px, py, s) => `M${px} ${py}l${s * ux - uy * .45} ${s * uy + ux * .45}M${px} ${py}l${s * ux + uy * .45} ${s * uy - ux * .45}`;
      g.innerHTML = `<path class="mass" d="M${ax} ${ay}L${ex} ${ey}${tip(ax, ay, 1)}${tip(ex, ey, -1)}"/>`;
    }
    for (const m of step.fluchten || []) {
      if (x < (m.ab || 0) || x > (m.bis ?? 1)) continue;
      const {b, g} = tag(n), it = tags[n++], [ax, ay] = flatten(vec(...m.von), w, h), [ex, ey] = flatten(vec(...m.zu).applyMatrix4(parts[m.am].group.matrix), w, h);
      b.hidden = true; it.text = '';
      g.innerHTML = `<path class="flucht" d="M${ax} ${ay}L${ex} ${ey}"/>`;
    }
    for (const m of step.kreuze || []) {
      if (x < (m.ab || 0)) continue;
      const {b, g} = tag(n), it = tags[n++], [px, py] = spot(m), k = m.r * w;
      b.hidden = true; it.text = '';
      g.innerHTML = `<path class="kreuz" d="M${px - k} ${py - k}L${px + k} ${py + k}M${px + k} ${py - k}L${px - k} ${py + k}"/>`;
    }
    for (; n < tags.length; n++) { tags[n].b.hidden = true; tags[n].g.innerHTML = ''; }
  }

  // ---------------------------------------------------------------- Ein Bild
  let step = null, x = 0;
  function pose(at) {
    ringAt = 0;
    for (const p of Object.values(parts)) { p.group.visible = false; p.group.matrix.identity(); }
    const grey = list(step.da || ''), fresh = list(step.neu || '');
    api.neu(grey, false);
    api.neu(fresh, true);
    api.zeig(grey);
    api.zeig(fresh);
    for (const s of Object.values(screws).flat()) if (!grey.includes(s.key)) dye(s.p, true);
    for (const t of ['dreher', 'kurz', 'kolben', 'bohrer', 'gewinde', 'stift']) dye(parts[t], false);
    for (const {was, weg, k, out} of step.bewegt || []) {
      if (at < k[0][0] && k[0][0] > .1) { api.zeig(was, false); continue; }
      const v = between(k, at);
      api.setze(was, weg ? travel(weg, v, out) : v.length === 4 ? turned(list(was)[0], v) : v);
    }
    if (step.dazu) step.dazu(at, api);
  }
  const turned = (name, [a, b, c, angle]) => { const p = parts[name].center.toArray(); return shift(add(p, [a, b, c])).multiply(M4().makeRotationX(angle * rad)).multiply(shift(mul(p, -1))); };
  const cutting = (on, only) => { for (const [name, p] of Object.entries(parts)) for (const [u] of p.looks) u.cut.value = on && (!only || only.includes(name)) ? 1 : 0; };
  function knife({an, n}) { const v = vec(...n).normalize(); clip.value.set(v.x, v.y, v.z, v.dot(vec(...an)) + .01); }
  let width = 0, height = 0, scale = 1;
  // time in ms seit dem letzten Bild, 0 setzt die Kamera sofort an ihr Ziel
  function draw(time = 0) {
    if (!step) return;
    const bounds = canvas.parentNode.getBoundingClientRect();
    if (bounds.width < 2) return;
    const ratio = Math.min(2, window.devicePixelRatio || 1), w = Math.round(bounds.width * ratio), h = Math.round(bounds.height * ratio);
    if (w !== width || h !== height) { R.setSize(w, h, false); width = w; height = h; scale = ratio; }
    pose(x);
    world.updateMatrixWorld(true);
    const goal = aim(typeof step.blick === 'function' ? step.blick(x) : step.blick, x, w / h), glide = time && look ? 1 - Math.exp(-time / 190) : 1;
    if (!look) look = goal;
    else { look.q.slerp(goal.q, glide); look.mit.lerp(goal.mit, glide); look.dist += (goal.dist - look.dist) * glide; }
    // Lupe
    const lupe = step.lupe && (typeof step.lupe === 'function' ? step.lupe(x) : step.lupe);
    const seen = lupe ? ease(part(x, lupe.ab ?? 0, (lupe.ab ?? 0) + .06)) * (1 - ease(part(x, lupe.bis ?? 2, (lupe.bis ?? 2) + .05))) : 0;
    lensBox.style.opacity = lensName.style.opacity = seen;
    if (seen > 0) {
      const r = lupe.r, n = vec(...lupe.n).normalize(), at = vec(...lupe.an), s = Math.min(Math.round(lensBox.clientWidth * ratio), h);
      Object.assign(ortho, {left: -r, right: r, top: r, bottom: -r});
      ortho.up.set(...(lupe.oben || [0, 0, -1]));
      ortho.position.copy(at).addScaledVector(n, 300);
      ortho.lookAt(at);
      ortho.updateProjectionMatrix();
      ortho.updateMatrixWorld();
      far0.value = 300;
      knife(lupe);
      cutting(true);
      shoot(ortho, small, s, s, 1.6 * ratio, lupe.dz || r / 16);
      if (lens.width !== s) lens.width = lens.height = s;
      const pen = lens.getContext('2d');
      pen.drawImage(canvas, 0, h - s, s, s, 0, 0, s, s);
      lensName.textContent = lupe.t;
    }
    // Hauptbild, neben der Lupe etwas nach links gerückt
    const away = (step.lupe ? 1 : 0) * (step.lupe && step.lupe.neben === false ? 0 : 1);
    look.away = look.away === undefined || !time ? away : look.away + (away - look.away) * glide;
    cam.aspect = w / h;
    cam.quaternion.copy(look.q);
    cam.position.copy(look.mit).add(vec(0, 0, look.dist).applyQuaternion(look.q));
    cam.setViewOffset(w, h, w * .15 * look.away, 0, w, h);
    cam.updateMatrixWorld();
    far0.value = look.dist;
    if (step.schnitt) knife(step.schnitt);
    cutting(!!step.schnitt, step.schnitt && step.schnitt.nur && list(step.schnitt.nur));
    shoot(cam, main, w, h, 1.5 * ratio, step.dz || 2.4);
    label(step, x, bounds.width, bounds.height, seen);
    lines.setAttribute('viewBox', `0 0 ${bounds.width} ${bounds.height}`);
  }

  // Ziehen dreht, Doppelklick stellt zurück
  let grab = null;
  canvas.addEventListener('pointerdown', e => { grab = [e.clientX, e.clientY, ...drag]; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener('pointermove', e => { if (grab) { drag = [grab[2] + (e.clientX - grab[0]) * .45, grab[3] + (e.clientY - grab[1]) * .3]; draw(); } });
  for (const type of ['pointerup', 'pointercancel']) canvas.addEventListener(type, () => { grab = null; });
  canvas.addEventListener('dblclick', () => { drag = [0, 0]; draw(); });
  canvas.addEventListener('webglcontextlost', e => e.preventDefault());
  canvas.addEventListener('webglcontextrestored', () => draw());

  if (!AKKU) window.cassettoKoerper({T, vec, add, mul, shape, plain, rod, slab, wire, ring, slope, on, parts, model, data});
  const matrix = o => (...p) => vec(...p).applyMatrix4(o.matrixWorld).toArray();
  const filme = window.cassettoFilme(P, {add, mul, ease, part, AUS, EIN, QUER, INNEN, slope, pin, pi: matrix(kind('pi')[0]), hat: matrix(kind('hat')[0]), lcd: on, mitte: name => parts[name].center.toArray(), ecke: name => parts[name].bounds,
    griffloch: AKKU && [-12.7, 12.7].map(x => { const c = parts.griffschrauben.bounds; return [55.25 + x, (c.min.y + c.max.y) / 2, (c.min.z + c.max.z) / 2]; }),
    glas: data.glass, luft: [[-18, 88.6, 43.4], [-18, 110, 43.4]],
    stufe: (name, n) => paths[name].len[n] / paths[name].all});
  return {
    canvas, parts, filme,
    // Neuer Schritt. Innerhalb einer Seite fährt die Kamera, sonst springt sie.
    lade(next, glide) { step = next; x = 0; drag = [0, 0]; if (!glide) look = null; },
    bild(at, time) { x = at; draw(time); },
    fein(q) { fine = q; },
    get stelle() { return x; },
  };
};
