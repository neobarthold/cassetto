//! Virtuelles Nachtlicht gegen einen laufenden Cassetto. Dort muss das Nachtlicht
//! eingeschaltet sein (`lamps = true` in `cassetto.toml`).
//!
//! ```sh
//! cargo run -p cassetto-lamp -- http://192.168.1.20 /tmp/nachtlicht 8090
//! ```
//!
//! Ohne Cassetto, mit Zeitraffer: `cargo run -p cassetto-lamp --example nachtlicht`.

use std::path::PathBuf;

use cassetto_lamp::{Options, Virtual, page};

fn main() -> std::io::Result<()> {
    let mut args = std::env::args().skip(1);
    let url = args
        .next()
        .unwrap_or_else(|| "http://cassetto.local".into());
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "/tmp/nachtlicht".into()));
    let port = args.next().and_then(|p| p.parse().ok()).unwrap_or(8090);
    let v = Virtual::start(Options::new(&url, &dir))?;
    println!("Nachtlicht für {url}: http://localhost:{port}");
    page::serve(v, port)
}
