//! Ersatz für die Hardware im Emulator (QEMU, `-machine esp32c6`), der weder WLAN
//! noch Fühler noch LEDs nachbildet. Dafür hat er eine Netzwerkkarte, die es auf dem
//! echten Chip nicht gibt (OpenCores Ethernet).

use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicU32, Ordering};
use core::task::Context;

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;

use cassetto_light::lamp::LEDS;
use cassetto_light::sk9822::Output;
use embassy_executor::Spawner;
use embassy_net_driver::{Capabilities, Driver, HardwareAddress, LinkState, RxToken, TxToken};
use embassy_sync::waitqueue::AtomicWaker;
use embassy_time::Timer;

/// Netzteil und Chip sind immer gut
pub struct Sensors;

impl Sensors {
    pub fn measure(&mut self) -> (Option<f32>, Option<f32>) {
        (Some(38.0), Some(45.0))
    }
}

/// Der Emulator hat keinen Zufall. Hier genügt etwas, das sich jedes Mal ändert.
pub fn random() -> [u8; 16] {
    crate::seconds()
        .to_bits()
        .to_le_bytes()
        .repeat(2)
        .try_into()
        .expect("16 Bytes")
}

/// LEDs als Text: Stufe und Farben, höchstens einmal je Sekunde
pub fn show(light: &Output<LEDS>) {
    static LAST: AtomicU32 = AtomicU32::new(u32::MAX);
    let now = crate::seconds() as u32;
    if LAST.swap(now, Ordering::Relaxed) != now {
        let mut text = String::new();
        for [r, g, b] in light.leds {
            let _ = write!(text, "{r:02x}{g:02x}{b:02x}");
        }
        log::info!("LED {} {text}", light.step);
    }
}

const BASE: usize = 0x600C_D000;
const MODER: usize = BASE;
const TX_BD_NUM: usize = BASE + 0x20;
const MAC0: usize = BASE + 0x40;
const MAC1: usize = BASE + 0x44;
/// Beschreibungen der Puffer: erst eine zum Senden, dann die zum Empfangen
const DESC: usize = BASE + 0x400;
const RX: usize = 8;
const SIZE: usize = 1600;

const TX_READY: u32 = 0xF800;
const RX_EMPTY: u32 = 0x8000;
const RX_LAST: u32 = 0x2000;

static WAKER: AtomicWaker = AtomicWaker::new();

fn get(at: usize) -> u32 {
    // SAFETY: Register der Netzwerkkarte, nur im Emulator
    unsafe { read_volatile(at as *const u32) }
}

fn set(at: usize, v: u32) {
    // SAFETY: wie oben
    unsafe { write_volatile(at as *mut u32, v) }
}

pub struct Card {
    /// Puffer: Senden, dann Empfangen. Die Karte schreibt selbst hinein.
    buffers: *mut [u8; SIZE],
    next: usize,
    /// `false`: ohne Netzwerkkarte gestartet, wie eine Lampe ohne WLAN
    plugged: bool,
}

impl Card {
    pub fn start(spawner: &Spawner) -> Self {
        let buffers = vec![[0; SIZE]; RX + 1].leak().as_mut_ptr();
        set(TX_BD_NUM, 1);
        // ohne Karte liest sich alles als 0
        let plugged = get(TX_BD_NUM) == 1;
        for i in 0..RX {
            let last = if i == RX - 1 { RX_LAST } else { 0 };
            // SAFETY: `i + 1` liegt in den RX + 1 Puffern
            set(DESC + 8 * (i + 1) + 4, unsafe { buffers.add(i + 1) } as u32);
            set(DESC + 8 * (i + 1), RX_EMPTY | last);
        }
        // Prüfsumme, auffüllen, senden und empfangen
        set(MODER, 0xA003);
        spawner.spawn(poll().expect("nur einmal"));
        Self {
            buffers,
            next: 0,
            plugged,
        }
    }
}

/// Unterbrechungen nutzt dieser Treiber nicht, er sieht nach.
#[embassy_executor::task]
async fn poll() -> ! {
    loop {
        Timer::after_millis(5).await;
        WAKER.wake();
    }
}

impl Driver for Card {
    type RxToken<'a> = Received;
    type TxToken<'a> = Send;

    fn receive(&mut self, cx: &mut Context) -> Option<(Received, Send)> {
        let at = DESC + 8 * (self.next + 1);
        let flags = get(at);
        if !self.plugged || flags & RX_EMPTY != 0 {
            WAKER.register(cx.waker());
            return None;
        }
        // hinten hängt eine Prüfsumme
        let length = ((flags >> 16) as usize).saturating_sub(4).min(SIZE);
        // SAFETY: Der Puffer gehört dem Programm, bis RX_EMPTY wieder gesetzt ist.
        let data = unsafe { &(&*self.buffers.add(self.next + 1))[..length] }.to_vec();
        set(at, RX_EMPTY | flags & RX_LAST);
        self.next = (self.next + 1) % RX;
        Some((Received(data), Send(self.buffers)))
    }

    fn transmit(&mut self, _: &mut Context) -> Option<Send> {
        Some(Send(self.buffers))
    }

    fn link_state(&mut self, _: &mut Context) -> LinkState {
        if self.plugged {
            LinkState::Up
        } else {
            LinkState::Down
        }
    }

    fn capabilities(&self) -> Capabilities {
        let mut c = Capabilities::default();
        c.max_transmission_unit = 1514;
        c.max_burst_size = Some(1);
        c
    }

    fn hardware_address(&self) -> HardwareAddress {
        let ([.., a, b], [c, d, e, f]) = (get(MAC1).to_be_bytes(), get(MAC0).to_be_bytes());
        HardwareAddress::Ethernet([a, b, c, d, e, f])
    }
}

pub struct Received(Vec<u8>);

impl RxToken for Received {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(mut self, f: F) -> R {
        f(&mut self.0)
    }
}

pub struct Send(*mut [u8; SIZE]);

impl TxToken for Send {
    fn consume<R, F: FnOnce(&mut [u8]) -> R>(self, len: usize, f: F) -> R {
        // SAFETY: Der erste Puffer ist zum Senden da. Der Emulator sendet beim
        // Schreiben der Länge sofort, danach ist er wieder frei.
        let buffer = unsafe { &mut *self.0 };
        let r = f(&mut buffer[..len]);
        set(DESC + 4, self.0 as u32);
        set(DESC, (len as u32) << 16 | TX_READY);
        r
    }
}
