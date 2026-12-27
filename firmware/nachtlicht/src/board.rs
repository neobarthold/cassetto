//! LEDs und Taste. Verdrahtung: `hardware/nachtlicht/README.md`.

use cassetto_light::lamp::LEDS;
use cassetto_light::sk9822::{Output as Light, frame_bytes};
use esp_hal::Blocking;
use esp_hal::gpio::{Input, InputConfig, Level, Output, OutputConfig, Pull};
use esp_hal::peripherals::{GPIO9, GPIO15, GPIO18, GPIO19, SPI2};
use esp_hal::spi::Mode;
use esp_hal::spi::master::{Config, Spi};
use esp_hal::time::Rate;

pub struct Parts {
    pub spi: SPI2<'static>,
    /// D8 und D10: Takt und Daten der LEDs
    pub clock: GPIO19<'static>,
    pub data: GPIO18<'static>,
    /// Taste „BOOT“ auf dem Chip
    pub button: GPIO9<'static>,
    /// gelbe LED auf dem Chip
    pub led: GPIO15<'static>,
}

pub struct Board {
    spi: Spi<'static, Blocking>,
    button: Input<'static>,
    /// gelbe LED: aus, sie schiene sonst durch die Haube
    _led: Output<'static>,
}

impl Board {
    pub fn new(p: Parts) -> Self {
        let config = Config::default()
            .with_frequency(Rate::from_mhz(1))
            .with_mode(Mode::_0);
        let spi = Spi::new(p.spi, config)
            .expect("feste Werte")
            .with_sck(p.clock)
            .with_mosi(p.data);
        let mut board = Self {
            spi,
            button: Input::new(p.button, InputConfig::default().with_pull(Pull::Up)),
            _led: Output::new(p.led, Level::High, OutputConfig::default()),
        };
        board.show(&Light::DARK);
        board
    }

    /// Bild an die LEDs, dauert rund eine Tausendstelsekunde
    pub fn show(&mut self, light: &Light<LEDS>) {
        const BYTES: usize = frame_bytes(LEDS);
        // geht etwas schief, kommt gleich das nächste Bild
        let _ = self.spi.write(&light.bytes::<BYTES>());
    }

    pub fn pressed(&self) -> bool {
        self.button.is_low()
    }
}
