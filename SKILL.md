---
name: "talend-job-diff"
description: "Grundwissen zum Projekt Talend-Job-Diff: Ziel, Abgrenzung und Aufbau von Talend-Job-Dateien. Nutzen, wenn es um das Diff-Tool für Talend Jobs geht."
---

# Projekt: Diff-Tool für Talend Jobs

## Ziel und Abgrenzung

- Das Tool macht Unterschiede zwischen zwei Versionen eines Talend-Jobs **lesbar sichtbar**.
- **Nur Diff.** Kein Merge, keine Konfliktauflösung, keine eigene Versionsverwaltung.
- **Routinen** sind reiner Java-Code. Für sie reicht ein vorhandenes Text-Diff-Tool, sie gehören nicht zum Scope.
- **Joblets** sind vorerst ausgeklammert.
- **Git wird nicht nachgebaut.** Historie, Branches und Commits bleiben Sache von Git (oder einem anderen VCS). Das Tool bekommt zwei Stände und vergleicht sie.
- Bei Vorschlägen und Code immer prüfen: Gehört das zum Vergleichen und Darstellen, oder ist es schon VCS- oder Merge-Funktionalität? Im zweiten Fall ist es außerhalb des Scopes, außer der Nutzer will den Scope ausdrücklich erweitern.

## Technische Anforderungen

- Die zu vergleichenden Jobs sollen aus Git stammen. Es soll aber auch möglich sein, unterschiedliche Jobversionen zu vergleichen, die in derselben Working Copy liegen.
- Das Werkzeug soll sich so verhalten, dass es als Diff-Tool in Git-Clients einbindbar ist.
- Ein Job besteht immer aus drei Dateien (`.item`, `.properties`, `.screenshot`). Das Tool vergleicht immer alle drei zusammen, auch wenn es nur mit einer davon aufgerufen wird. Die beiden anderen Dateien sucht es selbst anhand des gemeinsamen Namens (`JobName_Version`).
- Verglichen wird immer genau ein Job, nie ganze Verzeichnisse. In einem `process/`-Ordner liegen viele Jobs nebeneinander, ein Verzeichnisvergleich ist daher nicht sinnvoll.
- Aufrufarten:
  - **Zwei Dateien** (z. B. aus `git difftool` oder einem Git-Client, der nur zwei Pfade übergibt): Das Tool vergleicht, was es findet. Fehlt auf einer Seite die `.screenshot`- oder `.properties`-Datei (z. B. weil Git die alte Version als temporäre Einzeldatei ablegt), werden die betroffenen Knoten als „nicht verfügbar“ angezeigt. Die `.item`-Datei ist immer vorhanden.
  - **Mit Revisionen**: `talend-diff <rev-alt> <rev-neu> <pfad-zur-item-Datei>`. Das Tool liest alle drei Dateien beider Stände selbst über `git show <rev>:<pfad>`. Das ist kein Nachbau von Git, sondern nur das Lesen von Dateiständen über die Git-Kommandozeile.
