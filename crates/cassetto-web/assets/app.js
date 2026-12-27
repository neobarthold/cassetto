// Cassetto Eltern-App. Ohne Build-Schritt, ohne Bibliotheken.
// Tabs Figuren / Suchen / Gerät wie im Prototyp (docs/prototyp.html).

const $ = (s, el = document) => el.querySelector(s);
const $$ = (s, el = document) => [...el.querySelectorAll(s)];
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c]);
const color = (c) => (/^#[0-9a-f]{6}$/i.test(c) ? c : '#888888');

const TITLES = { pair: 'Verbinden', figs: 'Figuren', search: 'Suchen', dev: 'Gerät' };

// Home-Bildschirm: `navigator.standalone` gibt es nur in Safari auf iPhone/iPad
// (false im Browser, true in der App vom Home-Bildschirm). Die App hat eigene
// Cookies, muss also einmal selbst gekoppelt werden; darum der Tipp schon beim
// Verbinden und, ausblendbar, über den Figuren.
const A2HS_KEY = 'cassetto.a2hs.dismissed';
const iosBrowser = navigator.standalone === false;
function a2hsDismissed() {
  try {
    return localStorage.getItem(A2HS_KEY) === '1';
  } catch {
    return false;
  }
}
function a2hsCard() {
  if (!iosBrowser || a2hsDismissed()) return '';
  return `<div class="a2hs" id="a2hs"><button class="x" type="button" id="a2hs-x" aria-label="Tipp ausblenden">×</button><b>Cassetto als App</b>Teilen <span class="share" aria-label="Teilen-Symbol"></span> (bei neuem iOS im Menü unten links) → „Zum Home-Bildschirm“. In der App danach einmal neu verbinden.</div>`;
}
function bindA2hs() {
  $('#a2hs-x')?.addEventListener('click', () => {
    try {
      localStorage.setItem(A2HS_KEY, '1');
    } catch {
      /* privates Fenster: nur für diesmal ausblenden */
    }
    $('#a2hs')?.remove();
  });
}
$('#a2hs-pair').hidden = !iosBrowser;
// figView: Unterseite im Tab „Figuren“ (`sleep` = Einschlafhörbücher)
const st = { tab: 'figs', figView: null, lib: null, sleep: null, source: { kind: 'spotify', label: 'Spotify' }, searchSeq: 0, updatePoll: null, sheetSeq: 0, lampEdits: 0 };

// ---------------------------------------------------------------- Netz

class ApiError extends Error {
  constructor(status, body) {
    super(limitText(body?.retry_at) || body?.error || `Fehler ${status}`);
    this.status = status;
    this.code = body?.code;
    this.retryAt = body?.retry_at;
  }
}

// Spotify-Grenze: Uhrzeit (auf dem Handy), ab der es wieder geht
function limitText(retryAt) {
  if (!retryAt) return '';
  return `Spotify-Grenze erreicht, Import wieder ab ${aboutTime(retryAt)}`;
}

// „ca. 14:30 Uhr“ bzw. „ca. morgen 08:10 Uhr“ (Unix-Zeit, Uhr des Handys)
function aboutTime(t) {
  const d = new Date(t * 1000);
  const time = d.toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
  const day = d.toDateString() === new Date().toDateString() ? '' : ' morgen';
  return `ca.${day} ${time} Uhr`;
}

async function api(method, path, body) {
  let r;
  try {
    r = await fetch(path, {
      method,
      credentials: 'same-origin',
      headers: body ? { 'Content-Type': 'application/json' } : {},
      body: body ? JSON.stringify(body) : undefined,
    });
  } catch (e) {
    setOnline(false);
    throw new ApiError(0, { error: 'Cassetto ist gerade nicht erreichbar', code: 'offline' });
  }
  setOnline(true);
  let data = null;
  try { data = await r.json(); } catch { /* leer */ }
  if (r.status === 401 && data?.code === 'unpaired') {
    showPair();
    throw new ApiError(401, data);
  }
  if (!r.ok) throw new ApiError(r.status, data);
  return data;
}

function setOnline(on) {
  const o = $('#online');
  o.classList.toggle('off', !on);
  o.textContent = on ? 'Online' : 'Offline';
}

let toastT;
function toast(t) {
  const p = $('#ptoast');
  p.textContent = t;
  p.hidden = false;
  clearTimeout(toastT);
  toastT = setTimeout(() => (p.hidden = true), 2800);
}

// Verlauf mit Kürzel; hat die Figur ein Bild (`image`, nur eigene Adressen
// `/api/…`), liegt es darüber. Lädt es nicht, verschwindet es wieder (siehe
// unten) und Verlauf mit Kürzel bleiben sichtbar statt einer leeren Fläche.
const avatar = (c, cls = '') => {
  const img = typeof c.image === 'string' && c.image.startsWith('/api/') ? `<img class="av-img" src="${esc(c.image)}" alt="">` : '';
  return `<span class="av ${cls}" style="--c1:${color(c.c1)};--c2:${color(c.c2)}">${esc(c.mono)}${img}</span>`;
};

// Bild einer Figur nicht ladbar (Datei fehlt, 404): Bild entfernen. `error`
// steigt nicht auf, deshalb in der Capture-Phase; Inline-`onerror` verbietet
// die Content-Security-Policy.
document.addEventListener(
  'error',
  (e) => {
    const t = e.target;
    if (t instanceof HTMLImageElement && t.classList.contains('av-img')) t.remove();
  },
  true,
);

// ---------------------------------------------------------------- Rahmen

function setTab(t) {
  st.tab = t;
  // Tab (auch „Figuren“ selbst) führt immer zurück zur Liste
  st.figView = null;
  clearTimeout(st.sleepT);
  clearTimeout(st.wakeT);
  clearTimeout(st.lampT);
  clearInterval(st.wakeMin);
  $$('[data-pt]').forEach((b) => b.classList.toggle('on', b.dataset.pt === t));
  ['pair', 'figs', 'search', 'dev'].forEach((x) => ($('#p-' + x).hidden = x !== t));
  setHead();
  $('#tabs').hidden = t === 'pair';
  try { sessionStorage.setItem('tab', t); } catch { /* egal */ }
  if (t === 'figs') loadLibrary();
  if (t === 'dev') loadDevice();
  if (t === 'search' && !$('#results').childElementCount) runSearch();
  if (t !== 'dev') stopUpdatePoll();
}

$$('[data-pt]').forEach((b) => b.addEventListener('click', () => setTab(b.dataset.pt)));

// Kopf: Titel des Tabs bzw. der Unterseite mit „‹ Figuren“ statt Cassetto-Name
function setHead() {
  const sub = st.tab === 'figs' && st.figView === 'sleep';
  $('#ptitle').textContent = sub ? 'Einschlafhörbücher' : TITLES[st.tab];
  $('#pback').hidden = !sub;
  $('#cassetto-name').hidden = sub;
}
$('#pback').addEventListener('click', () => setTab('figs'));

// ---------------------------------------------------------------- Kopplung

function showPair() {
  if (st.tab === 'pair') return;
  closeSheet();
  setTab('pair');
  requestCode();
}

// Ein Code gilt 2 min. Bleibt die Seite offen oder startet der Cassetto neu
// (z. B. nach einem Update), fragt sie beim Zurückkehren bzw. nach Ablauf
// selbst einen neuen an.
let codeAsked = 0;

async function requestCode(show = false) {
  const err = $('#pair-err');
  err.hidden = true;
  codeAsked = Date.now();
  try {
    await api('POST', '/api/pair/start', show ? { show: true } : undefined);
    // im iPhone-Browser nicht: die Tastatur würde den Home-Bildschirm-Tipp verdecken
    if (!show && !iosBrowser) $$('#code input')[0].focus();
  } catch (e) {
    err.textContent = e.message;
    err.hidden = false;
  }
}

const digits = $$('#code input');
digits.forEach((inp, i) => {
  inp.addEventListener('input', () => {
    const v = inp.value.replace(/\D/g, '');
    if (v.length > 1) {
      // eingefügt oder automatisch ausgefüllt: auf die Felder verteilen
      [...v.slice(0, 4)].forEach((d, k) => digits[k] && (digits[k].value = d));
      digits[Math.min(v.length, 4) - 1].focus();
    } else {
      inp.value = v;
      if (v && digits[i + 1]) digits[i + 1].focus();
    }
    const code = digits.map((d) => d.value).join('');
    $('#pair-go').disabled = code.length !== 4;
    if (code.length === 4) pair();
  });
  inp.addEventListener('keydown', (e) => {
    if (e.key === 'Backspace' && !inp.value && digits[i - 1]) digits[i - 1].focus();
  });
});

async function pair() {
  const code = digits.map((d) => d.value).join('');
  if (code.length !== 4) return;
  const btn = $('#pair-go');
  btn.disabled = true;
  const err = $('#pair-err');
  err.hidden = true;
  try {
    await api('POST', '/api/pair', { code });
    digits.forEach((d) => (d.value = ''));
    toast('Verbunden. Viel Spaß mit Cassetto!');
    start();
  } catch (e) {
    err.textContent = e.message;
    err.hidden = false;
    digits.forEach((d) => (d.value = ''));
    digits[0].focus();
    if (e.code === 'burned' || e.code === 'no_code') {
      // nach der Pause selbst einen neuen Code anfordern
      const wait = e.code === 'burned' ? 31000 : 0;
      setTimeout(() => st.tab === 'pair' && requestCode(), wait);
    }
  } finally {
    btn.disabled = true;
  }
}
$('#pair-go').addEventListener('click', pair);
$('#pair-new').addEventListener('click', () => requestCode(true));
// Seite lange offen: Code auffrischen, bevor er abläuft
setInterval(() => {
  if (st.tab === 'pair' && document.visibilityState === 'visible' && Date.now() - codeAsked > 110000) requestCode();
}, 5000);

// ---------------------------------------------------------------- Figuren

async function loadLibrary() {
  try {
    const d = await api('GET', '/api/library');
    st.lib = d;
    st.source = d.source;
    srcHint();
    // Unterseite offen (Import fertig o. Ä.): Daten neu, Ansicht bleibt
    if (st.figView !== 'sleep') renderFigs();
  } catch (e) {
    if (e.status !== 401) $('#p-figs').innerHTML = `<p class="err">${esc(e.message)}</p>`;
  }
}

function figSub(c) {
  const visible = c.episodes - c.hidden_episodes;
  const parts = [`${visible} ${visible === 1 ? 'Folge' : 'Folgen'}`];
  if (c.hidden) parts.push('ausgeblendet');
  else if (c.auto_follow) parts.push('neue kommen automatisch');
  if (c.hidden_episodes) parts.push(`${c.hidden_episodes} ausgeblendet`);
  return parts.join(' · ');
}

function renderFigs() {
  const list = st.lib?.characters || [];
  const ro = st.lib?.read_only;
  const rows = list
    .map(
      (c) => `<div class="prow tap${c.hidden ? ' muted' : ''}" data-id="${c.id}" role="button" tabindex="0">
      ${avatar(c)}
      <span class="tx"><b>${esc(c.name)}</b><span>${esc(figSub(c))}</span></span><span class="grip" aria-label="Verschieben">⋮⋮</span></div>`,
    )
    .join('');
  // ältere Version ohne Einschlafhörbücher: keine Zeile
  const n = st.lib?.sleep?.count;
  const sleepRow =
    n == null
      ? ''
      : `<div class="prow sleep tap" id="sleep-row" role="button" tabindex="0"><span class="av moon">${MOON}</span><span class="tx"><b>Einschlafhörbücher</b><span>${n ? `${n} ${n === 1 ? 'Hörbuch' : 'Hörbücher'}` : 'noch keine'} · nur abends</span></span><span class="chev" aria-hidden="true">›</span></div><div class="sec">Auf der Startseite</div>`;
  $('#p-figs').innerHTML =
    a2hsCard() +
    `<div class="jobs" id="jobs" ${st.jobsHtml ? '' : 'hidden'}>${st.jobsHtml || ''}</div>` +
    (ro ? `<p class="err">Diese Bibliothek stammt von einer neueren Cassetto-Version und ist nur lesbar.</p>` : '') +
    sleepRow +
    `<p class="hint">Die Reihenfolge hier ist die Reihenfolge auf dem Gerät.</p>` +
    (list.length ? `<div id="fig-list" style="display:grid;gap:10px">${rows}</div>` : `<div class="empty">Noch keine Figuren. Such dir unter „Suchen“ eine aus.</div>`) +
    `<button class="pbtn ghost block" type="button" id="add-fig">Figur hinzufügen</button>`;
  bindA2hs();
  const sr = $('#sleep-row');
  sr?.addEventListener('click', openSleep);
  sr?.addEventListener('keydown', (e) => e.key === 'Enter' && openSleep());
  $('#jobs').addEventListener('click', async (e) => {
    const b = e.target.closest('[data-job]');
    if (!b) return;
    b.disabled = true;
    try {
      await api('DELETE', `/api/jobs/${b.dataset.job}`);
      toast('Import abgebrochen');
    } catch (err) {
      toast(err.message);
    }
    loadJobs();
  });
  loadJobs();
  $('#add-fig').addEventListener('click', () => {
    setTab('search');
    $('#q').focus();
  });
  $$('#fig-list .prow').forEach((row) => {
    row.addEventListener('click', (e) => {
      if (e.target.closest('.grip')) return;
      openFigure(+row.dataset.id);
    });
    row.addEventListener('keydown', (e) => e.key === 'Enter' && openFigure(+row.dataset.id));
    enableDrag(row);
  });
}

// Laufende und wartende Importe über der Figuren-Liste. Alle 10 s neu,
// solange es welche gibt; ist einer fertig, die Bibliothek neu laden.
function jobText(j) {
  if (j.state === 'waiting') return `wartet auf Spotify, ${aboutTime(j.retry_at)}`;
  return j.total ? `wird übertragen (${j.done} von ${j.total})` : 'wird übertragen …';
}

async function loadJobs() {
  clearTimeout(st.jobsT);
  let d;
  try {
    d = await api('GET', '/api/jobs');
  } catch {
    return; // offline oder ältere Version ohne Aufträge-Liste
  }
  // Einschlafhörbücher zeigt ihre eigene Liste
  const jobs = (d.jobs || []).filter((j) => !j.sleep);
  const gone = (st.jobIds || []).some((id) => !jobs.some((j) => j.id === id));
  st.jobIds = jobs.map((j) => j.id);
  st.jobsHtml = jobs
    .map(
      (j) => `<div class="prow jobrow${j.state === 'waiting' ? ' wait' : ''}"><span class="jt"><b>${esc(j.name)}</b> · ${esc(jobText(j))}</span>${
        j.state === 'waiting' ? `<button class="pbtn ghost" type="button" data-job="${j.id}">Abbrechen</button>` : ''
      }</div>`,
    )
    .join('');
  const box = $('#jobs');
  if (box) {
    box.innerHTML = st.jobsHtml;
    box.hidden = !jobs.length;
  }
  if (gone) return loadLibrary();
  if (jobs.length && st.tab === 'figs' && st.figView !== 'sleep') st.jobsT = setTimeout(loadJobs, 10000);
}

// Verschieben am Griff (Touch und Maus). Bewegungen auf window hören: Beim
// Umhängen im DOM kann die Zeiger-Bindung an den Griff verloren gehen.
function enableDrag(row, save = saveOrder) {
  const grip = $('.grip', row);
  grip.addEventListener('pointerdown', (e) => {
    e.preventDefault();
    let lastY = e.clientY;
    let ty = 0;
    let moved = false;
    row.classList.add('dragging');
    const onMove = (ev) => {
      ty += ev.clientY - lastY;
      lastY = ev.clientY;
      if (Math.abs(ty) > 4) moved = true;
      const prev = row.previousElementSibling;
      const next = row.nextElementSibling;
      if (next && ty > next.offsetHeight / 2 + 5) {
        const h = next.offsetHeight + 10;
        next.after(row);
        ty -= h;
      } else if (prev && ty < -(prev.offsetHeight / 2 + 5)) {
        const h = prev.offsetHeight + 10;
        prev.before(row);
        ty += h;
      }
      row.style.transform = `translateY(${ty}px)`;
    };
    const onUp = () => {
      window.removeEventListener('pointermove', onMove);
      window.removeEventListener('pointerup', onUp);
      window.removeEventListener('pointercancel', onUp);
      row.classList.remove('dragging');
      row.style.transform = '';
      if (moved) save();
    };
    window.addEventListener('pointermove', onMove);
    window.addEventListener('pointerup', onUp);
    window.addEventListener('pointercancel', onUp);
  });
}

let orderT;
function saveOrder() {
  clearTimeout(orderT);
  orderT = setTimeout(async () => {
    const ids = $$('#fig-list .prow').map((r) => +r.dataset.id);
    try {
      await api('PUT', '/api/order', { ids });
      toast('Reihenfolge übernommen');
    } catch (e) {
      toast(e.message);
      loadLibrary();
    }
  }, 250);
}

async function openFigure(id) {
  const seq = sheetToken();
  let d;
  try {
    d = await api('GET', `/api/characters/${id}`);
  } catch (e) {
    return toast(e.message);
  }
  if (st.sheetSeq !== seq) return; // inzwischen ein anderes Sheet
  const c = d.character;
  const eps = d.episodes;
  const visible = eps.filter((e) => !e.hidden).length;
  host().innerHTML = `<div class="sheet-bg" id="sheet-bg"><div class="sheet" role="dialog" aria-label="${esc(c.name)}">
    <div class="head">${avatar(c, 'lg')}<div><h3 id="f-name">${esc(c.name)}</h3><span class="hint" style="margin:0">${visible} von ${eps.length} Folgen sichtbar</span></div></div>
    <label class="toggle" for="f-show">Auf dem Cassetto zeigen<input type="checkbox" id="f-show" ${c.hidden ? '' : 'checked'}></label>
    <label class="toggle" for="f-auto">Neue Folgen automatisch hinzufügen<input type="checkbox" id="f-auto" ${c.auto_follow ? 'checked' : ''}></label>
    <label class="toggle" for="f-music">Lieder-Alben weglassen, nur Hörspiele<input type="checkbox" id="f-music" ${c.skip_music ? 'checked' : ''}></label>
    <div class="sec">Folgen · antippen zum Aus- oder Einblenden</div>
    <div class="list" id="f-eps">${eps
      .map(
        (e, i) => `<label class="li${e.hidden ? ' off' : ''}" data-id="${e.id}"><input type="checkbox" ${e.hidden ? '' : 'checked'}><span class="n">${e.number ?? i + 1}</span><span class="t">${esc(e.title)}</span>${e.heard ? '<span class="tag">gehört</span>' : ''}</label>`,
      )
      .join('')}</div>
    <button class="pbtn ghost block" type="button" id="f-sync">Jetzt nach neuen Folgen suchen</button>
    <button class="pbtn ghost block" type="button" id="f-rename">Umbenennen</button>
    <button class="wide danger" type="button" id="f-del">Figur löschen</button>
    <button class="wide ghost" type="button" id="f-close">Fertig</button></div></div>`;
  const patch = async (body, msg) => {
    try {
      await api('PATCH', `/api/characters/${id}`, body);
      if (msg) toast(msg);
      loadLibrary();
    } catch (e) {
      toast(e.message);
    }
  };
  $('#f-show').addEventListener('change', (e) => patch({ hidden: !e.target.checked }, e.target.checked ? 'Wird auf dem Cassetto gezeigt' : 'Auf dem Cassetto ausgeblendet'));
  $('#f-auto').addEventListener('change', (e) => patch({ auto_follow: e.target.checked }, e.target.checked ? 'Neue Folgen kommen automatisch' : 'Keine automatischen Folgen mehr'));
  $('#f-music').addEventListener('change', (e) => patch({ skip_music: e.target.checked }));
  $('#f-eps').addEventListener('change', async (e) => {
    const li = e.target.closest('.li');
    if (!li) return;
    const hidden = !e.target.checked;
    li.classList.toggle('off', hidden);
    try {
      await api('PATCH', `/api/episodes/${li.dataset.id}`, { hidden });
      loadLibrary();
    } catch (err) {
      e.target.checked = hidden;
      li.classList.toggle('off', !hidden);
      toast(err.message);
    }
  });
  $('#f-sync').addEventListener('click', async (e) => {
    const b = e.currentTarget;
    b.disabled = true;
    b.textContent = 'Sucht …';
    try {
      const r = await api('POST', `/api/characters/${id}/sync`);
      toast(r.added.length ? `${r.added.length} neue ${r.added.length === 1 ? 'Folge' : 'Folgen'}` : 'Nichts Neues gefunden');
      if (r.added.length && st.sheetSeq === seq) return openFigure(id);
    } catch (err) {
      toast(err.message);
    }
    b.disabled = false;
    b.textContent = 'Jetzt nach neuen Folgen suchen';
  });
  $('#f-rename').addEventListener('click', async () => {
    const name = prompt('Name auf dem Cassetto', c.name);
    if (name && name.trim() && name.trim() !== c.name) {
      await patch({ name: name.trim() }, 'Umbenannt');
      $('#f-name').textContent = name.trim();
    }
  });
  let armed = false;
  $('#f-del').addEventListener('click', async (e) => {
    if (!armed) {
      armed = true;
      e.currentTarget.textContent = `Wirklich löschen? ${eps.length} Folgen und Hörstand gehen verloren`;
      return;
    }
    try {
      await api('DELETE', `/api/characters/${id}`);
      closeSheet();
      toast(`${c.name} gelöscht`);
      loadLibrary();
    } catch (err) {
      toast(err.message);
    }
  });
  $('#f-close').addEventListener('click', closeSheet);
  $('#sheet-bg').addEventListener('click', (e) => e.target.id === 'sheet-bg' && closeSheet());
}

// ---------------------------------------------------------------- Einschlafhörbücher
// Liste fürs Bett (Gerät: nur abends unter „Gute Nacht“, nie auf der
// Startseite). Reihenfolge per Griff; Antippen zeigt Stand und „Entfernen“.

const MOON = '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20.5 14.6A8.6 8.6 0 0 1 9.4 3.5a8.6 8.6 0 1 0 11.1 11.1z"/></svg>';

// „52 Min“, „1 Std 10 Min“
function dur(ms) {
  const m = Math.max(1, Math.round((ms || 0) / 60000));
  return m < 60 ? `${m} Min` : `${Math.floor(m / 60)} Std${m % 60 ? ` ${m % 60} Min` : ''}`;
}

// Cover (eigene Adresse `/api/…`) über Verlauf mit Anfangsbuchstaben
function coverAv(it, cls = '') {
  const img = typeof it.cover === 'string' && it.cover.startsWith('/api/') ? `<img class="av-img" src="${esc(it.cover)}" alt="">` : '';
  return `<span class="av ${cls}" style="--c1:${color(it.c1)};--c2:${color(it.c2)}">${esc(initials(it.title || it.name || '?'))}${img}</span>`;
}

function sleepSub(it) {
  const parts = [`${it.tracks} Kapitel`, dur(it.duration_ms)];
  if (it.heard) parts.push('gehört');
  else if (it.chapter) parts.push(`Kapitel ${it.chapter}`);
  if (it.figure) parts.push(`aus „${it.figure}“`);
  return parts.join(' · ');
}

const sleepBar = (it) => (it.chapter && !it.heard ? `<div class="prog"><i style="width:${Math.round(100 * it.progress)}%"></i></div>` : '');

async function openSleep() {
  st.figView = 'sleep';
  clearTimeout(st.jobsT);
  setHead();
  $('#p-figs').scrollTop = 0;
  // die Figuren-Liste hat den Bereich ersetzt: neu aufbauen
  st.sleepSig = null;
  await loadSleep();
}

async function loadSleep() {
  clearTimeout(st.sleepT);
  let d;
  try {
    d = await api('GET', '/api/sleep');
  } catch (e) {
    if (e.status !== 401 && st.figView === 'sleep') $('#p-figs').innerHTML = `<p class="err">${esc(e.message)}</p>`;
    return;
  }
  st.sleep = d;
  if (st.tab !== 'figs' || st.figView !== 'sleep') return;
  // Liste nur neu aufbauen, wenn sich an ihr etwas geändert hat, und nie
  // während gezogen wird oder eine neue Reihenfolge noch gespeichert wird
  // (sonst ginge das Ziehen verloren); sonst nur den Auftragsbereich
  const sig = JSON.stringify([d.items, d.read_only]);
  const busy = !!$('#sleep-list .dragging') || st.sleepOrderBusy;
  if (sig !== st.sleepSig && !busy) {
    st.sleepSig = sig;
    renderSleep();
  } else renderSleepJobs();
  const later = busy && sig !== st.sleepSig;
  // laufende Aufträge: nachziehen, bis sie fertig sind
  if (d.jobs.length || later) st.sleepT = setTimeout(loadSleep, later ? 1000 : d.jobs.some((j) => j.state === 'running') ? 1500 : 10000);
}

// Laufende und wartende Aufträge über der Liste (Bereich bleibt stehen)
function renderSleepJobs() {
  const box = $('#sleep-jobs');
  if (!box) return;
  box.innerHTML = st.sleep.jobs
    .map(
      (j) => `<div class="prow jobrow${j.state === 'waiting' ? ' wait' : ''}"><span class="jt"><b>${esc(j.name)}</b> · ${esc(sleepJobText(j))}</span>${
        j.state === 'waiting' ? `<button class="pbtn ghost" type="button" data-job="${j.id}">Abbrechen</button>` : ''
      }</div>`,
    )
    .join('');
  box.hidden = !st.sleep.jobs.length;
}

function sleepJobText(j) {
  if (j.state === 'waiting') return `wartet auf Spotify, ${aboutTime(j.retry_at)}`;
  return 'wird geholt …';
}

function renderSleep() {
  const d = st.sleep;
  const items = d.items;
  const rows = items
    .map(
      (it) => `<div class="prow tap" data-id="${it.id}" role="button" tabindex="0">${coverAv(it)}<span class="tx"><b>${esc(it.title)}</b><span>${esc(sleepSub(it))}</span>${sleepBar(it)}</span>${
        it.last ? '<span class="pill acc">zuletzt</span>' : ''
      }<span class="grip" aria-label="Verschieben">⋮⋮</span></div>`,
    )
    .join('');
  const ro = d.read_only;
  $('#p-figs').innerHTML =
    `<div class="jobs" id="sleep-jobs" hidden></div>` +
    (ro ? `<p class="err">Diese Bibliothek stammt von einer neueren Cassetto-Version und ist nur lesbar.</p>` : '') +
    (items.length
      ? `<div id="sleep-list" style="display:grid;gap:10px">${rows}</div>`
      : `<div class="empty sleep-empty"><span class="av lg moon">${MOON}</span><b>Noch keine Einschlafhörbücher</b><p>Ruhige Hörbücher fürs Bett. Am Cassetto stehen sie nur abends unter „Gute Nacht“, nie auf der Startseite. Hol eins von Spotify oder nimm eine ruhige Folge einer Figur.</p></div>`) +
    `<button class="pbtn block" type="button" id="sleep-add" ${ro ? 'disabled' : ''}>+ Hörbuch hinzufügen</button>` +
    (items.length ? `<p class="hint">Reihenfolge hier = Reihenfolge am Cassetto. Antippen: Stand ansehen oder entfernen.</p>` : '');
  renderSleepJobs();
  $('#sleep-add').addEventListener('click', () => openSleepAdd('sp'));
  $('#sleep-jobs').addEventListener('click', async (e) => {
    const b = e.target.closest('[data-job]');
    if (!b) return;
    b.disabled = true;
    try {
      await api('DELETE', `/api/jobs/${b.dataset.job}`);
      toast('Abgebrochen');
    } catch (err) {
      toast(err.message);
    }
    loadSleep();
  });
  $$('#sleep-list .prow').forEach((row) => {
    const it = items.find((x) => x.id === +row.dataset.id);
    row.addEventListener('click', (e) => {
      if (e.target.closest('.grip')) return;
      openSleepItem(it);
    });
    row.addEventListener('keydown', (e) => e.key === 'Enter' && openSleepItem(it));
    enableDrag(row, saveSleepOrder);
  });
}

let sleepOrderT;
function saveSleepOrder() {
  // bis gespeichert ist, baut niemand die Liste neu auf (siehe loadSleep)
  st.sleepOrderBusy = true;
  clearTimeout(sleepOrderT);
  sleepOrderT = setTimeout(async () => {
    const ids = $$('#sleep-list .prow').map((r) => +r.dataset.id);
    try {
      await api('PUT', '/api/sleep/order', { ids });
      toast('Reihenfolge übernommen');
    } catch (e) {
      toast(e.message);
      st.sleepSig = null; // alte Reihenfolge wieder zeigen
    }
    st.sleepOrderBusy = false;
    loadSleep();
  }, 250);
}

// Ein Hörbuch: Stand, Herkunft, entfernen (mit Nachfrage wie „Figur löschen“)
function openSleepItem(it) {
  sheetToken();
  const stand = it.heard ? 'gehört' : it.chapter ? `Kapitel ${it.chapter} von ${it.tracks}` : 'noch nicht angefangen';
  const own = !it.figure;
  host().innerHTML = `<div class="sheet-bg" id="sheet-bg"><div class="sheet" role="dialog" aria-label="${esc(it.title)}">
    <div class="head">${coverAv(it, 'lg')}<div><h3>${esc(it.title)}</h3><span class="hint" style="margin:0">${it.tracks} Kapitel · ${dur(it.duration_ms)}</span></div></div>
    ${sleepBar(it)}
    <div class="kv"><span>Stand</span><span>${esc(stand)}</span></div>
    <div class="kv"><span>Herkunft</span><span>${esc(own ? it.origin || 'Spotify' : `Figur „${it.figure}“`)}</span></div>
    ${it.last ? '<div class="kv"><span>Am Cassetto</span><span>zuletzt gewählt</span></div>' : ''}
    <p class="hint">${own ? 'Entfernen löscht das Hörbuch samt Hörstand vom Cassetto.' : `Entfernen nimmt die Folge nur aus dieser Liste, sie bleibt bei „${esc(it.figure)}“.`}</p>
    <button class="wide danger" type="button" id="s-del">${own ? 'Hörbuch löschen' : 'Aus der Liste nehmen'}</button>
    <button class="wide ghost" type="button" id="s-close">Fertig</button></div></div>`;
  let armed = false;
  $('#s-del').addEventListener('click', async (e) => {
    const b = e.currentTarget;
    if (b.disabled) return;
    if (!armed) {
      armed = true;
      b.textContent = own ? 'Wirklich löschen? Hörstand geht verloren' : 'Wirklich aus der Liste nehmen?';
      return;
    }
    // gesperrt, solange die Anfrage läuft (kein zweites DELETE)
    b.disabled = true;
    try {
      await api('DELETE', `/api/sleep/${it.id}`);
      closeSheet();
      toast(own ? `„${it.title}“ gelöscht` : `„${it.title}“ aus der Liste genommen`);
      loadSleep();
    } catch (err) {
      b.disabled = false;
      toast(err.message);
    }
  });
  $('#s-close').addEventListener('click', closeSheet);
  $('#sheet-bg').addEventListener('click', (e) => e.target.id === 'sheet-bg' && closeSheet());
}

// Sheet „Hörbuch hinzufügen“: Spotify (Albensuche) oder aus der Bibliothek
// (Figur wählen, Folgen anhaken). `fig`: gleich diese Figur öffnen.
function openSleepAdd(mode = 'sp', fig = null) {
  const seq = sheetToken();
  const live = () => st.sheetSeq === seq;
  const spLabel = st.source.kind === 'spotify' ? 'Spotify' : esc(st.source.label);
  host().innerHTML = `<div class="sheet-bg" id="sheet-bg"><div class="sheet" role="dialog" aria-label="Hörbuch hinzufügen">
    <div class="sheet-top"><h3>Hörbuch hinzufügen</h3><button class="x" type="button" id="add-x" aria-label="Schließen">✕</button></div>
    <div class="seg" id="add-seg"><button type="button" data-m="sp">${spLabel}</button><button type="button" data-m="lib">Aus der Bibliothek</button></div>
    <div id="add-body" style="display:grid;gap:10px"></div>
    <button class="wide ghost" type="button" id="add-close">Fertig</button></div></div>`;
  const show = (m, f = null) => {
    $$('#add-seg button').forEach((b) => b.classList.toggle('on', b.dataset.m === m));
    if (m === 'sp') addSpotify(live);
    else addLibrary(live, f);
  };
  $('#add-seg').addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (b) show(b.dataset.m);
  });
  $('#add-x').addEventListener('click', closeSheet);
  $('#add-close').addEventListener('click', closeSheet);
  $('#sheet-bg').addEventListener('click', (e) => e.target.id === 'sheet-bg' && closeSheet());
  show(mode, fig);
}

