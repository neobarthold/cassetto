//! Temperaturen: am Netzteil (Fühler an D0 bis D2) und im Chip selbst.
//!
//! Beide Messungen benutzen eine Leitung im Chip, an der auch der Funk arbeitet, und
//! niemand dort nimmt Rücksicht. Deshalb misst der Ablauf mit dem kleinsten Vorrang:
//! Er kommt nur dran, wenn der Funk nichts tut, und lässt sich dabei nicht
//! unterbrechen.

use esp_hal::Blocking;
use esp_hal::analog::adc::{Adc, AdcCalCurve, AdcConfig, AdcPin, Attenuation};
use esp_hal::gpio::{Level, Output, OutputConfig};
use esp_hal::peripherals::{ADC1, APB_SARADC, GPIO0, GPIO1, GPIO2, TSENS};
use esp_hal::tsens::{Config, MeasurementRange, TemperatureSensor};

pub struct Parts {
    pub adc: ADC1<'static>,
    /// D0: Mitte des Fühlers, D1 und D2: seine Versorgung
    pub sense: GPIO0<'static>,
    pub supply: GPIO1<'static>,
    pub ground: GPIO2<'static>,
    pub chip: TSENS<'static>,
}

type Pin = AdcPin<GPIO0<'static>, ADC1<'static>, AdcCalCurve<ADC1<'static>>>;

pub struct Sensors {
    /// `None`: Dem Chip fehlen seine Eichwerte. Dann gibt es kein Licht.
    psu: Option<(Adc<'static, ADC1<'static>, Blocking>, Pin)>,
    chip: TemperatureSensor<'static>,
    /// halten ihren Pegel, solange es sie gibt
    _supply: [Output<'static>; 2],
}

impl Sensors {
    pub fn new(p: Parts) -> Self {
        let supply = [
            Output::new(p.supply, Level::High, OutputConfig::default()),
            Output::new(p.ground, Level::Low, OutputConfig::default()),
        ];
        let mut config = AdcConfig::new();
        let pin = config.enable_pin_with_cal(p.sense, Attenuation::_11dB);
        let psu = Adc::new(p.adc, config).ok().zip(pin.ok());
        Self {
            psu,
            chip: TemperatureSensor::new(p.chip, Config::default()).expect("feste Werte"),
            _supply: supply,
        }
    }

    /// Netzteil und Chip in °C. Nur aus dem Ablauf mit dem kleinsten Vorrang.
    pub fn measure(&mut self) -> (Option<f32>, Option<f32>) {
        (self.power_supply(), self.chip())
    }

    /// Der Funk schaltet diesen Fühler ab, wenn er schläft, und stellt seinen Bereich
    /// um, wenn es kälter als 20 °C ist. Deshalb jedes Mal neu einstellen.
    fn chip(&mut self) -> Option<f32> {
        // Die Grenze liegt bei 95 °C. Unter 20 °C darf der Wert ungenau sein. Nur ein
        // anderer Bereich als zuletzt wird wirklich eingestellt, daher erst der andere.
        let ranges = [
            MeasurementRange::Minus10To80C,
            MeasurementRange::Plus20To100C,
        ];
        // rund eine halbe Tausendstelsekunde
        let t = critical_section::with(|_| {
            APB_SARADC::regs()
                .tsens_ctrl()
                .modify(|_, w| w.pu().set_bit());
            for range in ranges {
                let config = Config::default().with_range(range);
                self.chip.apply_config(&config).ok()?;
            }
            Some(self.chip.get_temperature())
        })?;
        Some(
            t.to_celsius()
                .unwrap_or_else(|| t.to_uncalibrated_celsius()),
        )
    }

    fn power_supply(&mut self) -> Option<f32> {
        const SAMPLES: u32 = 8;
        let (adc, pin) = self.psu.as_mut()?;
        let mut sum = 0;
        for _ in 0..SAMPLES {
            let v = critical_section::with(|_| nb::block!(adc.read_oneshot(pin)));
            sum += u32::from(v.ok()?);
        }
        // in Millivolt, versorgt mit 3,3 V
        cassetto_light::lamp::celsius(sum as f32 / SAMPLES as f32 / 3300.0)
    }
}
