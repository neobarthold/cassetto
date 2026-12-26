// Cassetto Nachtlicht · Testprogramm für den XIAO ESP32-C6 (Arduino, Boardpaket esp32 von Espressif).
//
// Nur zum Bauen und Prüfen: LEDs einzeln durchgehen, Stufen je Streifen einstellen, Wärmetest.
// Es kennt weder den Cassetto noch die Aufstehzeit. Lizenz: GPL-3.0 wie die übrige Software.
//
// Bedienung: Die Lampe öffnet ein eigenes WLAN „Nachtlicht-Test“. Das Passwort würfelt sie beim ersten
// Start und zeigt es im seriellen Monitor (115200 Baud). Seite: http://192.168.4.1
//
// Rechnung wie crates/cassetto-core/src/strip.rs: Jedes Bild geht durch `senden`, dort gilt die Stromgrenze.
// Sie begrenzt den gerechneten Mittelwert, nicht den Spitzenstrom.
//
// Schutz: Eine eigene Aufgabe misst und malt, unabhängig von der Webseite. LEDs leuchten erst nach drei guten
// Messungen und gehen bei der ersten schlechten aus. Grenzen dieses Schutzes: „Aus“ ist nur ein dunkles Bild. Reißt
// die Datenleitung, behalten die LEDs ihre letzte Farbe, und das Netzteil bleibt immer unter Spannung.
//
// Antenne: Das Boardpaket schaltet beim Start selbst auf die eingebaute (GPIO3 und GPIO14 auf LOW, siehe
// variants/XIAO_ESP32C6/variant.cpp). Eine eigene Firmware muss das selbst tun.

#include <Preferences.h>
#include <SPI.h>
#include <WebServer.h>
#include <WiFi.h>
#include <esp_task_wdt.h>
#include <atomic>

// Reihenfolge der Daten: rechts, oben, links, unten, vorn, vorn oben (von vorn gesehen)
struct Streifen { const char *name; uint8_t leds; std::atomic<uint8_t> stufe; };
Streifen streifen[] = {{"rechts", 6, 70}, {"oben", 3, 100}, {"links", 6, 70}, {"unten", 3, 45}, {"vorn", 4, 14}, {"vornoben", 3, 8}};
constexpr int STREIFEN = sizeof(streifen) / sizeof(streifen[0]), LEDS = 25;

constexpr int TAKT = 19, DATEN = 18;         // XIAO D8 und D10
constexpr float GRENZE_MA = 350;             // Mittel über alle LEDs, siehe Bauanleitung
constexpr float RUHE_MA = 1, KANAL_MA = 20;  // je LED und je Farbe bei voller Helligkeit, wie in strip.rs
// Fühler am Netzteil: NTC 10 kΩ, B 3950, zwischen D0 und D2. Dazu 10 kΩ von D0 nach D1
constexpr int FUEHLER = 0, FUEHLER_PLUS = 1, FUEHLER_MINUS = 2, GELBE_LED = 15;
constexpr float ZU_WARM = 60, CHIP_ZU_WARM = 95;  // °C. Vorläufig, bis echte Messwerte da sind
constexpr uint32_t WAERMETEST_MS = 4UL * 3600 * 1000;

enum Art { AUS, ROT, GRUEN, WARM, WEISS, EINZELN, WAERME };
const char *ARTEN[] = {"aus", "rot", "gruen", "warm", "weiss", "einzeln", "waerme"};

Preferences speicher;
WebServer server(80);
// Gemeinsam für Webseite und Lichtaufgabe. Die Webseite schreibt nur `wunsch`, `prozent` und die Stufen
std::atomic<int> wunsch{AUS}, prozent{10};
std::atomic<const char *> gesperrt{nullptr};  // Grund. Bleibt, bis die Lampe neu startet
std::atomic<bool> frei{false};                // drei gute Messungen in Folge, seitdem keine schlechte
std::atomic<float> netzteil{NAN}, chip{NAN}, strom{0};
std::atomic<float> test_max{NAN};             // letzter Wärmetest: höchster Wert am Netzteil
std::atomic<uint32_t> test_ms{0};             // und seine Dauer
bool gespeichert = true;
Art art = AUS;                                // was gerade läuft, gehört der Lichtaufgabe
uint32_t seit = 0;

