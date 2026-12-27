/* Seite des virtuellen Nachtlichts: fragt die Lampe laufend nach ihrem Stand. */
(() => {
  'use strict';
  const $ = s => document.querySelector(s), $$ = s => [...document.querySelectorAll(s)];
  const show = window.zimmer($('.room'), $('.room canvas'));
  const act = body => fetch('/api/do', {method: 'POST', headers: {'content-type': 'application/json'}, body: JSON.stringify(body)});
  const fmt = o => { const f = new Intl.DateTimeFormat('de-DE', o); return t => f.format(new Date(t * 1000)); };
  const hm = fmt({hour: '2-digit', minute: '2-digit'}), hms = fmt({hour: '2-digit', minute: '2-digit', second: '2-digit'});
  const long = fmt({weekday: 'short', hour: '2-digit', minute: '2-digit', second: '2-digit'}), dayHm = fmt({weekday: 'short', hour: '2-digit', minute: '2-digit'});
  const set = (el, text) => { if (el.textContent !== text) el.textContent = text; };
  const NAMES = {aus: '', rot: 'Rot', dunkel: 'Dunkel', uebergang: '', gruen: 'Grün', eigen: 'Eigen'};
  let last = null, bar = '', log = '', qr = '';

  function plan(s) {
    // von gestern bzw. heute 12 Uhr an 48 Stunden
    const now = s.time ? s.time.now : (s.clock ?? Date.now() / 1000), noon = new Date(now * 1000);
    if (noon.getHours() < 12) noon.setDate(noon.getDate() - 1);
    noon.setHours(12, 0, 0, 0);
    const from = noon / 1000, to = from + 48 * 3600, x = t => Math.max(0, Math.min(100, (t - from) / (to - from) * 100));
    $('#mark').style.left = x(now) + '%';
    const p = s.plan, key = from + JSON.stringify(p);
    if (key === bar) return;
    bar = key;
    $('#bar').replaceChildren(...(p ? p.steps : []).map((st, i) => {
      const end = p.steps[i + 1]?.at ?? p.expires, el = document.createElement('i'), a = x(st.at), b = x(Math.min(end, p.expires));
      el.className = st.kind; el.style.left = a + '%'; el.style.width = b - a + '%';
      if (st.kind === 'eigen') { const c = st.look.colors; el.style.background = c.length > 1 ? `linear-gradient(90deg,${c.join()})` : c[0]; }
      if (b - a > 7) el.textContent = NAMES[st.kind];
      el.title = `${dayHm(st.at)} ${st.kind}`;
      return el;
    }).filter(el => el.style.width !== '0%'));
    $('#ticks').replaceChildren(...[...Array(8)].map((_, i) => { const el = document.createElement('span'), t = from + i * 6 * 3600; el.textContent = hm(t).slice(0, 2); el.style.left = x(t) + '%'; return el; }));
    set($('#plan'), p ? `Nummer ${p.revision}, gilt bis ${dayHm(p.expires)}. Danach bleibt sie dunkel.` : 'Noch keiner gespeichert.');
  }

  function render(s) {
    last = s;
    const now = s.time ? s.time.now : (s.clock ?? Date.now() / 1000), d = new Date(now * 1000);
    show(s.leds, s.place, d.getHours() + d.getMinutes() / 60);
    set($('#text'), s.text.charAt(0).toUpperCase() + s.text.slice(1));
    set($('#sub'), s.power ? `Uhr der Lampe: ${s.clock === null ? 'unbekannt' : hms(s.clock)}, etwa ${s.milliamps} mA` : '');
    $('#time').hidden = !s.time;
    if (s.time) { set($('#now'), long(now)); $$('[data-speed]').forEach(b => b.setAttribute('aria-pressed', String(+b.dataset.speed === s.time.speed))); }
    $('#next').disabled = !s.plan;
    $('#app').hidden = !s.app_code; set($('#app-code'), s.app_code ?? '');
    $('#pair').hidden = !s.qr;
    if (s.qr && s.qr.path !== qr) {
      qr = s.qr.path;
      $('#qr').setAttribute('viewBox', `-3 -3 ${s.qr.size + 6} ${s.qr.size + 6}`);
      $('#qr').innerHTML = `<path d="${qr}" fill="#000"/>`;
      set($('#code'), s.code); $('#link').href = s.link;
    }
    plan(s);
    $('#wlan').checked = s.wlan; $('#power').checked = s.power;
    set($('#radio'), !s.power ? '' : !s.wlan ? 'Aus: Sie folgt ihrem gespeicherten Plan.' : s.trouble ?? (s.heard === null ? 'Fragt …' : 'Mit dem Cassetto verbunden.'));
    $$('[data-heat]').forEach(b => b.setAttribute('aria-pressed', String(b.dataset.heat === s.heat)));
    const text = JSON.stringify(s.log);
    if (text !== log) {
      log = text;
      $('#log').replaceChildren(...s.log.slice().reverse().map(l => {
        const li = document.createElement('li'), t = document.createElement('time');
        t.textContent = l.at === null ? '??:??:??' : hms(l.at); li.append(t, l.text); return li;
      }));
    }
  }

  async function loop() {
    try { render(await (await fetch('/api/state')).json()); } catch { set($('#text'), 'Das Programm läuft nicht mehr.'); set($('#sub'), ''); }
    setTimeout(loop, 40);
  }

  $('#wlan').addEventListener('change', e => act({wlan: e.target.checked}));
  $('#power').addEventListener('change', e => act({power: e.target.checked}));
  $('#reset').addEventListener('click', () => act('reset'));
  $$('[data-heat]').forEach(b => b.addEventListener('click', () => act({heat: b.dataset.heat})));
  $$('[data-speed]').forEach(b => b.addEventListener('click', () => act({speed: +b.dataset.speed})));
  // drei Sekunden vorher, so sieht man das Überblenden
  $('#next').addEventListener('click', () => {
    const {now, speed} = last.time, to = last.plan.steps.map(s => s.at - 3 * speed).find(t => t > now + speed);
    if (to) act({jump: to});
  });
  $('#jump').addEventListener('submit', e => {
    e.preventDefault();
    const [h, m] = e.target.elements[0].value.split(':').map(Number), d = new Date(last.time.now * 1000);
    d.setHours(h, m, 0, 0);
    if (d / 1000 <= last.time.now) d.setDate(d.getDate() + 1);
    act({jump: d / 1000});
  });
  loop();
})();
