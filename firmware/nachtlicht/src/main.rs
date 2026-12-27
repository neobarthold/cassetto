//! Nachtlicht auf dem Funkchip XIAO ESP32-C6. Was die Lampe zeigt und fragt,
//! entscheidet [`cassetto_light`], derselbe Code wie in der virtuellen Lampe. Hier
//! steht nur, was am Chip hängt:
//!
//! - [`board`], [`sensors`]: LEDs, Taste, Temperaturen
//! - [`flash`]: Code und WLAN lesen, Schlüssel und Plan speichern
//! - [`wlan`], [`net`]: WLAN und Netzwerk
//! - [`talk`]: das Gespräch mit dem Cassetto
//!
//! Das Licht läuft in einem eigenen Ablauf mit Vorrang: Es atmet auch dann ruhig,
//! wenn der Funk gerade rechnet. Bleibt eines von beiden hängen, startet der
//! Wächter die Lampe neu. Sie ist dann dunkel, bis sie die Uhrzeit wieder kennt.
//! Gemessen wird dort, wo auch gesprochen wird, siehe [`sensors`].

#![no_std]
#![no_main]

extern crate alloc;

mod board;
#[cfg(not(feature = "wlan"))]
mod emulator;
mod flash;
mod net;
#[cfg(feature = "wlan")]
mod sensors;
mod talk;
#[cfg(feature = "wlan")]
mod wlan;

use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use cassetto_light::lamp::Lamp;
use embassy_executor::Spawner;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::mutex::Mutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Ticker, Timer};
use esp_hal::clock::CpuClock;
use esp_hal::peripherals::TIMG1;
use esp_hal::ram;
use esp_hal::timer::timg::{MwdtStage, TimerGroup, Wdt};
use static_cell::StaticCell;
#[cfg(not(feature = "wlan"))]
use {esp_hal::interrupt::Priority, esp_rtos::embassy::InterruptExecutor};
#[cfg(feature = "wlan")]
use {
    esp_rtos::embassy::Executor,
    esp_rtos::thread::{Stack, ThreadSpawner},
    static_cell::ConstStaticCell,
};

use crate::board::Board;
#[cfg(not(feature = "wlan"))]
use crate::emulator::Sensors;
#[cfg(feature = "wlan")]
use crate::sensors::Sensors;

esp_bootloader_esp_idf::esp_app_desc!();

/// Bilder je Sekunde
const FPS: u64 = 25;
/// So lange muss die Taste gedrückt sein, um alles zu vergessen
const HOLD_S: u64 = 5;
/// Ohne Lebenszeichen vom Licht startet der Wächter neu
const WATCHDOG_S: u64 = 8;
/// So lange darf der Funk höchstens schweigen. Eine Runde (WLAN suchen, fragen,
/// warten) dauert nie so lange, auch wenn der Cassetto aus ist.
const TALK_MAX_S: u32 = 300;
/// Kommt so lange keine neue Temperatur, zählt das wie ein fehlender Fühler: dunkel
const FRESH_S: f64 = 10.0;
/// höchster Vorrang in `esp-rtos`, noch vor dem WLAN
#[cfg(feature = "wlan")]
const LIGHT_PRIORITY: usize = 31;

pub struct Shared {
    pub lamp: Lamp,
    /// am Netzteil und im Chip, °C
    pub temperatures: (Option<f32>, Option<f32>),
    /// wann gemessen
    pub measured: f64,
}

pub type SharedLamp = Mutex<CriticalSectionRawMutex, Shared>;

/// Sofort fragen statt zu warten: Störung oder Taste
pub static HURRY: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// Taste lange gedrückt: alles vergessen
pub static RESET: AtomicBool = AtomicBool::new(false);
/// Sekunde des letzten Lebenszeichens vom Funk
pub static TALKED: AtomicU32 = AtomicU32::new(0);
/// Sekunde der letzten Antwort des Cassetto
pub static HEARD: AtomicU32 = AtomicU32::new(0);

/// Sekunden seit dem Einschalten
pub fn seconds() -> f64 {
    Instant::now().as_micros() as f64 / 1e6
}

#[unsafe(no_mangle)]
extern "Rust" fn _esp_log_timestamp() -> u64 {
    esp_hal::time::Instant::now()
        .duration_since_epoch()
        .as_millis()
}

/// Lieber neu starten als mit stehendem Bild hängen bleiben. Beim Start gehen
/// die LEDs als Erstes aus.
#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    log::error!("{info}");
    // der Emulator kann das nicht
    #[cfg(not(feature = "wlan"))]
    loop {}
    #[cfg(feature = "wlan")]
    esp_hal::system::software_reset()
}

