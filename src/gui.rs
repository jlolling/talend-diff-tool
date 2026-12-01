//! Anbindung des Vergleichsergebnisses an die Slint-Oberfläche.

use slint::{
    ComponentHandle, Image, ModelRc, Rgba8Pixel, SharedPixelBuffer, SharedString, VecModel,
};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use talend_diff::diff::{Detail, Row, Status, TreeNode};
use talend_diff::textdiff::{self, LineKind};

slint::include_modules!();

fn status_code(s: Status) -> i32 {
    match s {
        Status::Unchanged => 0,
        Status::Added => 1,
        Status::Removed => 2,
        Status::Changed => 3,
        Status::Moved => 4,
        Status::Unavailable => 5,
    }
}

fn mono_font() -> &'static str {
    if cfg!(target_os = "macos") {
        "Menlo"
    } else if cfg!(target_os = "windows") {
        "Consolas"
    } else {
        "monospace"
    }
}

struct State {
    tree: TreeNode,
    expanded: HashSet<Vec<usize>>,
    /// Pfade der aktuell sichtbaren Baumzeilen; Index = Zeilen-ID in der Oberfläche.
    visible: Vec<Vec<usize>>,
    selected: Vec<usize>,
    /// Aktuell angezeigte Tabellenzeilen (für den Diff-Button).
    rows: Vec<Row>,
}

impl State {
    fn node(&self, path: &[usize]) -> &TreeNode {
        path.iter().fold(&self.tree, |n, &i| &n.children[i])
    }
}

fn node_visible(node: &TreeNode, depth: usize, show_unchanged: bool, show_noise: bool) -> bool {
    depth <= 1 || show_unchanged || node.status_for(show_noise).is_diff()
}

/// Indizes der Kinder, die bei den aktuellen Schaltern sichtbar sind.
fn visible_children(node: &TreeNode, depth: usize, flags: (bool, bool)) -> Vec<usize> {
    node.children
        .iter()
        .enumerate()
        .filter(|(_, c)| node_visible(c, depth + 1, flags.0, flags.1))
        .map(|(i, _)| i)
        .collect()
}

/// Ergebnis eines Tastendrucks im Baum.
#[derive(Debug, PartialEq)]
enum Nav {
    Select(Vec<usize>),
    Expand(Vec<usize>),
    Collapse(Vec<usize>),
    Nothing,
}

/// Tastaturnavigation im Baum, wie in Dateibäumen üblich:
/// hoch/runter wechselt die Zeile, rechts klappt auf bzw. springt zum ersten Kind,
/// links klappt zu bzw. springt zum Elternknoten, Eingabe/Leertaste klappt um.
fn navigate(
    tree: &TreeNode,
    expanded: &HashSet<Vec<usize>>,
    visible: &[Vec<usize>],
    selected: &[usize],
    key: &str,
    page: usize,
    flags: (bool, bool),
) -> Nav {
    let Some(cur) = visible.iter().position(|p| p == selected) else {
        return visible
            .first()
            .map_or(Nav::Nothing, |p| Nav::Select(p.clone()));
    };
    let last = visible.len() - 1;
    let node = selected.iter().fold(tree, |n, &i| &n.children[i]);
    let has_children = !visible_children(node, selected.len(), flags).is_empty();
    let is_expanded = expanded.contains(selected);
    let to = |i: usize| Nav::Select(visible[i].clone());
    match key {
        "up" => to(cur.saturating_sub(1)),
        "down" => to((cur + 1).min(last)),
        "pageup" => to(cur.saturating_sub(page.max(1))),
        "pagedown" => to((cur + page.max(1)).min(last)),
        "home" => to(0),
        "end" => to(last),
        "right" if has_children && !is_expanded => Nav::Expand(selected.to_vec()),
        // Aufgeklappt: das erste Kind ist die nächste sichtbare Zeile.
        "right" if has_children => to((cur + 1).min(last)),
        "left" if has_children && is_expanded => Nav::Collapse(selected.to_vec()),
        "left" if !selected.is_empty() => Nav::Select(selected[..selected.len() - 1].to_vec()),
        "toggle" if has_children && is_expanded => Nav::Collapse(selected.to_vec()),
        "toggle" if has_children => Nav::Expand(selected.to_vec()),
        _ => Nav::Nothing,
    }
}

