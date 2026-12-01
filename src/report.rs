//! Textausgabe des Vergleichs (`--text`), z. B. für Tests oder Terminals ohne GUI.

use crate::diff::{Detail, Status, TreeNode};
use std::fmt::Write;

fn marker(s: Status) -> &'static str {
    match s {
        Status::Unchanged => " ",
        Status::Added => "+",
        Status::Removed => "-",
        Status::Changed => "~",
        Status::Moved => "↕",
        Status::Unavailable => "?",
    }
}

fn indent_block(text: &str, indent: &str) -> String {
    text.lines()
        .map(|l| format!("{indent}{l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn render(root: &TreeNode, show_unchanged: bool, show_noise: bool) -> String {
    let mut out = String::new();
    for line in root.detail.info() {
        let _ = writeln!(out, "# {line}");
    }
    render_node(&mut out, root, 0, show_unchanged, show_noise);
    out
}

fn render_node(
    out: &mut String,
    node: &TreeNode,
    depth: usize,
    show_unchanged: bool,
    show_noise: bool,
) {
    let status = node.status_for(show_noise);
    if depth > 1 && !status.is_diff() && !show_unchanged {
        return;
    }
    let pad = "  ".repeat(depth);
    let _ = writeln!(
        out,
        "{pad}[{}] {} ({})",
        marker(status),
        node.label,
        status.label()
    );
    if let Detail::Screenshots { pairs, .. } = &node.detail {
        for p in pairs {
            let size = |b: &Option<Vec<u8>>| {
                b.as_ref()
                    .map_or("—".to_string(), |b| format!("{} Bytes", b.len()))
            };
            let _ = writeln!(
                out,
                "{pad}    Bild {}: alt {}, neu {}",
                p.key,
                size(&p.old),
                size(&p.new)
            );
        }
    }
    for row in node.detail.rows() {
        if !row.visible(show_unchanged, show_noise)
            || depth == 0 && !row.status.is_diff() && !show_unchanged
        {
            continue;
        }
        let pos = if row.pos.is_empty() {
            String::new()
        } else {
            format!("[{}] ", row.pos)
        };
        let noise = if row.noise { " (Rauschen)" } else { "" };
        let _ = writeln!(
            out,
            "{pad}    {} {pos}{}{noise}",
            marker(row.status),
            row.name
        );
        if row.status.is_diff() {
            if !row.old.is_empty() {
                let _ = writeln!(
                    out,
                    "{}",
                    indent_block(&row.old, &format!("{pad}        alt: "))
                );
            }
            if !row.new.is_empty() {
                let _ = writeln!(
                    out,
                    "{}",
                    indent_block(&row.new, &format!("{pad}        neu: "))
                );
            }
        }
    }
    for c in &node.children {
        render_node(out, c, depth + 1, show_unchanged, show_noise);
    }
}