// Farbwerte 0 bis 1 als Lichtmenge, dazu die Stufe je Streifen
void senden(const float (&bild)[LEDS][3]) {
  constexpr float platz = GRENZE_MA - LEDS * RUHE_MA;
  static_assert(platz > 0, "Stromgrenze zu klein");
  float summe = 0, spitze = 0;
  for (auto &led : bild) for (float w : led) { summe += w; spitze = max(spitze, w); }
  // Erst die Summe unter die Grenze bringen, dann die kleinste Stufe wählen, die für die hellste Farbe reicht
  float k = min(1.0f, platz / max(0.001f, summe * KANAL_MA));
  int stufe = constrain((int)ceilf(31 * spitze * k), 1, 31);
  uint8_t aus[4 + 4 * LEDS + 4 + (LEDS + 15) / 16] = {};
  uint32_t werte = 0;
  for (int i = 0; i < LEDS; i++) {
    uint8_t *p = aus + 4 + 4 * i;
    p[0] = 0xE0 | stufe;
    for (int c = 0; c < 3; c++) {
      uint8_t v = min(255.0f, 255 * bild[i][c] * k * 31 / stufe);  // abrunden: nie über die Grenze
      p[3 - c] = v;                                               // Reihenfolge Blau, Grün, Rot
      werte += v;
    }
  }
  strom = LEDS * RUHE_MA + KANAL_MA * stufe / 31.0f * werte / 255.0f;
  SPI.beginTransaction(SPISettings(1000000, MSBFIRST, SPI_MODE0));
  SPI.writeBytes(aus, sizeof(aus));
  SPI.endTransaction();
}

float menge(float p) { return powf(constrain(p, 0.0f, 100.0f) / 100, 2.2f); }  // Prozent, wie das Auge sie sieht

void malen() {
  static float bild[LEDS][3];
  memset(bild, 0, sizeof(bild));
  const float t = (millis() - seit) / 1000.0f;
  float farbe[3] = {}, hell = menge(prozent);
  const bool an = frei && !gesperrt;
  if (an) switch (art) {
    case ROT: farbe[0] = 1; break;
    case GRUEN: farbe[1] = 1; hell *= 0.03f + 0.97f * powf(0.5f + 0.5f * cosf(TWO_PI * t / 6), 2.2f); break;  // atmet in 6 s
    case WARM: farbe[0] = 1; farbe[1] = 0.42f; farbe[2] = 0.10f; break;
    case WEISS: case WAERME: farbe[0] = farbe[1] = farbe[2] = 1; break;
    default: break;
  }
  if (art == WAERME) hell = 1;  // die Stromgrenze regelt herunter
  int i = 0;
  for (auto &s : streifen) for (int n = 0; n < s.leds; n++, i++)
    for (int c = 0; c < 3; c++) bild[i][c] = farbe[c] * hell * (art == WAERME ? 1 : s.stufe / 100.0f);
  if (art == EINZELN && an) {  // jede LED eine halbe Sekunde, Farben Rot, Grün, Blau im Wechsel
    int n = (int)(t * 2);
    bild[n % LEDS][(n / LEDS) % 3] = 0.15f;
  }
  senden(bild);
}

// Temperatur am Netzteil. NAN, wenn der Fühler fehlt, abgerissen oder kurzgeschlossen ist
float fuehler() {
  uint32_t mv = 0;
  for (int i = 0; i < 8; i++) mv += analogReadMilliVolts(FUEHLER);
  const float v = mv / 8 / 3300.0f;
  if (v <= 0.03f || v >= 0.92f) return NAN;  // über 130 °C oder unter -20 °C: kann nicht sein
  return 1 / (1 / 298.15f + logf(v / (1 - v)) / 3950) - 273.15f;
}

// Einmal je Sekunde. Drei schlechte Messungen in Folge sperren bis zum Neustart
void waechter() {
  static int gut = 0, schlecht = 0;
  const float n = fuehler(), c = temperatureRead();
  netzteil = n;
  chip = c;
  const char *grund = isnan(n) ? "Fühler fehlt" : !isfinite(c) ? "Chipfühler fehlt" : n >= ZU_WARM || c >= CHIP_ZU_WARM ? "Zu warm" : nullptr;
  gut = grund ? 0 : min(gut + 1, 3);
  schlecht = grund ? schlecht + 1 : 0;
  frei = !grund && (frei || gut >= 3);
  if (schlecht >= 3 && !gesperrt) gesperrt = grund;
  if (gesperrt) wunsch = AUS;
  if (art == WAERME && !isnan(n)) test_max = isnan(test_max) ? n : max((float)test_max, n);
}

// Wunsch der Webseite übernehmen, Wärmetest nach vier Stunden beenden
void wechseln() {
  const uint32_t jetzt = millis();
  if (art == WAERME) {
    test_ms = jetzt - seit;
    if (test_ms >= WAERMETEST_MS) { int alt = WAERME; wunsch.compare_exchange_strong(alt, AUS); }
  }
  const Art neu = (Art)(int)wunsch;
  if (neu == art) return;
  art = neu;
  seit = jetzt;
  if (neu == WAERME) { test_max = NAN; test_ms = 0; }
}