#[esp_hal::main]
async fn main(spawner: Spawner) -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));

    let mut watchdog = TimerGroup::new(p.TIMG1).wdt;
    watchdog.set_timeout(
        MwdtStage::Stage0,
        esp_hal::time::Duration::from_secs(WATCHDOG_S),
    );
    watchdog.enable();

    // zuerst dunkel: Nach dem Einstecken zeigen die LEDs sonst irgendetwas
    let board = Board::new(board::Parts {
        spi: p.SPI2,
        clock: p.GPIO19,
        data: p.GPIO18,
        button: p.GPIO9,
        led: p.GPIO15,
    });
    #[cfg(feature = "wlan")]
    esp_log::init_usb!(p);
    #[cfg(not(feature = "wlan"))]
    esp_log::init_uart!(p);
    log::info!("Nachtlicht {}", env!("CARGO_PKG_VERSION"));
    #[cfg(feature = "wlan")]
    let mut sensors = Sensors::new(sensors::Parts {
        adc: p.ADC1,
        sense: p.GPIO0,
        supply: p.GPIO1,
        ground: p.GPIO2,
        chip: p.TSENS,
    });
    #[cfg(not(feature = "wlan"))]
    let mut sensors = Sensors;

    esp_alloc::heap_allocator!(#[ram(reclaimed)] size: esp_bootloader_esp_idf::RECLAIMED_MEMORY_SIZE);
    esp_alloc::heap_allocator!(size: 128 * 1024);
    esp_rtos::start(TimerGroup::new(p.TIMG0).timer0);

    let (disk, setup, memory) = flash::open(p.FLASH);

    static SHARED: StaticCell<SharedLamp> = StaticCell::new();
    let shared: &SharedLamp = SHARED.init(Mutex::new(Shared {
        lamp: Lamp::new(memory.clone(), seconds()),
        temperatures: sensors.measure(),
        measured: seconds(),
    }));
    spawner.spawn(measure(sensors, shared).expect("nur einmal"));

    // Eigener Speicher: Ein Bild braucht rund 6 KB. In einem Interrupt nähme es sie
    // sich von dem, was gerade läuft, und das WLAN hat selbst nur knapp 7 KB.
    #[cfg(feature = "wlan")]
    {
        static STACK: ConstStaticCell<Stack<{ 16 * 1024 }>> = ConstStaticCell::new(Stack::new());
        static LIGHT: StaticCell<Executor> = StaticCell::new();
        ThreadSpawner::from_static(STACK.take())
            .with_name("licht")
            .with_priority(LIGHT_PRIORITY)
            .spawn(move || {
                LIGHT.init(Executor::new()).run(|spawner| {
                    spawner.spawn(light(board, shared, watchdog).expect("nur einmal"));
                })
            });
    }
    // Dem Emulator fehlt der Baustein, der zwischen Threads wechselt (CLINT).
    #[cfg(not(feature = "wlan"))]
    {
        static LIGHT: StaticCell<InterruptExecutor<2>> = StaticCell::new();
        let executor = LIGHT.init(InterruptExecutor::new(p.FROM_CPU_INTR2));
        executor
            .start(Priority::Priority2)
            .spawn(light(board, shared, watchdog).expect("nur einmal"));
    }

    let Some((setup, code)) = setup.and_then(|s| s.code().map(|c| (s, c))) else {
        log::error!("Noch nicht eingerichtet: Code und WLAN fehlen");
        loop {
            TALKED.store(seconds() as u32, Ordering::Relaxed);
            Timer::after_secs(5).await;
        }
    };
    log::info!("Kennung {}", code.lamp());
    #[cfg(feature = "wlan")]
    let interface = {
        let parts = wlan::Parts {
            wifi: p.WIFI,
            antenna_switch: p.GPIO3,
            external: p.GPIO14,
        };
        wlan::start(&spawner, parts, &setup).expect("WLAN startet")
    };
    #[cfg(not(feature = "wlan"))]
    let interface = emulator::Card::start(&spawner);
    let stack = net::start(&spawner, interface);
    talk::Talk::new(stack, shared, disk, memory, code, setup.cassetto)
        .run()
        .await
}

/// Jede Sekunde messen
#[embassy_executor::task]
async fn measure(mut sensors: Sensors, shared: &'static SharedLamp) -> ! {
    let mut tick = Ticker::every(Duration::from_secs(1));
    loop {
        tick.next().await;
        let temperatures = sensors.measure();
        let mut s = shared.lock().await;
        (s.temperatures, s.measured) = (temperatures, seconds());
    }
}

#[embassy_executor::task]
async fn light(
    mut board: Board,
    shared: &'static SharedLamp,
    mut watchdog: Wdt<TIMG1<'static>>,
) -> ! {
    let mut tick = Ticker::every(Duration::from_hz(FPS));
    let mut held = 0;
    let (mut fault, mut shows) = (None, "");
    // letzte gezählte Messung, und wann gezählt
    let (mut measured, mut counted) = (-1.0, seconds());
    loop {
        let now = seconds();
        let out = {
            let mut s = shared.lock().await;
            let new = s.measured != measured;
            if new || now - counted > FRESH_S {
                let (psu, chip) = if new { s.temperatures } else { (None, None) };
                s.lamp.guard.measure(psu, chip);
                (measured, counted) = (s.measured, now);
            }
            let out = s.lamp.frame(now, now);
            // eine Störung sofort melden, nicht erst nach der laufenden Frage
            if s.lamp.guard.fault() != fault {
                fault = s.lamp.guard.fault();
                HURRY.signal(());
            }
            let code = s.lamp.show(now, now).code();
            if code != shows {
                log::info!("Licht: {code}");
                shows = code;
            }
            out
        };
        board.show(&out);
        #[cfg(not(feature = "wlan"))]
        emulator::show(&out);

        held = if board.pressed() { held + 1 } else { 0 };
        if held == HOLD_S * FPS {
            RESET.store(true, Ordering::Relaxed);
            HURRY.signal(());
        }
        if (now as u32).saturating_sub(TALKED.load(Ordering::Relaxed)) < TALK_MAX_S {
            watchdog.feed();
        }
        tick.next().await;
    }
}
