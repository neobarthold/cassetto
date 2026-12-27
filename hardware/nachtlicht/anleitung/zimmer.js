/* Nachtlicht · Seite „Ausprobieren“: ein Kinderzimmer und eine Nacht im Zeitraffer.
   Zeiten wie `window` in crates/cassetto-library/src/wake.rs, Bewegungen wie `Scene::frame` in
   crates/cassetto-core/src/strip.rs, Stufen wie in light.rs. Maße in mm, Steckachse = (0,0), Z zeigt ins Zimmer. */
window.nachtlichtZimmer = () => {
  'use strict';
  const T = window.THREE, seite = document.getElementById('ausprobieren'), box = seite.querySelector('.zimmer'), canvas = box.querySelector('canvas');
  const $ = s => seite.querySelector(s), $$ = s => [...seite.querySelectorAll(s)];
  const calm = matchMedia('(prefers-reduced-motion: reduce)'), TAU = Math.PI * 2;

  // ---------------------------------------------------------------- Regeln
  const VON = 18 * 60, BIS = 33 * 60, UEBERGANG = 5;                      // Minuten ab Mitternacht des Vorabends
  const ROUTER = [23 * 60, 30 * 60], AUSFALL = [26 * 60, 26 * 60 + 10];   // WLAN 23 bis 6 Uhr aus, Strom 2:00 bis 2:10 weg
  const NACHT = [5, 10, 20], MORGEN = [20, 40, 80];                       // Prozent je Stufe, siehe light.rs
  const st = {t: 19 * 60, folgt: true, nachtrot: true, stufe: 1, rot: 19 * 60 + 30, auf: 31 * 60, gruen: 60, heute: false, router: false, ausfall: false,
    eigen: true, abend: 18 * 60 + 30, effekt: 'ruhig', farbe: '#ffac5a', hell: 40, tempo: 6};
  const uhr = m => String(Math.floor(m / 60) % 24).padStart(2, '0') + ':' + String(Math.floor(m) % 60).padStart(2, '0');
  const zeit = v => { const [h, m] = v.split(':').map(Number); return h * 60 + m + (h < 12 ? 1440 : 0); };

  // Was die Lampe zur Minute t zeigt: art, dazu ein Satz für die Eltern
  function lage(t) {
    if (st.ausfall && t >= AUSFALL[0]) {
      if (t < AUSFALL[1]) return {art: 'aus', text: 'Stromausfall. Die Lampe ist aus.'};
      const wieder = st.router && AUSFALL[1] < ROUTER[1] ? ROUTER[1] + 2 : AUSFALL[1] + 2;
      if (t < wieder) return {art: 'aus', text: 'Der Strom ist wieder da, die Uhrzeit noch nicht sicher. Die Lampe bleibt dunkel, damit sie nie falsch grün wird.'};
    }
    const offline = st.router && t >= ROUTER[0] && t < ROUTER[1], dazu = offline ? ' Das WLAN ist aus, die Lampe folgt ihrem gespeicherten Plan.' : '';
    if (st.folgt && !st.heute) {
      if (t >= st.rot && t < st.auf) return st.nachtrot ? {art: 'rot', text: 'Rot: noch liegen bleiben.' + dazu} : {art: 'aus', text: 'Rot ist abgeschaltet: dunkel bis zum Aufstehen.' + dazu};
      if (t >= st.auf && t < st.auf + UEBERGANG) return {art: 'uebergang', mix: (t - st.auf) / UEBERGANG, text: (st.nachtrot ? 'Rot blendet in fünf Minuten zu Grün.' : 'Grün blendet in fünf Minuten auf, ohne vorher rot zu werden.') + dazu};
      if (t >= st.auf && t < st.auf + st.gruen) return {art: 'gruen', text: 'Grün atmet: aufstehen.' + dazu};
    }
    // „Heute aus“ streicht nur Rot und Grün. Das eigene Licht endet trotzdem, wenn die Nacht beginnt
    const ende = st.folgt ? st.rot : 22 * 60;
    if (st.eigen && t >= st.abend && t < ende) return {art: 'eigen', text: (st.folgt ? 'Eigenes Licht, bis die Nacht beginnt.' : 'Eigenes Licht bis 22 Uhr.') + dazu};
    return {art: 'aus', text: st.heute && st.folgt && t >= st.rot ? 'Heute aus: Rot und Grün fallen für diese Nacht weg.' : 'Aus.'};
  }

  // ---------------------------------------------------------------- Licht
  const linear = h => [1, 3, 5].map(i => (parseInt(h.slice(i, i + 2), 16) / 255) ** 2.2);
  const puls = p => .03 + .97 * (.5 + .5 * Math.cos(TAU * p)) ** 2.2;
  const WECHSEL = ['#ffac5a', '#ff7b00', '#ba00ff', '#0000ff'].map(linear);
  const sicht = p => .2 + .8 * p / 100;           // Bildschirm: dunkle Stufen etwas angehoben, sonst sieht man sie nicht
  function light(s) {
    const still = (rgb, v) => ({rgb, v, mode: 0, pass: 0}), l = lage(st.t);
    if (l.art === 'aus') return still([1, 1, 1], 0);
    if (l.art === 'rot') return still([1, .006, 0], sicht(NACHT[st.stufe]) * 1.3);
    if (l.art === 'uebergang') {  // wie light.rs: jede Farbe für sich, Prozent mal Anteil, dann Gamma 2,2
      const r = st.nachtrot ? sicht(NACHT[st.stufe]) * 1.3 * (1 - l.mix) ** 2.2 : 0, g = sicht(MORGEN[st.stufe]) * .85 * l.mix ** 2.2;
      return still([r, g + .006 * r, .04 * g], 1);
    }
    if (l.art === 'gruen') return still([0, 1, .04], sicht(MORGEN[st.stufe]) * .85 * (calm.matches ? 1 : puls(s / 6)));
    const v = sicht(st.hell), pass = calm.matches ? 0 : s / st.tempo, rgb = linear(st.farbe);
    if (st.effekt === 'puls') return still(rgb, v * puls(pass));
    if (st.effekt === 'wechsel') {
      const i = Math.floor(pass), k = Math.max(0, (pass % 1) * 2 - 1), a = WECHSEL[i % 4], b = WECHSEL[(i + 1) % 4];
      return still(a.map((c, j) => c + (b[j] - c) * k), v);
    }
    if (st.effekt === 'lauf') return {rgb, v, mode: 1, pass};
    if (st.effekt === 'regenbogen') return {rgb: [.7, .6, .7], v, mode: 2, pass};
    return still(rgb, v);
  }

  // ---------------------------------------------------------------- Bedienung
  const regler = $('.z-zeit'), spiel = $('.z-spiel'), leiste = $('.z-leiste'), satz = $('.z-satz'), uhrzeit = $('.z-uhr');
  let laeuft = false, wake = () => {};
  function balken() {
    const w = t => (Math.min(BIS, Math.max(VON, t)) - VON) / (BIS - VON) * 100, teile = [];
    let von = VON, art = lage(VON).art;
    for (let t = VON + 1; t <= BIS; t++) { const a = t < BIS ? lage(t).art : ''; if (a !== art) { teile.push([art, von, t]); von = t; art = a; } }
    leiste.innerHTML = teile.map(([a, p, q]) => `<i class="${a}" style="left:${w(p)}%;width:${w(q) - w(p)}%"></i>`).join('') + (st.router ? `<i class="funk" style="left:${w(ROUTER[0])}%;width:${w(ROUTER[1]) - w(ROUTER[0])}%"><span>WLAN aus</span></i>` : '');
  }
  function show() {
    const l = lage(st.t);
    satz.textContent = l.text; uhrzeit.textContent = uhr(st.t); regler.value = st.t; regler.setAttribute('aria-valuetext', uhr(st.t) + ', ' + l.text);
    spiel.textContent = laeuft ? '❚❚' : '▶'; spiel.setAttribute('aria-label', laeuft ? 'Anhalten' : 'Nacht abspielen');
  }
  function zeige() {
    for (const [n, w] of [['stufe', st.stufe], ['effekt', st.effekt], ['farbe', st.farbe]]) $$(`[data-${n}]`).forEach(b => b.setAttribute('aria-pressed', String(b.dataset[n] === String(w))));
    $$('[data-schalter]').forEach(b => b.setAttribute('aria-checked', String(st[b.dataset.schalter])));
    $('.z-farben').hidden = st.effekt === 'regenbogen' || st.effekt === 'wechsel';
    $('[name=tempo]').closest('label').hidden = st.effekt === 'ruhig';
    $('[name=hell]').nextElementSibling.value = st.hell + ' %'; $('[name=tempo]').nextElementSibling.value = st.tempo + ' s';
    $('.z-eigen').hidden = !st.eigen;
    balken(); show(); wake();
  }
  const anhalten = () => { laeuft = false; show(); };
  regler.addEventListener('input', () => { laeuft = false; st.t = +regler.value; show(); wake(); });
  spiel.addEventListener('click', () => { laeuft = !laeuft; if (laeuft && st.t >= BIS - 1) st.t = VON; show(); wake(); });
  $$('[data-sprung]').forEach(b => b.addEventListener('click', () => { laeuft = false; st.t = {tag: BIS - 5, abend: Math.max(VON, Math.min(st.rot - 5, st.abend + 20)), rot: Math.min(Math.max(st.rot + 5, 22 * 60), st.auf - 5), uebergang: st.auf + 2.5, gruen: st.auf + 15}[b.dataset.sprung]; show(); wake(); }));
  // Beim Einstellen in die passende Zeit springen, damit man die Wirkung sofort sieht
  const hin = art => { if (lage(st.t).art !== art) { const t = {eigen: st.abend + 5, rot: st.rot + 60, gruen: st.auf + 15}[art]; if (lage(t).art === art) st.t = t; } anhalten(); };
  $$('[data-stufe]').forEach(b => b.addEventListener('click', () => { st.stufe = +b.dataset.stufe; if (lage(st.t).art !== 'gruen') hin('rot'); zeige(); }));
  $$('[data-effekt]').forEach(b => b.addEventListener('click', () => { st.effekt = b.dataset.effekt; hin('eigen'); zeige(); }));
  $$('[data-farbe]').forEach(b => b.addEventListener('click', () => { st.farbe = b.dataset.farbe; hin('eigen'); zeige(); }));
  for (const n of ['hell', 'tempo']) $(`[name=${n}]`).addEventListener('input', e => { st[n] = +e.target.value; hin('eigen'); zeige(); });
  $$('[data-schalter]').forEach(b => b.addEventListener('click', () => { st[b.dataset.schalter] = !st[b.dataset.schalter]; zeige(); }));
  // Die Leiste zeigt 18 bis 9 Uhr. Was nicht hineinpasst, wird nicht übernommen, und das Feld springt zurück
  const fehler = $('.z-fehler');
  for (const n of ['rot', 'auf']) $(`[name=${n}]`).addEventListener('change', e => {
    const w = e.target.value ? zeit(e.target.value) : NaN, neu = {rot: st.rot, auf: st.auf, [n]: w};
    const gut = neu.rot >= VON && neu.auf >= neu.rot + 60 && neu.auf <= BIS - st.gruen;
    fehler.textContent = gut ? '' : 'Geht hier nicht: Die Nacht beginnt ab 18 Uhr, Aufstehen ist mindestens eine Stunde später und spätestens um 8 Uhr.';
    if (gut) { st[n] = w; zeige(); } else e.target.value = uhr(st[n]);
  });
  zeige();

  // ---------------------------------------------------------------- Zimmer
  let renderer;
  try { renderer = new T.WebGLRenderer({canvas, antialias: true, preserveDrawingBuffer: true}); } catch { box.classList.add('ohne'); return {stop() {}, start() {}}; }
  renderer.setPixelRatio(Math.min(2, devicePixelRatio || 1));
  renderer.localClippingEnabled = true;
  renderer.toneMapping = T.ACESFilmicToneMapping;
  const scene = new T.Scene(), camera = new T.PerspectiveCamera(30, 1, 10, 3000);
  const mat = (color, roughness = .8) => new T.MeshStandardMaterial({color, roughness});
  const slab = (w, h, d, r, m, holes = []) => {
    const s = new T.Shape(), rr = (p, x, y, w, h, r) => { p.moveTo(x + r, y); p.lineTo(x + w - r, y); p.quadraticCurveTo(x + w, y, x + w, y + r); p.lineTo(x + w, y + h - r); p.quadraticCurveTo(x + w, y + h, x + w - r, y + h); p.lineTo(x + r, y + h); p.quadraticCurveTo(x, y + h, x, y + h - r); p.lineTo(x, y + r); p.quadraticCurveTo(x, y, x + r, y); };
    rr(s, -w / 2, -h / 2, w, h, r);
    for (const [y, a] of holes) { const p = new T.Path(); rr(p, -a / 2, y - a / 2, a, a, 1); s.holes.push(p); }
    return new T.Mesh(new T.ExtrudeGeometry(s, {depth: d - 2, bevelEnabled: true, bevelThickness: 2, bevelSize: 2, bevelOffset: -2, bevelSegments: 4, curveSegments: 6}), m);
  };
  const wall = new T.Group(); scene.add(wall);
  const put = (g, m, x, y, z, rx = 0) => { m.position.set(x, y, z); m.rotation.x = rx; g.add(m); return m; };
  const cream = mat('#efe7d6', .35);
  put(wall, new T.Mesh(new T.PlaneGeometry(1800, 1400), mat('#e6d8c4', .95)), 0, 0, -10);
  put(wall, slab(80.7, 151.8, 11.4, 6, cream, [[35.5, 56], [-35.5, 56]]), 0, 35.5, -10);
  put(wall, slab(55, 55, 9, 1, cream), 0, 71, -8, -.045);
  put(wall, slab(55, 55, 8, 1, cream), 0, 0, -9);
  put(wall, new T.Mesh(new T.BoxGeometry(70, 1400, 26), mat('#f4f0e8', .5)), -138, 0, 0);
  const hemi = new T.HemisphereLight('#dfe6ff', '#6b5a4a', 1), sun = new T.DirectionalLight('#fff4e0', 1);
  sun.position.set(-260, 380, 520); scene.add(hemi, sun);
  const lamps = [[0, -9, 34], [0, -9, 185]].map(p => { const l = new T.PointLight('#fff', 0, 0, 1.6); l.position.set(...p); scene.add(l); return l; });
  const halo = (() => {
    const c = document.createElement('canvas'); c.width = c.height = 256; const g = c.getContext('2d'), f = g.createRadialGradient(128, 128, 20, 128, 128, 128);
    f.addColorStop(0, 'rgba(255,255,255,.55)'); f.addColorStop(.35, 'rgba(255,255,255,.2)'); f.addColorStop(1, 'rgba(255,255,255,0)');
    g.fillStyle = f; g.fillRect(0, 0, 256, 256);
    const s = new T.Sprite(new T.SpriteMaterial({map: new T.CanvasTexture(c), blending: T.AdditiveBlending, depthTest: false, depthWrite: false, transparent: true}));
    s.position.set(0, -9, 32); s.scale.setScalar(300); scene.add(s); return s;
  })();
  const uni = {uPass: {value: 0}, uMode: {value: 0}, uMid: {value: new T.Vector2(0, -9)}};
  const glow = new T.MeshStandardMaterial({color: '#f3eee2', roughness: .5, emissive: '#fff', side: T.DoubleSide, clippingPlanes: [new T.Plane(new T.Vector3(0, 0, 1), -2.2)]});
  glow.onBeforeCompile = s => {
    Object.assign(s.uniforms, uni);
    s.vertexShader = s.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 vOrt;').replace('#include <begin_vertex>', '#include <begin_vertex>\nvOrt=position;');
    s.fragmentShader = s.fragmentShader.replace('#include <common>', '#include <common>\nvarying vec3 vOrt;uniform float uPass;uniform int uMode;uniform vec2 uMid;')
      .replace('#include <emissivemap_fragment>', `
        float ndv=clamp(dot(normalize(normal),normalize(vViewPosition)),0.,1.);
        float w=atan(vOrt.x-uMid.x,vOrt.y-uMid.y)/6.28318;
        if(uMode==1){float d=fract(w-uPass+.5)-.5;totalEmissiveRadiance*=.05+1.25*exp(-d*d*26.);}
        if(uMode==2){vec3 h=clamp(abs(fract(vec3(uPass+.125*(1.-cos(w*6.28318)))+vec3(0.,.6667,.3333))*6.-3.)-1.,0.,1.);totalEmissiveRadiance*=h*h*.85;}
        totalEmissiveRadiance*=.5+.62*pow(ndv,.7);`);
  };
  scene.add(new T.Mesh(new T.SphereGeometry(50, 96, 64).translate(0, -9, 32), glow));

  // ---------------------------------------------------------------- Bild
  let yaw = .32, pitch = .1, amb = null, drag = null, an = false, pending = 0, last = 0;
  // Tageslicht: abends bis 20 Uhr heller, morgens ab 6 Uhr
  const sonne = t => { const a = Math.max(0, 1 - Math.max(0, t - 18.5 * 60) / 80), b = Math.max(0, (t - 30 * 60) / 180); return .09 + .75 * Math.max(a * .75, Math.min(1, b)); };
  const c = new T.Color();
  function frame(now) {
    pending = 0;
    if (!an) return;
    const s = now / 1000, dt = Math.min(.1, s - last); last = s;
    // Sprünge an den Übergängen langsamer: fünf Minuten Rot zu Grün dauern sonst nur einen Wimpernschlag
    if (laeuft) { const u = lage(st.t).art === 'uebergang'; st.t = Math.min(BIS - .01, st.t + dt * (u ? 1.6 : 32)); if (st.t >= BIS - .02) laeuft = false; show(); }
    const l = light(s), day = sonne(st.t);
    amb = amb === null || calm.matches ? day : amb + (day - amb) * Math.min(1, dt * 5);
    hemi.intensity = 1.9 * amb; sun.intensity = 2.1 * amb; renderer.toneMappingExposure = 1.02;
    c.setRGB(...(l.mode === 2 ? [.75, .55, .8] : l.rgb), T.LinearSRGBColorSpace);
    glow.emissive.setRGB(...(l.mode === 2 ? [1, 1, 1] : l.rgb), T.LinearSRGBColorSpace); glow.emissiveIntensity = l.v * 1.55;
    uni.uMode.value = l.mode; uni.uPass.value = l.pass;
    lamps[0].color.copy(c); lamps[1].color.copy(c); lamps[0].intensity = l.v * 3000; lamps[1].intensity = l.v * 500;
    halo.material.color.copy(c); halo.material.opacity = l.v * .42;
    const w = box.clientWidth, h = box.clientHeight;
    if (w && h) {
      renderer.setSize(w, h, false); camera.aspect = w / h;
      const d = 455 * Math.max(1, 1.12 / camera.aspect), y = 18;
      camera.position.set(d * Math.sin(yaw) * Math.cos(pitch), y + d * Math.sin(pitch), 20 + d * Math.cos(yaw) * Math.cos(pitch));
      camera.lookAt(0, y, 14); camera.updateProjectionMatrix();
      renderer.render(scene, camera);
    }
    const art = lage(st.t).art, bewegt = art === 'gruen' || (art === 'eigen' && st.effekt !== 'ruhig');
    if (laeuft || (bewegt && !calm.matches) || Math.abs(day - amb) > .002 || drag) wake();
  }
  wake = () => { if (!pending && an) pending = requestAnimationFrame(frame); };
  new ResizeObserver(() => wake()).observe(box);
  const turn = (dx, dy) => { yaw = Math.max(-1.15, Math.min(1.15, yaw + dx)); pitch = Math.max(-.25, Math.min(.7, pitch + dy)); wake(); };
  canvas.addEventListener('pointerdown', e => { drag = [e.clientX, e.clientY]; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener('pointermove', e => { if (!drag) return; turn((drag[0] - e.clientX) / 200, e.pointerType === 'touch' ? 0 : (e.clientY - drag[1]) / 260); drag = [e.clientX, e.clientY]; });
  for (const n of ['pointerup', 'pointercancel']) canvas.addEventListener(n, () => { drag = null; });
  canvas.addEventListener('keydown', e => { const k = {ArrowLeft: [-.12, 0], ArrowRight: [.12, 0], ArrowUp: [0, .08], ArrowDown: [0, -.08]}[e.key]; if (k) { e.preventDefault(); e.stopPropagation(); turn(...k); } });
  return {
    start() { an = true; amb = null; wake(); }, stop() { an = false; if (laeuft) anhalten(); },
    set(p) { Object.assign(st, p); amb = null; zeige(); }, lage, st,
  };
};
