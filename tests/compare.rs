//! Integrationstests gegen synthetische Talend-Jobs in `tests/data`.
//! `tests/data/generate.py` erzeugt sie; dort ist jede Änderung im neuen Stand beschrieben.

use std::path::{Path, PathBuf};
use talend_diff::diff::{self, Detail, Status, TreeNode};
use talend_diff::input;

fn data(side: &str, file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(side)
        .join(file)
}

fn compare(file: &str) -> TreeNode {
    let loaded = input::load_files(&data("old", file), &data("new", file)).unwrap();
    diff::compare(&loaded.title, &loaded.old, &loaded.new)
}

fn child<'a>(node: &'a TreeNode, label: &str) -> &'a TreeNode {
    node.children
        .iter()
        .find(|c| c.label == label)
        .unwrap_or_else(|| panic!("Knoten '{label}' fehlt unter '{}'", node.label))
}

fn path<'a>(root: &'a TreeNode, labels: &[&str]) -> &'a TreeNode {
    labels.iter().fold(root, |n, l| child(n, l))
}

fn row<'a>(node: &'a TreeNode, name: &str) -> &'a diff::Row {
    node.detail
        .rows()
        .iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| panic!("Zeile '{name}' fehlt in '{}'", node.label))
}

const ORDERS: &str = "Demo_Bestellungen_0.1.item";
const CHAIN: &str = "Demo_Kette_0.1.item";

#[test]
fn identical_job_has_no_differences() {
    let f = data("old", ORDERS);
    let loaded = input::load_files(&f, &f).unwrap();
    let tree = diff::compare(&loaded.title, &loaded.old, &loaded.new);
    assert_eq!(tree.status_with_noise, Status::Unchanged);
    assert!(loaded.old.errors.is_empty(), "{:?}", loaded.old.errors);
}

#[test]
fn tree_has_expected_top_level_nodes() {
    let tree = compare(ORDERS);
    let labels: Vec<&str> = tree.children.iter().map(|c| c.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Job-Einstellungen",
            "Context",
            "Jobdesign",
            "Komponenten",
            "Verbindungen"
        ]
    );
    assert_eq!(tree.label, "Demo_Bestellungen 0.1");
}

/// Änderung 6
#[test]
fn job_setting_change() {
    let tree = compare(ORDERS);
    let settings = child(&tree, "Job-Einstellungen");
    let r = row(settings, "MULTI_THREAD_EXECATION");
    assert_eq!(
        (r.old.as_str(), r.new.as_str(), r.status),
        ("false", "true", Status::Changed)
    );
    assert!(!r.noise);
    // Änderung 9: routinesParameter wird ignoriert.
    assert!(
        settings
            .detail
            .rows()
            .iter()
            .all(|r| !r.name.contains("routines"))
    );
}

/// Änderung 5
#[test]
fn context_changes() {
    let tree = compare(ORDERS);
    let prod = path(&tree, &["Context", "Prod"]);
    assert_eq!(row(prod, "max_rows").status, Status::Added);
    let dir = row(prod, "input_dir");
    assert_eq!(dir.status, Status::Changed);
    assert!(dir.new.contains("eingang_neu"));
    // Nur internalId geändert: Rauschen.
    let host = row(prod, "db_host");
    assert_eq!(host.status, Status::Changed);
    assert!(host.noise);
    // Passwort: geändert, aber Rauschen und ohne Wert.
    let pw = row(prod, "db_password");
    assert_eq!(pw.status, Status::Changed);
    assert!(pw.noise);
    assert!(!pw.old.contains("enc:") && !pw.new.contains("enc:"));
    assert_eq!(
        path(&tree, &["Context", "Default"]).status,
        Status::Unchanged
    );
}

/// Änderungen 1 und 8
#[test]
fn moved_component_is_noise_only() {
    let tree = compare(ORDERS);
    let comp = path(&tree, &["Komponenten", "tDBInput_1 (tMysqlInput)"]);
    let pos = row(comp, "posX");
    assert_eq!(pos.status, Status::Changed);
    assert!(pos.noise);
    let conn = path(
        &tree,
        &["Komponenten", "tDBConnection_1 (tMysqlConnection)"],
    );
    assert!(row(conn, "Subjob: SUBJOB_COLOR").noise);
}

/// Änderung 14
#[test]
fn password_param_is_hidden_noise() {
    let tree = compare(ORDERS);
    let conn = path(
        &tree,
        &["Komponenten", "tDBConnection_1 (tMysqlConnection)"],
    );
    let pass = row(conn, "PASS");
    assert_eq!(pass.status, Status::Changed);
    assert!(pass.noise);
    assert_eq!(pass.old, diff::HIDDEN);
    assert_eq!(pass.new, diff::CHANGED);
    // Nur Rauschen geändert: Komponente gilt als unverändert.
    assert_eq!(conn.status, Status::Unchanged);
    assert_eq!(conn.status_with_noise, Status::Changed);
}

