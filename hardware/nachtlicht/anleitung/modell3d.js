/* Nachtlicht · drehbares Modell auf der Titelseite. Alle Teile kommen aus netze.js. */
window.cassettoModell = (host, data, screens, openPart) => {
  'use strict';
  const N = window.nachtlichtNetze(), {T, m} = N, $ = s => host.querySelector(s), $$ = s => [...host.querySelectorAll(s)];
  const canvas = $('canvas'), frame = canvas.parentElement, regler = $('.m3d-k'), info = $('.m3d-info'), ruhig = matchMedia('(prefers-reduced-motion:reduce)');
  const renderer = new T.WebGLRenderer({canvas, antialias: true, alpha: true});
  renderer.setPixelRatio(Math.min(2, window.devicePixelRatio || 1));
  const scene = new T.Scene(), cam = new T.PerspectiveCamera(26, 1, 10, 4000), himmel = new T.HemisphereLight('#fff', '#8d8a86', 1.75), sonne = new T.DirectionalLight('#fff', 2);
  scene.add(himmel, sonne);

  // Teil: Name, Nummer in der Teileliste, Weg beim Auseinanderziehen (mm), Netze, Kennung
  const cad = (n, farbe) => [[N.cad(n), 1, farbe]], F = N.FARBEN, schrauben = m.schrauben.map((_, i) => [N.cad('schraube-' + i), 1, '#aeb8c0']);
  const TEILE = [
    ['Haube', 'D03', 116, cad('haube', F.haube), 'haube'],
    ['LED-Streifen', '03', 46, N.REIHE.flatMap(r => N.S[r].g), 'led'],
    ['Leitungen', '10', 46, [...Object.values(N.bruecken).flat(), ...Object.values(N.adern).flat()], 'draht'],
    ['Träger', 'D01', 46, cad('traeger', F.traeger), 'traeger'],
    ['Funkplatine', '02', 46, N.funk, 'funk'],
    ['Treiberplatine', '04', 46, N.treiber, 'treiber'],
    ['Elko', '06', 46, N.elko, 'elko'],
    ['USB-Winkelstecker', '07', 74, [...N.stecker, ...N.kabel, ...N.sicherung], 'usb'],
    ['Temperaturfühler', '14', 46, [...N.fuehler, ...N.fuehlerR], 'fuehler'],
    ['Netzteil', '01', 0, cad('netzteil', F.netzteil), 'netzteil'],
    ['Boden', 'D02', -62, cad('boden', F.boden), 'boden'],
    ['Vier Schrauben M3 × 8', '11', -92, schrauben, 'schrauben'],
    ['Gewindestift, verriegelt die Haube', '12', 46, cad('gewindestift', '#aeb8c0'), 'stift'],
  ];
  const wahl = $('.m3d-teil');
  const teile = TEILE.map(([name, nr, weg, netze, id]) => {
    const g = new T.Group();
    g.userData = {name, nr, weg, id};
    for (const [geo, ton, farbe] of netze) {
      const auge = id === 'led' && farbe === '#ffd27a', c = new T.Color(farbe).multiplyScalar(auge ? 1 : ton);
      const mat = new T.MeshStandardMaterial({color: c, roughness: id === 'usb' || id.startsWith('schr') ? .4 : .6, side: id === 'haube' ? T.DoubleSide : T.FrontSide});
      mat.userData = {farbe: c.clone(), auge};
      g.add(new T.Mesh(geo, mat));
    }
    scene.add(g);
    return g;
  });
  const von = id => teile.find(g => g.userData.id === id), haube = von('haube'), kuppel = haube.children[0].material;
  kuppel.emissive = new T.Color(0);
  const innen = new T.PointLight('#fff', 0, 0, 1.7);
  innen.position.set(0, 4, 80);
  scene.add(innen);

  const BLICK = {vorn: [.55, .16], seite: [1.35, .12], hinten: [Math.PI - .6, .26]};
  const LICHT = {aus: null, rot: [1, .02, .004], gruen: [.02, 1, .09], warm: [1, .55, .2]};
  let k = 0, ziel = 0, wechsel = 0, yaw = .55, pitch = .16, zoom = 1, licht = 'aus', alt = 'rot', hell = 0, drag = null, pend = 0, film = 0, heiss = null, letzt = 0;
  const glatt = t => { t = Math.max(0, Math.min(1, t)); return t * t * (3 - 2 * t); };
  const wake = () => { if (!pend) pend = requestAnimationFrame(draw); };
  function draw(now) {
    pend = 0;
    const w = frame.clientWidth, h = frame.clientHeight;
    if (!w || !h) return;
    const dt = Math.min(60, now - letzt || 16);
    letzt = now;
    // Haube zuerst: bis 35 % löst sich nur sie
    const ab = glatt(k / .35), rest = glatt((k - .35) / .65);
    for (const g of teile) {
      const {weg, id} = g.userData;
      g.position.z = id === 'haube' ? 62 * ab + (weg - 62) * rest : weg * rest;
      // Zum Aufsetzen steckt der Stift ganz im Fuß, verriegelt schaut er in die Tasche der Haube
      if (id === 'stift') g.position.z += (m.stift_auf - m.stift_zu) * Math.max(glatt(k / .1), glatt(wechsel / .25));
      g.rotation.z = 0;
    }
    if (wechsel) {
      haube.rotation.z = glatt((wechsel - .28) / .25) * m.dreh * Math.PI / 180;
      haube.position.z = 116 * glatt((wechsel - .58) / .42);
    }
    // Licht blendet weich um, das Zimmer wird dabei dunkel
    const soll = licht === 'aus' ? 0 : 1;
    hell = ruhig.matches ? soll : hell + Math.sign(soll - hell) * Math.min(Math.abs(soll - hell), dt / 380);
    if (LICHT[licht]) alt = licht;
    const c = LICHT[alt], offen = Math.max(ab, wechsel > .6 ? 1 : 0);
    himmel.intensity = 1.75 - 1.62 * hell;
    sonne.intensity = 2 - 1.93 * hell;
    kuppel.emissive.setRGB(...c, T.LinearSRGBColorSpace);
    kuppel.emissiveIntensity = hell * (.95 - .75 * offen);
    innen.color.setRGB(...c, T.LinearSRGBColorSpace);
    innen.intensity = hell * offen * 5200;
    for (const q of von('led').children) if (q.material.userData.auge) { q.material.emissive.setRGB(...c, T.LinearSRGBColorSpace); q.material.emissiveIntensity = hell * 2.2; }
    frame.classList.toggle('dunkel', hell > .5);
    renderer.setSize(w, h, false);
    cam.aspect = w / h;
    const e = Math.max(.42 * ab + .58 * rest, glatt((wechsel - .5) * 2) * .5), d = (285 + 265 * e) * Math.max(1, 1.32 / cam.aspect) / zoom;
    const z = 24 + (wechsel ? 40 * e : 30 * ab - 24 * rest);
    cam.position.set(d * Math.sin(yaw) * Math.cos(pitch), d * Math.sin(pitch), z + d * Math.cos(yaw) * Math.cos(pitch));
    cam.lookAt(0, 0, z);
    cam.updateProjectionMatrix();
    sonne.position.copy(cam.position).add(new T.Vector3(-120, 220, 60));
    renderer.render(scene, cam);
    if (Math.abs(soll - hell) > .001) wake();
  }
  function lauf(ms, f) {
    cancelAnimationFrame(film);
    if (ruhig.matches) { f(1); wake(); return; }
    const t0 = performance.now();
    const s = t => { const x = Math.min(1, Math.max(0, (t - t0) / ms)); f(x); wake(); if (x < 1) film = requestAnimationFrame(s); };
    film = requestAnimationFrame(s);
  }
  const druck = (n, v) => $$(`[data-${n}]`).forEach(b => b.setAttribute('aria-pressed', String(b.dataset[n] === String(v))));
  // `dreh`: zum Zerlegen auf die Seite drehen, von vorn verdeckt die Haube sonst alles
  function stelle(v, ms = 700, dreh = false) {
    const a = k, von = yaw, zu = dreh && v && Math.cos(yaw) > .5 ? 1.15 : yaw;
    if (zu !== von) druck('blick', '');
    ziel = v; wechsel = 0; regler.value = v; druck('k', v);
    if (!ms) { cancelAnimationFrame(film); k = v / 100; wake(); return; }
    lauf(ms, x => { k = a + (v / 100 - a) * glatt(x); yaw = von + (zu - von) * glatt(x); regler.value = k * 100; });
  }
  function blick(n) {
    const a = yaw, b = pitch, q = BLICK[n];
    druck('blick', n);
    k = ziel / 100; regler.value = ziel;
    lauf(600, x => { yaw = a + (q[0] - a) * glatt(x); pitch = b + (q[1] - b) * glatt(x); });
  }
  // Angetipptes Teil färben und beim Namen nennen
  function melde(g) {
    if (g === heiss) return;
    for (const [t, an] of [[heiss, false], [g, true]]) if (t) for (const q of t.children) q.material.color.copy(q.material.userData.farbe).lerp(new T.Color('#ff9f2e'), an ? .55 : 0);
    heiss = g;
    wahl.value = g ? g.userData.id : '';
    info.replaceChildren();
    if (g) {
      const b = document.createElement('b'), l = document.createElement('button');
      b.textContent = g.userData.nr + ' · ' + g.userData.name;
      l.type = 'button';
      l.textContent = 'In der Teileliste';
      l.onclick = () => openPart(g.userData.nr);
      info.append(b, l);
    }
    wake();
  }
  // Dieselben Teile als Liste, für alle, die nicht tippen oder klicken
  for (const g of teile) wahl.add(new Option(g.userData.name, g.userData.id));
  wahl.onchange = () => { if (wahl.value && ziel < 100) stelle(100, 700, true); melde(wahl.value ? von(wahl.value) : null); };
  const strahl = new T.Raycaster();
  function treffer(e) {
    const r = canvas.getBoundingClientRect();
    strahl.setFromCamera(new T.Vector2((e.clientX - r.left) / r.width * 2 - 1, 1 - (e.clientY - r.top) / r.height * 2), cam);
    const q = strahl.intersectObjects(teile, true)[0];
    return q ? q.object.parent : null;
  }
  $$('[data-k]').forEach(b => { b.onclick = () => stelle(+b.dataset.k, 700, true); });
  $$('[data-blick]').forEach(b => { b.onclick = () => blick(b.dataset.blick); });
  $$('[data-licht]').forEach(b => { b.onclick = () => { licht = b.dataset.licht; druck('licht', licht); wake(); }; });
  $('.m3d-wechsel').onclick = () => {
    k = ziel = 0; regler.value = 0; yaw = Math.PI + .7; pitch = .25;
    druck('k', 0); druck('blick', 'hinten');
    lauf(5200, x => { wechsel = x; });
  };
  regler.oninput = () => stelle(+regler.value, 0);
  const zoomen = f => { zoom = Math.max(.6, Math.min(3, zoom * f)); wake(); };
  $('.m3d-in').onclick = () => zoomen(1.25);
  $('.m3d-out').onclick = () => zoomen(.8);
  $('.m3d-reset').onclick = () => { zoom = 1; melde(null); stelle(0, 0); [yaw, pitch] = BLICK.vorn; druck('blick', 'vorn'); };
  canvas.addEventListener('pointerdown', e => { drag = [e.clientX, e.clientY, 0]; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener('pointermove', e => {
    if (!drag) return;
    const dx = e.clientX - drag[0], dy = e.clientY - drag[1];
    yaw -= dx / 160;
    if (e.pointerType !== 'touch' || host.closest('dialog')) pitch = Math.max(-1.3, Math.min(1.3, pitch + dy / 200));
    drag = [e.clientX, e.clientY, drag[2] + Math.abs(dx) + Math.abs(dy)];
    druck('blick', '');
    wake();
  });
  canvas.addEventListener('pointerup', e => { if (drag && drag[2] < 5) melde(treffer(e)); drag = null; });
  canvas.addEventListener('pointercancel', () => { drag = null; });
  canvas.addEventListener('wheel', e => { if (!host.closest('dialog') && !e.ctrlKey) return; e.preventDefault(); zoomen(Math.exp(-e.deltaY / 400)); }, {passive: false});
  canvas.addEventListener('keydown', e => {
    const q = {ArrowLeft: [-.15, 0], ArrowRight: [.15, 0], ArrowUp: [0, .1], ArrowDown: [0, -.1]}[e.key];
    if (q) { yaw += q[0]; pitch = Math.max(-1.3, Math.min(1.3, pitch + q[1])); }
    else if (e.key === '+' || e.key === '-') zoomen(e.key === '+' ? 1.2 : .84);
    else return;
    e.preventDefault(); e.stopPropagation(); wake();
  });
  new ResizeObserver(wake).observe(frame);
  druck('k', 0); druck('blick', 'vorn'); druck('licht', 'aus');
  wake();
  return {
    stelle: v => stelle(v, 0), blick(a, b) { yaw = a; pitch = b; wake(); }, wechsel(v) { k = 0; wechsel = v; wake(); },
    licht(v) { licht = v; hell = v === 'aus' ? 0 : 1; druck('licht', v); wake(); }, melde: id => melde(id ? von(id) : null),
  };
};