void lichtaufgabe(void *) {
  if (esp_task_wdt_add(nullptr) != ESP_OK) gesperrt = "Wachhund fehlt";
  uint32_t gemessen = millis() - 1000;
  for (;;) {
    if (millis() - gemessen >= 1000) { gemessen = millis(); waechter(); }
    wechseln();
    malen();
    esp_task_wdt_reset();
    vTaskDelay(pdMS_TO_TICKS(25));
  }
}

const char SEITE[] PROGMEM = R"HTML(<!doctype html><html lang="de"><meta charset="utf-8"><meta name="viewport" content="width=device-width">
<title>Nachtlicht-Test</title><style>body{font:17px/1.5 Arial,sans-serif;margin:auto;max-width:520px;padding:16px}button{font:inherit;font-weight:700;padding:12px 14px;margin:0 6px 8px 0;border:2px solid;border-radius:8px;background:#fff;color:#111}button[aria-pressed=true]{background:#111;color:#fff}
label{display:grid;grid-template-columns:5.4em minmax(0,1fr) 3.4em;gap:10px;align-items:center;margin:10px 0}input{width:100%;min-width:0;margin:0}#s,#m:not(:empty){padding:12px;background:#f1f1ee;border-radius:8px}#m:not(:empty){background:#ffe1b8}</style>
<h1>Nachtlicht-Test</h1><p id="s">…</p><p id="m" role="status"></p><p id="b"></p><label>Helligkeit<input id="h" type="range" min="1" max="100"><output></output></label><h2>Stufe je Streifen</h2><div id="g"></div>
<script>
const $=i=>document.getElementById(i),A={aus:'Aus',rot:'Rot',gruen:'Grün',warm:'Warmweiß',weiss:'Weiß',einzeln:'Einzeln',waerme:'Wärmetest'},B={},R={};let zieht='',z={};
const hol=(u,o)=>fetch(u,{...o,signal:AbortSignal.timeout(4000)}).then(r=>{if(!r.ok)throw 0;return r.json()});
async function ruf(q){try{zeig(await hol('/setzen?'+q,{method:'POST'}));$('m').textContent=z.speicher?'':'Die Stufen ließen sich nicht dauerhaft speichern.'}catch{$('m').textContent='Nicht angekommen. Bitte noch einmal.'}}
for(const a in A){const b=B[a]=document.createElement('button');b.textContent=A[a];b.onclick=()=>{if(a=='waerme'&&z.art!=a&&z.minuten&&!confirm('Neuer Wärmetest? Die Werte des letzten gehen verloren.'))return;ruf('art='+a)};$('b').append(b)}
function regler(k,e){R[k]=e;const o=e.nextElementSibling;e.oninput=()=>{zieht=k;o.value=e.value+' %'};e.onchange=async()=>{await ruf(k+'='+e.value);zieht=''};e.onblur=()=>zieht=''}
regler('hell',$('h'));
const grad=v=>v==null?'–':v.toFixed(1).replace('.',',')+' °C';
function zeig(n){z=n;for(const [k,v] of [['hell',z.hell],...Object.entries(z.stufen)]){if(!R[k]){const l=document.createElement('label'),r=document.createElement('input');r.type='range';r.min=0;r.max=100;l.append(k=='vornoben'?'vorn oben':k,r,document.createElement('output'));$('g').append(l);regler(k,r)}if(zieht!=k){R[k].value=v;R[k].nextElementSibling.value=v+' %'}}
for(const a in B)B[a].setAttribute('aria-pressed',a==z.art);
$('s').textContent=(z.gesperrt?z.gesperrt+': LEDs aus. Lampe ausstecken und nachsehen.':!z.frei?'Fühler wird geprüft, LEDs aus.':A[z.art]+(z.rest?', noch '+z.rest+' min':''))+' · LEDs '+z.strom+' mA (gerechnet) · Netzteil '+grad(z.netzteil)+' · Chip '+grad(z.chip)+(z.minuten?' · Wärmetest: '+z.minuten+' min, höchstens '+grad(z.max):'')}
async function lies(){try{zeig(await hol('/stand'))}catch{$('s').textContent='Keine Verbindung. Die Regler zeigen alte Werte.'}}
lies();setInterval(lies,2000)
</script></html>)HTML";

String wert(float v) { return isfinite(v) ? String(v, 1) : String("null"); }

