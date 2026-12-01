# talend-diff

[![CI](https://github.com/jlolling/talend-diff-tool/actions/workflows/ci.yml/badge.svg)](https://github.com/jlolling/talend-diff-tool/actions/workflows/ci.yml)

Macht Unterschiede zwischen zwei Versionen eines Talend-Jobs lesbar sichtbar.
Statt eines zeilenweisen XML-Diffs vergleicht das Tool **semantisch**: Komponenten,
Parameter, Schemas, tMap-Mappings, Context-Variablen, Verbindungen und Job-Einstellungen.
Verschobene Komponenten, Subjob-Farben, Zeitstempel und Ähnliches gelten als Rauschen
und sind standardmäßig ausgeblendet.

Nur Diff: kein Merge, keine Versionsverwaltung. Die Anforderungen stehen in [SKILL.md](SKILL.md).

## Bauen

Voraussetzung ist eine aktuelle Rust-Toolchain (Edition 2024).

```sh
cargo build --release
# Programm: target/release/talend-diff
```

Auf Linux braucht Slint zusätzlich die Entwicklerpakete für Fontconfig und xkbcommon,
unter Debian/Ubuntu z. B. `libfontconfig1-dev libxkbcommon-dev`.

Der Stil der Oberfläche richtet sich nach dem Zielsystem: Cupertino auf macOS, Fluent auf
Windows und Linux (Slint hat keinen GNOME-Stil). Mit `SLINT_STYLE=<stil> cargo build` lässt
er sich beim Bauen überschreiben.

## Aufruf

```sh
# Zwei Dateien vergleichen (je eine von .item, .properties, .screenshot).
# Die anderen beiden Dateien des Jobs werden jeweils daneben gesucht.
talend-diff process/Job_0.1.item process/Job_0.2.item

# Zwei Git-Stände vergleichen. Das Tool liest alle drei Dateien beider Stände
# selbst über `git show <rev>:<pfad>`.
talend-diff HEAD~1 HEAD process/Job_0.1.item

# Ergebnis als Text statt GUI (z. B. im Terminal oder in Skripten)
talend-diff --text [--noise] [--all] <alt> <neu>
```

Ist für denselben Job schon ein Fenster offen, holt ein weiterer Aufruf dieses Fenster
nach vorn, statt ein neues zu öffnen.

## Bedienung per Tastatur

Der Baum hat beim Start den Tastaturfokus. Ein Klick in den Baum gibt ihm den Fokus zurück.

| Taste | Wirkung |
|---|---|
| ↑ / ↓ | vorige / nächste Zeile |
| → | aufklappen; ist der Knoten schon offen, zum ersten Unterknoten |
| ← | zuklappen; ist der Knoten schon zu, zum Elternknoten |
| Eingabe / Leertaste | auf- oder zuklappen |
| Pos1 / Ende | erste / letzte Zeile |
| Bild ↑ / Bild ↓ | eine Seite nach oben / unten |
| Esc | Text-Diff schließen, zurück zur Tabelle |

## Einbindung in Git

```sh
git config --global difftool.talend.cmd 'talend-diff "$LOCAL" "$REMOTE"'

# Arbeitskopie gegen den letzten Commit, nur die Jobdefinitionen:
git difftool -t talend -- '*.item'
```

Git ruft ein Difftool für jede geänderte Datei einzeln auf. Weil das Tool ohnehin alle
drei Dateien eines Jobs zusammen vergleicht, reicht es, auf `*.item` einzuschränken.

**Einschränkung beim Vergleich zweier Commits:** Git legt dann beide Seiten als
Einzeldateien in temporären Ordnern ab und übergibt keine Revision. Die `.properties`-
und `.screenshot`-Dateien sind dann nicht auffindbar, der Knoten „Jobdesign“ zeigt
„nicht verfügbar“. Für diesen Fall den Revisionsmodus verwenden:

```sh
talend-diff <commit-alt> <commit-neu> process/Job_0.1.item
```

## Entwicklung

```sh
cargo test                       # Unit- und Integrationstests
python3 tests/data/generate.py   # erzeugt die Testjobs in tests/data/old und tests/data/new neu
```

GitHub Actions baut und testet jeden Push auf `main` und jeden Pull Request unter Linux,
macOS und Windows (Formatierung, Clippy, Tests, Release-Build). Die fertigen Programme
liegen als Artefakte am jeweiligen Lauf.

### Release erstellen

1. Version in `Cargo.toml` erhöhen, `cargo build` ausführen (aktualisiert `Cargo.lock`), committen und pushen.
2. Annotierten Tag mit den Release-Notizen anlegen und pushen:

   ```sh
   git tag -a v0.2.0 -m "Release-Notizen in Markdown …"
   git push origin v0.2.0
   ```

Der Workflow `release.yml` prüft, dass Tag und Version in `Cargo.toml` zusammenpassen,
baut und testet auf allen drei Systemen und veröffentlicht ein GitHub-Release mit den
Archiven und `SHA256SUMS.txt`. Die Tag-Nachricht wird zu den Release-Notizen; ein Tag
ohne Nachricht bekommt automatisch erzeugte Notizen. Tags mit Bindestrich
(z. B. `v0.2.0-rc1`) erscheinen als Vorabversion.

Die Integrationstests (`tests/compare.rs`) vergleichen synthetische Jobs aus `tests/data`.
Alle Inhalte sind erfunden; der Aufbau folgt echten Talend-8-Dateien. `generate.py`
beschreibt jede Änderung zwischen altem und neuem Stand, die Tests prüfen sie einzeln.
Ein Job enthält eine tMap mit Variablen, damit auch der Variablen-Block abgedeckt ist.

Für Screenshots der Oberfläche ohne Bedienung gibt es Umgebungsvariablen:
`TALEND_DIFF_SNAPSHOT=<datei.png>` speichert das Fenster und beendet das Programm,
`TALEND_DIFF_SELECT=Komponenten/tMap_1 (tMap)` wählt vorher einen Knoten,
`TALEND_DIFF_DIFFROW=<n>` öffnet das Text-Diff der n-ten Zeile,
`TALEND_DIFF_FLAGS=unchanged,noise` setzt die Schalter,
`TALEND_DIFF_KEYS=down,right,...` schickt Tastendrücke an das Fenster.

## Lizenz

GPL-3.0 (siehe [LICENSE](LICENSE)). Die Oberfläche nutzt [Slint](https://slint.dev)
unter der GPLv3.
