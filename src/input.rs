//! Auflösen der Aufrufparameter: Dateigruppe finden, Dateien oder Git-Stände lesen.

use crate::diff::Side;
use crate::parse;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const EXTENSIONS: [&str; 3] = ["item", "properties", "screenshot"];

/// Was das Tool vergleichen soll.
#[derive(Debug)]
pub struct Loaded {
    /// Anzeigename des Jobs, z. B. „Demo_Kette 0.1“.
    pub title: String,
    /// Schlüssel, um ein bereits offenes Fenster für denselben Job zu finden.
    pub key: String,
    pub old: Side,
    pub new: Side,
}

/// Zerlegt einen Pfad in Verzeichnis und Dateistamm ohne Endung.
/// Gibt einen Fehler, wenn die Endung keine der drei Job-Endungen ist.
fn split_job_path(path: &Path) -> Result<(PathBuf, String), String> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default();
    if !EXTENSIONS.contains(&ext) {
        return Err(format!(
            "{}: keine Talend-Jobdatei (erwartet .item, .properties oder .screenshot)",
            path.display()
        ));
    }
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .ok_or_else(|| format!("{}: ungültiger Dateiname", path.display()))?
        .to_string();
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    Ok((dir, stem))
}

fn is_temp_dir(dir: &Path) -> bool {
    let temp = std::env::temp_dir();
    let canon = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    canon(dir).starts_with(canon(&temp))
        || dir.starts_with("/tmp")
        || dir.starts_with("/var/folders")
}

/// Entfernt das Zufallspräfix, das `git difftool` temporären Dateien voranstellt
/// (z. B. `Xy12ab_JobName_0.1.item`). Nur für Dateien im Temp-Verzeichnis.
fn strip_temp_prefix(stem: &str, dir: &Path) -> String {
    if !is_temp_dir(dir) {
        return stem.to_string();
    }
    let bytes = stem.as_bytes();
    if bytes.len() > 7 && bytes[6] == b'_' && bytes[..6].iter().all(u8::is_ascii_alphanumeric) {
        stem[7..].to_string()
    } else {
        stem.to_string()
    }
}

/// „JobName_0.1“ → „JobName 0.1“.
fn title_from_stem(stem: &str) -> String {
    if let Some((name, version)) = stem.rsplit_once('_')
        && !version.is_empty()
        && version.chars().all(|c| c.is_ascii_digit() || c == '.')
        && version.contains('.')
    {
        return format!("{name} {version}");
    }
    stem.to_string()
}

fn read_side_from_dir(dir: &Path, stem: &str, label: String) -> Side {
    let mut side = Side {
        label,
        ..Default::default()
    };
    for ext in EXTENSIONS {
        let path = dir.join(format!("{stem}.{ext}"));
        if !path.exists() {
            continue;
        }
        match std::fs::read(&path) {
            Ok(bytes) => store(
                &mut side,
                ext,
                &String::from_utf8_lossy(&bytes),
                &path.display().to_string(),
            ),
            Err(e) => side.errors.push(format!("{}: {e}", path.display())),
        }
    }
    side
}

fn store(side: &mut Side, ext: &str, text: &str, origin: &str) {
    let result = match ext {
        "item" => parse::parse_item(text).map(|j| side.job = Some(j)),
        "properties" => parse::parse_properties(text).map(|p| side.properties = Some(p)),
        _ => parse::parse_screenshots(text).map(|s| side.screenshots = Some(s)),
    };
    if let Err(e) = result {
        side.errors.push(format!("{origin}: {e}"));
    }
}

