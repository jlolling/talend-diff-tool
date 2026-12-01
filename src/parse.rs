//! Einlesen der drei Dateien eines Talend-Jobs.

use crate::model::*;
use base64::Engine;
use roxmltree::{Document, Node as XNode};

#[derive(Debug)]
pub struct ParseError(pub String);

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ParseError {}

fn parse_doc(text: &str) -> Result<Document<'_>, ParseError> {
    let opts = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    Document::parse_with_options(text, opts).map_err(|e| ParseError(format!("XML-Fehler: {e}")))
}

fn elements<'a, 'i>(node: XNode<'a, 'i>) -> impl Iterator<Item = XNode<'a, 'i>> {
    node.children().filter(|n| n.is_element())
}

fn local<'a>(node: &XNode<'a, '_>) -> &'a str {
    node.tag_name().name()
}

fn attr(node: &XNode, name: &str) -> String {
    node.attribute(name).unwrap_or_default().to_string()
}

/// Alle Attribute ohne Namespace (also ohne `xmi:id`, `xsi:type` usw.), außer den ausgeschlossenen.
fn attrs_except(node: &XNode, exclude: &[&str]) -> Vec<(String, String)> {
    node.attributes()
        .filter(|a| a.namespace().is_none() && !exclude.contains(&a.name()))
        .map(|a| (a.name().to_string(), a.value().to_string()))
        .collect()
}

fn parse_param(node: &XNode) -> Param {
    let field = attr(node, "field");
    let value = if field == "TABLE" {
        // Die elementValue-Einträge stehen flach hintereinander. Eine neue Zeile
        // beginnt, sobald sich ein elementRef in der aktuellen Zeile wiederholt.
        let mut rows: Vec<Vec<(String, String)>> = Vec::new();
        let mut current: Vec<(String, String)> = Vec::new();
        for ev in elements(*node).filter(|n| local(n) == "elementValue") {
            let r = attr(&ev, "elementRef");
            let v = attr(&ev, "value");
            if current.iter().any(|(cr, _)| *cr == r) {
                rows.push(std::mem::take(&mut current));
            }
            current.push((r, v));
        }
        if !current.is_empty() {
            rows.push(current);
        }
        ParamValue::Table(rows)
    } else {
        ParamValue::Single(attr(node, "value"))
    };
    Param {
        name: attr(node, "name"),
        field,
        value,
    }
}

fn parse_params(node: &XNode) -> Vec<Param> {
    elements(*node)
        .filter(|n| local(n) == "elementParameter")
        .map(|n| parse_param(&n))
        .collect()
}

fn find_param<'a>(params: &'a [Param], name: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|p| p.name == name)
        .and_then(|p| match &p.value {
            ParamValue::Single(v) => Some(v.as_str()),
            ParamValue::Table(_) => None,
        })
}

fn parse_schema(node: &XNode) -> Schema {
    let columns = elements(*node)
        .filter(|n| local(n) == "column")
        .map(|c| {
            let mut attrs = attrs_except(&c, &["name"]);
            for af in elements(c).filter(|n| local(n) == "additionalField") {
                attrs.push((
                    format!("additional:{}", attr(&af, "key")),
                    attr(&af, "value"),
                ));
            }
            Column {
                name: attr(&c, "name"),
                attrs,
            }
        })
        .collect();
    Schema {
        connector: attr(node, "connector"),
        name: attr(node, "name"),
        label: attr(node, "label"),
        columns,
    }
}

fn parse_mapper(node: &XNode) -> Vec<MapperTable> {
    let mut tables = Vec::new();
    for t in elements(*node) {
        let kind = match local(&t) {
            "inputTables" => MapperTableKind::Input,
            "outputTables" => MapperTableKind::Output,
            "varTables" => MapperTableKind::Var,
            _ => continue,
        };
        let entries = elements(t)
            .filter(|n| local(n) == "mapperTableEntries")
            .map(|e| MapperEntry {
                name: attr(&e, "name"),
                attrs: attrs_except(&e, &["name"]),
            })
            .collect();
        tables.push(MapperTable {
            kind,
            name: attr(&t, "name"),
            attrs: attrs_except(&t, &["name"]),
            entries,
        });
    }
    tables
}