function addSpotify(live) {
  const spotify = st.source.kind === 'spotify';
  $('#add-body').innerHTML = `<label class="search" for="aq">
      <svg viewBox="0 0 24 24" width="18" height="18"><path fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" d="M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13zM15.5 15.5 20 20"/></svg>
      <input id="aq" type="search" placeholder="Album suchen, z. B. einschlafen" autocomplete="off" enterkeyhint="search"></label>
    <p class="hint">${spotify ? 'Nur Alben von Spotify (keine Spotify-Hörbücher). Die Titel werden zu Kapiteln.' : 'Beispielkatalog zum Ausprobieren, solange der Spotify-Zugang fehlt.'}</p>
    <div class="alist" id="a-res"></div>`;
  let seq = 0;
  let results = [];
  const row = (a, i) => {
    const av = a.image_url ? `<span class="av img" style="background-image:url('${esc(a.image_url)}')"></span>` : coverAv({ name: a.name, cover: a.cover, c1: a.c1, c2: a.c2 });
    const sub = `Album · ${a.tracks} Titel${a.artist ? ` · ${esc(a.artist)}` : ''}`;
    // schon Folge einer Figur: diese aufnehmen statt das Album noch einmal zu holen
    const act = a.in_list
      ? '<span class="pill ok">drin</span>'
      : a.job
        ? '<span class="pill">wird geholt</span>'
        : a.figure
          ? `<button class="pbtn ghost" type="button" data-take="${i}" aria-label="Folge von ${esc(a.figure)} aufnehmen">bei „${esc(a.figure)}“</button>`
          : `<button class="pbtn add" type="button" data-add="${i}" aria-label="${esc(a.name)} hinzufügen">+</button>`;
    return `<div class="prow" data-row="${i}">${av}<span class="tx"><b>${esc(a.name)}</b><span class="sub">${sub}</span></span>${act}</div>`;
  };
  const render = () => {
    $('#a-res').innerHTML = results.length ? results.map(row).join('') : `<p class="hint">${$('#aq').value.trim() ? 'Nichts gefunden. Probier ein anderes Wort.' : 'Such nach einem Titel oder Wort wie „einschlafen“ oder „Traumreise“.'}</p>`;
  };
  const search = async () => {
    const my = ++seq;
    const q = $('#aq').value.trim();
    let d;
    try {
      d = await api('GET', `/api/sleep/search?q=${encodeURIComponent(q)}`);
    } catch (e) {
      if (!live() || my !== seq || e.status === 401) return;
      $('#a-res').innerHTML =
        e.code === 'missing_credentials'
          ? '<p class="hint">Spotify-Zugang fehlt noch (Datei /etc/cassetto/spotify-client.toml auf dem Cassetto). Aus der Bibliothek geht schon.</p>'
          : `<p class="err">${esc(e.message)}</p>`;
      return;
    }
    if (!live() || my !== seq) return;
    results = d.results;
    render();
  };
  let t;
  $('#aq').addEventListener('input', () => {
    clearTimeout(t);
    t = setTimeout(search, 300);
  });
  $('#a-res').addEventListener('click', async (e) => {
    const take = e.target.closest('[data-take]');
    if (take && !take.disabled) {
      const a = results[+take.dataset.take];
      take.disabled = true;
      try {
        await api('POST', '/api/sleep', { episode_id: a.figure_episode_id });
      } catch (err) {
        take.disabled = false;
        return toast(err.message);
      }
      a.in_list = true;
      a.episode_id = a.figure_episode_id;
      toast(`Folge von „${a.figure}“ ist in der Liste`);
      render();
      return loadSleep();
    }
    const b = e.target.closest('[data-add]');
    if (!b || b.disabled) return;
    const a = results[+b.dataset.add];
    b.disabled = true;
    let job;
    try {
      job = (await api('POST', '/api/sleep/import', { album_id: a.id, name: a.name })).job;
    } catch (err) {
      b.disabled = false;
      return toast(err.message);
    }
    a.job = job;
    render();
    // Zeile dieses Albums (nach einer neuen Suche womöglich nicht mehr da)
    const rowOf = () => (live() && results.includes(a) ? $(`#a-res [data-row="${results.indexOf(a)}"]`) : null);
    pollSleepJob(job, a, rowOf, () => live() && render());
  });
  search();
}