- Wird das Tool für einen Job aufgerufen, der bereits in einem offenen Fenster verglichen wird (z. B. weil Git es für jede der drei Dateien einzeln aufruft), öffnet es kein neues Fenster, sondern holt das bestehende nach vorn.
- Die Programmiersprache ist Rust.
- Die Darstellung erfolgt grafisch im Tool selbst.
- Die Darstellung ist vertikal geteilt: **links** ein Baum, **rechts** die Unterschiede zum gewählten Knoten (für Attribute der Komponenten z. B. als Tabelle mit Alt und Neu).
- Aufbau des Baums, mit dem Job als oberstem Knoten:
  - **Job-Einstellungen** (`parameters`): erster Unterknoten direkt unter dem Job.
  - **Context**
  - **Jobdesign** (die Screenshots): wird immer angezeigt. Ist der Knoten gewählt, stehen rechts der alte und der neue Screenshot nebeneinander. Unterscheiden sich die Screenshots, wird der Knoten im Baum als geändert markiert.
  - **Komponenten**: ein Knoten pro Komponente. Darunter:
    - ein Knoten pro Schema, benannt nach dem `connector` (z. B. „Schema FLOW“, „Schema REJECT“). Hat eine Komponente mehrere Schemas mit demselben `connector`, steht der `name` des Schemas in Klammern dahinter. Das betrifft vor allem `tMap`, die pro Ausgabe ein `FLOW`-Schema hat (z. B. „Schema FLOW (out_ok)“, „Schema FLOW (out_reject)“). Schemas werden zwischen den Versionen über `connector` + `name` zugeordnet; ein Schema, das auf beiden Seiten vorkommt, zählt dabei nur einmal.
    - bei `tMap` ein Knoten pro Mapping-Tabelle (z. B. „Eingabe row1“, „Ausgabe out_ok“, „Variablen“)
    - Rechts zeigt jeder dieser Knoten eine Tabelle der Spalten mit Alt und Neu, bei Mapping-Tabellen einschließlich der Ausdrücke und gegebenenfalls des Filters.
    - Der Knoten „Variablen“ zeigt zusätzlich den ganzen Variablen-Block als einen Code-Block: eine Zeile pro Variable in der Reihenfolge der tMap, jeweils mit Typ, Name und Ausdruck und mit `;` abgeschlossen (z. B. `Double betrag = row1.menge * row1.preis;`). So baut Talend die Variablen auch in den generierten Job-Code ein. Der Typ ist der Java-Typ aus dem Attribut `type` ohne das Präfix `id_` (`id_Double` → `Double`). Ist die Variable nicht `nullable` und hat der Typ ein primitives Gegenstück, steht wie im generierten Code der primitive Typ: `id_Integer` → `int`, `id_Long` → `long`, `id_Short` → `short`, `id_Byte` → `byte`, `id_Double` → `double`, `id_Float` → `float`, `id_Boolean` → `boolean`, `id_Character` → `char`. Alle anderen Typen (z. B. `String`, `Date`, `BigDecimal`, `Object`) bleiben auch ohne `nullable` beim Objekttyp. Dadurch zeigt das Text-Diff auch Typänderungen. Der Block hat einen eigenen Diff-Button, der ihn als Ganzes zeilenweise vergleicht. Damit werden geänderte Ausdrücke, neue, entfernte und verschobene Variablen in einem Text-Diff sichtbar.
    - Die Spaltenreihenfolge ist bei Schemas, tMap-Ausgabetabellen und tMap-Variablen relevant (Variablen werden der Reihe nach ausgewertet und können sich auf vorherige beziehen). Die Tabelle zeigt die Spalten in der neuen Reihenfolge mit einer Spalte „Position“ (alt → neu, z. B. `3 → 5`), verschobene Zeilen sind markiert. Alte und neue Spalten werden über den Spaltennamen zugeordnet, eine verschobene Spalte erscheint also nicht als „entfernt + hinzugefügt“.
  - **Verbindungen**: keine Unterknoten pro Verbindung. Rechts steht eine Tabelle mit allen hinzugefügten, entfernten und geänderten Verbindungen.
