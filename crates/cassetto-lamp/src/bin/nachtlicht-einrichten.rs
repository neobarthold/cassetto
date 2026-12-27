//! Vor dem Zubauen am Rechner: Code und WLAN für eine Lampe vorbereiten.
//!
//! ```sh
//! cargo run -p cassetto-lamp --bin nachtlicht-einrichten -- ~/nachtlicht
//! ```
//!
//! Wie es danach auf den Chip kommt: `docs/entwicklung.md`, „Firmware des
//! Nachtlichts“. Eine andere Adresse als `cassetto.local` ist das zweite Argument.

use std::io::{BufRead, IsTerminal, Write};
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use cassetto_lamp::setup::{IMAGE, STICKER, prepare};

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        eprintln!("Aufruf: nachtlicht-einrichten <ordner> [adresse des Cassetto]");
        return ExitCode::FAILURE;
    };
    let done = ask("Name des WLANs (2,4 GHz)")
        .and_then(|wlan| Ok((wlan, secret("Passwort (bleibt unsichtbar)")?)))
        .map_err(|e| e.to_string())
        .and_then(|(wlan, password)| prepare(&dir, &wlan, &password, args.next().as_deref()));
    if let Err(e) = done {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }
    println!("{}", dir.join(IMAGE).display());
    println!("{}", dir.join(STICKER).display());
    println!("Beide Dateien geheim halten: Darin stehen Code und WLAN-Passwort.");
    ExitCode::SUCCESS
}

fn ask(what: &str) -> std::io::Result<String> {
    print!("{what}: ");
    std::io::stdout().flush()?;
    let mut line = String::new();
    std::io::stdin().lock().read_line(&mut line)?;
    Ok(line.trim_end_matches(['\r', '\n']).into())
}

/// Wie [`ask`], aber das Terminal zeigt nicht, was getippt wird
fn secret(what: &str) -> std::io::Result<String> {
    if !std::io::stdin().is_terminal() {
        return ask(what);
    }
    let echo = |v| Command::new("stty").arg(v).status();
    if !echo("-echo")?.success() {
        return Err(std::io::Error::other("Eingabe lässt sich nicht verbergen."));
    }
    let answer = ask(what);
    let _ = echo("echo");
    println!();
    answer
}