// Auftrag eines Einschlafhörbuchs verfolgen: Stand in der Zeile, am Ende
// „drin“ und die Liste neu
async function pollSleepJob(id, a, rowOf, redraw) {
  let j;
  try {
    j = await api('GET', `/api/jobs/${id}`);
  } catch (e) {
    if (e.status === 404 || e.status === 401) {
      a.job = null;
      redraw();
      return loadSleep();
    }
    return setTimeout(() => pollSleepJob(id, a, rowOf, redraw), 1500);
  }
  const r = rowOf();
  if (j.state === 'running' || j.state === 'waiting') {
    const sub = r && $('.sub', r);
    if (sub) sub.textContent = j.state === 'waiting' ? `wartet auf Spotify, ${aboutTime(j.retry_at)}` : j.total ? `wird geholt (${j.done} von ${j.total}) …` : 'wird geholt …';
    // wartet: nur nachsehen, solange die Zeile zu sehen ist (die Liste zeigt den Stand)
    if (j.state === 'running' || r) setTimeout(() => pollSleepJob(id, a, rowOf, redraw), j.state === 'running' ? 600 : 5000);
    return;
  }
  a.job = null;
  if (j.state === 'done') {
    a.in_list = true;
    a.episode_id = j.episode_id;
    toast(j.added ? `„${j.name}“ ist in der Liste` : j.figure ? `Folge von „${j.figure}“ ist in der Liste` : `„${j.name}“ stand schon in der Liste`);
  } else {
    toast(`${a.name}: ${limitText(j.retry_at) || j.message || 'Holen gescheitert'}`);
  }
  redraw();
  loadSleep();
}

async function addLibrary(live, fig) {
  const body = $('#add-body');
  if (!st.lib) {
    try {
      st.lib = await api('GET', '/api/library');
    } catch (e) {
      if (live()) body.innerHTML = `<p class="err">${esc(e.message)}</p>`;
      return;
    }
  }
  if (!live()) return;
  const figs = st.lib.characters;
  if (fig == null) {
    body.innerHTML =
      `<p class="hint">Figur wählen, dann Folgen anhaken. Die Folge bleibt bei ihrer Figur und teilt den Hörstand.</p>` +
      (figs.length
        ? `<div class="alist" id="l-figs">${figs
            .map((c) => `<div class="prow tap" data-fig="${c.id}" role="button" tabindex="0">${avatar(c)}<span class="tx"><b>${esc(c.name)}</b><span>${c.episodes - c.hidden_episodes} Folgen</span></span><span class="chev" aria-hidden="true">›</span></div>`)
            .join('')}</div>`
        : '<p class="hint">Noch keine Figuren auf dem Cassetto.</p>');
    $$('#l-figs [data-fig]').forEach((r) => {
      r.addEventListener('click', () => addLibrary(live, +r.dataset.fig));
      r.addEventListener('keydown', (e) => e.key === 'Enter' && addLibrary(live, +r.dataset.fig));
    });
    return;
  }
  body.innerHTML = '<p class="hint">Folgen werden geladen …</p>';
  let d;
  try {
    d = await api('GET', `/api/characters/${fig}`);
    if (!st.sleep) st.sleep = await api('GET', '/api/sleep');
  } catch (e) {
    if (live()) body.innerHTML = `<p class="err">${esc(e.message)}</p>`;
    return;
  }
  if (!live()) return;
  const inList = new Set(st.sleep.items.map((x) => x.id));
  const eps = d.episodes.filter((e) => !e.hidden);
  body.innerHTML = `<button class="linkbtn" type="button" id="l-back">‹ Alle Figuren</button>
    <div class="head" style="display:flex;gap:12px;align-items:center">${avatar(d.character)}<div><b>${esc(d.character.name)}</b><span class="hint" style="display:block;margin:0">Folgen anhaken, die in die Liste sollen</span></div></div>
    <div class="list" id="l-eps">${eps
      .map(
        (e, i) => `<label class="li"><input type="checkbox" value="${e.id}" ${inList.has(e.id) ? 'checked disabled' : ''}><span class="n">${e.number ?? i + 1}</span><span class="t">${esc(e.title)}</span>${inList.has(e.id) ? '<span class="tag in">drin</span>' : e.heard ? '<span class="tag">gehört</span>' : ''}</label>`,
      )
      .join('')}</div>
    <button class="wide" type="button" id="l-go" disabled>Hinzufügen</button>`;
  const picked = () => $$('#l-eps input:checked:not(:disabled)').map((x) => +x.value);
  $('#l-back').addEventListener('click', () => addLibrary(live, null));
  $('#l-eps').addEventListener('change', () => {
    const n = picked().length;
    $('#l-go').disabled = !n;
    $('#l-go').textContent = n ? `${n} ${n === 1 ? 'Folge' : 'Folgen'} hinzufügen` : 'Hinzufügen';
  });
  $('#l-go').addEventListener('click', async () => {
    const ids = picked();
    $('#l-go').disabled = true;
    let n = 0;
    for (const id of ids) {
      try {
        await api('POST', '/api/sleep', { episode_id: id });
        n++;
      } catch (e) {
        toast(e.message);
        break;
      }
    }
    if (n) toast(`${n} ${n === 1 ? 'Folge' : 'Folgen'} in der Liste`);
    await loadSleep();
    if (live()) addLibrary(live, fig);
  });
}

// ---------------------------------------------------------------- Suchen

let searchT;
$('#q').addEventListener('input', () => {
  clearTimeout(searchT);
  searchT = setTimeout(runSearch, 300);
});

function srcHint() {
  $('#src-name').textContent = st.source.label;
  $('#src-hint').textContent =
    st.source.kind === 'spotify'
      ? 'Ein Treffer wird zur Figur, seine Alben zu Folgen.'
      : 'Zum Ausprobieren, solange der Spotify-Zugang fehlt. Ein Treffer wird zur Figur, seine Alben zu Folgen.';
}

async function runSearch() {
  const box = $('#results');
  const q = $('#q').value.trim();
  const seq = ++st.searchSeq;
  let d;
  try {
    d = await api('GET', `/api/search?q=${encodeURIComponent(q)}`);
  } catch (e) {
    if (seq !== st.searchSeq || e.status === 401) return;
    box.innerHTML =
      e.code === 'missing_credentials'
        ? `<div class="card"><h4>Spotify-Zugang fehlt noch</h4><p>Für die Suche braucht der Cassetto die Zugangsdaten einer Spotify-Entwickler-App (Datei <b>/etc/cassetto/spotify-client.toml</b> auf dem Gerät). Bis dahin spielt alles weiter, nur neue Figuren lassen sich nicht suchen.</p></div>`
        : `<div class="card"><h4>Suche gerade nicht möglich</h4><p>${esc(e.message)}</p></div>`;
    return;
  }
  if (seq !== st.searchSeq) return;
  st.source = d.source;
  srcHint();
  st.results = d.results;
  if (!d.results.length) {
    box.innerHTML = q ? `<p class="hint">Nichts gefunden. Probier einen kürzeren Namen.</p>` : `<p class="hint">Gib den Namen eines Hörspiels oder einer Figur ein.</p>`;
    return;
  }
  box.innerHTML = d.results
    .map((r, i) => {
      const have = r.on_device != null;
      const sub = r.album_count ? `${r.album_count} Alben · ${esc(st.source.label)}` : r.genres?.length ? esc(r.genres.slice(0, 2).join(', ')) : esc(st.source.label);
      const av = r.image_url ? `<span class="av img" style="background-image:url('${esc(r.image_url)}')"></span>` : avatar({ c1: r.c1, c2: r.c2, mono: r.mono || initials(r.name) });
      return `<div class="prow">${av}<span class="tx"><b>${esc(r.name)}</b><span>${sub}</span></span>
        <button class="pbtn" type="button" data-imp="${i}" ${have ? 'disabled' : ''}>${have ? 'Auf Cassetto' : 'Importieren'}</button></div>`;
    })
    .join('');
}

function initials(name) {
  if (name.includes('???')) return '???';
  const skip = ['der', 'die', 'das', 'den', 'ein', 'eine', 'kleine', 'kleiner', 'the'];
  const w = name.split(/[^\p{L}\p{N}]+/u).filter(Boolean);
  const pick = w.find((x) => !skip.includes(x.toLowerCase())) || w[0] || '?';
  return pick.charAt(0).toUpperCase() + pick.charAt(1).toLowerCase();
}

$('#results').addEventListener('click', (e) => {
  const b = e.target.closest('[data-imp]');
  if (b && !b.disabled) openImport(st.results[+b.dataset.imp]);
});

