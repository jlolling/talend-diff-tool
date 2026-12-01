//! Semantischer Vergleich zweier Job-Stände. Ergebnis ist ein Baum, wie ihn die GUI anzeigt.

use crate::model::*;
use std::collections::HashMap;

pub const HIDDEN: &str = "(verborgen)";
pub const CHANGED: &str = "geändert";
pub const UNAVAILABLE: &str = "nicht verfügbar";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Unchanged,
    Added,
    Removed,
    Changed,
    /// Nur die Position hat sich verändert.
    Moved,
    /// Auf einer Seite fehlt die Datei.
    Unavailable,
}

impl Status {
    pub fn is_diff(self) -> bool {
        self != Status::Unchanged
    }

    pub fn label(self) -> &'static str {
        match self {
            Status::Unchanged => "unverändert",
            Status::Added => "hinzugefügt",
            Status::Removed => "entfernt",
            Status::Changed => "geändert",
            Status::Moved => "verschoben",
            Status::Unavailable => "nicht verfügbar",
        }
    }
}

/// Eine Zeile der Tabelle rechts.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// Position (alt → neu), nur bei Spaltentabellen.
    pub pos: String,
    pub name: String,
    pub old: String,
    pub new: String,
    pub status: Status,
    /// Die Änderung in dieser Zeile ist Rauschen (standardmäßig ausgeblendet).
    pub noise: bool,
    /// Lange Texte: alter und neuer Wert für das separate Text-Diff.
    pub text_diff: Option<(String, String)>,
}