/// Aufruf mit zwei Dateien. Die jeweils anderen beiden Dateien werden daneben gesucht.
pub fn load_files(old: &Path, new: &Path) -> Result<Loaded, String> {
    for p in [old, new] {
        if !p.exists() {
            return Err(format!("{}: Datei nicht gefunden", p.display()));
        }
    }
    let (old_dir, old_stem) = split_job_path(old)?;
    let (new_dir, new_stem) = split_job_path(new)?;
    let new_name = strip_temp_prefix(&new_stem, &new_dir);
    let canon_dir = std::fs::canonicalize(&new_dir).unwrap_or(new_dir.clone());
    Ok(Loaded {
        title: title_from_stem(&new_name),
        key: canon_dir.join(&new_name).display().to_string(),
        old: read_side_from_dir(
            &old_dir,
            &old_stem,
            old_dir.join(&old_stem).display().to_string(),
        ),
        new: read_side_from_dir(
            &new_dir,
            &new_stem,
            new_dir.join(&new_stem).display().to_string(),
        ),
    })
}

fn git_show(dir: &Path, rev: &str, file: &str) -> Result<Option<String>, String> {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .arg("show")
        .arg(format!("{rev}:./{file}"))
        .output()
        .map_err(|e| format!("git konnte nicht gestartet werden: {e}"))?;
    if out.status.success() {
        return Ok(Some(String::from_utf8_lossy(&out.stdout).into_owned()));
    }
    let err = String::from_utf8_lossy(&out.stderr);
    // Datei existiert in dieser Revision nicht: kein Fehler, nur „nicht verfügbar“.
    if err.contains("does not exist") || err.contains("exists on disk, but not in") {
        return Ok(None);
    }
    Err(err.trim().to_string())
}

fn verify_revision(dir: &Path, rev: &str) -> Result<(), String> {
    let dir = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--verify", "--quiet"])
        .arg(format!("{rev}^{{commit}}"))
        .output()
        .map_err(|e| format!("git konnte nicht gestartet werden: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "'{rev}' ist keine gültige Git-Revision in {}",
            dir.display()
        ))
    }
}

fn read_side_from_git(dir: &Path, stem: &str, rev: &str) -> Side {
    let mut side = Side {
        label: format!("{rev}:{}", dir.join(stem).display()),
        ..Default::default()
    };
    for ext in EXTENSIONS {
        let file = format!("{stem}.{ext}");
        match git_show(dir, rev, &file) {
            Ok(Some(text)) => store(&mut side, ext, &text, &format!("{rev}:{file}")),
            Ok(None) => {}
            Err(e) => side.errors.push(format!("{rev}:{file}: {e}")),
        }
    }
    side
}

/// Aufruf mit zwei Revisionen und dem Pfad einer der drei Dateien.
pub fn load_revisions(old_rev: &str, new_rev: &str, path: &Path) -> Result<Loaded, String> {
    let (dir, stem) = split_job_path(path)?;
    for rev in [old_rev, new_rev] {
        verify_revision(&dir, rev)?;
    }
    let canon_dir = std::fs::canonicalize(&dir).unwrap_or(dir.clone());
    Ok(Loaded {
        title: title_from_stem(&stem),
        key: format!("{}@{old_rev}..{new_rev}", canon_dir.join(&stem).display()),
        old: read_side_from_git(&dir, &stem, old_rev),
        new: read_side_from_git(&dir, &stem, new_rev),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn title() {
        assert_eq!(title_from_stem("Demo_Kette_0.1"), "Demo_Kette 0.1");
        assert_eq!(title_from_stem("no_version"), "no_version");
    }

    #[test]
    fn temp_prefix_only_in_temp_dir() {
        let tmp = std::env::temp_dir();
        assert_eq!(strip_temp_prefix("Ab12cd_Job_0.1", &tmp), "Job_0.1");
        assert_eq!(
            strip_temp_prefix("Ab12cd_Job_0.1", Path::new("/home/x/process")),
            "Ab12cd_Job_0.1"
        );
    }

    #[test]
    fn rejects_other_extensions() {
        assert!(split_job_path(Path::new("a/b.txt")).is_err());
        let (dir, stem) = split_job_path(Path::new("a/Job_0.1.screenshot")).unwrap();
        assert_eq!(dir, PathBuf::from("a"));
        assert_eq!(stem, "Job_0.1");
    }
}
