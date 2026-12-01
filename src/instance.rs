//! Ein Fenster pro Job: Läuft für denselben Job schon ein Fenster, wird es nach vorn geholt,
//! statt ein neues zu öffnen.
//!
//! Die laufende Instanz lauscht auf einem lokalen TCP-Port (nur 127.0.0.1) und legt den Port
//! in einer Datei im Temp-Verzeichnis ab. Der Dateiname enthält einen Hash des Job-Schlüssels.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::{BufRead, BufReader, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

const HELLO: &str = "talend-diff raise";

fn port_file(key: &str) -> PathBuf {
    let mut h = DefaultHasher::new();
    key.hash(&mut h);
    std::env::temp_dir().join(format!("talend-diff-{:016x}.port", h.finish()))
}

/// Versucht, ein bereits offenes Fenster für diesen Job nach vorn zu holen.
/// Gibt `true` zurück, wenn das gelungen ist.
pub fn forward(key: &str) -> bool {
    let Ok(text) = std::fs::read_to_string(port_file(key)) else {
        return false;
    };
    let Ok(port) = text.trim().parse::<u16>() else {
        return false;
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(500)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    if writeln!(stream, "{HELLO}\t{key}").is_err() {
        return false;
    }
    let mut answer = String::new();
    BufReader::new(stream).read_line(&mut answer).is_ok() && answer.trim() == "ok"
}

/// Entfernt die Port-Datei, wenn das Fenster geschlossen wird.
pub struct Guard(PathBuf);

impl Drop for Guard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

/// Lauscht auf Anfragen weiterer Aufrufe für denselben Job und ruft dann `on_raise` auf
/// (aus einem Hintergrund-Thread).
pub fn listen(key: &str, on_raise: impl Fn() + Send + 'static) -> Option<Guard> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).ok()?;
    let port = listener.local_addr().ok()?.port();
    let file = port_file(key);
    std::fs::write(&file, port.to_string()).ok()?;
    let key = key.to_string();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut line = String::new();
            let mut reader = BufReader::new(&stream);
            if reader.read_line(&mut line).is_err() {
                continue;
            }
            if line.trim_end() == format!("{HELLO}\t{key}") {
                on_raise();
                let _ = writeln!(&stream, "ok");
            }
        }
    });
    Some(Guard(file))
}
