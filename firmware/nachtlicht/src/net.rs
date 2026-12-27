//! Netzwerk über WLAN oder, im Emulator, über eine Netzwerkkarte: Adresse holen
//! und behalten.

use embassy_executor::Spawner;
use embassy_net::{Config, DhcpConfig, Runner, Stack, StackResources};
use esp_hal::rng::Rng;
use static_cell::StaticCell;

#[cfg(not(feature = "wlan"))]
use crate::emulator::Card as Interface;
#[cfg(feature = "wlan")]
use esp_radio::wifi::Interface;

pub fn start(spawner: &Spawner, interface: Interface) -> Stack<'static> {
    static RESOURCES: StaticCell<StackResources<4>> = StaticCell::new();
    let rng = Rng::new();
    let seed = (rng.random() as u64) << 32 | rng.random() as u64;
    let mut dhcp = DhcpConfig::default();
    // so heißt sie in der Liste des Routers
    dhcp.hostname = "nachtlicht".try_into().ok();
    let (stack, runner) = embassy_net::new(
        interface,
        Config::dhcpv4(dhcp),
        RESOURCES.init(StackResources::new()),
        seed,
    );
    spawner.spawn(run(runner).expect("nur einmal"));
    stack
}

#[embassy_executor::task]
async fn run(mut runner: Runner<'static, Interface>) -> ! {
    runner.run().await
}
