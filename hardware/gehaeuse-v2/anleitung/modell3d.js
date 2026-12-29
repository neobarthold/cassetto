/* Cassetto · drehbares Modell auf der Titelseite. Die Teile kommen aus modell3d-teile.js. */
window.cassettoModell = (host, data, screens, openPart) => {
  'use strict';
  const T = window.THREE, rad = Math.PI / 180;
  const vec = (...v) => new T.Vector3(...v);
  const $ = sel => host.querySelector(sel);
  const canvas = $('canvas'), frame = canvas.parentElement, slider = $('.m3d-k');
  const renderer = new T.WebGLRenderer({canvas, antialias: true, alpha: true});
  renderer.setPixelRatio(Math.min(2, window.devicePixelRatio || 1));
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = T.PCFShadowMap;
  renderer.shadowMap.autoUpdate = false;
  const shine = renderer.capabilities.getMaxAnisotropy();
  const scene = new T.Scene(), camera = new T.PerspectiveCamera(24, 1, 20, 6000);
  camera.up.set(0, 0, 1);

  // ---------------------------------------------------------------- Licht
  const studio = new T.Scene();
  studio.add(new T.Mesh(new T.BoxGeometry(20, 20, 20), new T.MeshBasicMaterial({color: 0x9a9da3, side: T.BackSide})));
  for (const [x, y, z, w, h, v] of [[0, 0, 9.5, 11, 11, 2], [-9.5, -4, 3, 5, 9, 3.2], [9.5, 2, 2, 4, 8, 2], [0, -9.5, 2, 12, 3, 1.6]]) {
    const lamp = new T.Mesh(new T.PlaneGeometry(w, h), new T.MeshBasicMaterial({color: new T.Color(v, v, v), side: T.DoubleSide}));
    lamp.position.set(x, y, z);
    lamp.lookAt(0, 0, 0);
    studio.add(lamp);
  }
  const pmrem = new T.PMREMGenerator(renderer);
  scene.environment = pmrem.fromScene(studio, .03).texture;
  const sun = new T.DirectionalLight(0xfffaf2, 1.5), fill = new T.DirectionalLight(0xe6eeff, .4);
  sun.castShadow = true;
  sun.shadow.mapSize.set(2048, 2048);
  sun.shadow.bias = -.0006;
  sun.shadow.normalBias = .5;
  sun.shadow.radius = 7;
  scene.add(sun, sun.target, fill, fill.target);
  const floor = new T.Mesh(new T.PlaneGeometry(3000, 3000), new T.ShadowMaterial({opacity: .2}));
  floor.receiveShadow = true;
  scene.add(floor);

  // ---------------------------------------------------------------- Teile
  const AKKU = !!data.usv;                         // sonst das Originalgehäuse
  const {body, W, D, H, inward, glow, view, LEDS, ledSpot, eyes, halo} = window.cassettoTeile(data, shine);
  const stand = new T.Group();
  scene.add(stand);
  stand.add(body);

  // ---------------------------------------------------------------- Explosion
  // Richtung in Körperkoordinaten: minus Z geht durch die Bodenöffnung hinaus. Von, bis: Abschnitt auf dem Regler.
  // Die vierte Angabe ist ein Zwischenhalt bei 28 %: Dann sind nur Kabel und Deckel ab.
  const along = (n, y = 0) => [0, inward.y * n + y, inward.z * n];
  const MOVES = !AKKU ? {
    // Das Display ist der Deckel, sein ganzer Stapel hebt sich nach oben ab.
    hat: [along(-84), .28, .9, along(-84)], pi: [along(-122), .28, .9, along(-84)], glas: [along(-162), .28, .9, along(-84)],
    ton: [[0, -74, 0], .28, .9], kontakt: [[0, 52, 0], .28, .9],
  } : {
    deckelschraube: [[0, 0, -226], .3, .8, [0, 0, -128]], padboden: [[0, 0, -210], .3, .8, [0, 0, -112]], deckel: [[0, 0, -198], .3, .8, [0, 0, -104]], schalter: [[0, 0, -176], .3, .8, [0, 0, -86]],
    schlittenschraube: [[0, 150, -96], .32, .8], schlitten: [[0, 128, -96], .32, .8], pmma: [[0, 102, -96], .32, .8], zelle: [[0, 74, -96], .32, .8], ups: [[0, 40, -96], .32, .8], winkel: [[0, 40, -122], .3, .8],
    adapter: [along(172, -8), .36, .86], hat: [along(150, -8), .4, .88], pi: [along(126, -8), .44, .92], rahmenschraube: [along(114, -4), .48, .96], rahmen: [along(102, -4), .48, .96], auflage: [along(90, -2), .52, 1], glas: [along(80, -2), .52, 1],
    ton: [[0, -62, -84], .4, .9], boxstreifen: [[0, -74, -84], .4, .9], boxhalter: [[0, -34, -84], .38, .88], tonschraube: [[0, -16, -84], .36, .86],
    sockel: [[0, 62, 0], .3, .8], led: [[0, 92, 0], .34, .84], scheibe: [[0, 118, 0], .38, .88], sockelschraube: [[0, 142, 0], .42, .92], pads: [[0, 156, 0], .42, .92],
    lage: [[-58, 0, -62], .36, .86], sensor: [[-82, 30, -78], .36, .86], schutz: [[66, -12, -76], .36, .86],
    riegelschraube: [[58, -24, 8], .44, .92], riegel: [[58, -12, -4], .44, .92], kontakt: [[58, 6, -22], .44, .92], fassung: [[58, 24, -40], .44, .92],
    steckring: [[58, 40, -56], .3, .8, [0, 26, -26]], stecker: [[58, 52, -68], .3, .8, [0, 26, -26]], griff: [[58, 66, -82], .3, .8, [0, 26, -26]], griffschraube: [[58, 76, -92], .3, .8, [0, 26, -26]],
  };
  const SLANTED = new Set(['adapter', 'hat', 'pi', 'rahmenschraube', 'rahmen', 'auflage', 'glas']);
  // Kabel im Inneren zeigt das Modell nur, solange alles an seinem Platz sitzt.
  const WIRES = new Set(['leitung']);
  const ease = t => t * t * (3 - 2 * t);
  const items = body.children.filter(o => o.userData.kind);
  for (const o of items) o.userData.rest = o.position.clone();
  body.updateMatrixWorld(true);
  const corners = [];
  for (const o of items) {
    const b = new T.Box3().setFromObject(o).applyMatrix4(new T.Matrix4().makeTranslation(0, D / 2, H / 2));
    for (let i = 0; i < 8; i++) corners.push([o.userData, vec(i & 1 ? b.min.x : b.max.x, i & 2 ? b.min.y : b.max.y, i & 4 ? b.min.z : b.max.z)]);
  }
  function moved(kind, k, target) {
    const m = MOVES[kind];
    if (!m || !k) return target;
    const part = (from, to) => ease(Math.min(1, Math.max(0, (k - from) / (to - from))));
    // Was seitlich wegrückt, fährt erst nach unten aus der Schale und dann zur Seite.
    if (!m[3] && !SLANTED.has(kind)) {
      const cut = m[2] - m[1], down = part(m[1], m[1] + cut * .65), out = part(m[1] + cut * .45, m[2]);
      return target.add(vec(m[0][0] * out, m[0][1] * out, m[0][2] * down));
    }
    const first = m[3] ? vec(...m[3]).multiplyScalar(part(0, .28)) : vec();
    return target.add(first.lerp(vec(...m[0]), part(m[1], m[2])));
  }

  // ---------------------------------------------------------------- Posen
  const turn = (x, z) => new T.Quaternion().setFromEuler(new T.Euler(x * rad, 0, z * rad, 'ZYX'));
  const POSES = {
    tag: {turn: turn(0, 0), yaw: 30, pitch: 27, open: AKKU ? [40, -34] : [34, 30], spread: AKKU ? [36, 14] : [44, 12], flip: false, cable: 'kabel'},
    nacht: {turn: turn(-90, 180), yaw: -26, pitch: 13, open: [-128, 20], spread: [-58, 20], flip: true, cable: 'kabel2'},
    kopf: {turn: turn(180, 0), yaw: -34, pitch: 38, open: [-34, 31], spread: [-34, 24], flip: false, cable: ''},
  };
  let pose = 'tag', screen = '', k = 0, zoom = 1, pan = vec(0, 0, 0);
  const now = {turn: POSES.tag.turn.clone(), k: 0, yaw: 30 * rad, pitch: 27 * rad, dist: 700, center: vec(0, 0, H / 2), lift: H / 2};
  let goal = null, dirty = false, hot = null;
  const quiet = matchMedia('(prefers-reduced-motion:reduce)');

  // Kleinste Höhe über dem Tisch bei dieser Drehung, mit Lichtsockel und Standfüßen
  const PAD = AKKU ? 1.9 : 0, BASE = data.base || 0;
  function rise(q) {
    const p = vec();
    let low = 0;
    for (let i = 0; i < 8; i++) low = Math.min(low, p.set((i & 1 ? 1 : -1) * W / 2, i & 2 ? D / 2 + BASE + PAD : -D / 2, i & 4 ? H / 2 : -H / 2 - PAD).applyQuaternion(q).z);
    return -low;
  }
  function visible(kind, amount, which = pose) {
    if (WIRES.has(kind)) return amount < .33;
    if (kind === 'kabel' || kind === 'kabel2') return amount < .08 && kind === POSES[which].cable;
    if (['stecker', 'steckring', 'griff', 'griffschraube'].includes(kind)) return which !== 'kopf' || amount > .33;
    return true;
  }
  // Kamera so weit weg, dass alles Sichtbare ins Bild passt
  function fit(q, amount, yaw, pitch, lift) {
    const dir = vec(Math.cos(pitch) * Math.sin(yaw), -Math.cos(pitch) * Math.cos(yaw), Math.sin(pitch));
    const right = vec(Math.cos(yaw), Math.sin(yaw), 0), up = vec().crossVectors(dir, right);
    const pts = [];
    for (const [u, c] of corners) {
      if (!visible(u.kind, amount) || u.kind.startsWith('kabel')) continue;
      pts.push(moved(u.kind, amount, c.clone()).add(body.position).applyQuaternion(q).add(vec(0, 0, lift)));
    }
    const range = axis => { let a = Infinity, b = -Infinity; for (const p of pts) { const v = p.dot(axis); a = Math.min(a, v); b = Math.max(b, v); } return (a + b) / 2; };
    const center = vec().addScaledVector(right, range(right)).addScaledVector(up, range(up)).addScaledVector(dir, range(dir));
    // Links und rechts Platz für die Nummern lassen
    const wide = frame.clientWidth, margin = amount > .97 && numbered() ? (frame.clientWidth > 900 ? 380 : 92) : 0;
    const full = Math.tan(camera.fov * rad / 2), tv = full * (1 - 72 / Math.max(240, frame.clientHeight)), th = full * camera.aspect * Math.max(.5, (wide - margin) / wide);
    let dist = 0;
    for (const p of pts) {
      const r = p.clone().sub(center);
      dist = Math.max(dist, Math.abs(r.dot(right)) / th + r.dot(dir), Math.abs(r.dot(up)) / tv + r.dot(dir));
    }
    return {center, dist: dist * 1.04};
  }
  function aim(time = 700, angles = true) {
    // Fertig, Deckel ab (Blick ins Innere) und Explosion haben je einen eigenen Blickwinkel.
    const p = POSES[pose], first = ease(Math.min(1, k / .28)), then = ease(Math.min(1, Math.max(0, (k - .28) / .4)));
    const angle = i => { const a = [p.yaw, p.pitch][i], b = a + (p.open[i] - a) * first; return (b + (p.spread[i] - b) * then) * rad; };
    const yaw = angles ? angle(0) : now.yaw, pitch = angles ? angle(1) : now.pitch;
    const lift = rise(p.turn);
    const from = {turn: now.turn.clone(), k: now.k, yaw: now.yaw, pitch: now.pitch, dist: now.dist, center: now.center.clone(), lift: now.lift};
    // Kürzester Weg um die Hochachse
    const spin = Math.round((from.yaw - yaw) / (2 * Math.PI)) * 2 * Math.PI;
    goal = {from, to: {turn: p.turn, k, yaw: yaw + spin, pitch, lift, ...fit(p.turn, k, yaw, pitch, lift)}, start: performance.now(), time: quiet.matches ? 0 : time};
    redraw();
  }
  function step(t) {
    if (!goal) return;
    const {from, to, start, time} = goal, f = time ? Math.min(1, Math.max(0, (t - start) / time)) : 1, e = ease(f);
    now.turn.slerpQuaternions(from.turn, to.turn, e);
    for (const key of ['k', 'yaw', 'pitch', 'dist']) now[key] = from[key] + (to[key] - from[key]) * e;
    now.center.lerpVectors(from.center, to.center, e);
    now.lift = rise(now.turn);
    if (f === 1) goal = null;
  }
  // ---------------------------------------------------------------- Licht
  // Raum für den Schein: Tisch und Wand rechnen je Bildpunkt alle LEDs einzeln zusammen.
  const FACE = D + 7.5;     // Außenseite der Streuscheibe, der Rand steht 1,5 mm davor
  const shine3 = {
    uLed: {value: ledSpot.map(() => vec())}, uPos: {value: ledSpot.map(v => vec(v.x, FACE, v.z))}, uInv: {value: new T.Matrix4()},
  };
  const glowing = (material, normal, gain) => {
    const own = {uN: {value: normal}, uGain: {value: gain}};
    material.transparent = true;
    material.onBeforeCompile = sh => {
      Object.assign(sh.uniforms, shine3, own);
      sh.vertexShader = sh.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 vRoom;')
        .replace('#include <project_vertex>', '#include <project_vertex>\nvRoom = (modelMatrix * vec4(position, 1.)).xyz;');
      sh.fragmentShader = sh.fragmentShader.replace('#include <common>', `#include <common>
        varying vec3 vRoom; uniform vec3 uLed[${LEDS}]; uniform vec3 uPos[${LEDS}]; uniform mat4 uInv; uniform vec3 uN; uniform float uGain;`)
        .replace('#include <emissivemap_fragment>', `
        vec3 q = (uInv * vec4(vRoom, 1.)).xyz, nb = normalize((uInv * vec4(uN, 0.)).xyz), sum = vec3(0.);
        float high = q.y - ${FACE.toFixed(2)};
        vec2 edge = abs(q.xz - vec2(0., 41.75)) - vec2(65.5, 34.25);
        float out_ = length(max(edge, 0.)) - 6.;
        float seen = clamp((15.2 - max(out_, 0.) * 1.5 / max(high - 1.5, .2)) / 12.6, 0., 1.);
        for (int i = 0; i < ${LEDS}; i++) {
          vec3 to = uPos[i] - q; float r2 = dot(to, to), r = sqrt(r2);
          sum += uLed[i] * max(-to.y / r, 0.) * max(dot(nb, to) / r, 0.) / (r2 + 30.);
        }
        sum *= mix(seen, 1., .1) * uGain * diffuseColor.rgb;
        sum = sum / (1. + .55 * max(sum.r, max(sum.g, sum.b)));
        totalEmissiveRadiance += sum;`);
    };
  };
  const room = [[0xb08d66, vec(0, 0, 1), 2600, 1700, [0, -480, 0], 0, 1], [0xd9d4c9, vec(0, -1, 0), 2600, 1700, [0, 158, 850], Math.PI / 2, .5]].map(([color, normal, w, h, at, tip, gain]) => {
    const material = new T.MeshStandardMaterial({color, roughness: .92, envMapIntensity: .5}), plane = new T.Mesh(new T.PlaneGeometry(w, h), material);
    plane.position.set(...at);
    plane.rotation.x = tip;
    plane.receiveShadow = true;
    plane.visible = false;
    glowing(material, normal, gain);
    scene.add(plane);
    return plane;
  });
  // Die Scheibe leuchtet dort am hellsten, wo eine LED dahinter sitzt.
  const pane = items.find(o => o.userData.kind === 'scheibe');
  if (AKKU) pane.material = new T.MeshStandardMaterial({color: 0xf4efe4, roughness: .7, envMapIntensity: .5});
  if (AKKU) pane.material.onBeforeCompile = sh => {
    Object.assign(sh.uniforms, shine3);
    sh.vertexShader = sh.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 vRoom;').replace('#include <begin_vertex>', '#include <begin_vertex>\nvRoom = position;');
    sh.fragmentShader = sh.fragmentShader.replace('#include <common>', `#include <common>\nvarying vec3 vRoom; uniform vec3 uLed[${LEDS}]; uniform vec3 uPos[${LEDS}];`)
      .replace('#include <emissivemap_fragment>', `vec3 sum = vec3(0.);
        for (int i = 0; i < ${LEDS}; i++) { vec2 to = uPos[i].xz - vRoom.xz; sum += uLed[i] * exp(-dot(to, to) / 70.); }
        totalEmissiveRadiance += sum * .0009;`);
  };
  // Steht der Cassetto auf dem Sockel, wirft der Tisch den Schein zurück an die Gehäusekanten.
  const shellMesh = items.find(o => o.userData.number === 'D01'), back = {value: 0};
  const uSpot = {value: ledSpot.map(v => Math.abs(v.x) > 58 ? vec(v.x + Math.sign(v.x) * 26, D + data.base + PAD, v.z) : vec(v.x, D + data.base + PAD, v.z + 22))};
  if (AKKU) shellMesh.material = shellMesh.material.clone();
  if (AKKU) shellMesh.material.onBeforeCompile = sh => {
    Object.assign(sh.uniforms, shine3, {uSpot, uBack: back});
    sh.vertexShader = sh.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 vRoom; varying vec3 vSide;').replace('#include <begin_vertex>', '#include <begin_vertex>\nvRoom = position; vSide = normal;');
    sh.fragmentShader = sh.fragmentShader.replace('#include <common>', `#include <common>
      varying vec3 vRoom; varying vec3 vSide; uniform vec3 uLed[${LEDS}]; uniform vec3 uSpot[${LEDS}]; uniform float uBack;`)
      .replace('#include <emissivemap_fragment>', `if (uBack > 0.) {
        vec3 sum = vec3(0.), n = normalize(vSide);
        for (int i = 0; i < ${LEDS}; i++) { vec3 to = uSpot[i] - vRoom; float r2 = dot(to, to); sum += uLed[i] * max(to.y, 0.) * max(dot(n, to), 0.) / (r2 * r2 + 9000.); }
        totalEmissiveRadiance += sum * uBack * (.25 + .75 * diffuseColor.rgb);
      }`);
  };
  const COLORS = {rot: [1, .05, .015], orange: [1, .27, .02], warm: [1, .62, .3], gruen: [.05, 1, .16], blau: [.06, .18, 1], violett: [.5, .08, 1]};
  const shown = new Map();
  for (const o of [scene]) o.traverse(m => { if (m.isMesh) for (const x of [].concat(m.material)) if (x.envMapIntensity !== undefined) shown.set(x, x.envMapIntensity); });
  const bright = {sun: sun.intensity, fill: fill.intensity};
  let effect = 'aus', tint = 'rot', dim = 0, dimmed = -1, since = 0, before = 0;
  const hue = h => [0, 2, 1].map(n => { const v = Math.abs(((h + n / 3) % 1) * 6 - 3) - 1; return Math.min(1, Math.max(0, v)) ** 1.8; });
  function ledColor(i, t) {
    const c = COLORS[tint];
    if (effect === 'ruhig') return c;
    if (effect === 'puls') { const v = .1 + .9 * (.5 - .5 * Math.cos(t * Math.PI / 2)) ** 1.5; return c.map(x => x * v); }
    if (effect === 'farben') return hue(t / 14 + i / LEDS * .22);
    if (effect === 'lauf') { const gap = Math.abs(((i / LEDS - t / 3.2) % 1 + 1.5) % 1 - .5), v = .06 + .94 * Math.exp(-gap * gap * 90); return c.map(x => x * v); }
    return [0, 0, 0];
  }
  function lightUp(t) {
    if (!AKKU) return false;
    // Der Raum wird dunkel, sobald das Licht an ist.
    const aimed = effect === 'aus' ? 0 : 1, gap = Math.min(60, t - before || 16);
    before = t;
    dim = quiet.matches ? aimed : dim + Math.sign(aimed - dim) * Math.min(Math.abs(aimed - dim), gap / 450);
    const open = Math.min(1, now.k / .2), level = 1 - dim * (.8 - .42 * open);
    if (level !== dimmed) {
      dimmed = level;
      sun.intensity = bright.sun * level;
      fill.intensity = bright.fill * level;
      for (const [x, v] of shown) x.envMapIntensity = v * level;
      pane.material.envMapIntensity = .5 * level;
      frame.classList.toggle('dunkel', dim > .4);
    }
    const color = new T.Color();
    for (let i = 0; i < LEDS; i++) {
      const c = ledColor(i, (t - since) / 1000);
      shine3.uLed.value[i].set(...c).multiplyScalar(380 * dim);
      eyes.setColorAt(i, color.setRGB(...c.map((x, n) => [.93, .8, .35][n] * (1 - dim) + dim * Math.min(1, .82 * x + .3 * Math.max(...c)))));
      halo.setColorAt(i, color.setRGB(...c));
    }
    eyes.instanceColor.needsUpdate = halo.instanceColor.needsUpdate = true;
    halo.visible = dim > .05 && open > .5;
    back.value = .16 * dim * (1 - open) * Math.max(0, -vec(0, 1, 0).applyQuaternion(now.turn).z) ** 4;
    shine3.uInv.value.copy(body.matrixWorld).invert();
    for (const plane of room) { plane.visible = dim > 0 && open < .3; plane.material.opacity = dim * (1 - open / .3); }
    return dim !== aimed || ['puls', 'farben', 'lauf'].includes(effect);
  }
  function setLight(id) {
    if (effect === 'aus' || id === 'aus') before = performance.now();
    effect = id;
    since = performance.now();
    host.querySelectorAll('[data-licht]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.licht === id)));
    host.dataset.licht = id;
    redraw();
  }
  function setTint(id) {
    tint = id;
    host.querySelectorAll('[data-farbe]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.farbe === id)));
    if (effect === 'aus' || effect === 'farben') setLight('ruhig'); else redraw();
  }

  const labels = $('.m3d-labels'), lines = labels.querySelector('svg');
  // Nummern am Rand, eine je Teil, mit Linie zum Teil. Im Vollbild stehen die Namen dabei.
  const nameOf = o => o.userData.tag || o.userData.number;
  const TAGS = !AKKU ? ['05', '02', '01', '03', 'ton', '06'] : ['D01', 'D02', 'D11', '02', 'D03', '01', '03', '15', '28', '29', 'D04', 'ton', 'D09', 'D10', 'D12', '09', '08', '23', '24', '30', 'D05', 'D06', '06', '27', 'D07', 'D08'];
  const tags = TAGS.map(number => {
    const o = items.find(i => nameOf(i) === number && i.userData.kind !== 'leitung'), a = document.createElement('a');
    const line = document.createElementNS('http://www.w3.org/2000/svg', 'path'), dot = document.createElementNS('http://www.w3.org/2000/svg', 'circle');
    a.href = '#teile';
    a.innerHTML = '<b></b><span></span>';
    a.firstChild.textContent = o.userData.number;
    a.lastChild.textContent = o.userData.title;
    a.title = a.ariaLabel = o.userData.number + ' · ' + o.userData.title;
    const on = lit => () => { light(lit ? o : null); line.classList.toggle('on', lit); };
    a.onclick = e => { e.preventDefault(); openPart(o.userData.number); };
    a.onmouseenter = a.onfocus = on(true);
    a.onmouseleave = a.onblur = on(false);
    dot.setAttribute('r', 2.6);
    lines.append(line, dot);
    labels.append(a);
    return {a, o, line, dot};
  });
  // Kleines Bild, in dem jede Nummer eine eigene Farbe hat: So trifft die Linie nur sichtbare Stellen.
  const mapScene = new T.Scene(), mapWide = 288, copies = [];
  let target = null, pixels = null;
  function buildMap() {
    const flat = TAGS.concat('').map((_, i) => new T.MeshBasicMaterial({color: new T.Color().setRGB((i + 1) * 8 / 255, 0, 0), side: T.DoubleSide, toneMapped: false}));
    for (const o of items) {
      if (['pmma', 'leitung', 'kabel', 'kabel2'].includes(o.userData.kind)) continue;
      const copy = o.clone(), i = TAGS.indexOf(nameOf(o));
      copy.traverse(m => { if (m.isMesh) m.material = flat[i < 0 ? TAGS.length : i]; });
      copy.matrixAutoUpdate = false;
      mapScene.add(copy);
      copies.push([o, copy]);
    }
  }
  function spotsInView() {
    if (!copies.length) buildMap();
    const w = mapWide, h = Math.round(w / camera.aspect);
    if (!target || target.height !== h) {
      if (target) target.dispose();
      target = new T.WebGLRenderTarget(w, h);
      pixels = new Uint8Array(w * h * 4);
    }
    for (const [o, copy] of copies) { copy.matrix.copy(o.matrixWorld); copy.visible = o.visible; }
    renderer.setRenderTarget(target);
    renderer.clear();
    renderer.render(mapScene, camera);
    renderer.readRenderTargetPixels(target, 0, 0, w, h, pixels);
    renderer.setRenderTarget(null);
    const at = (x, y) => x < 0 || y < 0 || x >= w || y >= h ? -1 : Math.round(pixels[(y * w + x) * 4] / 8) - 1;
    const sum = TAGS.map(() => [0, 0, 0]), best = TAGS.map(() => [Infinity, 0, 0]);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) { const s = sum[at(x, y)]; if (s) { s[0]++; s[1] += x; s[2] += y; } }
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
      const i = at(x, y), s = sum[i];
      if (!s) continue;
      // Mitte der sichtbaren Fläche, Ränder kosten extra
      const edge = [[2, 0], [-2, 0], [0, 2], [0, -2]].filter(([a, b]) => at(x + a, y + b) !== i).length;
      const far = Math.hypot(x - s[1] / s[0], y - s[2] / s[0]) + edge * 5;
      if (far < best[i][0]) best[i] = [far, (x + .5) / w, 1 - (y + .5) / h];
    }
    return best.map((b, i) => sum[i][0] > 5 ? b : null);
  }
  const numbered = () => $('.m3d-nr').getAttribute('aria-pressed') === 'true';
  function place2d() {
    const on = now.k > .97 && !goal && numbered(), w = frame.clientWidth, h = frame.clientHeight;
    labels.hidden = !on;
    if (!on) return;
    lines.setAttribute('viewBox', `0 0 ${w} ${h}`);
    const seen = spotsInView();
    // Auf kleinen Bildern werden die Nummern flacher, damit sie sich nicht überdecken.
    const tall = Math.min(w > 900 ? 25 : 23, Math.floor((h - 114) / Math.max(1, Math.ceil(seen.filter(Boolean).length / 2) - 1)) - 2);
    labels.style.setProperty('--tall', tall + 'px');
    const spots = tags.map((tag, i) => {
      for (const node of [tag.a, tag.line, tag.dot]) node.style.display = seen[i] ? '' : 'none';
      return seen[i] && {...tag, x: seen[i][1] * w, y: seen[i][2] * h, wide: tag.a.offsetWidth};
    }).filter(Boolean).sort((a, b) => a.x - b.x);
    const half = Math.ceil(spots.length / 2), top = 62, bottom = h - 52;
    for (const [side, list] of [[0, spots.slice(0, half)], [1, spots.slice(half)]]) {
      list.sort((a, b) => a.y - b.y);
      const gap = Math.min(34, (bottom - top) / Math.max(1, list.length - 1));
      // Erst auf Höhe des Teils, dann von oben nach unten und zurück auf Abstand bringen
      list.forEach((s, i) => s.at = Math.max(s.y, i ? list[i - 1].at + gap : top));
      for (let i = list.length - 1; i >= 0; i--) list[i].at = Math.min(list[i].at, i === list.length - 1 ? bottom : list[i + 1].at - gap);
      for (const s of list) {
        const x = side ? w - 10 - s.wide : 10, edge = side ? x : x + s.wide, bend = edge + (side ? -12 : 12);
        s.a.style.transform = `translate(${x.toFixed(1)}px,${(s.at - tall / 2).toFixed(1)}px)`;
        s.line.setAttribute('d', `M${edge} ${s.at.toFixed(1)}H${bend}L${s.x.toFixed(1)} ${s.y.toFixed(1)}`);
        s.dot.setAttribute('cx', s.x);
        s.dot.setAttribute('cy', s.y);
      }
    }
  }
  let drawn = '';
  function draw(t) {
    dirty = false;
    const w = frame.clientWidth, h = frame.clientHeight;
    if (w < 2 || h < 2) return;
    const ratio = renderer.getPixelRatio();
    if (canvas.width !== Math.floor(w * ratio) || canvas.height !== Math.floor(h * ratio)) {
      renderer.setSize(w, h, false);
      camera.aspect = w / h;
    }
    step(t);
    stand.quaternion.copy(now.turn);
    stand.position.z = now.lift;
    for (const o of items) {
      const u = o.userData;
      o.visible = visible(u.kind, now.k);
      o.position.copy(moved(u.kind, now.k, u.rest.clone()));
    }
    const dir = vec(Math.cos(now.pitch) * Math.sin(now.yaw), -Math.cos(now.pitch) * Math.cos(now.yaw), Math.sin(now.pitch));
    camera.position.copy(now.center).addScaledVector(dir, now.dist / zoom);
    camera.lookAt(now.center);
    camera.updateProjectionMatrix();
    // Licht folgt dem Blick, sonst läge die gezeigte Seite nach dem Drehen im Dunkeln.
    const side = now.yaw - .75, r = 420 + 340 * now.k;
    sun.position.copy(now.center).add(vec(Math.sin(side) * .62, -Math.cos(side) * .62, 1).multiplyScalar(r));
    sun.target.position.copy(now.center);
    fill.position.copy(now.center).add(vec(Math.sin(now.yaw + 1), -Math.cos(now.yaw + 1), -.35).multiplyScalar(r));
    fill.target.position.copy(now.center);
    const span = 170 + 210 * now.k;
    Object.assign(sun.shadow.camera, {left: -span, right: span, top: span, bottom: -span, near: 20, far: 1700});
    sun.shadow.camera.updateProjectionMatrix();
    // Schatten und Nummern nur neu rechnen, wenn sich etwas bewegt hat. Ein Lichteffekt allein ändert sie nicht.
    const moving = [w, h, !!goal, numbered(), zoom, now.k, now.yaw, now.pitch, now.dist, ...now.turn.toArray(), ...now.center.toArray()].join();
    if (moving !== drawn) renderer.shadowMap.needsUpdate = true;
    stand.updateMatrixWorld(true);
    const running = lightUp(t);
    floor.visible = now.pitch > .02 && now.k < .06 && dim < 1;
    renderer.render(scene, camera);
    if (moving !== drawn) place2d();
    drawn = moving;
    host.dataset.ready = goal ? '' : pose + ' ' + Math.round(now.k * 100) + ' ' + screen;
    if (goal || running) redraw();
  }
  function redraw() { if (!dirty) { dirty = true; requestAnimationFrame(draw); } }

  // ---------------------------------------------------------------- Bildschirm
  const pictures = {};
  function show(id) {
    screen = id;
    host.querySelectorAll('[data-screen]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.screen === id)));
    const source = screens.find(s => s.id === id).bild;
    const use = map => { glow.map = map; glow.color.set(map ? 0xffffff : 0x07070a); glow.needsUpdate = true; redraw(); };
    if (!source) return use(null);
    if (pictures[id]) return use(pictures[id]);
    const img = new Image();
    img.onload = () => {
      const map = new T.Texture(img);
      map.colorSpace = T.SRGBColorSpace;
      map.anisotropy = shine;
      map.needsUpdate = true;
      pictures[id] = map;
      if (screen === id) use(map);
    };
    img.src = source;
  }

  // ---------------------------------------------------------------- Bedienung
  function setPose(id) {
    pose = id;
    host.querySelectorAll('[data-pose]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.pose === id)));
    view.rotation.set(Math.PI, 0, POSES[id].flip ? Math.PI : 0);
    zoom = 1;
    aim(900);
  }
  function setSpread(value, time) {
    k = value / 100;
    slider.value = value;
    slider.setAttribute('aria-valuetext', value + ' Prozent zerlegt');
    host.querySelectorAll('[data-k]').forEach(b => b.setAttribute('aria-pressed', String(+b.dataset.k === +value)));
    $('.m3d-nr').hidden = k < .97;
    if (time) zoom = 1;
    aim(time, true);
  }
  const ray = new T.Raycaster(), info = $('.m3d-info');
  function hit(e) {
    const b = canvas.getBoundingClientRect();
    ray.setFromCamera(new T.Vector2((e.clientX - b.left) / b.width * 2 - 1, 1 - (e.clientY - b.top) / b.height * 2), camera);
    for (const h of ray.intersectObjects(items, true)) {
      let o = h.object;
      while (o && !o.userData.kind) o = o.parent;
      if (o && o.visible) return o;
    }
    return null;
  }
  const lit = new Map();
  function light(o) {
    if (hot === o) return;
    for (const [mesh, material] of lit) mesh.material = material;
    lit.clear();
    hot = o;
    if (o) o.traverse(m => {
      if (!m.isMesh || !m.material.emissive) return;
      lit.set(m, m.material);
      m.material = m.material.clone();
      m.material.emissive.set(0xff7a1a);
      m.material.emissiveIntensity = .38;
    });
    redraw();
  }
  function tell(o) {
    info.replaceChildren();
    if (!o) { info.textContent = frame.clientWidth < 440 ? 'Ziehen dreht. Antippen zeigt den Namen.' : 'Ziehen dreht das Modell. Ein Teil antippen zeigt seinen Namen.'; return; }
    const b = document.createElement('b');
    b.textContent = o.userData.title;
    info.append(b);
    if (o.userData.number) {
      const a = document.createElement('button');
      a.type = 'button';
      a.textContent = 'Teil ' + o.userData.number + ' in der Liste';
      a.onclick = () => openPart(o.userData.number);
      info.append(a);
    }
  }
  const touches = new Map();
  let start = null, pinch = 0;
  canvas.addEventListener('pointerdown', e => {
    touches.set(e.pointerId, [e.clientX, e.clientY]);
    canvas.setPointerCapture(e.pointerId);
    start = touches.size === 1 ? [e.clientX, e.clientY] : null;
    pinch = 0;
  });
  canvas.addEventListener('pointermove', e => {
    const last = touches.get(e.pointerId);
    if (!last) { if (e.pointerType === 'mouse' && !goal) { const o = hit(e); canvas.style.cursor = o ? 'pointer' : ''; } return; }
    touches.set(e.pointerId, [e.clientX, e.clientY]);
    if (touches.size === 2) {
      const [a, b] = [...touches.values()], n = Math.hypot(a[0] - b[0], a[1] - b[1]);
      if (pinch) zoom = Math.min(5, Math.max(.6, zoom * n / pinch));
      pinch = n;
    } else {
      if (start && Math.hypot(e.clientX - start[0], e.clientY - start[1]) > 5) start = null;
      if (start) return;
      goal = null;
      now.yaw -= (e.clientX - last[0]) * .009;
      now.pitch = Math.max(-1.5, Math.min(1.5, now.pitch + (e.clientY - last[1]) * .009));
    }
    redraw();
  });
  for (const type of ['pointerup', 'pointercancel']) canvas.addEventListener(type, e => {
    touches.delete(e.pointerId);
    pinch = 0;
    if (type === 'pointerup' && start) { const o = hit(e); light(o); tell(o); }
    start = null;
  });
  canvas.addEventListener('wheel', e => {
    if (!e.ctrlKey && !host.classList.contains('gross')) return;
    e.preventDefault();
    zoom = Math.min(5, Math.max(.6, zoom * Math.exp(-e.deltaY * (e.ctrlKey ? .01 : .0016))));
    redraw();
  }, {passive: false});
  canvas.addEventListener('keydown', e => {
    const d = {ArrowLeft: [-.14, 0], ArrowRight: [.14, 0], ArrowUp: [0, .14], ArrowDown: [0, -.14]}[e.key];
    if (d) { goal = null; now.yaw += d[0]; now.pitch = Math.max(-1.5, Math.min(1.5, now.pitch + d[1])); }
    else if (e.key === '+') zoom = Math.min(5, zoom * 1.15);
    else if (e.key === '-') zoom = Math.max(.6, zoom / 1.15);
    else return;
    e.preventDefault();
    e.stopPropagation();
    redraw();
  });
  canvas.addEventListener('contextmenu', e => e.preventDefault());
  host.querySelectorAll('[data-pose]').forEach(b => b.onclick = () => setPose(b.dataset.pose));
  host.querySelectorAll('[data-licht]').forEach(b => b.onclick = () => setLight(b.dataset.licht));
  host.querySelectorAll('[data-farbe]').forEach(b => b.onclick = () => setTint(b.dataset.farbe));
  host.querySelectorAll('[data-screen]').forEach(b => b.onclick = () => show(b.dataset.screen));
  host.querySelectorAll('[data-k]').forEach(b => b.onclick = () => setSpread(+b.dataset.k, 1300));
  slider.oninput = () => setSpread(+slider.value, 0);
  $('.m3d-in').onclick = () => { zoom = Math.min(5, zoom * 1.25); redraw(); };
  $('.m3d-out').onclick = () => { zoom = Math.max(.6, zoom / 1.25); redraw(); };
  $('.m3d-reset').onclick = () => { zoom = 1; light(null); tell(null); aim(500); };
  $('.m3d-nr').onclick = e => { const b = e.currentTarget; b.setAttribute('aria-pressed', String(b.getAttribute('aria-pressed') !== 'true')); aim(400, false); };
  canvas.addEventListener('webglcontextlost', e => e.preventDefault());
  canvas.addEventListener('webglcontextrestored', redraw);
  let size = '';
  new ResizeObserver(() => {
    const s = frame.clientWidth + 'x' + frame.clientHeight;
    if (s === size || frame.clientWidth < 2) return;
    size = s;
    camera.aspect = frame.clientWidth / frame.clientHeight;
    aim(0, !goal && zoom === 1 && now.dist === 700);
  }).observe(frame);
  camera.aspect = frame.clientWidth / Math.max(1, frame.clientHeight);
  tell(null);
  show(screens[0].id);
  setSpread(0, 0);
  setPose('tag');
  setLight('aus');
  if (AKKU) host.querySelector('[data-farbe=rot]').setAttribute('aria-pressed', 'true');
  return {redraw, setPose, setSpread, show};
};