fn parse_node(node: &XNode) -> Node {
    let params = parse_params(node);
    let unique_name = find_param(&params, "UNIQUE_NAME")
        .unwrap_or_default()
        .to_string();
    let mut schemas = Vec::new();
    let mut mapper = Vec::new();
    for child in elements(*node) {
        match local(&child) {
            "metadata" => schemas.push(parse_schema(&child)),
            "nodeData" => mapper.extend(parse_mapper(&child)),
            _ => {}
        }
    }
    Node {
        unique_name,
        component_name: attr(node, "componentName"),
        attrs: attrs_except(node, &["componentName"]),
        params,
        schemas,
        mapper,
        subjob_params: Vec::new(),
    }
}

fn parse_connection(node: &XNode) -> Connection {
    Connection {
        source: attr(node, "source"),
        target: attr(node, "target"),
        connector_name: attr(node, "connectorName"),
        label: attr(node, "label"),
        attrs: attrs_except(node, &["source", "target", "connectorName", "label"]),
        params: parse_params(node),
    }
}

fn parse_context(node: &XNode) -> ContextGroup {
    ContextGroup {
        name: attr(node, "name"),
        attrs: attrs_except(node, &["name"]),
        params: elements(*node)
            .filter(|n| local(n) == "contextParameter")
            .map(|p| ContextParam {
                name: attr(&p, "name"),
                attrs: attrs_except(&p, &["name"]),
            })
            .collect(),
    }
}

/// Liest eine `.item`-Datei.
pub fn parse_item(text: &str) -> Result<Job, ParseError> {
    let doc = parse_doc(text)?;
    let root = doc.root_element();
    if local(&root) != "ProcessType" {
        return Err(ParseError(format!(
            "Keine Talend-Jobdatei: Wurzelelement ist <{}>, erwartet <ProcessType>",
            root.tag_name().name()
        )));
    }
    let mut job = Job {
        attrs: attrs_except(&root, &[]),
        ..Default::default()
    };
    let mut subjobs: Vec<Vec<Param>> = Vec::new();
    for child in elements(root) {
        match local(&child) {
            "context" => job.contexts.push(parse_context(&child)),
            // routinesParameter steht ebenfalls unter <parameters>, wird aber ignoriert,
            // weil parse_params nur elementParameter liest.
            "parameters" => job.params = parse_params(&child),
            "node" => job.nodes.push(parse_node(&child)),
            "connection" => job.connections.push(parse_connection(&child)),
            "subjob" => subjobs.push(parse_params(&child)),
            // Signature, Timestamp usw. werden immer ignoriert.
            _ => {}
        }
    }
    // Subjob-Parameter der Startkomponente zuordnen.
    for params in subjobs {
        let Some(start) = find_param(&params, "UNIQUE_NAME").map(str::to_string) else {
            continue;
        };
        if let Some(node) = job.nodes.iter_mut().find(|n| n.unique_name == start) {
            node.subjob_params = params
                .into_iter()
                .filter(|p| p.name != "UNIQUE_NAME")
                .collect();
        }
    }
    Ok(job)
}

/// Liest eine `.properties`-Datei in eine flache Liste.
pub fn parse_properties(text: &str) -> Result<Properties, ParseError> {
    let doc = parse_doc(text)?;
    let mut entries = Vec::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        match local(&n) {
            "Property" => {
                entries.extend(attrs_except(&n, &["id", "item"]));
            }
            "additionalProperties" => {
                entries.push((attr(&n, "key"), attr(&n, "value")));
            }
            _ => {}
        }
    }
    Ok(Properties { entries })
}

/// Liest eine `.screenshot`-Datei. Jedes Element mit `key` und `value` ist ein Bild.
pub fn parse_screenshots(text: &str) -> Result<Screenshots, ParseError> {
    let doc = parse_doc(text)?;
    let engine = base64::engine::general_purpose::STANDARD;
    let mut images = Vec::new();
    for n in doc.descendants().filter(|n| n.is_element()) {
        if let (Some(key), Some(value)) = (n.attribute("key"), n.attribute("value")) {
            let cleaned: String = value.chars().filter(|c| !c.is_whitespace()).collect();
            let bytes = engine
                .decode(cleaned.as_bytes())
                .map_err(|e| ParseError(format!("Screenshot '{key}': Base64-Fehler: {e}")))?;
            images.push((key.to_string(), bytes));
        }
    }
    Ok(Screenshots { images })
}
