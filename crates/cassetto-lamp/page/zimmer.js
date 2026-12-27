/* Kinderzimmer mit Steckdose und Kugel. Wie auf der Seite „Ausprobieren“
   (hardware/nachtlicht/anleitung/zimmer.js), aber die Kugel zeigt die 25 LEDs der
   Lampe, wie sie wirklich angesteuert werden. Maße in mm, Z zeigt ins Zimmer. */
window.zimmer = (box, canvas) => {
  'use strict';
  const T = window.THREE, LEDS = 25, MITTE = -9, TAU = Math.PI * 2;
  let renderer;
  try { renderer = new T.WebGLRenderer({canvas, antialias: true}); } catch { return () => {}; }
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
  const put = (m, x, y, z, rx = 0) => { m.position.set(x, y, z); m.rotation.x = rx; scene.add(m); };
  const cream = mat('#efe7d6', .35);
  put(new T.Mesh(new T.PlaneGeometry(2400, 1800), mat('#e6d8c4', .95)), 0, 0, -10);
  put(slab(80.7, 151.8, 11.4, 6, cream, [[35.5, 56], [-35.5, 56]]), 0, 35.5, -10);
  put(slab(55, 55, 9, 1, cream), 0, 71, -8, -.045);
  put(slab(55, 55, 8, 1, cream), 0, 0, -9);
  put(new T.Mesh(new T.BoxGeometry(70, 1800, 26), mat('#f4f0e8', .5)), -138, 0, 0);
  const hemi = new T.HemisphereLight('#dfe6ff', '#6b5a4a', 1), sun = new T.DirectionalLight('#fff4e0', 1);
  sun.position.set(-260, 380, 520); scene.add(hemi, sun);
  const lights = [[0, MITTE, 34], [0, MITTE, 185]].map(p => { const l = new T.PointLight('#fff', 0, 0, 1.6); l.position.set(...p); scene.add(l); return l; });
  const halo = (() => {
    const c = document.createElement('canvas'); c.width = c.height = 256;
    const g = c.getContext('2d'), f = g.createRadialGradient(128, 128, 20, 128, 128, 128);
    f.addColorStop(0, 'rgba(255,255,255,.55)'); f.addColorStop(.35, 'rgba(255,255,255,.2)'); f.addColorStop(1, 'rgba(255,255,255,0)');
    g.fillStyle = f; g.fillRect(0, 0, 256, 256);
    const s = new T.Sprite(new T.SpriteMaterial({map: new T.CanvasTexture(c), blending: T.AdditiveBlending, depthTest: false, depthWrite: false, transparent: true}));
    s.position.set(0, MITTE, 30); s.scale.setScalar(300); scene.add(s); return s;
  })();
  // Die Haube streut: Jeder Punkt sieht die LEDs in seiner Nähe
  const uni = {uLed: {value: Array.from({length: LEDS}, () => new T.Vector3())}, uOrt: {value: Array.from({length: LEDS}, () => new T.Vector3())}};
  const glow = new T.MeshStandardMaterial({color: '#f3eee2', roughness: .5, emissive: '#fff', side: T.DoubleSide, clippingPlanes: [new T.Plane(new T.Vector3(0, 0, 1), -2.2)]});
  glow.onBeforeCompile = s => {
    Object.assign(s.uniforms, uni);
    s.vertexShader = s.vertexShader.replace('#include <common>', '#include <common>\nvarying vec3 vOrt;').replace('#include <begin_vertex>', '#include <begin_vertex>\nvOrt=position;');
    s.fragmentShader = s.fragmentShader.replace('#include <common>', `#include <common>\nvarying vec3 vOrt;uniform vec3 uLed[${LEDS}];uniform vec3 uOrt[${LEDS}];`)
      .replace('#include <emissivemap_fragment>', `
        vec3 sum=vec3(0.);float n=0.;
        for(int i=0;i<${LEDS};i++){vec3 d=vOrt-uOrt[i];float w=exp(-dot(d,d)/700.);sum+=w*uLed[i];n+=w;}
        float ndv=clamp(dot(normalize(normal),normalize(vViewPosition)),0.,1.);
        totalEmissiveRadiance=sum/n*1.55*(.5+.62*pow(ndv,.7));`);
  };
  scene.add(new T.Mesh(new T.SphereGeometry(48, 96, 64).translate(0, MITTE, 30), glow));

  let yaw = .32, pitch = .1, drag = null, amb = null;
  canvas.addEventListener('pointerdown', e => { drag = [e.clientX, e.clientY]; canvas.setPointerCapture(e.pointerId); });
  canvas.addEventListener('pointermove', e => {
    if (!drag) return;
    yaw = Math.max(-1.15, Math.min(1.15, yaw + (drag[0] - e.clientX) / 200));
    if (e.pointerType !== 'touch') pitch = Math.max(-.25, Math.min(.7, pitch + (e.clientY - drag[1]) / 260));
    drag = [e.clientX, e.clientY];
  });
  for (const n of ['pointerup', 'pointercancel']) canvas.addEventListener(n, () => { drag = null; });

  // Tageslicht im Winter: hell ab 9, dunkel ab 17 Uhr 30
  const day = h => .07 + .75 * Math.max(0, Math.min(1, (h - 7.5) / 1.5, (17.5 - h) / 1.5));
  // Der Bildschirm zeigt dunkle Stufen kaum, deshalb etwas angehoben
  const sicht = p => .2 * Math.min(1, p / .06) + .8 * p;

  return (leds, place, hour) => {
    const max = Math.max(1e-6, ...leds.flat()), k = sicht(max ** (1 / 2.2)) * 1.1 / max, mean = [0, 0, 0];
    leds.forEach((c, i) => {
      uni.uLed.value[i].set(...c).multiplyScalar(k);
      const ring = i < 18, r = ring ? 30 : 19, a = place[i] * TAU;
      uni.uOrt.value[i].set(r * Math.sin(a), MITTE + r * Math.cos(a), ring ? 26 : 46);
      c.forEach((v, j) => { mean[j] += v * k / LEDS; });
    });
    const d = day(hour);
    amb = amb === null ? d : amb + (d - amb) * .15;
    hemi.intensity = 1.9 * amb; sun.intensity = 2.1 * amb;
    lights.forEach((l, i) => { l.color.setRGB(...mean, T.LinearSRGBColorSpace); l.intensity = [3000, 500][i]; });
    halo.material.color.setRGB(...mean, T.LinearSRGBColorSpace); halo.material.opacity = .42;
    const w = box.clientWidth, h = box.clientHeight;
    if (!w || !h) return;
    renderer.setSize(w, h, false); camera.aspect = w / h;
    const f = 455 * Math.max(1, 1.12 / camera.aspect), y = 18;
    camera.position.set(f * Math.sin(yaw) * Math.cos(pitch), y + f * Math.sin(pitch), 20 + f * Math.cos(yaw) * Math.cos(pitch));
    camera.lookAt(0, y, 14); camera.updateProjectionMatrix();
    renderer.render(scene, camera);
  };
};