impl Row {
    pub fn visible(&self, show_unchanged: bool, show_noise: bool) -> bool {
        if self.noise && !show_noise {
            return false;
        }
        self.status.is_diff() || show_unchanged
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ScreenshotPair {
    pub key: String,
    pub old: Option<Vec<u8>>,
    pub new: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Detail {
    Table {
        info: Vec<String>,
        rows: Vec<Row>,
        show_pos: bool,
    },
    Screenshots {
        info: Vec<String>,
        pairs: Vec<ScreenshotPair>,
    },
}

impl Detail {
    pub fn rows(&self) -> &[Row] {
        match self {
            Detail::Table { rows, .. } => rows,
            Detail::Screenshots { .. } => &[],
        }
    }

    pub fn info(&self) -> &[String] {
        match self {
            Detail::Table { info, .. } | Detail::Screenshots { info, .. } => info,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TreeNode {
    pub label: String,
    /// Status nur aus relevanten Änderungen.
    pub status: Status,
    /// Status einschließlich Rauschen.
    pub status_with_noise: Status,
    /// Zählt der Knoten beim Status des Elternknotens mit?
    pub aggregate: bool,
    pub detail: Detail,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    pub fn status_for(&self, show_noise: bool) -> Status {
        if show_noise {
            self.status_with_noise
        } else {
            self.status
        }
    }

    fn new(
        label: impl Into<String>,
        detail: Detail,
        children: Vec<TreeNode>,
        fixed: Option<Status>,
    ) -> Self {
        let (status, status_with_noise) = match fixed {
            Some(s) => (s, s),
            None => {
                let rows = detail.rows();
                let rel = rows.iter().any(|r| r.status.is_diff() && !r.noise)
                    || children.iter().any(|c| c.aggregate && c.status.is_diff());
                let all = rows.iter().any(|r| r.status.is_diff())
                    || children
                        .iter()
                        .any(|c| c.aggregate && c.status_with_noise.is_diff());
                let s = |b: bool| {
                    if b {
                        Status::Changed
                    } else {
                        Status::Unchanged
                    }
                };
                (s(rel), s(all))
            }
        };
        TreeNode {
            label: label.into(),
            status,
            status_with_noise,
            aggregate: true,
            detail,
            children,
        }
    }
}

/// Ein Stand eines Jobs, so wie er aus den Dateien gelesen wurde.
#[derive(Debug, Clone, Default)]
pub struct Side {
    /// Anzeige der Herkunft (Pfad oder `rev:pfad`).
    pub label: String,
    pub job: Option<Job>,
    pub properties: Option<Properties>,
    pub screenshots: Option<Screenshots>,
    /// Lesefehler, die angezeigt werden sollen.
    pub errors: Vec<String>,
}

// ---------------------------------------------------------------------------
// Zuordnung von Elementen über Schlüssel
// ---------------------------------------------------------------------------

/// Zuordnung eines Elements: Index und Element auf der alten und neuen Seite.
type Pair<'a, T> = (Option<(usize, &'a T)>, Option<(usize, &'a T)>);

/// Ordnet Elemente über einen Schlüssel zu. Doppelte Schlüssel werden durchnummeriert.
/// Die Reihenfolge folgt der neuen Seite, entfernte Elemente stehen an ihrer alten Stelle.
fn match_keyed<'a, T>(old: &'a [T], new: &'a [T], key: impl Fn(&T) -> String) -> Vec<Pair<'a, T>> {
    fn keys<T>(items: &[T], key: &impl Fn(&T) -> String) -> Vec<String> {
        let mut seen: HashMap<String, usize> = HashMap::new();
        items
            .iter()
            .map(|it| {
                let k = key(it);
                let n = seen.entry(k.clone()).or_insert(0);
                *n += 1;
                if *n == 1 { k } else { format!("{k}#{n}") }
            })
            .collect()
    }
    let old_keys = keys(old, &key);
    let new_keys = keys(new, &key);
    let old_index: HashMap<&str, usize> = old_keys
        .iter()
        .enumerate()
        .map(|(i, k)| (k.as_str(), i))
        .collect();
    let new_set: HashMap<&str, usize> = new_keys
        .iter()
        .enumerate()
        .map(|(i, k)| (k.as_str(), i))
        .collect();

    let mut out = Vec::new();
    let mut emitted_old = vec![false; old.len()];
    let mut next_old = 0;
    let emit_removed_until = |limit: usize,
                              next_old: &mut usize,
                              emitted: &mut Vec<bool>,
                              out: &mut Vec<Pair<'a, T>>| {
        while *next_old < limit {
            let i = *next_old;
            if !emitted[i] && !new_set.contains_key(old_keys[i].as_str()) {
                emitted[i] = true;
                out.push((Some((i, &old[i])), None));
            }
            *next_old += 1;
        }
    };
    for (j, k) in new_keys.iter().enumerate() {
        match old_index.get(k.as_str()) {
            Some(&i) => {
                emit_removed_until(i, &mut next_old, &mut emitted_old, &mut out);
                emitted_old[i] = true;
                out.push((Some((i, &old[i])), Some((j, &new[j]))));
            }
            None => out.push((None, Some((j, &new[j])))),
        }
    }
    emit_removed_until(old.len(), &mut next_old, &mut emitted_old, &mut out);
    out
}

/// Liefert für zugeordnete Paare, ob sie relativ zueinander verschoben wurden.
/// Elemente auf der längsten aufsteigenden Teilfolge gelten als nicht verschoben.
fn moved_flags<T>(pairs: &[Pair<'_, T>]) -> Vec<bool> {
    let matched: Vec<(usize, usize)> = pairs
        .iter()
        .enumerate()
        .filter_map(|(p, (o, n))| match (o, n) {
            (Some((i, _)), Some(_)) => Some((p, *i)),
            _ => None,
        })
        .collect();
    // Längste aufsteigende Teilfolge der alten Indizes (O(n²) reicht für Spaltenzahlen).
    let n = matched.len();
    let mut len = vec![1usize; n];
    let mut prev = vec![usize::MAX; n];
    for a in 0..n {
        for b in 0..a {
            if matched[b].1 < matched[a].1 && len[b] + 1 > len[a] {
                len[a] = len[b] + 1;
                prev[a] = b;
            }
        }
    }
    let mut flags = vec![false; pairs.len()];
    for &(p, _) in &matched {
        flags[p] = true;
    }
    if let Some(mut cur) = (0..n).max_by_key(|&i| len[i]) {
        loop {
            flags[matched[cur].0] = false;
            if prev[cur] == usize::MAX {
                break;
            }
            cur = prev[cur];
        }
    }
    flags
}

fn pos_label<T>(pair: &Pair<'_, T>) -> String {
    match pair {
        (Some((i, _)), Some((j, _))) if i == j => format!("{}", j + 1),
        (Some((i, _)), Some((j, _))) => format!("{} → {}", i + 1, j + 1),
        (Some((i, _)), None) => format!("{} →", i + 1),
        (None, Some((j, _))) => format!("→ {}", j + 1),
        (None, None) => String::new(),
    }
}

// ---------------------------------------------------------------------------
// Zeilen
// ---------------------------------------------------------------------------

/// Zeilen für Parameter (`elementParameter`).
fn param_rows(
    old: &[Param],
    new: &[Param],
    prefix: &str,
    noise_names: &[&str],
    all_noise: bool,
) -> Vec<Row> {
    match_keyed(old, new, |p| p.name.clone())
        .into_iter()
        .map(|(o, n)| {
            let o = o.map(|(_, p)| p);
            let n = n.map(|(_, p)| p);
            let any = n.or(o).expect("Paar ohne Element");
            let password = o.is_some_and(Param::is_password) || n.is_some_and(Param::is_password);
            let long = any.is_memo() || matches!(any.value, ParamValue::Table(_));
            let status = match (o, n) {
                (Some(a), Some(b)) if a == b => Status::Unchanged,
                (Some(_), Some(_)) => Status::Changed,
                (None, Some(_)) => Status::Added,
                _ => Status::Removed,
            };
            let show = |p: Option<&Param>| match p {
                None => String::new(),
                Some(_) if password => HIDDEN.to_string(),
                Some(p) => p.display_value(),
            };
            let (old_text, mut new_text) = (show(o), show(n));
            if password && status == Status::Changed {
                new_text = CHANGED.to_string();
            }
            let text_diff = (long && !password).then(|| (show(o), show(n)));
            Row {
                pos: String::new(),
                name: format!("{prefix}{}", any.name),
                old: old_text,
                new: new_text,
                status,
                noise: all_noise || password || noise_names.contains(&any.name.as_str()),
                text_diff,
            }
        })
        .collect()
}

/// Zeilen für einfache Attribute (Schlüssel/Wert).
fn kv_rows(
    old: &[(String, String)],
    new: &[(String, String)],
    noise_keys: &[&str],
    all_noise: bool,
) -> Vec<Row> {
    match_keyed(old, new, |(k, _)| k.clone())
        .into_iter()
        .map(|(o, n)| {
            let o = o.map(|(_, kv)| kv);
            let n = n.map(|(_, kv)| kv);
            let key = &n.or(o).expect("Paar ohne Element").0;
            let status = match (o, n) {
                (Some(a), Some(b)) if a.1 == b.1 => Status::Unchanged,
                (Some(_), Some(_)) => Status::Changed,
                (None, Some(_)) => Status::Added,
                _ => Status::Removed,
            };
            Row {
                pos: String::new(),
                name: key.clone(),
                old: o.map(|kv| normalize_newlines(&kv.1)).unwrap_or_default(),
                new: n.map(|kv| normalize_newlines(&kv.1)).unwrap_or_default(),
                status,
                noise: all_noise || noise_keys.contains(&key.as_str()),
                text_diff: None,
            }
        })
        .collect()
}

/// Beschreibt, wie ein zusammengesetztes Element (Spalte, Variable, Mapping-Zeile, Verbindung)
/// als eine Tabellenzeile dargestellt wird.
struct CompoundSpec<'s> {
    /// Attribute, deren Änderung Rauschen ist.
    noise_keys: &'s [&'s str],
    /// Attribut, dessen Wert verborgen wird (Passwörter).
    masked_key: Option<&'s str>,
    /// Attribut mit langem Text, das per Diff-Button verglichen wird.
    long_key: Option<&'s str>,
    /// Zusammenfassung für unveränderte, neue und entfernte Elemente.
    summary: fn(&[(String, String)], masked: bool) -> String,
}

fn get<'v>(attrs: &'v [(String, String)], key: &str) -> Option<&'v str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn compound_row(
    name: String,
    pos: String,
    old: Option<&[(String, String)]>,
    new: Option<&[(String, String)]>,
    masked: bool,
    spec: &CompoundSpec,
) -> Row {
    let text_diff = spec.long_key.and_then(|k| {
        let a = old.and_then(|o| get(o, k));
        let b = new.and_then(|n| get(n, k));
        (a.is_some() || b.is_some()).then(|| {
            (
                normalize_newlines(a.unwrap_or_default()),
                normalize_newlines(b.unwrap_or_default()),
            )
        })
    });
    let (status, noise, old_text, new_text) = match (old, new) {
        (Some(o), Some(n)) => {
            let mut keys: Vec<&str> = o.iter().map(|(k, _)| k.as_str()).collect();
            for (k, _) in n {
                if !keys.contains(&k.as_str()) {
                    keys.push(k);
                }
            }
            let differing: Vec<&str> = keys
                .into_iter()
                .filter(|k| get(o, k) != get(n, k))
                .collect();
            if differing.is_empty() {
                let s = (spec.summary)(n, masked);
                (Status::Unchanged, false, (spec.summary)(o, masked), s)
            } else {
                let is_masked = |k: &str| masked && spec.masked_key == Some(k);
                let noise = differing
                    .iter()
                    .all(|k| spec.noise_keys.contains(k) || is_masked(k));
                let fmt = |side: &[(String, String)], k: &str, newer: bool| {
                    let v = get(side, k);
                    let v = match v {
                        None => "—".to_string(),
                        Some(_) if is_masked(k) => {
                            (if newer { CHANGED } else { HIDDEN }).to_string()
                        }
                        Some(v) => normalize_newlines(v),
                    };
                    format!("{k}: {v}")
                };
                let old_text = differing
                    .iter()
                    .map(|k| fmt(o, k, false))
                    .collect::<Vec<_>>()
                    .join("\n");
                let new_text = differing
                    .iter()
                    .map(|k| fmt(n, k, true))
                    .collect::<Vec<_>>()
                    .join("\n");
                (Status::Changed, noise, old_text, new_text)
            }
        }
        (None, Some(n)) => (
            Status::Added,
            false,
            String::new(),
            (spec.summary)(n, masked),
        ),
        (Some(o), None) => (
            Status::Removed,
            false,
            (spec.summary)(o, masked),
            String::new(),
        ),
        (None, None) => unreachable!(),
    };
    Row {
        pos,
        name,
        old: old_text,
        new: new_text,
        status,
        noise,
        text_diff,
    }
}

/// Wendet die Verschiebe-Information auf Zeilen an, die zu den Paaren gehören.
fn apply_moves<T>(rows: &mut [Row], pairs: &[Pair<'_, T>], order_relevant: bool) {
    for (row, moved) in rows.iter_mut().zip(moved_flags(pairs)) {
        if !moved {
            continue;
        }
        match row.status {
            Status::Unchanged => {
                row.status = Status::Moved;
                row.noise = !order_relevant;
            }
            Status::Changed if order_relevant => row.noise = false,
            _ => {}
        }
    }
}

// ---------------------------------------------------------------------------
// Zusammenfassungen
// ---------------------------------------------------------------------------

fn column_summary(a: &[(String, String)], _masked: bool) -> String {
    let mut parts = Vec::new();
    if let Some(t) = get(a, "type") {
        parts.push(t.to_string());
    }
    match get(a, "length") {
        Some(l) if !l.is_empty() && l != "-1" => match get(a, "precision") {
            Some(p) if !p.is_empty() && p != "0" && p != "-1" => parts.push(format!("({l},{p})")),
            _ => parts.push(format!("({l})")),
        },
        _ => {}
    }
    let mut s = parts.join("");
    if get(a, "key") == Some("true") {
        s.push_str(", Key");
    }
    if get(a, "nullable") == Some("false") {
        s.push_str(", not null");
    }
    for k in ["pattern", "default", "comment"] {
        if let Some(v) = get(a, k).filter(|v| !v.is_empty()) {
            s.push_str(&format!(", {k}: {v}"));
        }
    }
    s
}

fn entry_summary(a: &[(String, String)], _masked: bool) -> String {
    let mut first = get(a, "type").unwrap_or_default().to_string();
    if get(a, "nullable") == Some("true") {
        first.push_str(", nullable");
    }
    if let Some(op) = get(a, "operator").filter(|v| !v.is_empty()) {
        first.push_str(&format!(", operator: {op}"));
    }
    match get(a, "expression").filter(|v| !v.is_empty()) {
        Some(e) => format!("{first}\n{}", normalize_newlines(e)),
        None => first,
    }
}

fn context_summary(a: &[(String, String)], masked: bool) -> String {
    let ty = get(a, "type").unwrap_or_default();
    let value = if masked {
        HIDDEN.to_string()
    } else {
        normalize_newlines(get(a, "value").unwrap_or_default())
    };
    let mut s = format!("{value}\n({ty})");
    if let Some(c) = get(a, "comment").filter(|v| !v.is_empty()) {
        s.push_str(&format!("\n{c}"));
    }
    s
}

fn connection_summary(a: &[(String, String)], _masked: bool) -> String {
    format!("label: {}", get(a, "label").unwrap_or_default())
}

// ---------------------------------------------------------------------------
// Baum aufbauen
// ---------------------------------------------------------------------------

const JOB_PARAM_NOISE: &[&str] = &["SCREEN_OFFSET_X", "SCREEN_OFFSET_Y"];
const NODE_ATTR_NOISE: &[&str] = &[
    "posX",
    "posY",
    "offsetLabelX",
    "offsetLabelY",
    "sizeX",
    "sizeY",
];
const MAPPER_TABLE_NOISE: &[&str] = &["sizeState", "minimized", "activateCondensedTool"];
const CONTEXT_PARAM_NOISE: &[&str] = &["internalId"];
const CONNECTION_NOISE: &[&str] = &[
    "offsetLabelX",
    "offsetLabelY",
    "lineStyle",
    "param:UNIQUE_NAME",
];

fn table(info: Vec<String>, rows: Vec<Row>, show_pos: bool) -> Detail {
    Detail::Table {
        info,
        rows,
        show_pos,
    }
}

fn one_sided(o: bool, n: bool) -> Option<Status> {
    match (o, n) {
        (false, true) => Some(Status::Added),
        (true, false) => Some(Status::Removed),
        _ => None,
    }
}

fn job_settings_node(old: &Job, new: &Job) -> TreeNode {
    let mut rows = kv_rows(&old.attrs, &new.attrs, &[], false);
    rows.extend(param_rows(
        &old.params,
        &new.params,
        "",
        JOB_PARAM_NOISE,
        false,
    ));
    TreeNode::new(
        "Job-Einstellungen",
        table(vec![], rows, false),
        vec![],
        None,
    )
}

fn context_node(old: &Job, new: &Job) -> TreeNode {
    let spec = CompoundSpec {
        noise_keys: CONTEXT_PARAM_NOISE,
        masked_key: Some("value"),
        long_key: None,
        summary: context_summary,
    };
    let children = match_keyed(&old.contexts, &new.contexts, |g| g.name.clone())
        .into_iter()
        .map(|(o, n)| {
            let o = o.map(|(_, g)| g);
            let n = n.map(|(_, g)| g);
            let name = n.or(o).unwrap().name.clone();
            let empty = ContextGroup {
                name: String::new(),
                attrs: vec![],
                params: vec![],
            };
            let og = o.unwrap_or(&empty);
            let ng = n.unwrap_or(&empty);
            let mut rows = kv_rows(&og.attrs, &ng.attrs, &[], false);
            for (po, pn) in match_keyed(&og.params, &ng.params, |p| p.name.clone()) {
                let po = po.map(|(_, p)| p);
                let pn = pn.map(|(_, p)| p);
                let masked = po.is_some_and(ContextParam::is_password)
                    || pn.is_some_and(ContextParam::is_password);
                let pname = pn.or(po).unwrap().name.clone();
                rows.push(compound_row(
                    pname,
                    String::new(),
                    po.map(|p| p.attrs.as_slice()),
                    pn.map(|p| p.attrs.as_slice()),
                    masked,
                    &spec,
                ));
            }
            TreeNode::new(
                name,
                table(vec![], rows, false),
                vec![],
                one_sided(o.is_some(), n.is_some()),
            )
        })
        .collect();
    TreeNode::new("Context", table(vec![], vec![], false), children, None)
}

fn screenshot_node(old: Option<&Screenshots>, new: Option<&Screenshots>) -> TreeNode {
    let empty = Screenshots::default();
    let pairs: Vec<ScreenshotPair> = match_keyed(
        &old.unwrap_or(&empty).images,
        &new.unwrap_or(&empty).images,
        |(k, _)| k.clone(),
    )
    .into_iter()
    .map(|(o, n)| ScreenshotPair {
        key: n.or(o).unwrap().1.0.clone(),
        old: o.map(|(_, (_, b))| b.clone()),
        new: n.map(|(_, (_, b))| b.clone()),
    })
    .collect();
    let mut info = Vec::new();
    let status = if old.is_none() || new.is_none() {
        info.push(format!(
            "Die Screenshot-Datei ist auf der {} Seite nicht verfügbar.",
            if old.is_none() { "alten" } else { "neuen" }
        ));
        Status::Unavailable
    } else if pairs.iter().any(|p| p.old != p.new) {
        Status::Changed
    } else {
        Status::Unchanged
    };
    info.push("Der Screenshot ist nicht Teil des semantischen Vergleichs.".to_string());
    let mut node = TreeNode::new(
        "Jobdesign",
        Detail::Screenshots { info, pairs },
        vec![],
        Some(status),
    );
    node.aggregate = false;
    node
}

fn schema_label(schema: &Schema, all: &[&Schema]) -> String {
    // Schemas, die auf beiden Seiten vorkommen, nur einmal zählen.
    let mut names: Vec<&str> = all
        .iter()
        .filter(|s| s.connector == schema.connector)
        .map(|s| s.name.as_str())
        .collect();
    names.sort_unstable();
    names.dedup();
    if names.len() > 1 {
        format!("Schema {} ({})", schema.connector, schema.name)
    } else {
        format!("Schema {}", schema.connector)
    }
}

fn schema_nodes(old: &[Schema], new: &[Schema], fixed: Option<Status>) -> Vec<TreeNode> {
    let spec = CompoundSpec {
        noise_keys: &[],
        masked_key: None,
        long_key: None,
        summary: column_summary,
    };
    let all: Vec<&Schema> = new.iter().chain(old.iter()).collect();
    match_keyed(old, new, |s| format!("{}\u{0}{}", s.connector, s.name))
        .into_iter()
        .map(|(o, n)| {
            let o = o.map(|(_, s)| s);
            let n = n.map(|(_, s)| s);
            let label = schema_label(n.or(o).unwrap(), &all);
            let empty: Vec<Column> = Vec::new();
            let oc = o.map(|s| &s.columns).unwrap_or(&empty);
            let nc = n.map(|s| &s.columns).unwrap_or(&empty);
            let pairs = match_keyed(oc, nc, |c| c.name.clone());
            let mut rows: Vec<Row> = pairs
                .iter()
                .map(|pair| {
                    let (co, cn) = (pair.0.map(|(_, c)| c), pair.1.map(|(_, c)| c));
                    compound_row(
                        cn.or(co).unwrap().name.clone(),
                        pos_label(pair),
                        co.map(|c| c.attrs.as_slice()),
                        cn.map(|c| c.attrs.as_slice()),
                        false,
                        &spec,
                    )
                })
                .collect();
            apply_moves(&mut rows, &pairs, true);
            let fixed = fixed.or(one_sided(o.is_some(), n.is_some()));
            TreeNode::new(label, table(vec![], rows, true), vec![], fixed)
        })
        .collect()
}

/// Java-Typ einer tMap-Variablen, wie im generierten Code: `id_` entfernt, und bei
/// nicht-nullable Typen mit primitivem Gegenstück der primitive Typ.
pub fn var_java_type(talend_type: &str, nullable: bool) -> String {
    let base = talend_type.strip_prefix("id_").unwrap_or(talend_type);
    if !nullable {
        let primitive = match base {
            "Integer" => Some("int"),
            "Long" => Some("long"),
            "Short" => Some("short"),
            "Byte" => Some("byte"),
            "Double" => Some("double"),
            "Float" => Some("float"),
            "Boolean" => Some("boolean"),
            "Character" => Some("char"),
            _ => None,
        };
        if let Some(p) = primitive {
            return p.to_string();
        }
    }
    base.to_string()
}

/// Der ganze Variablen-Block als Code: eine Zeile pro Variable, `Typ name = ausdruck;`.
/// Mehrzeilige Ausdrücke bleiben mehrzeilig.
pub fn var_block(entries: &[MapperEntry]) -> String {
    entries
        .iter()
        .map(|e| {
            let ty = var_java_type(
                e.attr("type").unwrap_or_default(),
                e.attr("nullable") == Some("true"),
            );
            let expr = normalize_newlines(e.attr("expression").unwrap_or_default());
            format!("{ty} {} = {};", e.name, expr.trim_end())
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Zeile „Variablen-Block“ mit dem ganzen Block als Code und Diff-Button.
fn var_block_row(old: Option<&[MapperEntry]>, new: Option<&[MapperEntry]>) -> Option<Row> {
    let a = old.map(var_block);
    let b = new.map(var_block);
    if a.as_deref().unwrap_or_default().is_empty() && b.as_deref().unwrap_or_default().is_empty() {
        return None;
    }
    let status = match (&a, &b) {
        (Some(x), Some(y)) if x == y => Status::Unchanged,
        (Some(_), Some(_)) => Status::Changed,
        (None, Some(_)) => Status::Added,
        _ => Status::Removed,
    };
    let (a, b) = (a.unwrap_or_default(), b.unwrap_or_default());
    Some(Row {
        pos: String::new(),
        name: "Variablen-Block".into(),
        old: a.clone(),
        new: b.clone(),
        status,
        noise: false,
        text_diff: Some((a, b)),
    })
}

fn mapper_nodes(old: &[MapperTable], new: &[MapperTable], fixed: Option<Status>) -> Vec<TreeNode> {
    let spec = CompoundSpec {
        noise_keys: &[],
        masked_key: None,
        long_key: Some("expression"),
        summary: entry_summary,
    };
    let kind_key = |k: MapperTableKind| match k {
        MapperTableKind::Input => 0,
        MapperTableKind::Var => 1,
        MapperTableKind::Output => 2,
    };
    let mut pairs = match_keyed(old, new, |t| format!("{}\u{0}{}", kind_key(t.kind), t.name));
    // Eingaben, dann Variablen, dann Ausgaben – wie im tMap-Editor.
    pairs.sort_by_key(|(o, n)| kind_key(n.or(*o).unwrap().1.kind));
    pairs
        .into_iter()
        .map(|(o, n)| {
            let o = o.map(|(_, t)| t);
            let n = n.map(|(_, t)| t);
            let any = n.or(o).unwrap();
            let label = match any.kind {
                MapperTableKind::Input => format!("Eingabe {}", any.name),
                MapperTableKind::Output => format!("Ausgabe {}", any.name),
                MapperTableKind::Var if any.name == "Var" => "Variablen".to_string(),
                MapperTableKind::Var => format!("Variablen {}", any.name),
            };
            let empty: Vec<(String, String)> = Vec::new();
            let mut rows = kv_rows(
                o.map(|t| &t.attrs).unwrap_or(&empty),
                n.map(|t| &t.attrs).unwrap_or(&empty),
                MAPPER_TABLE_NOISE,
                false,
            );
            // Der Filter ist ein Java-Ausdruck und bekommt einen Diff-Button.
            for row in rows.iter_mut().filter(|r| r.name == "expressionFilter") {
                row.text_diff = Some((row.old.clone(), row.new.clone()));
            }
            let empty_entries: Vec<MapperEntry> = Vec::new();
            let oe = o.map(|t| &t.entries).unwrap_or(&empty_entries);
            let ne = n.map(|t| &t.entries).unwrap_or(&empty_entries);
            if any.kind == MapperTableKind::Var {
                rows.extend(var_block_row(
                    o.map(|t| t.entries.as_slice()),
                    n.map(|t| t.entries.as_slice()),
                ));
            }
            let entry_pairs = match_keyed(oe, ne, |e| e.name.clone());
            let mut entry_rows: Vec<Row> = entry_pairs
                .iter()
                .map(|pair| {
                    let (eo, en) = (pair.0.map(|(_, e)| e), pair.1.map(|(_, e)| e));
                    compound_row(
                        en.or(eo).unwrap().name.clone(),
                        pos_label(pair),
                        eo.map(|e| e.attrs.as_slice()),
                        en.map(|e| e.attrs.as_slice()),
                        false,
                        &spec,
                    )
                })
                .collect();
            // Reihenfolge relevant bei Ausgaben (legt das Ausgabeschema fest) und bei Variablen
            // (sie werden der Reihe nach ausgewertet und können sich auf vorherige beziehen).
            apply_moves(
                &mut entry_rows,
                &entry_pairs,
                matches!(any.kind, MapperTableKind::Output | MapperTableKind::Var),
            );
            rows.extend(entry_rows);
            let fixed = fixed.or(one_sided(o.is_some(), n.is_some()));
            TreeNode::new(label, table(vec![], rows, true), vec![], fixed)
        })
        .collect()
}

/// Natürliche Sortierung, damit `tMap_2` vor `tMap_10` steht.
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn chunks(s: &str) -> Vec<(bool, String)> {
        let mut out: Vec<(bool, String)> = Vec::new();
        for c in s.chars() {
            let d = c.is_ascii_digit();
            match out.last_mut() {
                Some((ld, buf)) if *ld == d => buf.push(c),
                _ => out.push((d, c.to_string())),
            }
        }
        out
    }
    let (ca, cb) = (chunks(a), chunks(b));
    for ((da, sa), (db, sb)) in ca.iter().zip(cb.iter()) {
        let ord = if *da && *db {
            let na = sa.trim_start_matches('0');
            let nb = sb.trim_start_matches('0');
            na.len().cmp(&nb.len()).then_with(|| na.cmp(nb))
        } else {
            sa.to_lowercase().cmp(&sb.to_lowercase())
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    ca.len().cmp(&cb.len())
}

fn component_nodes(old: &Job, new: &Job) -> TreeNode {
    let mut pairs = match_keyed(&old.nodes, &new.nodes, |n| n.unique_name.clone());
    pairs.sort_by(|a, b| {
        let na = &a.1.or(a.0).unwrap().1.unique_name;
        let nb = &b.1.or(b.0).unwrap().1.unique_name;
        natural_cmp(na, nb)
    });
    let children = pairs
        .into_iter()
        .map(|(o, n)| {
            let o = o.map(|(_, x)| x);
            let n = n.map(|(_, x)| x);
            let any = n.or(o).unwrap();
            let fixed = one_sided(o.is_some(), n.is_some());
            let empty_attrs: Vec<(String, String)> = Vec::new();
            let empty_params: Vec<Param> = Vec::new();
            let mut rows = Vec::new();
            if let (Some(a), Some(b)) = (o, n)
                && a.component_name != b.component_name
            {
                rows.push(Row {
                    pos: String::new(),
                    name: "componentName".into(),
                    old: a.component_name.clone(),
                    new: b.component_name.clone(),
                    status: Status::Changed,
                    noise: false,
                    text_diff: None,
                });
            }
            rows.extend(kv_rows(
                o.map(|x| &x.attrs).unwrap_or(&empty_attrs),
                n.map(|x| &x.attrs).unwrap_or(&empty_attrs),
                NODE_ATTR_NOISE,
                false,
            ));
            rows.extend(param_rows(
                o.map(|x| &x.params).unwrap_or(&empty_params),
                n.map(|x| &x.params).unwrap_or(&empty_params),
                "",
                &[],
                false,
            ));
            rows.extend(param_rows(
                o.map(|x| &x.subjob_params).unwrap_or(&empty_params),
                n.map(|x| &x.subjob_params).unwrap_or(&empty_params),
                "Subjob: ",
                &[],
                true,
            ));
            let mut children = schema_nodes(
                o.map(|x| x.schemas.as_slice()).unwrap_or(&[]),
                n.map(|x| x.schemas.as_slice()).unwrap_or(&[]),
                fixed,
            );
            children.extend(mapper_nodes(
                o.map(|x| x.mapper.as_slice()).unwrap_or(&[]),
                n.map(|x| x.mapper.as_slice()).unwrap_or(&[]),
                fixed,
            ));
            let info = vec![format!(
                "Komponente {} vom Typ {}",
                any.unique_name, any.component_name
            )];
            TreeNode::new(
                format!("{} ({})", any.unique_name, any.component_name),
                table(info, rows, false),
                children,
                fixed,
            )
        })
        .collect();
    TreeNode::new("Komponenten", table(vec![], vec![], false), children, None)
}

fn connection_attrs(c: &Connection) -> Vec<(String, String)> {
    let mut a = vec![("label".to_string(), c.label.clone())];
    a.extend(c.attrs.iter().cloned());
    for p in &c.params {
        a.push((format!("param:{}", p.name), p.display_value()));
    }
    a
}

fn connections_node(old: &Job, new: &Job) -> TreeNode {
    let spec = CompoundSpec {
        noise_keys: CONNECTION_NOISE,
        masked_key: None,
        long_key: None,
        summary: connection_summary,
    };
    let rows = match_keyed(&old.connections, &new.connections, |c| {
        format!("{}\u{0}{}\u{0}{}", c.source, c.target, c.connector_name)
    })
    .into_iter()
    .map(|(o, n)| {
        let o = o.map(|(_, c)| c);
        let n = n.map(|(_, c)| c);
        let any = n.or(o).unwrap();
        let oa = o.map(connection_attrs);
        let na = n.map(connection_attrs);
        compound_row(
            format!("{} → {} ({})", any.source, any.target, any.connector_name),
            String::new(),
            oa.as_deref(),
            na.as_deref(),
            false,
            &spec,
        )
    })
    .collect();
    TreeNode::new("Verbindungen", table(vec![], rows, false), vec![], None)
}

/// Ersetzt „hinzugefügt“/„entfernt“ durch „nicht verfügbar“, wenn eine Seite ganz fehlt.
fn mark_unavailable(node: &mut TreeNode) {
    for s in [&mut node.status, &mut node.status_with_noise] {
        if matches!(*s, Status::Added | Status::Removed) {
            *s = Status::Unavailable;
        }
    }
    if let Detail::Table { rows, .. } = &mut node.detail {
        for row in rows {
            match row.status {
                Status::Added => {
                    row.status = Status::Unavailable;
                    row.old = UNAVAILABLE.to_string();
                }
                Status::Removed => {
                    row.status = Status::Unavailable;
                    row.new = UNAVAILABLE.to_string();
                }
                _ => {}
            }
        }
    }
    for c in &mut node.children {
        mark_unavailable(c);
    }
}

/// Vergleicht zwei Stände eines Jobs.
pub fn compare(title: &str, old: &Side, new: &Side) -> TreeNode {
    let empty = Job::default();
    let oj = old.job.as_ref().unwrap_or(&empty);
    let nj = new.job.as_ref().unwrap_or(&empty);
    let item_missing = old.job.is_none() || new.job.is_none();

    let mut children = vec![
        job_settings_node(oj, nj),
        context_node(oj, nj),
        screenshot_node(old.screenshots.as_ref(), new.screenshots.as_ref()),
        component_nodes(oj, nj),
        connections_node(oj, nj),
    ];
    if item_missing {
        for c in children.iter_mut().filter(|c| c.label != "Jobdesign") {
            mark_unavailable(c);
        }
    }

    let empty_props = Properties::default();
    let mut prop_rows = kv_rows(
        &old.properties.as_ref().unwrap_or(&empty_props).entries,
        &new.properties.as_ref().unwrap_or(&empty_props).entries,
        &[],
        true,
    );
    if old.properties.is_none() || new.properties.is_none() {
        let mut tmp = TreeNode::new(
            "",
            table(vec![], std::mem::take(&mut prop_rows), false),
            vec![],
            None,
        );
        mark_unavailable(&mut tmp);
        if let Detail::Table { rows, .. } = tmp.detail {
            prop_rows = rows;
        }
    }
    for r in &mut prop_rows {
        r.name = format!("Eigenschaft: {}", r.name);
    }

    let mut info = vec![format!("Alt: {}", old.label), format!("Neu: {}", new.label)];
    let describe = |side: &Side, which: &str| {
        let mut v = Vec::new();
        if side.job.is_none() {
            v.push(format!(
                "Die .item-Datei ist auf der {which} Seite nicht verfügbar."
            ));
        }
        if side.properties.is_none() {
            v.push(format!(
                "Die .properties-Datei ist auf der {which} Seite nicht verfügbar."
            ));
        }
        if side.screenshots.is_none() {
            v.push(format!(
                "Die .screenshot-Datei ist auf der {which} Seite nicht verfügbar."
            ));
        }
        v.extend(
            side.errors
                .iter()
                .map(|e| format!("Fehler ({which} Seite): {e}")),
        );
        v
    };
    info.extend(describe(old, "alten"));
    info.extend(describe(new, "neuen"));
    info.push("Die Eigenschaften aus der .properties-Datei gelten als Rauschen.".to_string());

    TreeNode::new(title, table(info, prop_rows, false), children, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(name: &str, ty: &str) -> Column {
        Column {
            name: name.into(),
            attrs: vec![("type".into(), ty.into())],
        }
    }

    fn schema(connector: &str, name: &str) -> Schema {
        Schema {
            connector: connector.into(),
            name: name.into(),
            label: String::new(),
            columns: vec![],
        }
    }

    #[test]
    fn schema_label_shows_name_only_when_needed() {
        let flow = schema("FLOW", "tDBInput_1");
        // Dasselbe Schema auf beiden Seiten zählt nur einmal.
        assert_eq!(schema_label(&flow, &[&flow, &flow]), "Schema FLOW");
        let insert = schema("FLOW", "out_ok");
        let update = schema("FLOW", "out_reject");
        assert_eq!(
            schema_label(&insert, &[&insert, &update]),
            "Schema FLOW (out_ok)"
        );
    }

    fn mapper(kind: MapperTableKind, names: &[&str]) -> MapperTable {
        MapperTable {
            kind,
            name: "t".into(),
            attrs: vec![],
            entries: names
                .iter()
                .map(|n| MapperEntry {
                    name: n.to_string(),
                    attrs: vec![("expression".into(), format!("expr_{n}"))],
                })
                .collect(),
        }
    }

    /// Reihenfolge vertauscht: Welche Zeile gilt als verschoben, und ist das Rauschen?
    fn swapped_move_noise(kind: MapperTableKind) -> Vec<bool> {
        let old = [mapper(kind, &["a", "b", "c"])];
        let new = [mapper(kind, &["a", "c", "b"])];
        let node = &mapper_nodes(&old, &new, None)[0];
        node.detail
            .rows()
            .iter()
            .filter(|r| r.status == Status::Moved)
            .map(|r| r.noise)
            .collect()
    }

    fn var(name: &str, ty: &str, nullable: Option<&str>, expr: &str) -> MapperEntry {
        let mut attrs = vec![
            ("expression".to_string(), expr.to_string()),
            ("type".to_string(), ty.to_string()),
        ];
        if let Some(n) = nullable {
            attrs.push(("nullable".into(), n.into()));
        }
        MapperEntry {
            name: name.into(),
            attrs,
        }
    }

    #[test]
    fn var_types() {
        assert_eq!(var_java_type("id_Integer", false), "int");
        assert_eq!(var_java_type("id_Integer", true), "Integer");
        assert_eq!(var_java_type("id_Character", false), "char");
        assert_eq!(var_java_type("id_String", false), "String");
        assert_eq!(var_java_type("id_BigDecimal", false), "BigDecimal");
        assert_eq!(var_java_type("id_Date", true), "Date");
    }

    #[test]
    fn var_block_format() {
        let entries = [
            var("menge", "id_Integer", None, "row1.menge"),
            var(
                "betrag",
                "id_Double",
                Some("true"),
                "Var.menge * row1.preis",
            ),
            var("text", "id_String", None, "\"a\" +\r\n\"b\""),
        ];
        assert_eq!(
            var_block(&entries),
            "int menge = row1.menge;\nDouble betrag = Var.menge * row1.preis;\nString text = \"a\" +\n\"b\";"
        );
    }

    #[test]
    fn var_block_row_in_tree() {
        let table = |entries: Vec<MapperEntry>| MapperTable {
            kind: MapperTableKind::Var,
            name: "Var".into(),
            attrs: vec![],
            entries,
        };
        let old = [table(vec![
            var("a", "id_Integer", None, "1"),
            var("b", "id_Integer", None, "Var.a + 1"),
        ])];
        let new = [table(vec![
            var("b", "id_Integer", None, "Var.a + 1"),
            var("a", "id_Integer", None, "1"),
        ])];
        let node = &mapper_nodes(&old, &new, None)[0];
        let row = &node.detail.rows()[0];
        assert_eq!(row.name, "Variablen-Block");
        assert_eq!(row.status, Status::Changed);
        assert!(!row.noise);
        assert_eq!(
            row.text_diff.as_ref().unwrap().1,
            "int b = Var.a + 1;\nint a = 1;"
        );
        // Leere Variablentabelle: keine Block-Zeile.
        let empty = [table(vec![])];
        assert!(
            mapper_nodes(&empty, &empty, None)[0]
                .detail
                .rows()
                .is_empty()
        );
    }

    #[test]
    fn mapper_order_relevance() {
        assert_eq!(
            swapped_move_noise(MapperTableKind::Var),
            vec![false],
            "Variablen: relevant"
        );
        assert_eq!(
            swapped_move_noise(MapperTableKind::Output),
            vec![false],
            "Ausgaben: relevant"
        );
        assert_eq!(
            swapped_move_noise(MapperTableKind::Input),
            vec![true],
            "Eingaben: Rauschen"
        );
    }

    #[test]
    fn natural_sort() {
        let mut v = vec!["tMap_10", "tMap_2", "tDBInput_1"];
        v.sort_by(|a, b| natural_cmp(a, b));
        assert_eq!(v, vec!["tDBInput_1", "tMap_2", "tMap_10"]);
    }

    #[test]
    fn insertion_does_not_mark_followers_as_moved() {
        let old = vec![col("a", "s"), col("b", "s"), col("c", "s")];
        let new = vec![col("x", "s"), col("a", "s"), col("b", "s"), col("c", "s")];
        let pairs = match_keyed(&old, &new, |c| c.name.clone());
        assert_eq!(moved_flags(&pairs), vec![false, false, false, false]);
    }

    #[test]
    fn swapped_column_is_moved() {
        let old = vec![col("a", "s"), col("b", "s"), col("c", "s")];
        let new = vec![col("a", "s"), col("c", "s"), col("b", "s")];
        let pairs = match_keyed(&old, &new, |c| c.name.clone());
        assert_eq!(moved_flags(&pairs).iter().filter(|m| **m).count(), 1);
    }

    #[test]
    fn removed_items_keep_their_place() {
        let old = vec![col("a", "s"), col("b", "s"), col("c", "s")];
        let new = vec![col("a", "s"), col("c", "s")];
        let names: Vec<String> = match_keyed(&old, &new, |c| c.name.clone())
            .iter()
            .map(|(o, n)| n.or(*o).unwrap().1.name.clone())
            .collect();
        assert_eq!(names, vec!["a", "b", "c"]);
    }

    #[test]
    fn password_is_never_shown() {
        let p = |v: &str| Param {
            name: "PASS".into(),
            field: "PASSWORD".into(),
            value: ParamValue::Single(v.into()),
        };
        let rows = param_rows(&[p("enc:1")], &[p("enc:2")], "", &[], false);
        assert_eq!(rows[0].old, HIDDEN);
        assert_eq!(rows[0].new, CHANGED);
        assert!(rows[0].noise);
        assert!(rows[0].text_diff.is_none());
    }
}
