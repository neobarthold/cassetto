#!/bin/bash
# Cassetto: Mixer des WM8960-Audio-HAT so stellen, dass der Lautsprecher spielt.
# Läuft bei jedem Start (cassetto-audio.service), ohne HAT tut es nichts.
#
# Ab Werk ist der DAC nicht auf die Ausgangsmischer geschaltet
# (Left/Right Output Mixer PCM = off): Dann bleibt der Lautsprecher stumm, auch
# wenn alles andere stimmt. Pegel wie in der alten Mello: Playback (digital)
# 100 % = 0 dB, Speaker 94 % (mittlere Lautstärkestufe). Lautstärke regelt
# später die App über 'Speaker'.
#
# Mono: Im Originalgehäuse hängt nur eine Box an einem Kanal, sonst fehlte alles,
# was im Hörspiel auf der anderen Seite liegt. Der WM8960 mischt digital und senkt
# dabei selbst um 6 dB ab, es übersteuert also nichts (Datenblatt, „DAC output
# phase and mono mixing“). Bluetooth bleibt stereo.
set -u
CARD=wm8960soundcard

for _ in $(seq 20); do
    grep -q "\[$CARD" /proc/asound/cards 2>/dev/null && break
    sleep 0.5
done
if ! grep -q "\[$CARD" /proc/asound/cards 2>/dev/null; then
    echo "cassetto-audio: kein WM8960 gefunden, nichts zu tun"
    exit 0
fi

fail=0
mix() {
    if ! amixer -q -c "$CARD" sset "$@"; then
        echo "cassetto-audio: amixer sset $* fehlgeschlagen" >&2
        fail=1
    fi
}
mix 'Left Output Mixer PCM' on
mix 'Right Output Mixer PCM' on
mix 'Playback' 255
mix 'Speaker' 94%
mix 'Speaker Playback ZC' on
mix 'DAC Mono Mix' Mono

alsactl store "$CARD" 2>/dev/null || true
echo "cassetto-audio: Lautsprecher eingestellt (Speaker $(amixer -c "$CARD" sget Speaker | grep -o '\[[-0-9.]*dB\]' | head -1))"
exit $fail