/// Änderung 4
#[test]
fn schema_reorder_and_length() {
    let tree = compare(ORDERS);
    let schema = path(
        &tree,
        &["Komponenten", "tDBInput_1 (tMysqlInput)", "Schema FLOW"],
    );
    let moved: Vec<&str> = schema
        .detail
        .rows()
        .iter()
        .filter(|r| r.status == Status::Moved)
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(
        moved.len(),
        1,
        "genau eine der vertauschten Spalten gilt als verschoben"
    );
    assert!(
        schema
            .detail
            .rows()
            .iter()
            .all(|r| r.status != Status::Moved || !r.noise)
    );
    let status = row(schema, "STATUS");
    assert_eq!(status.status, Status::Changed);
    assert_eq!(status.pos, "6");
    assert!(status.new.contains("length: 30"));
    assert_eq!(row(schema, "AMOUNT").status, Status::Unchanged);
}

/// Änderung 3
#[test]
fn tmap_output_changes() {
    let tree = compare(ORDERS);
    let out = path(&tree, &["Komponenten", "tMap_1 (tMap)", "Ausgabe out_ok"]);
    let amount = row(out, "AMOUNT");
    assert_eq!(amount.status, Status::Changed);
    let (a, b) = amount.text_diff.as_ref().expect("Ausdruck hat Diff-Button");
    assert_eq!((a.as_str(), b.as_str()), ("row1.AMOUNT", "Var.netto"));
    assert!(
        out.detail
            .rows()
            .iter()
            .any(|r| r.status == Status::Moved && !r.noise)
    );
    assert!(row(out, "expressionFilter").text_diff.is_some());
    // Unveränderte Ausgabe bleibt unverändert.
    let reject = path(
        &tree,
        &["Komponenten", "tMap_1 (tMap)", "Ausgabe out_reject"],
    );
    assert_eq!(reject.status, Status::Unchanged);
}

/// Änderung 13
#[test]
fn tmap_variables() {
    let tree = compare(ORDERS);
    let vars = path(&tree, &["Komponenten", "tMap_1 (tMap)", "Variablen"]);
    assert_eq!(vars.status, Status::Changed);

    let block = row(vars, "Variablen-Block");
    assert_eq!(block.status, Status::Changed);
    let (old, new) = block.text_diff.as_ref().expect("Block hat Diff-Button");
    assert_eq!(
        old,
        "Double netto = row1.AMOUNT.doubleValue();\n\
         BigDecimal steuer = row1.AMOUNT.multiply(new BigDecimal(\"0.19\"));\n\
         BigDecimal brutto = row1.AMOUNT.add(Var.steuer);\n\
         boolean menge_ok = row1.QUANTITY != null && row1.QUANTITY > 0;"
    );
    assert!(new.starts_with("BigDecimal steuer = "));
    assert!(new.contains("BigDecimal rabatt = "));
    // Mehrzeiliger Ausdruck bleibt mehrzeilig.
    assert!(new.contains("BigDecimal brutto = Var.netto.add(Var.steuer)\n    .subtract("));

    // netto und steuer haben die Plätze getauscht. Als verschoben gilt die kleinste Menge
    // von Zeilen, hier netto (das außerdem den Typ gewechselt hat).
    let netto = row(vars, "netto");
    assert_eq!(netto.status, Status::Changed);
    assert_eq!(netto.pos, "1 → 2");
    assert!(netto.new.contains("id_BigDecimal"));
    assert!(!netto.noise);
    assert_eq!(row(vars, "steuer").status, Status::Unchanged);
    assert_eq!(row(vars, "rabatt").status, Status::Added);
    assert_eq!(row(vars, "brutto").status, Status::Changed);
    assert_eq!(row(vars, "menge_ok").status, Status::Unchanged);
}

#[test]
fn tmap_input_is_unchanged() {
    let tree = compare(ORDERS);
    let input = path(&tree, &["Komponenten", "tMap_1 (tMap)", "Eingabe row1"]);
    assert_eq!(input.status_with_noise, Status::Unchanged);
}