void stand() {
  const int w = wunsch;
  const uint32_t lief = test_ms;
  const char *grund = gesperrt;
  String s = "{\"art\":\"" + String(ARTEN[w]) + "\",\"hell\":" + (int)prozent + ",\"strom\":" + lroundf(strom) + ",\"chip\":" + wert(chip) + ",\"netzteil\":" + wert(netzteil)
           + ",\"max\":" + wert(test_max) + ",\"minuten\":" + lief / 60000 + ",\"rest\":" + (w == WAERME ? (WAERMETEST_MS - min(WAERMETEST_MS, lief) + 59999) / 60000 : 0)
           + ",\"frei\":" + (frei ? "true" : "false") + ",\"gesperrt\":" + (grund ? "\"" + String(grund) + "\"" : String("null")) + ",\"speicher\":" + (gespeichert ? "true" : "false") + ",\"stufen\":{";
  for (int i = 0; i < STREIFEN; i++) s += String(i ? "," : "") + "\"" + streifen[i].name + "\":" + (int)streifen[i].stufe;
  server.send(200, "application/json", s + "}}");
}

void stellen() {
  if (server.hasArg("art") && !gesperrt) for (int a = AUS; a <= WAERME; a++) if (server.arg("art") == ARTEN[a]) wunsch = a;
  if (server.hasArg("hell")) prozent = constrain(server.arg("hell").toInt(), 1, 100);
  for (auto &s : streifen) if (server.hasArg(s.name)) {
    s.stufe = constrain(server.arg(s.name).toInt(), 0, 100);
    gespeichert = speicher.putUChar(s.name, s.stufe) == 1;
  }
  stand();  // die Seite zeigt danach, was wirklich gilt
}

void setup() {
  SPI.begin(TAKT, -1, DATEN, -1);
  malen();  // zuerst dunkel: Die LEDs behalten sonst ihre letzte Farbe
  pinMode(GELBE_LED, OUTPUT);
  digitalWrite(GELBE_LED, HIGH);  // aus
  pinMode(FUEHLER_PLUS, OUTPUT);
  digitalWrite(FUEHLER_PLUS, HIGH);
  pinMode(FUEHLER_MINUS, OUTPUT);
  digitalWrite(FUEHLER_MINUS, LOW);
  // Hängt das Programm 8 Sekunden, startet der Chip neu und die LEDs gehen aus
  const esp_task_wdt_config_t wache = {.timeout_ms = 8000, .idle_core_mask = 0, .trigger_panic = true};
  if (esp_task_wdt_reconfigure(&wache) != ESP_OK && esp_task_wdt_init(&wache) != ESP_OK) gesperrt = "Wachhund fehlt";
  enableLoopWDT();
  Serial.begin(115200);
  gespeichert = speicher.begin("nachtlicht", false);
  for (auto &s : streifen) s.stufe = min((uint8_t)100, speicher.getUChar(s.name, s.stufe));
  // Höher als die Webseite: Eine hängende Verbindung hält Messung und Abschaltung nicht auf
  if (xTaskCreate(lichtaufgabe, "licht", 4096, nullptr, 5, nullptr) != pdPASS) gesperrt = "Lichtaufgabe fehlt";
  String wort = speicher.getString("wlan", "");
  if (wort.length() < 8) {
    const char *zeichen = "abcdefghkmnpqrstuvwxyz23456789";  // ohne leicht verwechselbare
    wort = "";
    for (int i = 0; i < 12; i++) wort += zeichen[esp_random() % strlen(zeichen)];
    gespeichert = speicher.putString("wlan", wort) > 0;
  }
  WiFi.mode(WIFI_AP);
  if (!WiFi.softAP("Nachtlicht-Test", wort, 1, 0, 2)) Serial.println("Das WLAN startet nicht");
  server.on("/", HTTP_GET, [] { server.send_P(200, "text/html; charset=utf-8", SEITE); });
  server.on("/stand", HTTP_GET, stand);
  server.on("/setzen", HTTP_POST, stellen);
  server.begin();
  Serial.printf("\nWLAN: Nachtlicht-Test · Passwort: %s · http://%s\n", wort.c_str(), WiFi.softAPIP().toString().c_str());
}

void loop() {
  static uint32_t wort = 0;
  server.handleClient();
  // Der serielle Monitor kommt oft erst nach dem Start dazu
  if (millis() - wort >= 10000) {
    wort = millis();
    const char *grund = gesperrt;
    Serial.printf("WLAN: Nachtlicht-Test · Passwort: %s · %s · %.0f mA · Netzteil %.1f °C · Chip %.1f °C%s%s\n", speicher.getString("wlan").c_str(), ARTEN[(int)wunsch], (float)strom, (float)netzteil, (float)chip, grund ? " · " : "", grund ? grund : "");
  }
  delay(1);
}