async function openImport(r) {
  const art = r.image_url ? `<span class="av lg img" style="background-image:url('${esc(r.image_url)}')"></span>` : avatar({ c1: r.c1, c2: r.c2, mono: r.mono || initials(r.name) }, 'lg');
  // späte Antworten und Zeitgeber dieses Sheets wirken nur, solange es offen ist
  const seq = sheetToken();
  const live = () => st.sheetSeq === seq;
  host().innerHTML = `<div class="sheet-bg" id="sheet-bg"><div class="sheet" role="dialog" aria-label="Figur importieren">
    <div class="head">${art}<div><h3>${esc(r.name)}</h3><span class="hint" style="margin:0" id="imp-count">Alben werden geladen …</span></div></div>
    <div class="seg" id="imp-seg"><button class="on" type="button" data-m="all" id="imp-all">Alle Folgen</button><button type="button" data-m="pick">Auswählen</button></div>
    <div class="pickbar" id="imp-bar" hidden><span class="hint" id="imp-sel"></span><button class="pbtn ghost" type="button" id="imp-toggle"></button></div>
    <div class="list" id="imp-list" hidden></div>
    <label class="toggle" for="auto-new">Neue Folgen automatisch hinzufügen<input type="checkbox" id="auto-new" checked></label>
    <label class="toggle" for="skip-music">Lieder-Alben weglassen, nur Hörspiele<input type="checkbox" id="skip-music" checked></label>
    <div id="imp-progress" hidden style="display:grid;gap:6px"><div class="bar"><b></b></div><span class="hint" id="imp-step"></span></div>
    <p class="hint" id="imp-note" hidden></p>
    <p class="err" id="imp-err" hidden></p>
    <button class="wide" type="button" id="imp-go" disabled>Auf Cassetto übertragen</button>
    <button class="pbtn ghost block" type="button" id="imp-abort" hidden>Import abbrechen</button>
    <button class="wide ghost" type="button" id="imp-cancel">Abbrechen</button></div></div>`;
  let preview = null;
  let mode = 'all';
  // Spotify-Grenze erreicht: „Alle Folgen“ geht trotzdem (der Cassetto wartet
  // selbst), die Auswahl-Liste lädt zur angegebenen Zeit von selbst
  let limited = false;
  // Zähler und „Alle auswählen/abwählen“ über der Auswahl-Liste
  const boxes = () => $$('#imp-list input');
  const showPicked = () => {
    const all = boxes();
    const n = all.filter((x) => x.checked).length;
    $('#imp-sel').textContent = all.length ? `${n} von ${all.length} ausgewählt` : '';
    $('#imp-bar').hidden = mode !== 'pick' || !all.length;
    $('#imp-toggle').textContent = n === all.length ? 'Alle abwählen' : 'Alle auswählen';
  };
  // Spotify: erst nur Seite 1 und die Gesamtzahl (schont Spotifys Grenze);
  // die ganze Liste lädt erst „Auswählen“ bzw. der Import selbst
  const load = async (full = false) => {
    clearTimeout(st.listT);
    $('#imp-go').disabled = true;
    $('#imp-err').hidden = true;
    $('#imp-note').hidden = true;
    try {
      preview = await api('GET', `/api/catalog/${encodeURIComponent(r.id)}/albums?skip_music=${$('#skip-music').checked}${full ? '&full=true' : ''}`);
    } catch (e) {
      if (!live()) return; // Sheet inzwischen zu oder ein anderes offen
      if (e.code === 'rate_limited' && e.retryAt) {
        limited = true;
        if (full) {
          $('#imp-list').innerHTML = `<p class="hint">Spotify-Grenze erreicht. Die Liste kommt ab ${aboutTime(e.retryAt)} – lass das Fenster offen, sie lädt dann von selbst. „Alle Folgen“ kannst du schon jetzt übertragen, der Cassetto wartet dann selbst.</p>`;
          showPicked();
          const ms = Math.max(0, e.retryAt * 1000 - Date.now()) + 5000;
          st.listT = setTimeout(() => live() && mode === 'pick' && !st.importing && load(true), ms);
        } else {
          if (!preview) $('#imp-count').textContent = 'Spotify-Grenze erreicht';
          $('#imp-note').textContent = `Spotify-Grenze erreicht. Du kannst trotzdem übertragen: Der Cassetto wartet dann selbst und startet ${aboutTime(e.retryAt)}.`;
          $('#imp-note').hidden = false;
        }
        $('#imp-go').disabled = mode === 'pick';
        return;
      }
      $('#imp-count').textContent = '';
      $('#imp-err').textContent = e.message;
      $('#imp-err').hidden = false;
      return;
    }
    if (!live()) return;
    limited = false;
    if (preview.complete) {
      const left = preview.filtered ? ` · ${preview.filtered} weggelassen` : '';
      $('#imp-count').textContent = `${preview.total} Alben gefunden${left}`;
      $('#imp-all').textContent = `Alle ${preview.keep} Folgen`;
      $('#imp-list').innerHTML = preview.albums
        .filter((a) => a.keep)
        .map((a, i) => `<label class="li"><input type="checkbox" checked value="${esc(a.id)}"><span class="n">${a.number ?? i + 1}</span><span class="t">${esc(a.name)}</span></label>`)
        .join('');
      showPicked();
      $('#imp-go').disabled = preview.keep === 0;
    } else {
      $('#imp-count').textContent = `${preview.total} Alben bei Spotify`;
      $('#imp-all').textContent = 'Alle Folgen';
      $('#imp-list').innerHTML = '<p class="hint">Liste wird geladen …</p>';
      showPicked();
      $('#imp-go').disabled = preview.total === 0;
      if (mode === 'pick') await load(true);
    }
  };
  $('#imp-seg').addEventListener('click', (e) => {
    const b = e.target.closest('button');
    if (!b) return;
    mode = b.dataset.m;
    $$('#imp-seg button').forEach((x) => x.classList.toggle('on', x === b));
    $('#imp-list').hidden = mode !== 'pick';
    showPicked();
    if (mode !== 'pick') clearTimeout(st.listT);
    if (limited && !st.importing) $('#imp-go').disabled = mode === 'pick';
    if (mode === 'pick' && (!preview || !preview.complete)) load(true);
  });
  $('#imp-list').addEventListener('change', showPicked);
  $('#imp-toggle').addEventListener('click', () => {
    const all = boxes();
    const on = !all.every((x) => x.checked);
    all.forEach((x) => (x.checked = on));
    showPicked();
  });
  // Filter neu anwenden: die schon geladene ganze Liste kommt aus dem Speicher
  $('#skip-music').addEventListener('change', () => load(!!preview?.complete && mode === 'pick'));
  $('#imp-cancel').addEventListener('click', closeSheet);
  $('#imp-abort').addEventListener('click', async () => {
    try {
      await api('DELETE', `/api/jobs/${st.impJob}`);
      if (live()) closeSheet();
      toast(`Import von ${r.name} abgebrochen`);
      if (st.tab === 'figs') loadJobs();
    } catch (e) {
      toast(e.message);
    }
  });
  $('#sheet-bg').addEventListener('click', (e) => e.target.id === 'sheet-bg' && !st.importing && closeSheet());
  $('#imp-go').addEventListener('click', async () => {
    const selected = mode === 'pick' ? $$('#imp-list input:checked').map((x) => x.value) : null;
    // nur ausdrücklich abgewählte bleiben weg; was erst später erscheint,
    // bringt der Abgleich
    const deselected = mode === 'pick' ? $$('#imp-list input:not(:checked)').map((x) => x.value) : null;
    if (selected && !selected.length) return toast('Bitte mindestens eine Folge auswählen');
    $('#imp-go').disabled = true;
    $('#imp-err').hidden = true;
    let job;
    try {
      job = (
        await api('POST', '/api/import', {
          artist_id: r.id,
          name: r.name,
          auto_follow: $('#auto-new').checked,
          skip_music: $('#skip-music').checked,
          selected,
          deselected,
          // wird das Bild der Figur (der Cassetto lädt nur von Spotifys CDN)
          image_url: r.image_url || null,
        })
      ).job;
    } catch (e) {
      if (!live()) return;
      $('#imp-err').textContent = e.message;
      $('#imp-err').hidden = false;
      $('#imp-go').disabled = false;
      return;
    }
    // Sheet inzwischen zu: nur noch die Meldung am Ende
    if (!live()) return pollJob(job, r.name);
    st.importing = true;
    st.impJob = job;
    clearTimeout(st.listT);
    $('#imp-note').hidden = true;
    $('#imp-progress').hidden = false;
    $('#imp-go').textContent = 'Wird übertragen …';
    $('#imp-cancel').textContent = 'Im Hintergrund weiter';
    pollJob(job, r.name);
  });
  load();
}

async function pollJob(id, name) {
  let j;
  try {
    j = await api('GET', `/api/jobs/${id}`);
  } catch (e) {
    if (e.status === 404) return jobGone(id);
    if (e.status === 401) return;
    return setTimeout(() => pollJob(id, name), 1500);
  }
  // Sheet zu oder ein anderes offen: nur noch Meldung am Ende
  const mine = st.impJob === id;
  const step = mine ? $('#imp-step') : null;
  const waiting = j.state === 'waiting';
  if (step) {
    const pct = !waiting && j.total ? Math.round((100 * j.done) / j.total) : 0;
    $('#imp-progress .bar b').style.width = pct + '%';
    step.textContent = waiting
      ? `Wartet auf Spotify, startet ${aboutTime(j.retry_at)} von selbst. Du kannst das Fenster schließen.`
      : j.total
        ? `${j.done} von ${j.total} · ${j.current}`
        : j.current;
    $('#imp-abort').hidden = !waiting;
    $('#imp-go').textContent = waiting ? 'Wartet auf Spotify' : 'Wird übertragen …';
    $('#imp-cancel').textContent = waiting ? 'Schließen' : 'Im Hintergrund weiter';
  }
  if (j.state === 'running') return setTimeout(() => pollJob(id, name), 600);
  // wartet: langsamer nachsehen; ohne Sheet zeigt „Figuren“ den Stand
  if (waiting) return step ? setTimeout(() => pollJob(id, name), 5000) : undefined;
  if (mine) st.importing = false;
  if (j.state === 'done') {
    if (mine) closeSheet();
    toast(`${name} ist auf Cassetto. ${j.message || ''}`);
    runSearch();
    loadLibrary();
  } else if (j.message === 'Abgebrochen') {
    // auch von einem anderen Handy aus: Sheet nicht hängen lassen
    if (step) importEnded('Import abgebrochen', 'Auf Cassetto übertragen');
  } else if (step) {
    importEnded('', 'Erneut versuchen');
    $('#imp-err').textContent = limitText(j.retry_at) || j.message || 'Import gescheitert';
    $('#imp-err').hidden = false;
  } else toast(`${name}: ${limitText(j.retry_at) || j.message || 'Import gescheitert'}`);
}

// Import im offenen Sheet beendet: Fortschritt zurück, Knöpfe wieder bereit
function importEnded(note, go) {
  st.importing = false;
  $('#imp-progress .bar b').style.width = '0%';
  $('#imp-step').textContent = note;
  $('#imp-abort').hidden = true;
  $('#imp-cancel').textContent = 'Schließen';
  $('#imp-go').disabled = false;
  $('#imp-go').textContent = go;
}

// Auftrag unbekannt (Cassetto neu gestartet; gespeicherte Importe laufen unter
// neuer Nummer weiter): nicht weiter fragen, Stand neu laden
function jobGone(id) {
  if (st.impJob === id && $('#imp-step')) importEnded('Auftrag nicht mehr bekannt. Den Stand siehst du unter „Figuren“.', 'Erneut versuchen');
  loadLibrary();
}

// ---------------------------------------------------------------- Gerät

const fmtDate = (t) =>
  t ? new Date(t * 1000).toLocaleString('de-DE', { day: 'numeric', month: 'short', hour: '2-digit', minute: '2-digit' }) : '–';
const RESULT = {
  ok: ['ok', 'Neue Version installiert.'],
  'up-to-date': ['ok', 'Auf dem neuesten Stand.'],
  'no-internet': ['', 'Keine Verbindung zum Internet.'],
  failed: ['bad', 'Update fehlgeschlagen.'],
  'rolled-back': ['bad', 'Neue Version lief nicht sauber, zurück zur vorigen.'],
};

// WLAN und Bluetooth (Phase 4): nur anzeigen, verwaltet wird am Cassetto
// (Logo 3 s halten).
function systemCard(sys) {
  const w = sys.wifi || {};
  const b = sys.bluetooth || {};
  const wifi = !w.available
    ? 'nicht verfügbar'
    : w.setup === 'hotspot' || w.setup === 'joining'
      ? 'Einrichtung läuft'
      : w.connected
        ? `${esc(w.ssid || '?')}${w.signal != null ? ` · ${w.signal} %` : ''}`
        : 'nicht verbunden';
  const paired = (b.paired || []).map((d) => `${esc(d.name)}${d.connected ? ' (verbunden)' : ''}`);
  const bt = !b.available ? 'nicht verfügbar' : !b.powered ? 'aus' : b.connected ? `${esc(b.connected)} verbunden` : 'kein Gerät verbunden';
  return `<div class="card" id="sys-card">
      <h4>WLAN &amp; Bluetooth</h4>
      <div class="kv"><span>WLAN</span><span>${wifi}</span></div>
      ${w.ip ? `<div class="kv"><span>Adresse</span><span>${esc(w.ip)}</span></div>` : ''}
      <div class="kv"><span>Bekannte Netze</span><span>${(w.saved || []).map(esc).join(', ') || '–'}</span></div>
      <div class="kv"><span>Bluetooth</span><span>${bt}</span></div>
      ${paired.length ? `<div class="kv"><span>Gekoppelt</span><span>${paired.join(', ')}</span></div>` : ''}
      <p>Verwalten am Cassetto: Logo „cassetto“ oben links 3 Sekunden halten.</p>
    </div>`;
}

// Spotify (Phase 5): Soloist läuft / angemeldet / Alter der Programmdatei.
// Nur anzeigen; „Cassetto“ wählt man einmal in der Spotify-App.
function spotifyCard(sp) {
  const so = sp.soloist || {};
  if (sp.source !== 'spotify' && !so.key) return '';
  const st = so.status || {};
  const run = !so.key
    ? 'kein Soloist-Schlüssel'
    : so.connected
      ? 'läuft'
      : so.service === 'active' || so.service === 'activating'
        ? 'startet …'
        : 'läuft nicht';
  const login = so.connected == null ? '–' : so.logged_in ? (so.active ? 'angemeldet · spielt hier' : 'angemeldet') : 'noch nicht verbunden';
  const age = so.age_days == null ? '–' : `${so.age_days} Tage (läuft in ${so.expires_in_days} Tagen ab, wird nach 45 Tagen erneuert)`;
  const renew = st.result
    ? `<b class="${st.result === 'failed' ? 'bad' : 'ok'}">${esc(st.message || '')}${st.retry_at > Date.now() / 1000 ? `, ab ${aboutTime(st.retry_at)}` : ''}</b> · ${fmtDate(st.time)}`
    : '–';
  const hint = so.connected && !so.logged_in
    ? '<p><b>Einmal einrichten:</b> In der Spotify-App (gleiches WLAN) unten auf das Lautsprecher-Symbol tippen und „Cassetto“ wählen. Danach merkt sich der Cassetto das Konto.</p>'
    : '<p>Spielen über Spotify Connect; das Konto wählt man in der Spotify-App („Cassetto“).</p>';
  return `<div class="card" id="sp-card">
      <h4>Spotify</h4>
      <div class="kv"><span>Soloist</span><span>${run}</span></div>
      <div class="kv"><span>Spotify-Konto</span><span>${login}</span></div>
      <div class="kv"><span>Build-Alter</span><span>${age}</span></div>
      <div class="kv"><span>Letzte Prüfung</span><span>${renew}</span></div>
      ${hint}
    </div>`;
}