/// Änderungen 2 und 10
#[test]
fn memo_and_table_params_have_text_diff() {
    let tree = compare(ORDERS);
    let input = path(&tree, &["Komponenten", "tDBInput_1 (tMysqlInput)"]);
    let q = row(input, "QUERY");
    assert_eq!(q.status, Status::Changed);
    let (a, b) = q.text_diff.as_ref().unwrap();
    assert!(!a.contains("CANCELLED") && b.contains("CANCELLED"));
    assert!(!b.contains('\r'), "Zeilenumbrüche sind normalisiert");

    let output = path(&tree, &["Komponenten", "tDBOutput_1 (tMysqlOutput)"]);
    let opts = row(output, "FIELD_OPTIONS");
    assert_eq!(
        opts.status,
        Status::Changed,
        "Reihenfolge der TABLE-Zeilen ist relevant"
    );
    assert!(!opts.noise);
    assert!(opts.text_diff.is_some());
    assert!(opts.old.starts_with("SCHEMA_COLUMN=ORDER_ID;"));
    assert!(opts.new.starts_with("SCHEMA_COLUMN=CUSTOMER_ID;"));
    assert_eq!(child(output, "Schema REJECT").status, Status::Unchanged);
}

/// Änderung 11
#[test]
fn java_code_and_added_component() {
    let tree = compare(ORDERS);
    let java = path(&tree, &["Komponenten", "tJava_1 (tJava)"]);
    let code = row(java, "CODE");
    assert_eq!(code.status, Status::Changed);
    assert!(code.text_diff.as_ref().unwrap().1.contains("TalendDate"));

    let added = path(&tree, &["Komponenten", "tJava_2 (tJava)"]);
    assert_eq!(added.status, Status::Added);
    assert_eq!(child(added, "Schema FLOW").status, Status::Added);
}

#[test]
fn tmap_schema_labels_include_name() {
    let tree = compare(ORDERS);
    let tmap = path(&tree, &["Komponenten", "tMap_1 (tMap)"]);
    let labels: Vec<&str> = tmap.children.iter().map(|c| c.label.as_str()).collect();
    assert!(labels.contains(&"Schema FLOW (out_ok)"), "{labels:?}");
    assert!(labels.contains(&"Schema FLOW (out_reject)"), "{labels:?}");
}

/// Änderung 7
#[test]
fn connections() {
    let tree = compare(ORDERS);
    let conns = child(&tree, "Verbindungen");
    assert_eq!(
        row(conns, "tLogRow_1 → tJava_1 (SUBJOB_OK)").status,
        Status::Added
    );
    assert_eq!(
        row(conns, "tDBInput_1 → tJava_1 (SUBJOB_OK)").status,
        Status::Removed
    );
    assert_eq!(
        row(conns, "tDBInput_1 → tMap_1 (FLOW)").status,
        Status::Unchanged
    );
}

/// Änderung 12
#[test]
fn properties_are_noise() {
    let tree = compare(ORDERS);
    let r = row(&tree, "Eigenschaft: modified_date");
    assert_eq!(r.status, Status::Changed);
    assert!(r.noise);
}

#[test]
fn screenshot_unchanged_and_decodable() {
    let tree = compare(ORDERS);
    let design = child(&tree, "Jobdesign");
    assert_eq!(design.status, Status::Unchanged);
    let Detail::Screenshots { pairs, .. } = &design.detail else {
        panic!("Jobdesign zeigt Screenshots")
    };
    let png = pairs[0].new.as_ref().unwrap();
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
}

#[test]
fn screenshot_change_and_missing_properties() {
    let tree = compare(CHAIN);
    let design = child(&tree, "Jobdesign");
    assert_eq!(design.status, Status::Changed);
    assert!(matches!(&design.detail, Detail::Screenshots { pairs, .. } if pairs.len() == 1));
    // Screenshot zählt nicht für den Status des Jobs.
    assert_eq!(tree.status, Status::Unchanged);
    assert!(
        tree.detail
            .info()
            .iter()
            .any(|l| l.contains(".properties-Datei ist auf der neuen Seite nicht verfügbar"))
    );
}

#[test]
fn called_with_sibling_file() {
    let a = data("old", "Demo_Kette_0.1.properties");
    let b = data("new", "Demo_Kette_0.1.screenshot");
    let loaded = input::load_files(&a, &b).unwrap();
    assert!(loaded.old.job.is_some() && loaded.new.job.is_some());
}

#[test]
fn missing_item_marks_unavailable() {
    let dir = std::env::temp_dir().join(format!("talend-diff-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let props = dir.join("Demo_Kette_0.1.properties");
    std::fs::copy(data("old", "Demo_Kette_0.1.properties"), &props).unwrap();
    let loaded = input::load_files(&props, &data("old", CHAIN)).unwrap();
    let tree = diff::compare(&loaded.title, &loaded.old, &loaded.new);
    std::fs::remove_dir_all(&dir).ok();
    let comps = child(&tree, "Komponenten");
    assert!(!comps.children.is_empty());
    assert!(
        comps
            .children
            .iter()
            .all(|c| c.status == Status::Unavailable)
    );
}