/// Führt eine Navigation aus. Gibt `false` zurück, wenn nichts zu tun war.
fn apply_nav(ui: &AppWindow, state: &mut State, nav: Nav) -> bool {
    match nav {
        Nav::Nothing => return false,
        Nav::Select(path) => {
            if path == state.selected {
                return true;
            }
            state.selected = path;
            let id = state.visible.iter().position(|p| *p == state.selected);
            ui.global::<AppState>()
                .set_selected(id.map_or(-1, |i| i as i32));
            show_detail(ui, state);
        }
        Nav::Expand(path) => {
            state.expanded.insert(path);
            rebuild_tree(ui, state);
        }
        Nav::Collapse(path) => {
            state.expanded.remove(&path);
            // Lag die Auswahl im zugeklappten Teil, wandert sie auf den zugeklappten Knoten.
            let moved = state.selected.len() > path.len() && state.selected.starts_with(&path);
            if moved {
                state.selected = path;
            }
            rebuild_tree(ui, state);
            if moved {
                show_detail(ui, state);
            }
        }
    }
    true
}

fn rebuild_tree(ui: &AppWindow, state: &mut State) {
    let app = ui.global::<AppState>();
    let (show_unchanged, show_noise) = (app.get_show_unchanged(), app.get_show_noise());
    let mut rows = Vec::new();
    let mut paths = Vec::new();

    fn walk(
        node: &TreeNode,
        path: &mut Vec<usize>,
        expanded: &HashSet<Vec<usize>>,
        flags: (bool, bool),
        rows: &mut Vec<TreeRow>,
        paths: &mut Vec<Vec<usize>>,
    ) {
        let depth = path.len();
        let visible_children = visible_children(node, depth, flags);
        let is_expanded = expanded.contains(path);
        rows.push(TreeRow {
            id: paths.len() as i32,
            depth: depth as i32,
            label: node.label.as_str().into(),
            status: status_code(node.status_for(flags.1)),
            expandable: !visible_children.is_empty(),
            expanded: is_expanded,
        });
        paths.push(path.clone());
        if is_expanded {
            for i in visible_children {
                path.push(i);
                walk(&node.children[i], path, expanded, flags, rows, paths);
                path.pop();
            }
        }
    }

    walk(
        &state.tree,
        &mut Vec::new(),
        &state.expanded,
        (show_unchanged, show_noise),
        &mut rows,
        &mut paths,
    );
    if !paths.contains(&state.selected) {
        state.selected = Vec::new();
    }
    let selected_id = paths
        .iter()
        .position(|p| *p == state.selected)
        .map_or(-1, |i| i as i32);
    state.visible = paths;
    app.set_tree(ModelRc::new(VecModel::from(rows)));
    app.set_selected(selected_id);
}

fn decode_png(bytes: &[u8]) -> Option<Image> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .ok()?
        .to_rgba8();
    let buffer =
        SharedPixelBuffer::<Rgba8Pixel>::clone_from_slice(img.as_raw(), img.width(), img.height());
    Some(Image::from_rgba8(buffer))
}

fn show_detail(ui: &AppWindow, state: &mut State) {
    let app = ui.global::<AppState>();
    let (show_unchanged, show_noise) = (app.get_show_unchanged(), app.get_show_noise());
    let node = state.node(&state.selected).clone();
    app.set_detail_title(node.label.as_str().into());
    app.set_detail_status(status_code(node.status_for(show_noise)));
    let info: Vec<SharedString> = node
        .detail
        .info()
        .iter()
        .map(|s| s.as_str().into())
        .collect();
    app.set_info(ModelRc::new(VecModel::from(info)));
    match &node.detail {
        Detail::Table { rows, show_pos, .. } => {
            let shown: Vec<Row> = rows
                .iter()
                .filter(|r| r.visible(show_unchanged, show_noise))
                .cloned()
                .collect();
            let model: Vec<TableRow> = shown
                .iter()
                .map(|r| TableRow {
                    pos: r.pos.as_str().into(),
                    name: r.name.as_str().into(),
                    old: r.old.as_str().into(),
                    new: r.new.as_str().into(),
                    status: status_code(r.status),
                    noise: r.noise,
                    has_diff: r.text_diff.is_some(),
                })
                .collect();
            let hint = if !node.children.is_empty() && shown.is_empty() {
                "Links einen Unterknoten wählen."
            } else if rows.iter().any(|r| r.status.is_diff()) {
                "Nur Rauschen geändert. Mit „Rauschen einblenden“ werden diese Änderungen angezeigt."
            } else {
                "Keine Unterschiede. Mit „Unveränderte anzeigen“ werden alle Einträge angezeigt."
            };
            app.set_empty_hint(hint.into());
            app.set_show_pos(*show_pos);
            app.set_rows(ModelRc::new(VecModel::from(model)));
            state.rows = shown;
            app.set_view(0);
        }
        Detail::Screenshots { pairs, .. } => {
            let shots: Vec<ShotRow> = pairs
                .iter()
                .map(|p| {
                    let old = p.old.as_deref().and_then(decode_png);
                    let new = p.new.as_deref().and_then(decode_png);
                    ShotRow {
                        key: p.key.as_str().into(),
                        has_old: old.is_some(),
                        has_new: new.is_some(),
                        old: old.unwrap_or_default(),
                        new: new.unwrap_or_default(),
                    }
                })
                .collect();
            app.set_shots(ModelRc::new(VecModel::from(shots)));
            state.rows.clear();
            app.set_rows(ModelRc::new(VecModel::from(Vec::<TableRow>::new())));
            app.set_view(1);
        }
    }
}