async function loadDevice() {
  const box = $('#p-dev');
  let u, s, dv, sys, sp, sl, la;
  clearTimeout(st.wakeT);
  // ältere Version ohne /api/system bzw. /api/spotify: Karte einfach weglassen
  const optional = (path) => api('GET', path).catch((e) => (e.status === 401 ? Promise.reject(e) : null));
  try {
    [u, s, dv, sys, sp, sl, la] = await Promise.all([
      api('GET', '/api/update'),
      api('GET', '/api/settings'),
      api('GET', '/api/devices'),
      optional('/api/system'),
      optional('/api/spotify'),
      // Einschlafhörbücher für „Heute Abend“ (ältere Version: ohne)
      optional('/api/sleep'),
      // Nachtlichter (404: ausgeschaltet oder ältere Version)
      api('GET', '/api/lamps').catch((e) => (e.status === 401 ? Promise.reject(e) : { missing: e })),
    ]);
  } catch (e) {
    if (e.status !== 401) box.innerHTML = `<p class="err">${esc(e.message)}</p>`;
    return;
  }
  if (sl) st.sleep = sl;
  st.update = u;
  const res = u.status ? RESULT[u.status.result] || ['', u.status.result] : null;
  const seg = (name, values, cur, label) =>
    `<div class="seg" data-set="${name}">${values.map((v) => `<button type="button" data-v="${v}" class="${v === cur ? 'on' : ''}">${label(v)}</button>`).join('')}</div>`;
  // Auto-Pause: 0 = unbegrenzt. Zahl groß, Einheit klein darunter (passt
  // mit fünf Knöpfen auf ein schmales Handy)
  const apLabel = (v) => (v === 0 ? '∞<small>unbegrenzt</small>' : `${v}<small>Min</small>`);
  const apText = (v) =>
    v === 0
      ? 'Der Cassetto hält nicht von selbst an. Die Folge läuft bis zum Ende.'
      : `Nach ${v} Minuten Wiedergabe hält der Cassetto an und zeigt „Gute Nacht“. Die Zeit startet bei jedem Abspielen neu; ein Folgenwechsel setzt sie nicht zurück. Die Stelle bleibt gespeichert.`;
  const lv = s.volume_levels;
  const names = ['Leise', 'Mittel', 'Laut'];
  box.innerHTML = `
    <div class="card" id="upd-card">
      <h4>Software</h4>
      <div class="kv"><span>Installiert</span><span>${esc(u.version)}</span></div>
      ${u.channel ? `<div class="kv"><span>Kanal</span><span>${esc(u.channel)}</span></div>` : ''}
      <div class="kv"><span>Zuletzt geprüft</span><span>${u.status ? fmtDate(u.status.time) : 'noch nie'}</span></div>
      <div id="upd-box" style="display:grid;gap:8px">
        ${res ? `<p><b class="${res[0]}">${esc(res[1])}</b> ${esc(u.status.message)}</p>` : ''}
        <div class="bar busy" id="upd-bar" ${u.running || u.requested ? '' : 'hidden'}><b></b></div>
        <button class="wide" id="upd-btn" type="button" ${u.supported ? '' : 'disabled'}>${u.running || u.requested ? 'Prüft und installiert …' : 'Jetzt aktualisieren'}</button>
      </div>
      <p>${u.supported ? 'Startet die neue Version nicht sauber, kehrt das Gerät von selbst zur vorigen zurück.' : 'Updates gibt es nur auf dem Gerät.'}</p>
    </div>
    <div class="card">
      <h4>Auto-Pause</h4>
      ${seg('auto_pause_minutes', s.options.auto_pause_minutes, s.auto_pause_minutes, apLabel)}
      <p id="ap-text">${apText(s.auto_pause_minutes)}</p>
    </div>
    <div class="card">
      <h4>Weiterhören</h4>
      ${seg('resume_hours', s.options.resume_hours, s.resume_hours, (v) => `${v} Std`)}
      <p>So lange geht eine angefangene Folge an der alten Stelle weiter, danach von vorn.</p>
    </div>
    ${wakeCard(s)}
    <div class="card night-card" id="night-card" hidden></div>
    ${lightCard(s.light)}
    ${la.missing ? '' : '<div id="lamps"></div>'}
    <div class="card" id="vol-card">
      <h4>Lautstärke-Stufen</h4>
      ${lv
        .map(
          (l, i) =>
            `<label class="slider"><span>${names[i]}</span><input type="range" min="${s.options.speaker_range[0]}" max="${s.options.speaker_range[1]}" value="${l.speaker}" data-i="${i}"><output>${l.speaker} %</output></label>`,
        )
        .join('')}
      <p>Die drei Stufen des Lautstärke-Knopfs am Cassetto (Lautsprecher).</p>
    </div>
    ${sp ? spotifyCard(sp) : ''}
    ${sys && sys.available ? systemCard(sys) : ''}
    <div class="card">
      <h4>Gerät</h4>
      <div class="kv"><span>Ausgabe</span><span>Lautsprecher</span></div>
      <div class="kv"><span>Speicher</span><span>${Math.round(u.storage.cover_files / 3)} Cover · ${Math.round(u.storage.cover_bytes / 1048576)} MB</span></div>
      <div class="kv"><span>Figuren</span><span>${st.lib ? st.lib.characters.length : '–'}</span></div>
    </div>
    <div class="card">
      <h4>Verbundene Handys</h4>
      ${dv.devices
        .map(
          (d) => `<div class="prow" style="padding:8px"><span class="tx"><b>${esc(d.name)}${d.current ? '<span class="tagme">Dieses Handy</span>' : ''}</b><span>seit ${fmtDate(d.created_at)} · zuletzt ${fmtDate(d.last_seen)}</span></span>
          <button class="pbtn ghost" type="button" data-dev="${d.id}" data-self="${d.current ? 1 : 0}">Entfernen</button></div>`,
        )
        .join('')}
      <p>Neue Handys verbinden sich mit dem Code, den der Cassetto anzeigt.</p>
    </div>
    ${sys && sys.available ? OFF_CARD : ''}`;

  $$('[data-set]', box).forEach((g) =>
    g.addEventListener('click', async (e) => {
      const b = e.target.closest('[data-v]');
      if (!b) return;
      const key = g.dataset.set;
      try {
        await api('PUT', '/api/settings', { [key]: +b.dataset.v });
        $$('button', g).forEach((x) => x.classList.toggle('on', x === b));
        const v = +b.dataset.v;
        if (key === 'auto_pause_minutes') {
          $('#ap-text', box).textContent = apText(v);
          toast(v === 0 ? 'Auto-Pause: aus (unbegrenzt)' : `Auto-Pause: ${v} Minuten`);
        } else {
          toast(`Weiterhören: ${v} Stunden`);
        }
      } catch (err) {
        toast(err.message);
      }
    }),
  );
  let volT;
  $$('#vol-card input', box).forEach((inp) =>
    inp.addEventListener('input', () => {
      inp.nextElementSibling.textContent = `${inp.value} %`;
      clearTimeout(volT);
      volT = setTimeout(async () => {
        const vals = $$('#vol-card input', box).map((x) => +x.value);
        const levels = lv.map((l, i) => ({ speaker: vals[i], bt: l.bt }));
        try {
          await api('PUT', '/api/settings', { volume_levels: levels });
          toast('Lautstärke-Stufen gespeichert');
        } catch (err) {
          toast(err.message);
          loadDevice();
        }
      }, 400);
    }),
  );
  bindWake(box, s, sl ? sl.items : null);
  bindLight(box, s.light);
  st.lamps = null;
  if (!la.missing) {
    showLamps(la);
    clearTimeout(st.lampT);
    st.lampT = setTimeout(loadLamps, LAMP_EVERY_MS);
  }
  if (st.lampCode) {
    if (!la.missing) openLampAdd(st.lampCode);
    else toast(la.missing.status === 404 ? 'Dieser Cassetto kennt noch kein Nachtlicht' : la.missing.message);
    // bei einem Verbindungsfehler bis zum nächsten Laden behalten
    if (!la.missing || la.missing.status === 404) st.lampCode = null;
  }
  $$('[data-dev]', box).forEach((b) =>
    b.addEventListener('click', async () => {
      const self = b.dataset.self === '1';
      if (self && !confirm('Dieses Handy trennen? Danach brauchst du wieder einen Code vom Cassetto.')) return;
      try {
        await api('DELETE', `/api/devices/${b.dataset.dev}`);
        if (self) return showPair();
        toast('Handy entfernt');
        loadDevice();
      } catch (err) {
        toast(err.message);
      }
    }),
  );
  $('#upd-btn').addEventListener('click', requestUpdate);
  bindPowerOff();
  if (u.running || u.requested) startUpdatePoll(u.status?.time || 0);
}

// ---------- Aufstehlicht ----------

// Minuten als „30 min“, „1 h“, „1,5 h“
const minLabel = (v) => (v < 60 ? `${v} min` : `${String(v / 60).replace('.', ',')} h`);
// „Rot vorher“: 0 heißt Rot erst nach „Jetzt starten“
const redLabel = (v) => (v === 0 ? 'Ab Start' : minLabel(v));

function wakeCard(s) {
  if (s.wake_enabled === undefined) return ''; // ältere Version ohne Aufstehlicht
  const chips = (key, values, cur, label) =>
    `<div class="seg" data-wset="${key}">${values.map((v) => `<button type="button" data-v="${v}" class="${v === cur ? 'on' : ''}">${label(v)}</button>`).join('')}</div>`;
  return `<div class="card" id="wake-card">
      <h4>Aufstehlicht</h4>
      <label class="toggle" for="wake-on">Rot heißt „noch liegen bleiben“, grün „du darfst aufstehen“<input type="checkbox" id="wake-on" ${s.wake_enabled ? 'checked' : ''}></label>
      <div class="wake-body" id="wake-body" ${s.wake_enabled ? '' : 'hidden'}>
        <label class="timerow" for="wake-time"><span>Aufstehen ab<small>Mo – Fr</small></span><input type="time" id="wake-time" value="${esc(s.wake_time)}" required></label>
        <label class="timerow" for="wake-weekend"><span>Wochenende<small>Sa, So</small></span><input type="time" id="wake-weekend" value="${esc(s.wake_weekend_time)}" required></label>
        <div class="wake-sub">Rot vorher</div>
        ${chips('wake_red_minutes', s.options.wake_red_minutes, s.wake_red_minutes, redLabel)}
        <p>„Ab Start“: Rot erst nach „Jetzt starten“ (hier oder am Cassetto in den Einstellungen), sonst so lange vor der Aufstehzeit. Bei Rot gibt es keine Startseite und keine neue Folge.</p>
        <div class="wake-sub">Grün bleibt an</div>
        ${chips('wake_green_minutes', s.options.wake_green_minutes, s.wake_green_minutes, minLabel)}
      </div>
      <div class="kv"><span>Jetzt</span><span id="wake-status">${esc(s.wake_status)}</span></div>
      <div class="night" id="night" hidden></div>
      ${s.wake_start_label === undefined ? '' : `<div class="wake-start">
        <button class="pbtn block" type="button" id="wake-start">${esc(s.wake_start_label)}</button>
        <small id="wake-start-sub">${esc(s.wake_start_sub)}</small>
      </div>`}
      <div class="wake-btns">
        <button class="pbtn ghost block" type="button" id="wake-skip">${esc(skipLabel(s))}</button>
        <button class="pbtn ghost block" type="button" id="wake-preview">10 s am Cassetto zeigen</button>
      </div>
      <p>Aussehen am Cassetto im Lichtlabor einstellen (Logo „cassetto“ 3 s halten).</p>
    </div>`;
}

// Knopf „Heute aus“ / „Morgen früh aus“ / „Wieder an“ (Text vom Cassetto, wie am Gerät)
const skipLabel = (r) => r.wake_skip_label || (r.wake_skipped ? 'Wieder an' : 'Heute aus');

// Dauer der Vorschau am Cassetto (wakelight.rs PREVIEW)
const WAKE_PREVIEW_MS = 13000;

// ---------- Einschlafhörbuch: „Heute Abend“ und „Läuft gerade“ ----------

const NOBOOK =
  '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" d="M4 6.5c2.5-1.3 5.5-1.3 8 .5 2.5-1.8 5.5-1.8 8-.5v12c-2.5-1.3-5.5-1.3-8 .5-2.5-1.8-5.5-1.8-8-.5zM12 7v12M3 3l18 18"/></svg>';
// Zeile wie am Cassetto auf „Gute Nacht“: angefangen „Weiter bei Kapitel N“, sonst Dauer
const nightSub = (it) => (it.chapter && !it.heard ? `Weiter bei Kapitel ${it.chapter}` : dur(it.duration_ms));
// „Stopp nach“: 0 = am Ende des Hörbuchs (ganz abspielen)
const stopLabel = (v) => (v === 0 ? 'Hörbuch<small>ende</small>' : `${v}`);
const stopText = (v) => (v === 0 ? 'bis Hörbuchende' : `${v} Min`);
// Uhrzeit in `min` Minuten (Uhr des Handys; nur Vorschau vor dem Start)
const clockIn = (min) => new Date(Date.now() + min * 60000).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' });
// Solange ein Hörbuch läuft, sparsam nachfragen (Rest in Minuten); während
// des Ausblendens (60 s am Cassetto) etwas öfter, bis es fertig gemeldet ist
const NIGHT_POLL_MS = 30000;
const NIGHT_FADE_POLL_MS = 10000;
// „Jetzt starten“ nach einem Zustandswechsel kurz gesperrt (kein Doppeltipp)
const START_HOLD_MS = 1000;

function nobookAv() {
  return `<span class="av nobook">${NOBOOK}</span>`;
}

// Auswahl „Heute Abend“: Sheet mit „Ohne Hörbuch“ und der Liste
function openNightPick(items, sel, onPick) {
  sheetToken();
  const row = (id, av, title, sub) =>
    `<button class="prow tap np-row" type="button" data-ep="${id ?? ''}">${av}<span class="tx"><b>${esc(title)}</b><span>${esc(sub)}</span></span><span class="chk${
      id === sel ? ' on' : ''
    }" aria-hidden="true"></span></button>`;
  host().innerHTML = `<div class="sheet-bg" id="sheet-bg"><div class="sheet" role="dialog" aria-label="Hörbuch für heute Abend">
    <div class="sheet-top"><h3>Heute Abend</h3><button class="x" type="button" id="np-x" aria-label="Schließen">✕</button></div>
    <div class="alist">${row(null, nobookAv(), 'Ohne Hörbuch', 'Nur Rot, kein Hörbuch')}${items
      .map((it) => row(it.id, coverAv(it), it.title, nightSub(it)))
      .join('')}</div>
    <p class="hint">Die Liste pflegst du unter Figuren → Einschlafhörbücher. Am Cassetto steht dieselbe Wahl vorne.</p></div></div>`;
  $$('.np-row').forEach((b) =>
    b.addEventListener('click', () => {
      closeSheet();
      onPick(b.dataset.ep ? +b.dataset.ep : null);
    }),
  );
  $('#np-x').addEventListener('click', closeSheet);
  $('#sheet-bg').addEventListener('click', (e) => e.target.id === 'sheet-bg' && closeSheet());
}

