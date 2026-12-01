//! Zeilenweises Text-Diff für lange Werte (SQL, Java-Code, tMap-Ausdrücke).

use similar::{Algorithm, DiffOp, capture_diff_slices};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Equal,
    Removed,
    Added,
    Changed,
}

/// Eine Zeile der Nebeneinander-Ansicht: links alt, rechts neu.
#[derive(Debug, Clone, PartialEq)]
pub struct DiffLine {
    pub old_no: Option<usize>,
    pub old: Option<String>,
    pub new_no: Option<usize>,
    pub new: Option<String>,
    pub kind: LineKind,
}

fn split_lines(s: &str) -> Vec<&str> {
    if s.is_empty() {
        Vec::new()
    } else {
        s.split('\n').collect()
    }
}

/// Berechnet ein zeilenweises Diff und richtet es für die Darstellung nebeneinander aus.
pub fn side_by_side(old: &str, new: &str) -> Vec<DiffLine> {
    let old = crate::model::normalize_newlines(old);
    let new = crate::model::normalize_newlines(new);
    let a = split_lines(&old);
    let b = split_lines(&new);
    let mut out = Vec::new();
    for op in capture_diff_slices(Algorithm::Myers, &a, &b) {
        let (_, or, nr) = op.as_tag_tuple();
        match op {
            DiffOp::Equal { .. } => {
                for (i, j) in or.zip(nr) {
                    out.push(DiffLine {
                        old_no: Some(i + 1),
                        old: Some(a[i].to_string()),
                        new_no: Some(j + 1),
                        new: Some(b[j].to_string()),
                        kind: LineKind::Equal,
                    });
                }
            }
            DiffOp::Delete { .. } => {
                for i in or {
                    out.push(DiffLine {
                        old_no: Some(i + 1),
                        old: Some(a[i].to_string()),
                        new_no: None,
                        new: None,
                        kind: LineKind::Removed,
                    });
                }
            }
            DiffOp::Insert { .. } => {
                for j in nr {
                    out.push(DiffLine {
                        old_no: None,
                        old: None,
                        new_no: Some(j + 1),
                        new: Some(b[j].to_string()),
                        kind: LineKind::Added,
                    });
                }
            }
            DiffOp::Replace { .. } => {
                let n = or.len().max(nr.len());
                for k in 0..n {
                    let i = or.start + k;
                    let j = nr.start + k;
                    let has_old = i < or.end;
                    let has_new = j < nr.end;
                    out.push(DiffLine {
                        old_no: has_old.then_some(i + 1),
                        old: has_old.then(|| a[i].to_string()),
                        new_no: has_new.then_some(j + 1),
                        new: has_new.then(|| b[j].to_string()),
                        kind: match (has_old, has_new) {
                            (true, true) => LineKind::Changed,
                            (true, false) => LineKind::Removed,
                            _ => LineKind::Added,
                        },
                    });
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aligns_changes() {
        let lines = side_by_side("a\nb\nc", "a\nB\nc\nd");
        let kinds: Vec<_> = lines.iter().map(|l| l.kind).collect();
        assert_eq!(
            kinds,
            vec![
                LineKind::Equal,
                LineKind::Changed,
                LineKind::Equal,
                LineKind::Added
            ]
        );
        assert_eq!(lines[1].old.as_deref(), Some("b"));
        assert_eq!(lines[1].new.as_deref(), Some("B"));
    }

    #[test]
    fn crlf_is_normalized() {
        let lines = side_by_side("a\r\nb", "a\nb");
        assert!(lines.iter().all(|l| l.kind == LineKind::Equal));
    }
}
