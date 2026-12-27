//! Bereiche im Flash-Speicher (Aufteilung: `partitions.csv`): `fest` schreibt der
//! Rechner einmal vor dem Einbau, `stand` schreibt die Lampe.
//!
//! Während einer Löschung steht der ganze Chip rund 50 ms still. Das Licht setzt
//! dann ein Bild aus, das sieht niemand.

use cassetto_light::lamp::Memory;
use cassetto_light::setup::Setup;
use cassetto_light::store::{self, Store};
use esp_bootloader_esp_idf::partitions::{
    Error, PARTITION_TABLE_MAX_LEN, PartitionEntry, read_partition_table,
};
use esp_hal::Blocking;
use esp_hal::flash::{Config, Flash};
use esp_hal::peripherals::FLASH;

pub struct Disk {
    flash: Flash<'static, Blocking>,
    stand: PartitionEntry,
    store: Store,
}

/// Ein Bereich zum Lesen und Schreiben
struct Area<'a> {
    flash: &'a mut Flash<'static, Blocking>,
    entry: PartitionEntry,
}

impl store::Flash for Area<'_> {
    type Error = Error;

    fn read(&mut self, at: u32, to: &mut [u8]) -> Result<(), Error> {
        self.entry.as_flash_region(self.flash)?.read(at, to)
    }

    fn erase(&mut self, from: u32, to: u32) -> Result<(), Error> {
        self.entry.as_flash_region(self.flash)?.erase(from, to)
    }

    fn write(&mut self, at: u32, data: &[u8]) -> Result<(), Error> {
        self.entry.as_flash_region(self.flash)?.write(at, data)
    }
}

/// Speicher öffnen. Dazu, was der Rechner aufgeschrieben hat (`None`: noch
/// nichts), und was die Lampe sich gemerkt hat.
pub fn open(flash: FLASH<'static>) -> (Disk, Option<Setup>, Memory) {
    let mut flash = Flash::new(flash, Config::default()).expect("Speicherbaustein");
    let mut table = [0; PARTITION_TABLE_MAX_LEN];
    let table = read_partition_table(&mut flash, &mut table).expect("Aufteilung");
    let find = |name: &str| {
        table
            .iter()
            .find(|p| p.label_as_str() == name)
            .expect("Bereich fehlt")
    };
    let (fest, stand) = (find("fest"), find("stand"));
    let setup = Setup::read(&mut Area {
        flash: &mut flash,
        entry: fest,
    });
    let mut area = Area {
        flash: &mut flash,
        entry: stand,
    };
    let (store, saved) = Store::open(&mut area, stand.len());
    let memory = saved.and_then(|data| {
        serde_json::from_slice(&data)
            .inspect_err(|_| log::warn!("Speicher unlesbar, beginne von vorn"))
            .ok()
    });
    let disk = Disk {
        flash,
        stand,
        store,
    };
    (disk, setup, memory.unwrap_or_default())
}

impl Disk {
    /// `false`: nicht gespeichert, später noch einmal versuchen
    pub fn save(&mut self, memory: &Memory) -> bool {
        let Ok(data) = serde_json::to_vec(memory) else {
            return false;
        };
        let mut area = Area {
            flash: &mut self.flash,
            entry: self.stand,
        };
        match self.store.save(&mut area, &data) {
            Ok(()) => true,
            Err(e) => {
                log::error!("Speichern: {e:?}");
                false
            }
        }
    }
}
