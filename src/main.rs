mod gui;
mod instance;

use std::path::Path;
use std::process::ExitCode;
use talend_diff::{diff, input, report};

const USAGE: &str = "\
Aufruf:
  talend-diff [Optionen] <alt> <neu>
      Vergleicht zwei Stände eines Jobs. <alt> und <neu> sind je eine der drei
      Dateien (.item, .properties, .screenshot); die anderen werden daneben gesucht.
  talend-diff [Optionen] <rev-alt> <rev-neu> <pfad>
      Liest alle drei Dateien beider Stände über `git show <rev>:<pfad>`.

Optionen:
  --text        Ergebnis als Text ausgeben statt die GUI zu öffnen
  --noise       Rauschen einblenden (nur mit --text)
  --all         Auch Unverändertes ausgeben (nur mit --text)
  -h, --help    Diese Hilfe
  -V, --version Version ausgeben";

fn main() -> ExitCode {
    let mut text = false;
    let mut noise = false;
    let mut all = false;
    let mut positional = Vec::new();
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--text" => text = true,
            "--noise" => noise = true,
            "--all" => all = true,
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("talend-diff {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            s if s.starts_with("--") => {
                eprintln!("Unbekannte Option: {s}\n\n{USAGE}");
                return ExitCode::from(2);
            }
            _ => positional.push(arg),
        }
    }
    let loaded = match positional.as_slice() {
        [a, b] => input::load_files(Path::new(a), Path::new(b)),
        [ra, rb, p] => input::load_revisions(ra, rb, Path::new(p)),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        }
    };
    let loaded = match loaded {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Fehler: {e}");
            return ExitCode::from(2);
        }
    };
    let tree = diff::compare(&loaded.title, &loaded.old, &loaded.new);
    if text {
        use std::io::Write;
        // Fehler beim Schreiben (z. B. abgebrochene Pipe bei `| head`) sind kein Programmfehler.
        let _ = std::io::stdout().write_all(report::render(&tree, all, noise).as_bytes());
        return ExitCode::SUCCESS;
    }
    if instance::forward(&loaded.key) {
        return ExitCode::SUCCESS;
    }
    let key = loaded.key.clone();
    let mut guard = None;
    let result = gui::run(&loaded.title, tree, |weak| {
        guard = instance::listen(&key, move || {
            let weak = weak.clone();
            let _ = slint::invoke_from_event_loop(move || {
                if let Some(ui) = weak.upgrade() {
                    gui::raise(&ui);
                }
            });
        });
    });
    drop(guard);
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("Fehler beim Öffnen des Fensters: {e}");
            ExitCode::from(1)
        }
    }
}
