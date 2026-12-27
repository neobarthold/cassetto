//! WLAN: verbinden und verbunden bleiben. Der Rest der Lampe merkt davon nur, ob
//! es eine Verbindung gibt.

use core::sync::atomic::Ordering;

use cassetto_light::setup::Setup;
use embassy_executor::Spawner;
use embassy_time::{Duration, Timer, with_timeout};
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::peripherals::{GPIO3, GPIO14, WIFI};
use esp_hal::rng::Trng;
use esp_radio::wifi::sta::{ScanMethod, StationConfig};
use esp_radio::wifi::{
    AuthenticationMethodConfig, Config, ControllerConfig, Interface, PowerSaveMode, WifiController,
    WifiError,
};

use crate::{HEARD, seconds};

/// So lange darf der Cassetto trotz WLAN schweigen, bis die Lampe neu verbindet. Ist
/// er nur ausgeschaltet, schadet das nicht: Das Licht läuft weiter.
const SILENCE_MAX_S: u32 = 15 * 60;

pub struct Parts {
    pub wifi: WIFI<'static>,
    /// Antennenschalter auf dem Chip: Strom an, und eingebaut oder von außen
    pub antenna_switch: GPIO3<'static>,
    pub external: GPIO14<'static>,
}

pub fn start(spawner: &Spawner, p: Parts, setup: &Setup) -> Result<Interface, WifiError> {
    // ohne das empfängt der Chip fast nichts
    let antenna = [
        Output::new(p.antenna_switch, Level::Low, OutputConfig::default()),
        Output::new(p.external, Level::Low, OutputConfig::default()),
    ];
    let authentication = if setup.password.is_empty() {
        AuthenticationMethodConfig::Open
    } else {
        let password = setup.password.as_str().try_into();
        // WPA2 oder neuer
        AuthenticationMethodConfig::Wpa2Personal(password.map_err(|_| WifiError::InvalidArguments)?)
    };
    let station = StationConfig::default()
        .with_ssid(
            setup
                .wlan
                .as_str()
                .try_into()
                .map_err(|_| WifiError::InvalidArguments)?,
        )
        .with_authentication(authentication)
        // bei mehreren Sendern im Haus den stärksten nehmen
        .with_scan_method(ScanMethod::AllChannels);
    let config = ControllerConfig::default().with_initial_config(Config::Station(station));
    let mut controller = WifiController::new(p.wifi, config)?;
    // zwischen zwei Rufen des Routers schläft der Funk: weniger Wärme in der Kugel
    controller.set_power_saving(PowerSaveMode::Minimum)?;
    spawner.spawn(connection(controller, antenna).expect("nur einmal"));
    Ok(Interface::station())
}

/// Echter Zufall. Den gibt es nur, solange der Funk an ist ([`start`]).
pub fn random() -> [u8; 16] {
    let mut bytes = [0; 16];
    Trng::try_new().expect("Funk ist an").read(&mut bytes);
    bytes
}

#[embassy_executor::task]
async fn connection(
    mut controller: WifiController<'static>,
    // hält die Pegel, solange es sie gibt
    _antenna: [Output<'static>; 2],
) -> ! {
    let mut wait = 1;
    loop {
        match with_timeout(Duration::from_secs(30), controller.connect_async()).await {
            Ok(Ok(info)) => {
                let free = esp_alloc::HEAP.free() / 1024;
                log::info!("WLAN: verbunden auf Kanal {}, {free} KB frei", info.channel);
                wait = 1;
                stay(&mut controller).await;
            }
            Ok(Err(_)) => log::info!("WLAN: keine Verbindung"),
            Err(_) => {
                let give_up = controller.disconnect_async();
                let _ = with_timeout(Duration::from_secs(5), give_up).await;
            }
        }
        Timer::after_secs(wait).await;
        wait = (wait * 2).min(30);
    }
}

/// Bleibt, solange die Verbindung taugt.
async fn stay(controller: &mut WifiController<'static>) {
    let since = seconds() as u32;
    // Die Meldung „getrennt“ kann verloren gehen, deshalb jede Minute nachsehen.
    while controller.is_connected() {
        let lost = controller.wait_for_disconnect_async();
        if let Ok(Ok(info)) = with_timeout(Duration::from_secs(60), lost).await {
            log::info!("WLAN: getrennt, {:?}", info.reason);
            return;
        }
        let heard = HEARD.load(Ordering::Relaxed).max(since);
        if (seconds() as u32).saturating_sub(heard) > SILENCE_MAX_S {
            log::info!("WLAN: verbunden, aber still. Neuer Versuch");
            let give_up = controller.disconnect_async();
            let _ = with_timeout(Duration::from_secs(5), give_up).await;
            return;
        }
    }
}