function bindWake(box, s, items) {
  const card = $('#wake-card', box);
  if (!card) return;
  let cur = s;
  // Einschlafhörbücher (`null`: ältere Version ohne Liste) und Wahl für heute Abend
  const list = items || [];
  const inList = (id) => list.find((x) => x.id === id) || null;
  const pick = { ep: null, stop: 30 };
  // „Hörbuch jetzt stoppen“ gesendet (Folge), bis der Cassetto den Stopp speichert
  let stopping = null;
  // „Jetzt starten“ gesperrt: Anfrage läuft bzw. gerade gewechselt
  let startBusy = false;
  // fehlgeschlagene Nachfragen in Folge (Backoff)
  let fails = 0;
  const night = $('#night', card);
  const ncard = $('#night-card', box);
  // „Heute Abend“ braucht die Liste; „Läuft gerade“ nur `sleep_status`
  const sleepOn = s.sleep_stop !== undefined && items !== null;
  const runOn = s.sleep_status !== undefined;
  const fadingOf = (z) => !!z && !z.ended && (z.fading || z.minutes_left === 0 || stopping === z.episode);
  clearInterval(st.wakeMin);
  // Uhrzeit-Felder: noch nicht gesendete Eingabe (Feld → Timer)
  const pending = new Map();
  const show = (r) => {
    // alte Karte (Tab neu geladen): weder anzeigen noch Zeitgeber anfassen
    if (!card.isConnected) return;
    cur = r;
    if (sleepOn) {
      pick.ep = inList(r.sleep_episode) ? r.sleep_episode : null;
      pick.stop = r.sleep_stop;
    }
    $('#wake-status', card).textContent = r.wake_status;
    $('#wake-body', card).hidden = !r.wake_enabled;
    $('#wake-on', card).checked = r.wake_enabled;
    // Felder aus der Antwort, außer dort wird gerade getippt
    for (const [id, key] of [['#wake-time', 'wake_time'], ['#wake-weekend', 'wake_weekend_time']]) {
      const inp = $(id, card);
      if (!pending.has(inp) && document.activeElement !== inp) inp.value = r[key];
    }
    const skip = $('#wake-skip', card);
    skip.textContent = skipLabel(r);
    // ohne sichere Uhrzeit (kein Morgen) oder aus: nichts auszusetzen
    skip.disabled = !r.wake_enabled || !r.wake_morning;
    const start = $('#wake-start', card);
    if (start) {
      start.textContent = r.wake_start_label;
      start.classList.toggle('ghost', !!r.wake_started);
      // nur ohne sichere Uhrzeit gesperrt; „zu früh“/„vorbei“ prüft der
      // Cassetto beim Eintreffen (die Seite kann lange offen sein)
      start.disabled = !r.wake_morning || startBusy;
      $('#wake-start-sub', card).textContent = r.wake_start_sub + startSuffix(r);
    }
    if (sleepOn) renderNight();
    if (runOn) {
      const z = r.sleep_status;
      // der Cassetto hat den Stopp gespeichert (bzw. es ist vorbei): sein Stand gilt
      if (!z || z.ended || z.episode !== stopping || z.fading) stopping = null;
      renderRunning();
      // läuft ein Hörbuch: Rest nachziehen (sparsam); beim Ausblenden öfter,
      // bis der Cassetto den Stopp fertig meldet
      clearTimeout(st.wakeT);
      if (z && !z.ended) st.wakeT = setTimeout(reload, fadingOf(z) ? NIGHT_FADE_POLL_MS : NIGHT_POLL_MS);
    }
  };
  // Zeile unter „Jetzt starten“: „· Hörbuch stoppt um 20:00“ bzw. „· Hörbuch bis zum Ende“
  const startSuffix = (r) => {
    const z = r.sleep_status;
    if (r.wake_started) {
      if (!z || z.ended || fadingOf(z)) return '';
      return z.book_end ? ' · Hörbuch bis zum Ende' : z.stop_time ? ` · Hörbuch stoppt um ${z.stop_time}` : '';
    }
    if (!sleepOn || !r.wake_can_start || pick.ep === null) return '';
    return pick.stop === 0 ? ' · Hörbuch bis zum Ende' : ` · Hörbuch stoppt um ${clockIn(pick.stop)}`;
  };
  // „Heute Abend“: nur vor dem Start (gestartet zeigt die zweite Karte, was läuft)
  const renderNight = () => {
    night.hidden = cur.wake_started;
    if (night.hidden) return;
    if (!list.length) {
      night.innerHTML = `<div class="sec">Heute Abend</div>
        <div class="night-empty">${nobookAv()}<span>Noch keine Einschlafhörbücher. Ohne Hörbuch gibt es nur das Rot. <button class="linkbtn" type="button" id="night-list">Zur Liste der Einschlafhörbücher</button></span></div>`;
      return;
    }
    const it = inList(pick.ep);
    const opts = cur.options?.sleep_stop || [15, 30, 45, 60, 0];
    night.innerHTML = `<div class="sec">Heute Abend</div>
      <button class="prow tap pick" type="button" id="night-pick" aria-haspopup="dialog">${it ? coverAv(it) : nobookAv()}<span class="tx"><b>${esc(it ? it.title : 'Ohne Hörbuch')}</b><span>${esc(
        it ? nightSub(it) : 'Nur Rot, kein Hörbuch',
      )}</span></span><span class="chev" aria-hidden="true">▾</span></button>
      <div class="wake-sub">Stopp nach</div>
      <div class="seg" id="night-stop">${opts
        .map((v) => `<button type="button" data-stop="${v}" class="${it && v === pick.stop ? 'on' : ''}" ${it ? '' : 'disabled'}>${stopLabel(v)}</button>`)
        .join('')}</div>`;
  };
  // zweite Karte: läuft gerade bzw. für heute aus
  const renderRunning = () => {
    const z = cur.sleep_status;
    ncard.hidden = !z;
    if (!z) return;
    const av = coverAv({ title: z.title || '?', cover: z.cover, c1: z.c1, c2: z.c2 });
    const title = z.title || 'Einschlafhörbuch';
    if (z.ended) {
      ncard.innerHTML = `<div class="sec">Einschlafhörbuch</div>
        <div class="prow pick done">${av}<span class="tx"><b>${esc(title)}</b><span>Hörbuch ist für heute aus</span></span></div>`;
      return;
    }
    const fading = fadingOf(z);
    ncard.innerHTML = `<div class="sec">Läuft gerade</div>
      <div class="prow pick">${av}<span class="tx"><b>${esc(title)}</b><span>${esc(fading ? 'Wird ausgeblendet …' : z.text)}</span></span></div>
      <button class="pbtn block danger" type="button" id="night-stop-now" ${fading ? 'disabled' : ''}>${fading ? 'Wird ausgeblendet …' : 'Hörbuch jetzt stoppen'}</button>`;
  };
  // Anfragen nacheinander; nur die Antwort der letzten zählt (ältere sind
  // überholt und würden Felder und Zustand zurückdrehen)
  let chain = Promise.resolve();
  let seq = 0;
  const save = (body, msg) => {
    const my = ++seq;
    const run = async () => {
      try {
        const r = await api('PUT', '/api/settings', body);
        if (my === seq) show(r);
        if (msg) toast(msg(r));
        return r;
      } catch (err) {
        toast(err.message);
        if (my === seq) loadDevice();
        return null;
      }
    };
    chain = chain.then(run);
    return chain;
  };
  // Neuladen des Tabs wartet auf laufende Speicherungen (sonst zeigt die
  // neue Karte den alten Wert)
  st.wakeIdle = () => chain;
  // Zustand neu (nach dem Start, während ein Hörbuch läuft); hinter den
  // Speicherungen, nur solange die Karte steht
  const reload = () => {
    if (!card.isConnected) return;
    const my = ++seq;
    chain = chain.then(async () => {
      try {
        const r = await api('GET', '/api/settings');
        fails = 0;
        if (my === seq) show(r);
      } catch (err) {
        if (err.status === 401 || !card.isConnected) return;
        // nicht erreichbar: weiter nachfragen, immer seltener (bis 2 min)
        fails += 1;
        clearTimeout(st.wakeT);
        st.wakeT = setTimeout(reload, Math.min(120000, 5000 * 2 ** (fails - 1)));
      }
    });
  };
  // Vorschau „Hörbuch stoppt um …“ (Uhr des Handys) minütlich auffrischen,
  // solange die Karte zu sehen ist
  st.wakeMin = setInterval(() => {
    if (!card.isConnected) return clearInterval(st.wakeMin);
    if (document.visibilityState !== 'visible' || startBusy) return;
    const sub = $('#wake-start-sub', card);
    if (sub) sub.textContent = cur.wake_start_sub + startSuffix(cur);
  }, 60000);
  const saveChoice = () =>
    save({ sleep_episode: pick.ep, sleep_stop: pick.stop }, (r) => {
      const it = inList(r.sleep_episode);
      return it ? `Heute Abend: ${it.title} · ${stopText(r.sleep_stop)}` : 'Heute Abend: ohne Hörbuch';
    });
  if (runOn) {
    // Einmal tippen genügt: nichts geht verloren (Hörstand bleibt, Rot läuft
    // weiter), und es blendet ohnehin 60 s aus
    ncard.addEventListener('click', async (e) => {
      const b = e.target.closest('#night-stop-now');
      if (!b || b.disabled) return;
      b.disabled = true;
      try {
        await api('POST', '/api/sleep/stop');
        stopping = cur.sleep_status?.episode ?? null;
        toast('Hörbuch wird ausgeblendet');
        // Karte und Zeile neu; nachsehen, bis der Cassetto den Stopp meldet
        show(cur);
      } catch (err) {
        toast(err.message);
        reload();
      }
    });
  }
  if (sleepOn) {
    night.addEventListener('click', (e) => {
      if (e.target.closest('#night-pick')) {
        openNightPick(list, pick.ep, (id) => {
          pick.ep = id;
          renderNight();
          show({ ...cur, sleep_episode: id });
          saveChoice();
        });
        return;
      }
      if (e.target.closest('#night-list')) {
        setTab('figs');
        openSleep();
        return;
      }
      const b = e.target.closest('[data-stop]');
      if (!b || b.disabled) return;
      pick.stop = +b.dataset.stop;
      show({ ...cur, sleep_stop: pick.stop });
      saveChoice();
    });
  }
  show(s);
  $('#wake-on', card).addEventListener('change', (e) =>
    save({ wake_enabled: e.target.checked }, (r) => (r.wake_enabled ? 'Aufstehlicht an' : 'Aufstehlicht aus')),
  );
  // Uhrzeit: Tastatureingabe meldet jeden Teil (01:00, 10:00 …) – erst
  // 600 ms nach der letzten Änderung bzw. beim Verlassen des Felds senden.
  // Verglichen wird mit dem zuletzt gesendeten Wert (zurückstellen während
  // eine Speicherung läuft, geht sonst verloren).
  const sent = {};
  const flushers = [];
  for (const [id, key, name] of [
    ['#wake-time', 'wake_time', 'Aufstehen wochentags'],
    ['#wake-weekend', 'wake_weekend_time', 'Aufstehen am Wochenende'],
  ]) {
    const inp = $(id, card);
    const send = () => {
      clearTimeout(pending.get(inp));
      pending.delete(inp);
      if (!inp.value) return; // halb gelöschtes Feld
      const v = inp.value.slice(0, 5);
      if (v === (sent[key] ?? cur[key])) return;
      sent[key] = v;
      save({ [key]: v }, (r) => `${name}: ${r[key]}`).then((r) => {
        if (!r && sent[key] === v) delete sent[key]; // gescheitert: erneut senden erlauben
      });
    };
    const later = () => {
      clearTimeout(pending.get(inp));
      pending.set(inp, setTimeout(send, 600));
    };
    inp.addEventListener('input', later);
    inp.addEventListener('change', later);
    inp.addEventListener('blur', () => pending.has(inp) && send());
    flushers.push(() => pending.has(inp) && send());
  }
  // Seite wird verborgen/geschlossen: offene Eingaben sofort senden
  st.flushWake = () => flushers.forEach((f) => f());
  $$('[data-wset]', card).forEach((g) =>
    g.addEventListener('click', async (e) => {
      const b = e.target.closest('[data-v]');
      if (!b) return;
      const key = g.dataset.wset;
      const r = await save({ [key]: +b.dataset.v }, (r) =>
        key === 'wake_red_minutes'
          ? r.wake_red_minutes === 0
            ? 'Rot ab Start (von Hand)'
            : `Rot ${minLabel(r.wake_red_minutes)} vorher`
          : `Grün bleibt ${minLabel(r.wake_green_minutes)} an`,
      );
      if (r) $$('button', g).forEach((x) => x.classList.toggle('on', +x.dataset.v === r[key]));
    }),
  );
  // Den Morgen bestimmt der Cassetto beim Eintreffen (nicht das Datum von
  // vorhin, als die Seite geladen wurde)
  $('#wake-skip', card).addEventListener('click', () =>
    save({ wake_skip_current: !cur.wake_skipped }, (r) =>
      r.wake_skipped
        ? `Aus für ${r.wake_morning_label} – danach wieder an`
        : `Aufstehlicht für ${r.wake_morning_label} wieder an`,
    ),
  );
  // Starten: Rot ab jetzt bis zur Aufstehzeit (Morgen bestimmt der Cassetto)
  // Mit Hörbuch: dieselbe Anfrage nimmt die Wahl mit; der Ton beginnt am
  // Cassetto sofort, das Rot, sobald die Einstellungen dort zu sind
  $('#wake-start', card)?.addEventListener('click', async (e) => {
    // gesperrt, solange die Anfrage läuft und kurz danach (Doppeltipp)
    if (startBusy || e.currentTarget.disabled) return;
    startBusy = true;
    e.currentTarget.disabled = true;
    const starting = !cur.wake_started;
    const body = { wake_start_current: starting };
    if (starting && sleepOn) Object.assign(body, { sleep_episode: pick.ep, sleep_stop: pick.stop });
    const book = starting && sleepOn ? inList(pick.ep) : null;
    const r = await save(body, (r) =>
      !r.wake_started ? 'Start zurückgenommen' : book ? `Gestartet mit „${book.title}“: ${r.wake_status}` : `Gestartet: ${r.wake_status}`,
    );
    setTimeout(() => {
      startBusy = false;
      show(cur);
      // die Nacht schreibt der Cassetto gleich danach: kurz darauf nachsehen
      if (r?.wake_started && book) reload();
    }, START_HOLD_MS);
  });
  const prev = $('#wake-preview', card);
  prev.addEventListener('click', async () => {
    if (prev.disabled) return;
    prev.disabled = true;
    try {
      await api('POST', '/api/wake/preview');
      toast('Der Cassetto zeigt das Aufstehlicht');
      prev.textContent = 'Läuft am Cassetto …';
      // so lange wie die Vorschau am Cassetto (zweimal drücken startet sie neu)
      setTimeout(() => {
        prev.disabled = false;
        prev.textContent = '10 s am Cassetto zeigen';
      }, WAKE_PREVIEW_MS);
    } catch (err) {
      toast(err.message);
      prev.disabled = false;
    }
  });
}

// ---------- Licht einstellen (Sockellicht und Nachtlicht) ----------

const LIGHT_EFFECTS = [
  ['ruhig', 'Ruhig'],
  ['puls', 'Puls'],
  ['wechsel', 'Farbwechsel'],
  ['lauf', 'Lauflicht'],
  ['regenbogen', 'Regenbogen'],
];
// so gewählt, dass die LEDs den Namen treffen (am Bildschirm etwas heller)
const LIGHT_COLORS = [
  ['#ff0000', 'Rot'],
  ['#ff7b00', 'Orange'],
  ['#ffac5a', 'Warmweiß'],
  ['#00ff00', 'Grün'],
  ['#0000ff', 'Blau'],
  ['#ba00ff', 'Violett'],
];
// ohne Rot und Grün: Die gehören am Nachtlicht dem Aufstehen
const LAMP_COLORS = [
  ['#ffac5a', 'Warmweiß'],
  ['#ff7b00', 'Orange'],
  ['#ff5a8a', 'Rosa'],
  ['#ba00ff', 'Violett'],
  ['#0000ff', 'Blau'],
];

const lightSeg = (name, items) =>
  `<div class="seg" data-lset="${name}">${items.map(([v, t]) => `<button type="button" data-v="${v}">${t}</button>`).join('')}</div>`;

const press = (b, on) => {
  b.classList.toggle('on', on);
  b.setAttribute('aria-pressed', on);
};

function lookHtml(colors, o) {
  const range = (key, label, [min, max]) =>
    `<label class="slider wide-label"><span>${label}</span><input type="range" data-look="${key}" min="${min}" max="${max}"><output></output></label>`;
  return `${lightSeg('effect', LIGHT_EFFECTS)}
        <div class="swatches" role="group" aria-label="Farbe">
          ${colors.map(([c, n]) => `<button type="button" class="swatch" data-c="${c}" style="--c:${c}" aria-label="${n}" title="${n}"></button>`).join('')}
          <label class="swatch free" title="Eigene Farbe"><input type="color" aria-label="Eigene Farbe"></label>
        </div>
        <p class="look-many">Mehrere Farben antippen, das Licht wechselt der Reihe nach.</p>
        <button class="linkbtn look-free-off" type="button">Eigene Farbe entfernen</button>
        ${range('level', 'Helligkeit', o.level_range)}
        ${range('seconds', 'Durchgang', o.seconds_range)}`;
}

