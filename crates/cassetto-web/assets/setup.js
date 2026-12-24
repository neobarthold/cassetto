// Einrichtungsseite im Hotspot „Cassetto-Setup“ (Phase 4): Netz wählen,
// Passwort eingeben, verbinden. Der Cassetto beendet danach den Hotspot; das
// Handy verliert die Verbindung. Klappt es nicht, kommt der Hotspot zurück
// und diese Seite zeigt den Grund (das Handy verbindet sich meist von selbst
// wieder mit „Cassetto-Setup“).

const $ = (s) => document.querySelector(s);
const OTHER = '\u0000anderes';
const st = { nets: [], pick: null, sent: null, poll: null };

function bars(strength) {
  const n = strength > 70 ? 4 : strength > 50 ? 3 : strength > 30 ? 2 : 1;
  return `<span class="bars" aria-label="Empfang ${strength} %">${[6, 9, 12, 14]
    .map((h, i) => `<i style="height:${h}px" class="${i < n ? 'f' : ''}"></i>`)
    .join('')}</span>`;
}

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => `&#${c.charCodeAt(0)};`);

function needsPassword() {
  if (st.pick === OTHER) return true;
  const n = st.nets.find((x) => x.ssid === st.pick);
  return !n || n.security !== 'open';
}

function renderNets() {
  const items = st.nets
    .filter((n) => n.security !== 'enterprise')
    .map(
      (n) => `<button type="button" class="net${n.ssid === st.pick ? ' on' : ''}" data-ssid="${esc(n.ssid)}">
        <b>${esc(n.ssid)}</b><small>${n.security === 'open' ? 'offen' : '🔒'}</small>${bars(n.strength)}</button>`,
    );
  items.push(
    `<button type="button" class="net${st.pick === OTHER ? ' on' : ''}" data-ssid="${OTHER}"><b>Anderes Netz …</b><small>versteckt</small></button>`,
  );
  $('#nets').innerHTML = items.join('');
  $('#other').hidden = st.pick !== OTHER;
  $('#pwbox').hidden = !needsPassword();
  check();
}

function check() {
  const ssid = st.pick === OTHER ? $('#ssid').value.trim() : st.pick;
  const pw = $('#pw').value;
  $('#go').disabled = !ssid || (needsPassword() && (pw.length < 8 || pw.length > 63));
}

function show(state) {
  $('#off').hidden = state !== 'off';
  $('#form').hidden = state !== 'form';
  $('#busy').hidden = state !== 'busy';
}

function error(text) {
  $('#err').hidden = !text;
  $('#err').textContent = text || '';
}

async function load() {
  let r;
  try {
    r = await fetch('/api/setup', { cache: 'no-store' });
  } catch {
    // Hotspot gerade aus (Cassetto verbindet): später erneut
    return later(3000);
  }
  if (r.status === 404) {
    show('off');
    return later(5000);
  }
  const s = await r.json();
  if (s.phase === 'joining') {
    show('busy');
    $('#busy').innerHTML = `<p><b>Cassetto verbindet sich mit „${esc(s.target || '')}“ …</b></p>
      <p>Das Handy verliert jetzt die Verbindung zu „Cassetto-Setup“. Hat es geklappt, zeigt der Cassetto „Verbunden“.
      Klappt es nicht, erscheint „Cassetto-Setup“ wieder: dann erneut verbinden und diese Seite öffnen.</p>`;
    return later(3000);
  }
  if (s.phase !== 'hotspot') {
    show('off');
    return later(5000);
  }
  st.nets = s.networks || [];
  if (st.pick === null) st.pick = st.nets.length ? st.nets[0].ssid : OTHER;
  if (s.error) error(`${s.target ? `„${s.target}“: ` : ''}${s.error}. Bitte erneut versuchen.`);
  if ($('#form').hidden) {
    show('form');
    renderNets();
  }
  $('#left').textContent = s.ends_in_s
    ? `Die Einrichtung endet in ${Math.ceil(s.ends_in_s / 60)} min; danach geht der Cassetto zurück in sein bisheriges WLAN.`
    : '';
  later(4000);
}

function later(ms) {
  clearTimeout(st.poll);
  st.poll = setTimeout(load, ms);
}

$('#nets').addEventListener('click', (e) => {
  const b = e.target.closest('[data-ssid]');
  if (!b) return;
  st.pick = b.dataset.ssid;
  renderNets();
  if (st.pick === OTHER) $('#ssid').focus();
  else if (needsPassword()) $('#pw').focus();
});
$('#ssid').addEventListener('input', check);
$('#pw').addEventListener('input', check);
$('#show').addEventListener('click', () => {
  const pw = $('#pw');
  pw.type = pw.type === 'password' ? 'text' : 'password';
  $('#show').textContent = pw.type === 'password' ? 'Zeigen' : 'Verbergen';
});
$('#form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const ssid = st.pick === OTHER ? $('#ssid').value.trim() : st.pick;
  const password = needsPassword() ? $('#pw').value : '';
  $('#go').disabled = true;
  error('');
  try {
    const r = await fetch('/api/setup/connect', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ ssid, password }),
    });
    const body = await r.json().catch(() => ({}));
    if (!r.ok) {
      error(body.error || 'Das hat nicht geklappt.');
      check();
      return;
    }
    $('#pw').value = '';
    show('busy');
    $('#busy').innerHTML = `<p><b>Cassetto verbindet sich mit „${esc(ssid)}“ …</b></p>
      <p>Das Handy verliert jetzt die Verbindung zu „Cassetto-Setup“. Hat es geklappt, zeigt der Cassetto „Verbunden“.
      Klappt es nicht, erscheint „Cassetto-Setup“ wieder: dann erneut verbinden und diese Seite öffnen.</p>`;
    later(6000);
  } catch {
    // Verbindung schon weg: Cassetto verbindet bereits
    show('busy');
    later(6000);
  }
});

load();