- Lange Textinhalte: Komponenten-Attribute, deren `field` ein Memo-Typ ist (`MEMO`, `MEMO_SQL`, `MEMO_JAVA`, `MEMO_IMPORT`, `MEMO_MESSAGE`), werden in der Tabelle mit Alt und Neu mehrzeilig dargestellt. Zusätzlich hat jede solche Zeile einen eigenen Diff-Button, der nur diesen Text als zeilenweises Text-Diff vergleicht. Dasselbe gilt für tMap-Ausdrücke (`expression` der `mapperTableEntries`) und tMap-Filter (`expressionFilter`). Vorher werden die Werte aus dem XML entschlüsselt (Entities wie `&quot;` und `&#xA;` aufgelöst), damit Zeilenumbrüche und Anführungszeichen lesbar sind.
- Passwörter (Komponenten-Parameter mit `field="PASSWORD"` und Context-Variablen vom Typ `id_Password`) werden nie mit ihrem Wert angezeigt, auch nicht verschlüsselt. Bei einer Änderung erscheint in der Tabelle nur „geändert“.
- Die GUI soll sich möglichst am Design des Betriebssystems orientieren.
- Zielbetriebssysteme: Linux (GNOME, nicht KDE), macOS und Windows.
- GUI-Toolkit: **Slint**.
  - Stile: Fluent auf Windows, Cupertino auf macOS. Auf GNOME ist das ein Kompromiss: Slint hat keinen GNOME-Stil, und der native Linux-Stil nutzt Qt und sieht nach KDE aus. Auf GNOME wird daher der Fluent-Stil verwendet.
  - Slint hat kein fertiges Tree-Widget. Der Baum wird selbst gebaut (Liste mit Einrückung und Auf-/Zuklappen).
  - Lizenz: Slint wird unter der GPLv3 genutzt. Das Tool selbst wird damit ebenfalls unter der GPLv3 veröffentlicht. Alle weiteren Abhängigkeiten müssen GPLv3-kompatibel sein (z. B. MIT, Apache-2.0, BSD).

## Warum ein eigenes Diff nötig ist

Talend-Jobs werden als XML gespeichert. Ein zeilenbasiertes Text-Diff liefert dort viel Rauschen und wenig Bedeutung:

- Verschieben einer Komponente im Canvas ändert Koordinaten, fachlich passiert nichts.
- Reihenfolgen von Elementen können sich ändern, ohne dass sich etwas Relevantes ändert.
- Inhalte wie SQL, Java-Code oder tMap-Ausdrücke stehen escaped in Attributen und sind im Roh-Diff schwer lesbar.

Das Tool soll deshalb **semantisch** vergleichen: auf Ebene von Komponenten, Parametern, Verbindungen, Contexts und Mappings.

## Aufbau eines Talend-Jobs (Grundwissen, gegen echte Dateien prüfen)

Im Projektordner liegt ein Job unter `process/` als Dateigruppe, mit der Version im Namen:

- `JobName_0.1.item`: die eigentliche Jobdefinition (XML/XMI). **Hauptgegenstand des Diffs.**
- `JobName_0.1.properties`: Metadaten (Autor, Version, Status, Zeitstempel).
- `JobName_0.1.screenshot`: Vorschaubild des Jobs. Wird im Baum als eigener Knoten „Jobdesign“ angezeigt, ist aber nicht Teil des semantischen Vergleichs. Format: XMI mit `talendfile:ScreenshotsMap`-Einträgen (`key`/`value`), das Bild steht Base64-kodiert als PNG im `value`.

Wichtige Elemente in der `.item`-Datei:

- `node`: eine Komponente, mit `componentName` (z. B. `tMap`, `tDBInput`) und Position (`posX`, `posY`).
  - `elementParameter`: die Einstellungen der Komponente als `name`/`value`/`field`. `field` ist der Typ des Parameters, z. B. `TEXT`, `CHECK`, `CLOSED_LIST`, `TABLE` (mit `elementValue`-Kindern statt `value`), `PASSWORD` oder die Memo-Typen `MEMO_SQL`, `MEMO_JAVA` usw.
  - Der Parameter `UNIQUE_NAME` (z. B. `tMap_1`) identifiziert die Komponente im Job. Er ist der Schlüssel, um Komponenten zwischen zwei Versionen zuzuordnen. Umbenennungen werden vorerst nicht erkannt: Eine umbenannte Komponente erscheint als „entfernt + hinzugefügt“, ebenso ihre Verbindungen und ihr `FLOW`-Schema. Eine Heuristik zur Erkennung (gleicher `componentName`, fast gleiche Parameter) kann später ergänzt werden.
  - `nodeData`: zusätzliche Struktur, z. B. bei `tMap` die Eingabe-, Ausgabe- und Variablentabellen samt Ausdrücken.
  - `metadata`: Schema der Komponente (Spalten, Typen). Eine Komponente kann mehrere Schemas haben, unterschieden über `connector` (z. B. `FLOW`, `REJECT`, `CONTEXT_VARIABLES`). Beim `FLOW`-Schema ist `name` der `UNIQUE_NAME` der Komponente.
  - Bei `tMap` enthält `nodeData` (`TalendMapper:MapperData`) die Tabellen `inputTables`, `outputTables` und `varTables`, darin `mapperTableEntries` mit `name`, `type` und `expression`. Ausgabetabellen können einen Filter haben (`activateExpressionFilter`, `expressionFilter`). `minimized` und `sizeState` sind reine Darstellung im tMap-Editor.
- `connection`: Verbindung zwischen Komponenten, mit `source`, `target`, `connectorName` (z. B. `FLOW`, `SUBJOB_OK`) und `label` (z. B. `row1`, `OnSubjobOk`).
  - Auch Verbindungen haben einen Parameter `UNIQUE_NAME`. Bei Trigger-Verbindungen ist er durchnummeriert (`OnSubjobOk1`, `OnSubjobOk2`, …) und daher kein stabiler Schlüssel.
  - Zugeordnet werden Verbindungen zwischen zwei Versionen über `source` + `target` + `connectorName`. Eine umgehängte Verbindung erscheint dadurch als „entfernt + hinzugefügt“.
  - `offsetLabelX`/`offsetLabelY` sind reine Darstellung.
- `context`: Context-Gruppen mit `contextParameter` (Name, Typ, Wert).
- `parameters`: Job-Einstellungen.
- `subjob`: Darstellung von Subjobs (u. a. Farben), überwiegend Layout.
- `routinesParameter`: vom Job verwendete Routinen. Wird vom Tool immer ignoriert.
- `Signature` (XML-Signatur mit `DigestValue`, `SignatureValue`) und `Timestamp`: werden beim Speichern neu geschrieben und vom Tool immer ignoriert.

## Relevant vs. Rauschen

Standardmäßig **relevant**:

- Komponenten hinzugefügt oder entfernt
- Geänderte Komponenten-Parameter
- Verbindungen hinzugefügt, entfernt oder umgehängt
- Schemaänderungen, einschließlich geänderter Reihenfolge der Spalten
- tMap-Mappings und Ausdrücke, einschließlich geänderter Reihenfolge der Spalten in Ausgabetabellen und der Variablen
- `TABLE`-Parameter, einschließlich geänderter Reihenfolge der Zeilen
- Context-Variablen und ihre Werte
- Job-Einstellungen

Standardmäßig **Rauschen / ausblenden** (optional einblendbar):

- Positionen und Größen im Canvas (`posX`, `posY`, `offsetLabelX`, `offsetLabelY` usw.)
- Zeitstempel und ähnliche Metadaten in `.properties`, ebenso `purpose`, `description` und `status`
- Geänderte Passwörter (werden beim Einblenden nur als „geändert“ angezeigt, siehe oben)
- Reine Reihenfolgeänderungen ohne inhaltliche Änderung (Ausnahme: Reihenfolge der Spalten in Schemas und tMap-Ausgabetabellen, der tMap-Variablen sowie der Zeilen in `TABLE`-Parametern, siehe oben)
- Subjob-Farben und andere reine Darstellung
- Darstellung im tMap-Editor (`minimized`, `sizeState`)

**Immer ignorieren** (auch nicht einblendbar):

- XML-Signatur (`Signature`) und `Timestamp` in der `.item`-Datei
- `routinesParameter` (Routinen sind nicht im Scope)