// `get`: aktueller Stand, `save(patch, warten)`. Zurück kommt die Funktion, die
// den Stand zeigt.
function bindLook(el, colors, max, get, save) {
  const free = $('.free input', el);
  const known = (c) => colors.some(([k]) => k === c);
  const many = () => get().effect === 'wechsel';
  const ownColor = () => get().colors.find((c) => !known(c));
  // Farbe an- oder abwählen; beim Farbwechsel mehrere, mindestens eine bleibt
  const pick = (c) => {
    if (!many()) return save({ colors: [c] });
    const cur = get().colors;
    const list = cur.includes(c) ? cur.filter((x) => x !== c) : [...cur, c];
    if (!list.length) return;
    if (list.length > max) return toast(`Höchstens ${max} Farben`);
    save({ colors: list });
  };
  // eine neue eigene Farbe ersetzt die vorige eigene
  const pickFree = (c) => {
    const old = ownColor();
    if (!many() || (!old && !get().colors.includes(c))) return pick(c);
    if (old) save({ colors: [...new Set(get().colors.map((x) => (x === old ? c : x)))] });
  };
  $('[data-lset="effect"]', el).addEventListener('click', (e) => {
    const effect = e.target.closest('[data-v]')?.dataset.v;
    if (!effect) return;
    const patch = { effect };
    // ein Wechsel braucht zwei Farben
    if (effect === 'wechsel' && get().colors.length < 2) {
      const [c] = get().colors;
      patch.colors = [c, colors.map(([k]) => k).find((k) => k !== c)];
    }
    save(patch);
  });
  $('.swatches', el).addEventListener('click', (e) => {
    const b = e.target.closest('button[data-c]');
    if (b) pick(b.dataset.c);
  });
  free.addEventListener('change', () => pickFree(free.value));
  $('.look-free-off', el).addEventListener('click', () => {
    pick(ownColor());
    // sonst meldet der Farbwähler dieselbe Farbe nicht noch einmal
    free.value = '#808080';
  });
  $$('[data-look]', el).forEach((inp) => inp.addEventListener('input', () => save({ [inp.dataset.look]: +inp.value }, 250)));
  return () => {
    const cur = get();
    $$('[data-lset="effect"] button', el).forEach((b) => press(b, b.dataset.v === cur.effect));
    const sel = many() ? cur.colors : cur.colors.slice(0, 1);
    $$('button.swatch', el).forEach((b) => press(b, sel.includes(b.dataset.c)));
    const own = sel.find((c) => !known(c));
    $('.free', el).classList.toggle('on', !!own);
    $('.free', el).style.setProperty('--c', own || 'transparent');
    // nicht unter dem offenen Farbwähler ändern
    if (own && document.activeElement !== free) free.value = own;
    $('.swatches', el).hidden = cur.effect === 'regenbogen';
    $('.look-many', el).hidden = !many();
    $('.look-free-off', el).hidden = !(many() && own && sel.length > 1);
    $$('[data-look]', el).forEach((inp) => {
      const key = inp.dataset.look;
      // nicht unter dem Finger verschieben
      if (document.activeElement !== inp) inp.value = cur[key];
      inp.nextElementSibling.textContent = `${cur[key]} ${key === 'level' ? '%' : 's'}`;
    });
    $('[data-look="seconds"]', el).parentElement.hidden = cur.effect === 'ruhig';
  };
}

// Änderungen sofort zeigen, dann speichern (`wait`: Schieber sammeln). Es gehen nur
// die geänderten Felder hinaus: Ein zweites Handy oder das Rot kann das Licht
// inzwischen geändert haben. Anfragen laufen nacheinander, nur die Antwort nach
// der letzten Änderung zählt. `saved`: jede Antwort, auch eine schon überholte.
function lightSaver({ show, apply, put, saved, done, failed }) {
  let open = {};
  let chain = Promise.resolve();
  let seq = 0;
  let busy = 0;
  let timer;
  const run = (job) => {
    const my = seq;
    busy++;
    chain = chain.then(async () => {
      try {
        const r = await job();
        saved?.(r);
        if (my === seq) done(r);
      } catch (err) {
        toast(err.message);
        if (my === seq) failed(err);
      }
      busy--;
    });
  };
  const send = () => {
    clearTimeout(timer);
    if (!Object.keys(open).length) return;
    const patch = open;
    open = {};
    run(() => put(patch));
  };
  return {
    send,
    save(patch, wait = 0) {
      apply(patch);
      open = { ...open, ...patch };
      seq++;
      show();
      clearTimeout(timer);
      if (wait) timer = setTimeout(send, wait);
      else send();
    },
    // eigener Auftrag in derselben Reihe
    then(job) {
      send();
      seq++;
      run(job);
    },
    idle: () => chain,
    // nichts offen und nichts unterwegs?
    calm: () => !busy && !Object.keys(open).length,
  };
}

// ---------- Sockellicht ----------

// `null`: kein Lichtstreifen eingebaut, `undefined`: ältere Version
function lightCard(l) {
  if (!l) return '';
  return `<div class="card" id="light-card">
      <h4>Sockellicht</h4>
      <p id="light-problem"><b class="bad"></b></p>
      <label class="toggle" for="light-auto">Leuchtet von selbst<input type="checkbox" id="light-auto"></label>
      <div class="wake-body" id="light-auto-body">
        ${lightSeg('auto_level', [[0, 'Dunkel'], [1, 'Mittel'], [2, 'Hell']])}
        <p>Beim Einschlafhörbuch orange, danach dunkel. Zum Aufstehlicht rot und grün.</p>
      </div>
      <label class="toggle" for="light-on">Eigenes Licht<input type="checkbox" id="light-on"></label>
      <div class="wake-body" id="light-own">
        ${lookHtml(LIGHT_COLORS, l)}
        <p id="light-off-when"></p>
      </div>
    </div>`;
}

function bindLight(box, first) {
  const card = $('#light-card', box);
  if (!card) return;
  let cur = first;
  let showLook;
  const show = () => {
    // soll nichts leuchten, stört auch nichts
    $('#light-problem', card).hidden = !cur.problem || !(cur.auto || cur.on);
    $('#light-problem b', card).textContent = cur.problem || '';
    $('#light-auto', card).checked = cur.auto;
    $('#light-auto-body', card).hidden = !cur.auto;
    $('#light-on', card).checked = cur.on;
    $('#light-own', card).hidden = !cur.on;
    $$('[data-lset="auto_level"] button', card).forEach((b) => press(b, +b.dataset.v === cur.auto_level));
    showLook();
    $('#light-off-when', card).textContent = cur.auto
      ? 'Rot und Grün vom Aufstehlicht gehen vor. Beim Rot und beim Ausschalten des Cassetto geht das eigene Licht aus.'
      : 'Geht beim Ausschalten des Cassetto aus.';
  };
  const saver = lightSaver({
    show,
    apply: (patch) => (cur = { ...cur, ...patch }),
    put: (light) => api('PUT', '/api/settings', { light }),
    done: (r) => {
      if (!r.light) return;
      cur = r.light;
      if (card.isConnected) show();
    },
    failed: () => card.isConnected && loadDevice(),
  });
  st.lightIdle = saver.idle;
  st.flushLight = saver.send;
  showLook = bindLook($('#light-own', card), LIGHT_COLORS, cur.colors_max, () => cur, saver.save);
  $('#light-auto', card).addEventListener('change', (e) => saver.save({ auto: e.target.checked }));
  $('#light-on', card).addEventListener('change', (e) => saver.save({ on: e.target.checked }));
  $('[data-lset="auto_level"]', card).addEventListener('click', (e) => {
    const b = e.target.closest('[data-v]');
    if (b) saver.save({ auto_level: +b.dataset.v });
  });
  show();
}

// ---------- Nachtlicht ----------

const LAMP_EVERY_MS = 3000;
const LAMP_HELP_MS = 45000;

function lampCard(l, o) {
  const time = (key, label, small) =>
    `<label class="timerow"><span>${label}<small>${small}</small></span><input type="time" data-ltime="${key}" required></label>`;
  return `<div class="card lamp-card" data-lamp="${l.id}">
      <h4></h4>
      <div class="lamp-now"><i class="bulb" aria-hidden="true"></i><div role="status"><b></b><span></span></div></div>
      <p class="lamp-problem"><b class="bad"></b></p>
      <button class="pbtn ghost block lamp-switch" type="button"></button>
      <label class="toggle">Folgt dem Aufstehlicht<input type="checkbox" data-lkey="follow"></label>
      <div class="wake-body" data-if="follow">
        <p class="lamp-wake">Das Aufstehlicht ist aus. Rot und Grün kommen erst, wenn du es oben einschaltest.</p>
        ${time('night', 'Nacht ab', 'bis zum Aufstehen')}
        <label class="toggle">Rot in der Nacht<input type="checkbox" data-lkey="red"></label>
        <p class="lamp-dark">Grün kommt morgens trotzdem.</p>
      </div>
      <label class="toggle">Eigenes Licht<input type="checkbox" data-lkey="own"></label>
      <div class="wake-body" data-if="own">
        ${time('own_from', 'Leuchtet ab', 'bis die Nacht beginnt')}
        ${time('own_until', 'Leuchtet bis', '')}
        <p class="lamp-never">Um diese Zeit ist schon Nacht, das eigene Licht bleibt aus. Wähle eine frühere Uhrzeit.</p>
        ${lookHtml(LAMP_COLORS, o)}
      </div>
      <button class="linkbtn lamp-edit" type="button">Name ändern oder entfernen</button>
    </div>`;
}

// Farbe der Lampe jetzt
function bulbColor(l) {
  if (l.now === 'rot') return '#e02020';
  if (l.now === 'gruen' || l.now === 'uebergang') return '#22b14c';
  if (l.now !== 'eigen') return '';
  if (l.effect === 'regenbogen') return 'conic-gradient(red,#ff0,#0f0,#0ff,#00f,#f0f,red)';
  return l.effect === 'wechsel' ? `linear-gradient(120deg,${l.colors.join()})` : l.colors[0];
}

// Zählt jede Änderung mit: Eine ältere Abfrage zeigt sonst kurz den Stand davor.
async function changeLamp(...args) {
  st.lampEdits++;
  try {
    return await api(...args);
  } finally {
    st.lampEdits++;
  }
}

function bindLamp(card, o, first) {
  let cur = first;
  // zuletzt vom Cassetto gehört; gilt wieder, wenn Speichern scheitert
  let safe = first;
  let trouble = '';
  let showLook;
  // nur Änderungen: Vorleseprogramme lesen die Zeile sonst dauernd neu
  const text = (sel, t) => $(sel, card).textContent !== t && ($(sel, card).textContent = t);
  const show = () => {
    $('h4', card).textContent = cur.name === 'Nachtlicht' ? cur.name : `Nachtlicht „${cur.name}“`;
    const head = { wartet: 'Noch nicht verbunden', getrennt: 'Nicht erreichbar' }[cur.state] || (cur.problem ? 'Aus wegen einer Störung' : '');
    $('.bulb', card).style.background = head || trouble ? '' : bulbColor(cur);
    text('.lamp-now b', head || cur.now_text);
    text('.lamp-now span', trouble || cur.sync_text);
    $('.lamp-problem', card).hidden = !cur.problem;
    $('.lamp-problem b', card).textContent = cur.problem || '';
    const sw = $('.lamp-switch', card);
    sw.hidden = cur.state === 'wartet' || !!cur.problem;
    sw.disabled = cur.switch === null;
    sw.textContent = cur.switch_label;
    $$('[data-lkey]', card).forEach((x) => (x.checked = cur[x.dataset.lkey]));
    $$('[data-if]', card).forEach((x) => (x.hidden = !cur[x.dataset.if]));
    $$('[data-ltime]', card).forEach((x) => document.activeElement !== x && (x.value = cur[x.dataset.ltime]));
    $('.lamp-wake', card).hidden = cur.wake_enabled;
    $('.lamp-dark', card).hidden = cur.red;
    $('.lamp-never', card).hidden = !cur.own_never;
    $('[data-ltime="own_from"]', card).previousElementSibling.lastElementChild.hidden = !cur.follow;
    $('[data-ltime="own_until"]', card).parentElement.hidden = cur.follow;
    showLook();
  };
  const path = `/api/lamps/${cur.id}`;
  const saver = lightSaver({
    show,
    apply: (patch) => {
      st.lampEdits++;
      trouble = '';
      cur = { ...cur, ...patch, sync_text: 'Wird gespeichert …' };
    },
    put: (patch) => changeLamp('PATCH', path, patch),
    saved: (r) => (safe = r.lamps?.find((l) => l.id === first.id) || safe),
    done: showLamps,
    failed: (err) => {
      cur = safe;
      trouble = `Nicht gespeichert: ${err.message}`;
      show();
      // auch das Feld, in dem noch jemand steht
      $$('[data-ltime],[data-look]', card).forEach((x) => (x.value = cur[x.dataset.ltime || x.dataset.look]));
    },
  });
  showLook = bindLook($('[data-if="own"]', card), LAMP_COLORS, o.colors_max, () => cur, saver.save);
  $$('[data-lkey]', card).forEach((x) => x.addEventListener('change', () => saver.save({ [x.dataset.lkey]: x.checked })));
  $$('[data-ltime]', card).forEach((x) => {
    // Safari meldet jede Raste des Uhrzeit-Rads
    x.addEventListener('change', () => x.value && saver.save({ [x.dataset.ltime]: x.value }, 600));
    x.addEventListener('blur', () => !x.value && (x.value = cur[x.dataset.ltime]));
  });
  $('.lamp-switch', card).addEventListener('click', () => {
    if (cur.switch !== null) saver.then(() => changeLamp('POST', `${path}/switch`, { on: cur.switch }));
  });
  $('.lamp-edit', card).addEventListener('click', () => openLampEdit(cur));
  show();
  return {
    id: cur.id,
    saver,
    // nicht über eine Eingabe hinweg, die noch unterwegs ist
    update(l) {
      if (!saver.calm()) return;
      cur = safe = l;
      trouble = '';
      show();
    },
    // der Cassetto selbst antwortet nicht
    offline() {
      if (!saver.calm() || trouble) return;
      trouble = 'Der Cassetto ist gerade nicht erreichbar.';
      show();
    },
  };
}

// Lampen neu zeigen; bestehende Karten bleiben stehen (offene Eingaben)
function showLamps(r) {
  const box = $('#lamps');
  if (!box || !r?.lamps) return;
  const cards = st.lamps || [];
  if (box.childElementCount && cards.map((c) => c.id).join() === r.lamps.map((l) => l.id).join()) {
    // `done` läuft noch im Auftrag selbst, deshalb erst danach
    setTimeout(() => r.lamps.forEach((l, i) => cards[i].update(l)));
    return;
  }
  const add = (text) => `<button class="pbtn ghost block" id="lamp-add" type="button">${text}</button>`;
  box.innerHTML = r.lamps.length
    ? r.lamps.map((l) => lampCard(l, r)).join('') + (r.lamps.length < r.lamps_max ? add('Weiteres Nachtlicht hinzufügen') : '')
    : `<div class="card"><h4>Nachtlicht</h4><p>Leuchtende Kugel für die Steckdose. Sie zeigt Rot und Grün wie das Aufstehlicht und abends deine Farbe.</p>${add('Nachtlicht hinzufügen')}</div>`;
  st.lamps = r.lamps.map((l) => bindLamp($(`[data-lamp="${l.id}"]`, box), r, l));
  $('#lamp-add')?.addEventListener('click', () => openLampAdd());
}

// Stand holen und dranbleiben, solange der Gerät-Tab offen ist
async function loadLamps() {
  clearTimeout(st.lampT);
  const seq = (st.lampSeq = (st.lampSeq || 0) + 1);
  const edits = st.lampEdits;
  const r = await api('GET', '/api/lamps').catch(() => null);
  if (seq !== st.lampSeq) return;
  // inzwischen etwas geändert: Die Antwort ist schon veraltet
  if (r && edits === st.lampEdits) showLamps(r);
  if (!r) st.lamps?.forEach((l) => l.offline());
  if (st.tab === 'dev' && document.visibilityState === 'visible') st.lampT = setTimeout(loadLamps, LAMP_EVERY_MS);
}