fn open_diff(ui: &AppWindow, state: &State, index: usize) {
    let Some(row) = state.rows.get(index) else {
        return;
    };
    let Some((old, new)) = &row.text_diff else {
        return;
    };
    let lines: Vec<DiffLineRow> = textdiff::side_by_side(old, new)
        .into_iter()
        .map(|l| DiffLineRow {
            old_no: l.old_no.map(|n| n.to_string()).unwrap_or_default().into(),
            old: l.old.unwrap_or_default().into(),
            new_no: l.new_no.map(|n| n.to_string()).unwrap_or_default().into(),
            new: l.new.unwrap_or_default().into(),
            kind: match l.kind {
                LineKind::Equal => 0,
                LineKind::Removed => 1,
                LineKind::Added => 2,
                LineKind::Changed => 3,
            },
        })
        .collect();
    let app = ui.global::<AppState>();
    app.set_diff_title(format!("Text-Diff: {}", row.name).into());
    app.set_diff_lines(ModelRc::new(VecModel::from(lines)));
    app.set_view(2);
}

/// Holt das Fenster in den Vordergrund (für einen zweiten Aufruf zum selben Job).
pub fn raise(ui: &AppWindow) {
    let _ = ui.show();
    ui.window().set_minimized(false);
    use slint::winit_030::WinitWindowAccessor;
    ui.window().with_winit_window(|w| w.focus_window());
}

/// Öffnet das Fenster und blockiert, bis es geschlossen wird.
/// `on_start` bekommt eine schwache Referenz auf das Fenster, z. B. um es später nach vorn zu holen.
pub fn run(
    title: &str,
    tree: TreeNode,
    on_start: impl FnOnce(slint::Weak<AppWindow>),
) -> Result<(), slint::PlatformError> {
    let ui = AppWindow::new()?;
    let app = ui.global::<AppState>();
    app.set_title(title.into());
    app.set_mono_font(mono_font().into());

    // Anfangs aufgeklappt: der Job und alle Gruppen mit relevanten Änderungen.
    let mut expanded = HashSet::new();
    expanded.insert(Vec::new());
    for (i, c) in tree.children.iter().enumerate() {
        if c.status.is_diff() && !c.children.is_empty() {
            expanded.insert(vec![i]);
        }
    }
    let state = Rc::new(RefCell::new(State {
        tree,
        expanded,
        visible: Vec::new(),
        selected: Vec::new(),
        rows: Vec::new(),
    }));
    {
        let mut s = state.borrow_mut();
        rebuild_tree(&ui, &mut s);
        show_detail(&ui, &mut s);
    }

    let weak = ui.as_weak();
    let st = state.clone();
    app.on_select(move |id| {
        let ui = weak.unwrap();
        let mut s = st.borrow_mut();
        if let Some(path) = s.visible.get(id as usize).cloned() {
            s.selected = path;
            ui.global::<AppState>().set_selected(id);
            show_detail(&ui, &mut s);
        }
    });

    let weak = ui.as_weak();
    let st = state.clone();
    app.on_toggle(move |id| {
        let ui = weak.unwrap();
        let mut s = st.borrow_mut();
        if let Some(path) = s.visible.get(id as usize).cloned() {
            let nav = if s.expanded.contains(&path) {
                Nav::Collapse(path)
            } else {
                Nav::Expand(path)
            };
            apply_nav(&ui, &mut s, nav);
        }
    });

    let weak = ui.as_weak();
    let st = state.clone();
    app.on_tree_key(move |key, page| {
        let ui = weak.unwrap();
        let app = ui.global::<AppState>();
        let flags = (app.get_show_unchanged(), app.get_show_noise());
        let mut s = st.borrow_mut();
        let nav = navigate(
            &s.tree,
            &s.expanded,
            &s.visible,
            &s.selected,
            key.as_str(),
            page.max(1) as usize,
            flags,
        );
        apply_nav(&ui, &mut s, nav)
    });

    let weak = ui.as_weak();
    let st = state.clone();
    app.on_options_changed(move || {
        let ui = weak.unwrap();
        let mut s = st.borrow_mut();
        rebuild_tree(&ui, &mut s);
        show_detail(&ui, &mut s);
    });

    let weak = ui.as_weak();
    let st = state.clone();
    app.on_open_diff(move |i| {
        let ui = weak.unwrap();
        open_diff(&ui, &st.borrow(), i as usize);
    });

    let weak = ui.as_weak();
    app.on_close_diff(move || {
        weak.unwrap().global::<AppState>().set_view(0);
    });

    on_start(ui.as_weak());
    if let Ok(target) = std::env::var("TALEND_DIFF_SNAPSHOT") {
        dev_snapshot(&ui, state, target);
    }
    ui.run()
}

