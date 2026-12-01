# talend-diff

[![CI](https://github.com/jlolling/talend-diff-tool/actions/workflows/ci.yml/badge.svg)](https://github.com/jlolling/talend-diff-tool/actions/workflows/ci.yml)

Makes the differences between two versions of a Talend job readable.
Instead of a line-based XML diff, the tool compares **semantically**: components,
parameters, schemas, tMap mappings, context variables, connections and job settings.
Moved components, subjob colours, timestamps and the like count as noise and are
hidden by default.

Diff only: no merge, no version control. The requirements are described (in German) in
[SKILL.md](SKILL.md). The user interface is in German.

## Building

You need a current Rust toolchain (edition 2024).

```sh
cargo build --release
# binary: target/release/talend-diff
```

On Linux, Slint additionally needs the development packages for Fontconfig and xkbcommon,
e.g. `libfontconfig1-dev libxkbcommon-dev` on Debian/Ubuntu.

The UI style follows the target system: Cupertino on macOS, Fluent on Windows and Linux
(Slint has no GNOME style). It can be overridden at build time with
`SLINT_STYLE=<style> cargo build`.

## Usage

```sh
# Compare two files (each one of .item, .properties, .screenshot).
# The job's other two files are looked up next to each of them.
talend-diff process/Job_0.1.item process/Job_0.2.item

# Compare two Git revisions. The tool reads all three files of both revisions
# itself via `git show <rev>:<path>`.
talend-diff HEAD~1 HEAD process/Job_0.1.item

# Print the result as text instead of opening the GUI (e.g. in a terminal or script)
talend-diff --text [--noise] [--all] <old> <new>
```

If a window for the same job is already open, a further call brings that window to the
front instead of opening a new one.

## Keyboard navigation

The tree has the keyboard focus on start. Clicking into the tree gives it the focus back.

| Key | Action |
|---|---|
| ↑ / ↓ | previous / next row |
| → | expand; if the node is already expanded, go to its first child |
| ← | collapse; if the node is already collapsed, go to its parent |
| Enter / Space | expand or collapse |
| Home / End | first / last row |
| Page Up / Page Down | one page up / down |
| Esc | close the text diff and return to the table |

## Git integration

```sh
git config --global difftool.talend.cmd 'talend-diff "$LOCAL" "$REMOTE"'

# Working copy against the last commit, job definitions only:
git difftool -t talend -- '*.item'
```

Git calls a difftool once for every changed file. Since the tool always compares all three
files of a job together, restricting the call to `*.item` is sufficient.

**Limitation when comparing two commits:** Git then puts both sides into temporary folders
as single files and does not pass the revision. The `.properties` and `.screenshot` files
cannot be found, and the „Jobdesign“ node shows „nicht verfügbar“ (not available).
Use the revision mode for this case:

```sh
talend-diff <old-commit> <new-commit> process/Job_0.1.item
```

## Development

```sh
cargo test                       # unit and integration tests
python3 tests/data/generate.py   # regenerates the test jobs in tests/data/old and tests/data/new
```

The integration tests (`tests/compare.rs`) compare synthetic jobs from `tests/data`.
All contents are made up; the structure follows real Talend 8 files. `generate.py`
describes every change between the old and the new version, and the tests check each
one separately. One job contains a tMap with variables, so the variable block is covered
as well.

GitHub Actions builds and tests every push to `main` and every pull request on Linux,
macOS and Windows (formatting, Clippy, tests, release build). The resulting binaries are
attached to each run as artifacts.

For screenshots of the UI without user interaction there are environment variables:
`TALEND_DIFF_SNAPSHOT=<file.png>` saves the window and exits,
`TALEND_DIFF_SELECT=Komponenten/tMap_1 (tMap)` selects a node first (labels as shown in the tree),
`TALEND_DIFF_DIFFROW=<n>` opens the text diff of the n-th row,
`TALEND_DIFF_FLAGS=unchanged,noise` sets the toggles,
`TALEND_DIFF_KEYS=down,right,...` sends key presses to the window.

### Creating a release

1. Increase the version in `Cargo.toml`, run `cargo build` (updates `Cargo.lock`), commit and push.
2. Create an annotated tag containing the release notes and push it:

   ```sh
   git tag -a v0.2.0 -m "Release notes in Markdown …"
   git push origin v0.2.0
   ```

The `release.yml` workflow checks that the tag matches the version in `Cargo.toml`,
builds and tests on all three systems and publishes a GitHub release with the archives
and `SHA256SUMS.txt`. The tag message becomes the release notes; a tag without a message
gets automatically generated notes. Tags containing a hyphen (e.g. `v0.2.0-rc1`) are
published as pre-releases.

## License

GPL-3.0 (see [LICENSE](LICENSE)). The user interface uses [Slint](https://slint.dev)
under the GPLv3.