function lampSheet(title, body) {
  const seq = sheetToken();
  host().innerHTML = `<div class="sheet-bg" id="sheet-bg"><div class="sheet" role="dialog" aria-label="${title}">
    <div class="sheet-top"><h3>${title}</h3><button class="x" type="button" id="lamp-x" aria-label="Schließen">✕</button></div>
    ${body}</div></div>`;
  $('#lamp-x').addEventListener('click', closeSheet);
  $('#sheet-bg').addEventListener('click', (e) => e.target.id === 'sheet-bg' && closeSheet());
  return () => st.sheetSeq === seq;
}

const lampName = (v) => `<label class="lfield" for="lamp-name">Name<input id="lamp-name" type="text" maxlength="30" value="${esc(v)}" autocomplete="off" required></label>`;

// `code`: aus dem QR-Code. Hinzugefügt wird erst nach dem Tippen auf den Knopf.
function openLampAdd(code = '') {
  const live = lampSheet(
    'Nachtlicht hinzufügen',
    `<form id="lamp-form" class="lform">
      <p class="hint">Lampe einstecken, sie atmet dann weiß. Der Code steht auf ihrer Rückseite. Am schnellsten geht es, wenn du dort den QR-Code mit der Kamera-App scannst.</p>
      <label class="lfield" for="lamp-code">Code<input id="lamp-code" class="mono" type="text" placeholder="XXXX-XXXX-XXXX-XXXX" autocapitalize="characters" autocomplete="off" autocorrect="off" spellcheck="false" required></label>
      ${lampName('Nachtlicht')}
      <p class="err" id="lamp-err" role="alert" hidden></p>
      <button class="wide" id="lamp-go">Hinzufügen</button>
    </form>`,
  );
  const inp = $('#lamp-code');
  const groups = (v) => v.toUpperCase().replace(/[^0-9A-Z]/g, '').slice(0, 16).replace(/(.{4})(?=.)/g, '$1-');
  inp.value = groups(code);
  // nur am Ende gliedern, sonst springt die Schreibmarke
  inp.addEventListener('input', () => inp.selectionStart === inp.value.length && (inp.value = groups(inp.value)));
  $('#lamp-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    const err = $('#lamp-err');
    const go = $('#lamp-go');
    err.hidden = true;
    go.disabled = true;
    try {
      const r = await changeLamp('POST', '/api/lamps', { code: inp.value, name: $('#lamp-name').value });
      if (!live()) return showLamps(r);
      waitForLamp(r.added);
      showLamps(r);
    } catch (x) {
      if (!live()) return;
      err.textContent = x.message;
      err.hidden = false;
      go.disabled = false;
    }
  });
  if (!code) inp.focus();
}

// Begleitet, bis die Lampe sich meldet
function waitForLamp(id) {
  const live = lampSheet(
    'Nachtlicht hinzufügen',
    `<div class="bar busy" id="lamp-bar"><b></b></div>
    <p id="lamp-wait" role="status">Wartet auf die Lampe …</p>
    <button class="wide ghost" type="button" id="lamp-done">Schließen</button>`,
  );
  $('#lamp-done').addEventListener('click', closeSheet);
  const t0 = Date.now();
  const tick = async () => {
    const r = await api('GET', '/api/lamps').catch(() => null);
    if (!live()) return;
    if (r) showLamps(r);
    const l = r?.lamps.find((x) => x.id === id);
    if (r && !l) return closeSheet();
    if (l?.state === 'verbunden') {
      $('#lamp-bar').hidden = true;
      $('#lamp-wait').textContent = `„${l.name}“ ist verbunden und leuchtet ab jetzt nach Plan.`;
      const b = $('#lamp-done');
      b.className = 'wide';
      b.textContent = 'Fertig';
      return;
    }
    if (Date.now() - t0 > LAMP_HELP_MS) {
      $('#lamp-wait').textContent = 'Noch nichts gehört. Steckt die Lampe und atmet sie weiß? Wenn nicht: kurz herausziehen und wieder einstecken. Du kannst hier schließen, sie verbindet sich auch später.';
    }
    setTimeout(tick, 1000);
  };
  tick();
}

function openLampEdit(l) {
  const live = lampSheet(
    `Nachtlicht „${esc(l.name)}“`,
    `<form id="lamp-form" class="lform">${lampName(l.name)}
      <p class="err" id="lamp-err" role="alert" hidden></p>
      <button class="wide">Speichern</button></form>
    <p class="hint">Entfernen löscht die Einstellungen und den Plan, am Cassetto und auf der Lampe.${l.state === 'getrennt' ? ' Sie ist gerade nicht erreichbar und folgt noch ihrem letzten Plan, bis sie wieder da ist.' : ''}</p>
    <button class="wide danger" type="button" id="lamp-del">Nachtlicht entfernen</button>`,
  );
  const fail = (x) => {
    if (!live()) return;
    $('#lamp-err').textContent = x.message;
    $('#lamp-err').hidden = false;
  };
  $('#lamp-form').addEventListener('submit', async (e) => {
    e.preventDefault();
    try {
      showLamps(await changeLamp('PATCH', `/api/lamps/${l.id}`, { name: $('#lamp-name').value }));
      if (live()) closeSheet();
    } catch (x) {
      fail(x);
    }
  });
  let armed = false;
  $('#lamp-del').addEventListener('click', async (e) => {
    const b = e.currentTarget;
    if (!armed) {
      armed = true;
      b.textContent = 'Wirklich entfernen?';
      return;
    }
    b.disabled = true;
    try {
      showLamps(await changeLamp('DELETE', `/api/lamps/${l.id}`));
      if (live()) closeSheet();
      toast(`„${l.name}“ entfernt`);
    } catch (x) {
      b.disabled = false;
      fail(x);
    }
  });
}

// QR-Code der Lampe: `#lampe=<Code>`. Der Code verschwindet gleich aus der
// Adresse (Verlauf, geteilte Links).
function takeLampCode() {
  const m = location.hash.match(/^#lampe=([\w-]+)$/);
  if (!m) return false;
  history.replaceState(null, '', location.pathname + location.search);
  st.lampCode = m[1];
  return true;
}

async function requestUpdate() {
  const btn = $('#upd-btn');
  btn.disabled = true;
  btn.textContent = 'Prüft und installiert …';
  $('#upd-bar').hidden = false;
  const before = st.update?.status?.time || 0;
  try {
    await api('POST', '/api/update');
  } catch (e) {
    btn.disabled = false;
    btn.textContent = 'Jetzt aktualisieren';
    $('#upd-bar').hidden = true;
    return toast(e.message);
  }
  startUpdatePoll(before);
}

function stopUpdatePoll() {
  clearTimeout(st.updatePoll);
  st.updatePoll = null;
}

// Während des Updates startet der Cassetto neu: Verbindungsfehler sind dann normal.
// Zeitgrenzen: Updater startet nicht (Anforderung bleibt liegen) bzw. das
// Update dauert ungewöhnlich lange – dann aufhören und Bescheid geben.
const UPDATE_START_MS = 90 * 1000;
const UPDATE_MAX_MS = 15 * 60 * 1000;

function startUpdatePoll(before) {
  stopUpdatePoll();
  const t0 = Date.now();
  let sawRunning = false;
  const giveUp = (msg) => {
    stopUpdatePoll();
    toast(msg);
    loadDevice();
  };
  const tick = async () => {
    if (Date.now() - t0 > UPDATE_MAX_MS) return giveUp('Das Update dauert ungewöhnlich lange. Bitte später unter „Gerät“ nachsehen.');
    let u;
    try {
      u = await api('GET', '/api/update');
    } catch (e) {
      const btn = $('#upd-btn');
      if (btn) btn.textContent = 'Cassetto startet neu …';
      st.updatePoll = setTimeout(tick, 2000);
      return;
    }
    const done = !u.running && !u.requested && u.status && u.status.time > before;
    if (done) {
      stopUpdatePoll();
      const r = RESULT[u.status.result];
      toast(r ? r[1] : 'Update beendet');
      loadDevice();
      return;
    }
    if (u.running) sawRunning = true;
    if (!sawRunning && !u.running && u.requested && Date.now() - t0 > UPDATE_START_MS) {
      return giveUp('Der Updater startet nicht. Cassetto einmal neu starten und es noch einmal versuchen.');
    }
    const btn = $('#upd-btn');
    if (btn) btn.textContent = u.version !== st.update?.version ? 'Neue Version läuft, Prüfung …' : 'Prüft und installiert …';
    st.updatePoll = setTimeout(tick, 1500);
  };
  st.updatePoll = setTimeout(tick, 1500);
}

// ---------- Herunterfahren ----------

const OFF_CARD = `<div class="card" id="off-card">
      <h4>Ausschalten</h4>
      <p>Immer erst herunterfahren, dann den Strom trennen. Sonst kann die Speicherkarte Schaden nehmen.</p>
      <button class="wide danger" type="button" id="off-btn">Herunterfahren</button>
    </div>`;
// Nachfrage gilt so lange (wie „Neu starten“ am Cassetto: zweimal tippen)
const OFF_CONFIRM_MS = 5 * 1000;
// Der Web-Server endet früh beim Herunterfahren; danach beendet der Cassetto den
// Rest und schreibt die Speicherkarte zu Ende. Das sieht das Handy nicht mehr.
const OFF_WAIT_MS = 30 * 1000;
// so lange noch erreichbar: Das Herunterfahren hängt
const OFF_MAX_MS = 60 * 1000;

function bindPowerOff() {
  const btn = $('#off-btn');
  if (!btn) return;
  let armed = false;
  let armT;
  const reset = () => {
    clearTimeout(armT);
    armed = false;
    btn.disabled = false;
    btn.textContent = 'Herunterfahren';
  };
  btn.addEventListener('click', async () => {
    if (!armed) {
      armed = true;
      btn.textContent = 'Sicher? Nochmal tippen';
      armT = setTimeout(reset, OFF_CONFIRM_MS);
      return;
    }
    clearTimeout(armT);
    btn.disabled = true;
    try {
      await api('POST', '/api/system/power-off');
    } catch (e) {
      reset();
      return toast(e.message);
    }
    reset();
    openPowerOff();
  });
}

async function reachable() {
  const c = new AbortController();
  const t = setTimeout(() => c.abort(), 2000);
  try {
    await fetch('/api/session', { cache: 'no-store', credentials: 'same-origin', signal: c.signal });
    return true;
  } catch {
    return false;
  } finally {
    clearTimeout(t);
  }
}

// Begleitet bis zu dem Moment, ab dem der Strom weg darf
function openPowerOff() {
  const seq = sheetToken();
  host().innerHTML = `<div class="sheet-bg" id="sheet-bg"><div class="sheet" role="dialog" aria-label="Herunterfahren">
      <h3 id="off-title" role="status">Cassetto fährt herunter …</h3>
      <div class="bar busy" id="off-bar"><b></b></div>
      <p id="off-text">Strom noch nicht trennen.</p>
      <button class="wide ghost" type="button" id="off-close">Schließen</button>
    </div></div>`;
  $('#off-close').addEventListener('click', closeSheet);
  const end = (title, text) => {
    $('#off-title').textContent = title;
    $('#off-text').textContent = text;
    $('#off-bar').hidden = true;
  };
  const t0 = Date.now();
  let gone = 0;
  const tick = async () => {
    const up = await reachable();
    if (seq !== st.sheetSeq) return;
    setOnline(up);
    const now = Date.now();
    if (up) {
      gone = 0;
      if (now - t0 > OFF_MAX_MS) return end('Cassetto läuft noch', 'Das Herunterfahren hat nicht geklappt. Bitte noch einmal versuchen.');
    } else {
      gone ||= now;
      const left = OFF_WAIT_MS - (now - gone);
      if (left <= 0) {
        return end('Jetzt darf der Strom weg', 'Mit Akku den Schieber auf 0 stellen, sonst das Netzteil ziehen. Zum Einschalten den Schieber auf I stellen bzw. das Netzteil wieder einstecken.');
      }
      $('#off-text').textContent = `Strom noch nicht trennen, noch etwa ${Math.ceil(left / 5000) * 5} Sekunden.`;
    }
    setTimeout(tick, 1000);
  };
  tick();
}

// ---------------------------------------------------------------- Sheets

const host = () => $('#sheet-host');
function closeSheet() {
  host().innerHTML = '';
  sheetToken();
}

// Neue Nummer für das nächste (oder kein) Sheet; Zeitgeber und Auftrag des
// alten Sheets gelten nicht mehr
function sheetToken() {
  clearTimeout(st.listT);
  st.importing = false;
  st.impJob = null;
  return ++st.sheetSeq;
}

// ---------------------------------------------------------------- Start

async function start() {
  takeLampCode();
  let s;
  try {
    s = await api('GET', '/api/session');
  } catch (e) {
    $('#p-figs').hidden = false;
    $('#p-figs').innerHTML = `<div class="empty">${esc(e.message)}</div>`;
    return;
  }
  $('#cassetto-name').textContent = s.cassetto.name;
  if (!s.paired) return showPair();
  let t = 'figs';
  try { t = sessionStorage.getItem('tab') || 'figs'; } catch { /* egal */ }
  if (!['figs', 'search', 'dev'].includes(t)) t = 'figs';
  const hash = location.hash.slice(1);
  if (['figs', 'search', 'dev'].includes(hash)) t = hash;
  if (st.lampCode) t = 'dev';
  st.tab = null;
  if (!hash.startsWith('sleep')) setTab(t);
  // nur für Screenshots: Einschlafhörbücher, Hinzufügen (Spotify bzw. Bibliothek, optional mit Figur)
  if (hash.startsWith('sleep')) {
    setTab('figs');
    await openSleep();
    if (hash === 'sleep-add') openSleepAdd('sp');
    const item = hash.match(/^sleep-item-(\d+)$/);
    if (item) openSleepItem(st.sleep.items.find((x) => x.id === +item[1]));
    const m = hash.match(/^sleep-lib(?:-(\d+))?$/);
    if (m) openSleepAdd('lib', m[1] ? +m[1] : null);
  }
  if (hash === 'night-pick') {
    // nur für Screenshots: Auswahl „Heute Abend“ offen
    setTab('dev');
    const wait = () => ($('#night-pick') ? $('#night-pick').click() : setTimeout(wait, 100));
    wait();
  }
  if (hash === 'import') {
    // nur für Screenshots: erstes Suchergebnis im Import-Sheet
    setTab('search');
    const wait = () => (st.results?.length ? openImport(st.results.find((r) => r.on_device == null) || st.results[0]) : setTimeout(wait, 100));
    wait();
  }
}

const flushDevice = () => {
  st.flushWake?.();
  st.flushLight?.();
  st.lamps?.forEach((l) => l.saver.send());
};
window.addEventListener('pagehide', flushDevice);
// Seite schon offen und der QR-Code landet im selben Tab
window.addEventListener('hashchange', () => takeLampCode() && st.tab !== 'pair' && setTab('dev'));

document.addEventListener('visibilitychange', () => {
  if (document.visibilityState === 'hidden') {
    flushDevice();
    clearTimeout(st.wakeT);
    clearTimeout(st.lampT);
  }
  if (document.visibilityState === 'visible' && st.tab === 'figs') (st.figView === 'sleep' ? loadSleep : loadLibrary)();
  // Gerät-Tab: Zustand des Aufstehlichts („Heute aus“, Morgen) neu, außer ein
  // Update läuft (das fragt selbst nach); vorher offene Eingaben senden und
  // laufende Speicherungen abwarten
  if (document.visibilityState === 'visible' && st.tab === 'dev' && !(st.update?.running || st.update?.requested)) {
    flushDevice();
    Promise.all([st.wakeIdle?.(), st.lightIdle?.(), ...(st.lamps || []).map((l) => l.saver.idle())]).then(loadDevice);
  }
  if (document.visibilityState === 'visible' && st.tab === 'pair') requestCode();
});

start();
