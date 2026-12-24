//! Gerät neu starten und herunterfahren über logind (D-Bus). Die App läuft
//! als `cassetto` ohne Sitzung; die polkit-Regel `system/50-cassetto.rules`
//! (Migrationen 0007 und 0009) erlaubt ihr `org.freedesktop.login1.reboot*`
//! und `org.freedesktop.login1.power-off*`.

use std::time::Duration;

pub fn reboot() -> Result<(), String> {
    call("Reboot")
}

/// Kommt zurück, sobald logind den Auftrag angenommen hat; die Dienste (auch
/// die App) werden danach beendet.
pub fn power_off() -> Result<(), String> {
    call("PowerOff")
}

fn call(method: &str) -> Result<(), String> {
    let conn = zbus::blocking::connection::Builder::system()
        .map_err(|e| e.to_string())?
        .method_timeout(Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let p = zbus::blocking::Proxy::new(
        &conn,
        "org.freedesktop.login1",
        "/org/freedesktop/login1",
        "org.freedesktop.login1.Manager",
    )
    .map_err(|e| e.to_string())?;
    // false: nicht interaktiv nach einem Passwort fragen
    p.call::<_, _, ()>(method, &(false,))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    /// Ohne diese Einträge lehnt polkit ab („not authorized“). logind fragt
    /// die zweite Aktion, wenn noch jemand angemeldet ist (SSH).
    #[test]
    fn polkit_rule_allows_reboot_and_power_off() {
        let rules = include_str!("../../../system/50-cassetto.rules");
        for action in [
            "reboot",
            "reboot-multiple-sessions",
            "power-off",
            "power-off-multiple-sessions",
        ] {
            assert!(
                rules.contains(&format!("\"org.freedesktop.login1.{action}\"")),
                "{action} fehlt in 50-cassetto.rules"
            );
        }
    }
}