/// Nur für die Entwicklung: wählt einen Knoten, speichert das Fenster als PNG und beendet das Programm.
/// TALEND_DIFF_SNAPSHOT=<datei.png>, TALEND_DIFF_SELECT=<Label/Label/...>, TALEND_DIFF_DIFFROW=<Zeile>,
/// TALEND_DIFF_FLAGS=<unchanged,noise>, TALEND_DIFF_KEYS=<down,right,...>.
fn dev_snapshot(ui: &AppWindow, state: Rc<RefCell<State>>, target: String) {
    let weak = ui.as_weak();
    slint::Timer::single_shot(std::time::Duration::from_millis(600), move || {
        let ui = weak.unwrap();
        let app = ui.global::<AppState>();
        let flags = std::env::var("TALEND_DIFF_FLAGS").unwrap_or_default();
        app.set_show_unchanged(flags.contains("unchanged"));
        app.set_show_noise(flags.contains("noise"));
        {
            let mut s = state.borrow_mut();
            let mut path = Vec::new();
            let mut open = Vec::new();
            if let Ok(sel) = std::env::var("TALEND_DIFF_SELECT") {
                let mut node = &s.tree;
                for label in sel.split('/') {
                    let Some(i) = node.children.iter().position(|c| c.label == label) else {
                        break;
                    };
                    open.push(path.clone());
                    path.push(i);
                    node = &node.children[i];
                }
            }
            s.expanded.extend(open);
            s.selected = path;
            rebuild_tree(&ui, &mut s);
            show_detail(&ui, &mut s);
            if let Some(i) = std::env::var("TALEND_DIFF_DIFFROW")
                .ok()
                .and_then(|v| v.parse().ok())
            {
                open_diff(&ui, &s, i);
            }
        }
        // Simulierte Tasten über die echte Ereigniskette (Fokus, FocusScope, Rust-Logik).
        if let Ok(keys) = std::env::var("TALEND_DIFF_KEYS") {
            use slint::platform::{Key, WindowEvent};
            for name in keys.split(',').filter(|k| !k.is_empty()) {
                let text: SharedString = match name {
                    "up" => Key::UpArrow.into(),
                    "down" => Key::DownArrow.into(),
                    "left" => Key::LeftArrow.into(),
                    "right" => Key::RightArrow.into(),
                    "home" => Key::Home.into(),
                    "end" => Key::End.into(),
                    "pageup" => Key::PageUp.into(),
                    "pagedown" => Key::PageDown.into(),
                    "enter" => Key::Return.into(),
                    "space" => Key::Space.into(),
                    "esc" => Key::Escape.into(),
                    other => other.into(),
                };
                ui.window()
                    .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
                ui.window()
                    .dispatch_event(WindowEvent::KeyReleased { text });
            }
        }
        let weak = ui.as_weak();
        let target = target.clone();
        slint::Timer::single_shot(std::time::Duration::from_millis(600), move || {
            let ui = weak.unwrap();
            if let Ok(shot) = ui.window().take_snapshot() {
                let _ = image::save_buffer(
                    &target,
                    shot.as_bytes(),
                    shot.width(),
                    shot.height(),
                    image::ExtendedColorType::Rgba8,
                );
            }
            let _ = slint::quit_event_loop();
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use talend_diff::diff::Detail;

    fn node(label: &str, status: Status, children: Vec<TreeNode>) -> TreeNode {
        TreeNode {
            label: label.into(),
            status,
            status_with_noise: status,
            aggregate: true,
            detail: Detail::Table {
                info: vec![],
                rows: vec![],
                show_pos: false,
            },
            children,
        }
    }

    /// Job
    ///   A (geändert)
    ///     A1 (geändert)
    ///     A2 (unverändert)
    ///   B (unverändert)
    fn sample() -> TreeNode {
        node(
            "Job",
            Status::Changed,
            vec![
                node(
                    "A",
                    Status::Changed,
                    vec![
                        node("A1", Status::Changed, vec![]),
                        node("A2", Status::Unchanged, vec![]),
                    ],
                ),
                node("B", Status::Unchanged, vec![]),
            ],
        )
    }

    const FLAGS: (bool, bool) = (false, false);

    fn visible(expanded: &HashSet<Vec<usize>>) -> Vec<Vec<usize>> {
        // Gleiche Regel wie rebuild_tree, ohne Oberfläche.
        fn walk(
            n: &TreeNode,
            path: &mut Vec<usize>,
            e: &HashSet<Vec<usize>>,
            out: &mut Vec<Vec<usize>>,
        ) {
            out.push(path.clone());
            if e.contains(path) {
                for i in visible_children(n, path.len(), FLAGS) {
                    path.push(i);
                    walk(&n.children[i], path, e, out);
                    path.pop();
                }
            }
        }
        let mut out = Vec::new();
        walk(&sample(), &mut Vec::new(), expanded, &mut out);
        out
    }

    fn nav(expanded: &HashSet<Vec<usize>>, selected: &[usize], key: &str) -> Nav {
        navigate(
            &sample(),
            expanded,
            &visible(expanded),
            selected,
            key,
            10,
            FLAGS,
        )
    }

    #[test]
    fn up_and_down() {
        let e: HashSet<_> = [vec![], vec![0]].into();
        // sichtbar: Job, A, A1, B (A2 ist unverändert und ausgeblendet)
        assert_eq!(nav(&e, &[0], "down"), Nav::Select(vec![0, 0]));
        assert_eq!(nav(&e, &[0, 0], "down"), Nav::Select(vec![1]));
        assert_eq!(
            nav(&e, &[1], "down"),
            Nav::Select(vec![1]),
            "am Ende bleiben"
        );
        assert_eq!(nav(&e, &[], "up"), Nav::Select(vec![]), "am Anfang bleiben");
        assert_eq!(nav(&e, &[0, 0], "home"), Nav::Select(vec![]));
        assert_eq!(nav(&e, &[], "end"), Nav::Select(vec![1]));
        assert_eq!(nav(&e, &[], "pagedown"), Nav::Select(vec![1]));
    }

    #[test]
    fn right_expands_then_enters() {
        let e: HashSet<_> = [vec![]].into();
        assert_eq!(nav(&e, &[0], "right"), Nav::Expand(vec![0]));
        let e: HashSet<_> = [vec![], vec![0]].into();
        assert_eq!(nav(&e, &[0], "right"), Nav::Select(vec![0, 0]));
        assert_eq!(nav(&e, &[1], "right"), Nav::Nothing, "Blatt");
    }

    #[test]
    fn left_collapses_then_goes_to_parent() {
        let e: HashSet<_> = [vec![], vec![0]].into();
        assert_eq!(nav(&e, &[0], "left"), Nav::Collapse(vec![0]));
        assert_eq!(nav(&e, &[0, 0], "left"), Nav::Select(vec![0]));
        let e: HashSet<_> = [vec![]].into();
        assert_eq!(nav(&e, &[0], "left"), Nav::Select(vec![]));
    }

    #[test]
    fn toggle() {
        let e: HashSet<_> = [vec![]].into();
        assert_eq!(nav(&e, &[0], "toggle"), Nav::Expand(vec![0]));
        let e: HashSet<_> = [vec![], vec![0]].into();
        assert_eq!(nav(&e, &[0], "toggle"), Nav::Collapse(vec![0]));
    }

    #[test]
    fn unknown_selection_jumps_to_first_row() {
        let e: HashSet<_> = [vec![]].into();
        assert_eq!(nav(&e, &[5, 5], "down"), Nav::Select(vec![]));
    }
}
