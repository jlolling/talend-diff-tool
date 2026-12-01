//! Datenmodell eines Talend-Jobs, so wie es aus der `.item`-Datei gelesen wird.
//!
//! Das Modell enthält nur, was für den Vergleich gebraucht wird. Signatur,
//! Timestamp und `routinesParameter` werden beim Einlesen verworfen.

/// Ein Komponenten- oder Job-Parameter (`elementParameter`).
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    /// Typ des Parameters (`TEXT`, `CHECK`, `TABLE`, `MEMO_SQL`, ...).
    pub field: String,
    pub value: ParamValue,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ParamValue {
    Single(String),
    /// `TABLE`-Parameter: Zeilen aus (`elementRef`, `value`)-Paaren.
    Table(Vec<Vec<(String, String)>>),
}

impl Param {
    pub fn is_password(&self) -> bool {
        self.field == "PASSWORD"
    }

    pub fn is_memo(&self) -> bool {
        matches!(
            self.field.as_str(),
            "MEMO" | "MEMO_SQL" | "MEMO_JAVA" | "MEMO_IMPORT" | "MEMO_MESSAGE" | "MEMO_PERL"
        )
    }

    /// Text-Darstellung des Werts. Tabellen werden zeilenweise ausgegeben,
    /// damit das Text-Diff verschobene oder neue Zeilen zeigt.
    pub fn display_value(&self) -> String {
        match &self.value {
            ParamValue::Single(v) => normalize_newlines(v),
            ParamValue::Table(rows) => rows
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|(r, v)| format!("{r}={v}"))
                        .collect::<Vec<_>>()
                        .join("; ")
                })
                .collect::<Vec<_>>()
                .join("\n"),
        }
    }
}

/// Wandelt `\r\n` und `\r` in `\n`, damit Talend-Werte unter allen Systemen gleich aussehen.
pub fn normalize_newlines(s: &str) -> String {
    s.replace("\r\n", "\n").replace('\r', "\n")
}

/// Eine Spalte eines Schemas (`metadata/column`).
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub name: String,
    /// Alle Attribute außer `name`, in Dateireihenfolge. Enthält auch
    /// `additionalField`-Einträge als `additional:<key>`.
    pub attrs: Vec<(String, String)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Schema {
    pub connector: String,
    pub name: String,
    pub label: String,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapperTableKind {
    Input,
    Output,
    Var,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapperEntry {
    pub name: String,
    pub attrs: Vec<(String, String)>,
}

impl MapperEntry {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct MapperTable {
    pub kind: MapperTableKind,
    pub name: String,
    /// Tabellenattribute wie `matchingMode`, `expressionFilter`, `reject` usw.
    pub attrs: Vec<(String, String)>,
    pub entries: Vec<MapperEntry>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub unique_name: String,
    pub component_name: String,
    /// Attribute des `node`-Elements außer `componentName` (z. B. `posX`, `componentVersion`).
    pub attrs: Vec<(String, String)>,
    pub params: Vec<Param>,
    pub schemas: Vec<Schema>,
    pub mapper: Vec<MapperTable>,
    /// Parameter des Subjobs, der bei dieser Komponente beginnt (reine Darstellung).
    pub subjob_params: Vec<Param>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Connection {
    pub source: String,
    pub target: String,
    pub connector_name: String,
    pub label: String,
    /// Weitere Attribute (`lineStyle`, `metaname`, `offsetLabelX`, ...).
    pub attrs: Vec<(String, String)>,
    pub params: Vec<Param>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContextParam {
    pub name: String,
    pub attrs: Vec<(String, String)>,
}

impl ContextParam {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn is_password(&self) -> bool {
        self.attr("type") == Some("id_Password")
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContextGroup {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub params: Vec<ContextParam>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Job {
    /// Attribute des Wurzelelements (z. B. `defaultContext`, `jobType`).
    pub attrs: Vec<(String, String)>,
    pub params: Vec<Param>,
    pub contexts: Vec<ContextGroup>,
    pub nodes: Vec<Node>,
    pub connections: Vec<Connection>,
}

/// Inhalt der `.properties`-Datei als flache Schlüssel/Wert-Liste.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Properties {
    pub entries: Vec<(String, String)>,
}

/// Screenshots aus der `.screenshot`-Datei: Schlüssel und PNG-Bytes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Screenshots {
    pub images: Vec<(String, Vec<u8>)>,
}
