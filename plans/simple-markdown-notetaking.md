# Plan: simplify Moeka to a simple Markdown notetaking app

- Status: Tier 1 and Tier 2 landed (see `plans/archive/README.md`
  for the per-plan commits; remote-image fetching, Tier 1 item 5,
  removed 2026-12-10 — Moeka never fetches network images);
  Phase 0 hygiene done 2026-12-10 (empty `hhh.rs`
  deleted, `glob` already removed, landed plans archived). Tier 3
  (single pane, themes, i18n set) remains open and decision-gated —
  see `plans/repository-improvement-plan.md` §3 P2.11.
- Scope decision: Moeka becomes a local-first **Markdown notes** app — one
  folder of `.md` files, live preview/source editing, autosave and recovery.
  It stops trying to be a code editor, PDF reader, diagram/formula renderer,
  and multi-workspace knowledge IDE.
- Goal: delete whole subsystems (not hide them behind toggles), shrink the
  dependency tree, and keep the genuinely hard, valuable parts: the text
  buffer, IME/CJK input, Markdown rendering, file watching, and recovery.
- Expected diff: Tier 1+2 below removes roughly 30k+ gross lines and ~8 direct
  dependencies; the full scope plausibly halves `src/`. Net deletion is less
  than the file totals because every removal needs replacement plumbing
  (external-open placeholders, plain-scan search) and reference cleanup
  across `mod.rs`/`element.rs`/`helpers.rs` — the same pattern as the
  terminal removal (~6,000 file lines plus ~1,270 references in 37 files).

> Line numbers are from the current tree and may drift. Function and type
> names are the stable references. Verified baseline for this plan:
> `src/` = 153 `.rs` files / 214,414 lines, 1,897 `#[test]` occurrences,
> 912 packages in `Cargo.lock`, `cargo machete` flags only `glob` unused,
> `cargo fmt --check` passes.

## 1. Why this is one direction, not many features

Recent commits already landed this pattern (`3908f9e` terminal,
`7dcb4a1` SSH/self-update −22,845 lines, `a1ec299` PDF/PNG export −2,225).
Each removed subsystem was a leaf: a module pair, a dependency, a settings
section, a set of i18n strings. This plan continues in that order — leaves
first, data-model changes last — so each phase is one reviewable PR.

A note on `simple_mode`: it defaults on and hides UI, but the code under it
still compiles, tests, and breaks. This plan deletes code instead of hiding
it. (Same lesson as keeping `simple_mode` as a *setting* is a decision in
§8, not a substitute for the removals.)

## 2. Target product (the "simple" spec)

In scope:

- One notes folder (remembered), `.md`/`.txt` files only.
- File tree: create/rename/delete (to Trash), folders.
- Edit in live-preview or source mode; tabs; find/replace in file.
- Quick-open by filename; plain full-text scan across the folder.
- Daily-note button.
- Autosave + crash/session recovery; undo/redo.
- Local relative images in notes; paste/drop file becomes an attachment
  file in the folder and a Markdown link.
- Wiki links `[[file]]` and normal Markdown links, if already cheap to keep.
- System light/dark theme, font size / line height / content width.
- Clicking a non-Markdown attachment (`.pdf`, image file in the tree, …)
  opens it in the OS default app (see §5, Phase 1) instead of an in-app viewer.

Explicitly out of scope after this plan:

- In-app PDF/image/binary/code-file viewing; editing any non-Markdown file.
- Terminal, SSH/remote workspaces, self-update (already removed).
- Split panes, multiple workspaces, multi-cursor, embedded read-only editor.
- Visual table-cell editing, YAML properties UI, Mermaid/LaTeX rendering,
  syntax highlighting for ~100 languages.
- Network fetching of any kind at render/export time.
- Cloud sync, plugins, databases. Markdown files in a folder are the format.

## 3. Keep / remove / simplify

### Keep (the core worth protecting)

- Text core: `src/buffer.rs`, `src/cursor.rs`, undo history.
- Input correctness: `src/text_input.rs`, `src/editor/input_ime.rs`,
  `input_entity.rs`, `input_wrap.rs` — IME/CJK handling is essential and
  the hardest part to re-add. Do not "simplify" this.
- Markdown parse/render: `src/markdown.rs` (6,439 lines). Optional later
  trim of exotic extensions (callouts, sub/superscript, highlight, emoji
  shortcodes) only if measurements show they are unused — not Phase 1.
- `crates/moeka-fs` local backend (clean fs/content separation, keep).
- File watching for the single folder (`file_watch.rs`, `notify`).
- Autosave/recovery at a simple level (`auto_save.rs`, `temp_store.rs`;
  `session_store.rs`/`history_store.rs` shrink when PDF/pane state goes).
- `main.rs` window/single-instance/launch-path handling.
- Daily notes (`daily_notes.rs`, 349 lines — cheap, keep).
- The `opener` crate path for "open externally" (already used elsewhere).

### Remove outright (Tier 1 — leaf subsystems, no model change)

| Feature | Files / lines today | Dependency removed |
|---|---|---|
| PDF viewer (`pdf.rs` + `pdf_view.rs`: render, thumbnails, outline, text search/selection, tile raster) | 4,774 | `hayro` |
| Minimap (`minimap.rs` + `minimap/snapshot.rs`) | 2,611 | — |
| Theme debugger (`theme_debugger.rs` + `ToggleThemeDebugger`) | 1,339 | — |
| Code-file editing: `FileKind::Code`, `syntax.rs`, language detection/picker, `code_commands.rs`, 101 files in `assets/syntaxes/` | ~4,600 + assets | `syntect`, `two-face` |
| Runtime profiler in default build (`profiler.rs`, env-gated only) | 767 | `pprof`, `sysinfo` → feature-gate or delete |
| Remote-image fetching at render/export (`ureq` in `helpers.rs`, `navigation_io.rs`, `menus.rs`, `export/html.rs`) | 4 call sites | `ureq` |
| PDF search-count plumbing in commands/search/outline/render (see §4) | spread | — |

### Remove in Tier 2 (heavy editors / rendering, localized but large)

| Feature | Files / lines today | Dependency removed |
|---|---|---|
| WYSIWYG table editor: 9× `table_*` files (cell edit/render/list-edit/handles) + `table_ops.rs` | 13,403 + 1,333 | — (keep source-table insert + preview render) |
| Front-matter properties UI: `editor/front_matter*.rs` ×5 + `src/front_matter.rs` | 6,900 | `serde_yaml` only if no other user remains — check first |
| Mermaid (`mermaid_worker.rs` + helpers/export sections; 17 KB test fixture) | 1,194 + spread | `ondine` (git-pinned dep — supply-chain win) |
| LaTeX-in-preview rendering (in `helpers.rs`) | spread | `mathjax-svg-rs` |
| Indexed search (`search_index.rs`, tantivy plumbing in `workspace_search.rs`) | 322 + spread | `tantivy` → plain folder scan |
| HTML export asset-inlining (`export.rs` + `export/html.rs`) | 3,072 | `lol_html` (keep `pulldown-cmark` HTML, or drop HTML export) |
| Standalone image-format zoo (HEIC/JXL native paths, exotic format tests) | `platform/image_decode*` | `jxl-oxide`, `zune-jpegxl` (dev) — keep png/jpg/webp/gif/svg via `image` |

### Simplify in Tier 3 (architectural — data model, do last)

- Split panes, `pane_state!` swaps, multi-cursor, `embedded_editor` mode:
  one pane, one cursor. 283 pane references in `mod.rs` alone today.
- Multiple workspaces + workspace strip + cross-workspace starred files
  (~19 sidebar/workspace/search files, 17,881 lines): one folder.
- Themes: `theme.rs` (4,259) + `style.rs` (6,143) for a dozen curated
  themes × modes → system light/dark.
- i18n: `src/i18n.rs` (5,599) + `i18n/commands.rs` (1,505), 12 languages,
  12 help files in `docs/` → freeze set decided in §8.
- Packaging: 3 platforms × 2 arches × MAS + Homebrew/notarization
  (`Makefile`, 19 scripts, 4 workflows) → platform set decided in §8.
  Dropping macOS→Windows cross-compile also drops the `vendor/` GPUI patches.
- God object: `EditorView` has 587 fields (`src/editor/mod.rs:2227-2924`);
  `element.rs`/`mod.rs`/`helpers.rs` are ~14–15k lines each. Tier 1–2
  shrinks this; split remaining state by domain (document/layout/session/
  search/workspace) as its own phase so future removals are file deletions.

### Trivial (Phase 0, do immediately)

- Delete empty tracked file `src/editor/hhh.rs`.
- Remove unused `glob` dependency (confirmed by `cargo machete`).
- Delete `plans/remove-terminal.md` and `plans/remove-pdf-png-export.md`
  once their removals are landed (status text there is stale).

## 4. Blast radius (PDF viewer — the Phase 1 template)

PDF is the reference example because it touches the tab model, persistence,
search, outline, menus, and keyboard handling — every Tier 1/2 item has a
smaller version of this shape. All names below are current-tree anchors.

| Area | Files | Work |
|---|---|---|
| Subsystem | `src/editor/pdf.rs`, `src/editor/pdf_view.rs` | Delete both files |
| Module/state | `mod.rs` (`mod pdf;`, `mod pdf_view;`, `pdf_views`, `pdf_search_counts`), `types.rs` (`PdfViewState`, `OpenTab.pdf_view`, `FileKind::Pdf`) | Remove fields/variant; map PDFs to the external-open path (§5) |
| Persistence | `config_store.rs` (`TabViewState.pdf`), `session_store.rs` (save/restore `pdf_view`) | Drop fields; old JSON must still load (§6) |
| Render/input | `render.rs` (`prune_pdf_views`), `render_pane.rs` (PDF mouse/context/drag branches, `render_pdf_view`, search-bar gate), `handlers.rs` (`scroll_pdf` on Up/Down/Page/Home/End, copy/select-all branches) | Remove branches; generic editor paths remain |
| Search/outline | `search.rs` (PDF query/navigation/count branches), `outline.rs` (PDF outline panel), `commands.rs` (`pdf`/`pdf_match_count` gating, `pdf_command_capabilities_keep_reader_read_only` test) | Text-search-only paths; delete PDF tests |
| Menus/tabs/status | `menus.rs` (`ContextMenuKind::Pdf`, `pdf_menu_view`, save/copy-image items), `tabs.rs` (close cleanup, `pdf_view` init ×5), `status_bar.rs` (`FileKind::Pdf => "PDF"`) | Remove menu kind and inits |
| i18n | `i18n/runtime.rs` (`PdfLoading`…`PdfUnsupportedDestination`, 9 strings), `i18n.rs` (`PdfControlText`, `pdf_control_label`) | Delete strings with no producer |
| Classification | `crates/moeka-fs/src/content.rs` (`ContentKind::Pdf`, `%PDF-` sniff), `mod.rs` classification mapping | Decide: keep fs-level `Pdf` detection for the external-open placeholder, or fold into `Binary` |
| Dependency | `Cargo.toml`: `hayro = "0.9"` | Remove; regenerate `Cargo.lock`; `cargo tree -i hayro` must be empty |

Note the unrelated keepers, to avoid false-positive deletions in the `rg`
audit: `Pdf` as an *attachment extension* (`navigation_io.rs` import tests,
`attachments.rs`) stays — dropped/attached PDFs are still valid note files,
they just open externally. Historical release notes keep PDF mentions.

## 5. Phases

Each phase = one PR/branch. No phase compiles halfway through a subsystem —
delete the module and all its references in the same commit series, exactly
as `remove-terminal.md` prescribed. Land Phase 0, then 1, then 2; Tier 3
items are decision-gated (§8).

### Phase 0 — decision + hygiene (no behaviour change)

1. Confirm §8 decisions (or accept the defaults written there).
2. Trivial deletions from §3 (empty file, `glob`, stale plans).
3. Add `cargo machete` to CI so unused deps fail loudly.
4. Record baseline: `src` line count, lockfile package count, binary size.

### Phase 1 — leaf subsystems (Tier 1)

1. **PDF viewer** per §4. Replacement UX: a `.pdf` opened from the tree or
   a link shows the same placeholder treatment as `Binary` files, with an
   "Open externally" action (`opener`, already a dependency); attachments
   keep working as files. Ctrl-click on a Markdown PDF link likewise opens
   externally. No `FileKind::Pdf` tab state, no persisted view state.
2. **Minimap**: delete module + `MinimapState`/motion fields + settings.
3. **Theme debugger**: delete view + `ToggleThemeDebugger` action/binding.
4. **Profiler**: feature-gate `profiler.rs` + `pprof`/`sysinfo` behind an
   off-by-default `profile` feature (or delete outright — decide in §8).
5. **Remote images**: stop fetching in render/export/menu paths; render a
   placeholder/link. Keep explicit user-initiated download-on-paste only if
   it stays local-file-only; otherwise this kills `ureq` entirely.
6. **Code-file editing**: restrict `classify`/open to Markdown/Text/Image/
   Binary(+Pdf-external); delete `FileKind::Code`, language picker/
   detection, `code_commands.rs`, `assets/syntaxes/` (101 files), and the
   `syntect`/`two-face` deps. Code *blocks* in notes render unhighlighted
   (or with a single embedded Markdown grammar, if trivially separable).
7. Regenerate `Cargo.lock`; run the full gate in §7; `rg -i pdf` audit
   should only match attachments/external-open/historical notes.

### Phase 2 — heavy editors and renderers (Tier 2)

1. **Tables**: delete `table_cell_*`, `table_handles`, `table_column_widths`
   editing paths. Keep: Markdown table parsing/rendering in preview,
   "insert table" command, `table_source.rs`/`table_ops.rs` if still needed
   for source-level ops (rename/trim as needed).
2. **Front matter**: delete the properties UI files; keep verbatim
   preservation in source mode (parse only enough to not corrupt it).
3. **Mermaid/LaTeX**: delete worker + MathJax rendering; fenced `mermaid`
   and `math` blocks render as code. Delete the 17 KB Mermaid fixture tests.
4. **Search**: replace tantivy with a bounded plain scan of the notes
   folder (reuse watcher/file-tree state); delete index build/invalidation.
   Revisit only with a measured >10k-file problem.
5. **Export**: Markdown stays (it is the file). HTML becomes plain
   `pulldown-cmark` output or is dropped (§8); delete asset-inlining,
   JXL re-encode, and network fetch paths.
6. **Images**: keep png/jpg/jpeg/gif/webp/bmp/svg inline; delete HEIC/JXL
   native decode branches and exotic-format tests, `jxl-oxide` dep.
7. Full §7 gate + per-feature `rg` audits (no dangling settings/i18n/icons).

### Phase 3 — architectural simplification (Tier 3, decision-gated)

1. Single pane: remove pane state/swaps/multi-cursor/`embedded_editor`.
2. Single workspace: remove workspace strip/multi-root/starred sections.
3. Split the remaining `EditorView` by domain; split `element.rs`/`helpers.rs`.
4. Slim themes to system light/dark; slim i18n to the §8 language set;
   move `docs/` translations accordingly.
5. Simplified session format (see §6) once PDF/pane/workspace state is gone.

### Phase 4 — distribution (optional, decision-gated)

Pick platforms (e.g. current OS only, or macOS+Windows+Linux unsigned),
drop MAS and/or Homebrew/notarization targets not in the set, and — if
macOS→Windows cross-compile goes — drop `vendor/` patches for upstream GPUI.

## 6. Compatibility rules

- **Old session/config JSON must load.** `TabViewState.pdf: PdfViewState`
  (`#[serde(default)]`) is dropped in Phase 1: serde ignores the unknown
  field on read and omits it on write. Add a regression test loading a
  fixture with `pdf` present (precedent: legacy-state tests in `pdf.rs`).
  Apply the same rule to pane/workspace fields in Phase 3.
- **Keybindings naming removed commands stay harmless** (unknown command
  names resolve to `None`) — precedent from `remove-pdf-png-export.md`.
- **User files are untouched.** Removing viewers never deletes or moves
  note/attachment files; PDFs remain valid attachments in the folder.
- **Settings migration:** removed settings keys are dropped on next save;
  defaults test in `app_settings.rs` extended per removal (precedent:
  terminal settings removal).
- **Historical release notes** (`packaging/release-notes/`) keep their
  mentions of removed features. New release note describes removals once,
  when the next release is cut.
- **Tests:** delete tests whose only subject was a removed subsystem;
  convert behaviour tests (e.g. PDF command gating) to the replacement
  behaviour (external-open placeholder, read-only commands) where one exists.

## 7. Verification (every phase)

Per `AGENTS.md`, plus dep audits:

```sh
cargo fmt --all -- --check
cargo clippy --release --locked --all-targets
cargo test --release --locked
cargo build --release --locked
cargo test --release --locked --features gpui-test-support
cargo check --release --locked --features mas   # until/unless MAS is dropped
git diff --check
node scripts/check-assets.mjs
cargo machete
cargo tree -i <removed-crate>   # must report not found, per removed dep
rg -i '<feature>' src crates    # only allowlisted matches remain (see §4)
```

Native UI behaviour (IME, panes until Phase 3, persistence, exports) still
needs a manual pass on the target platform — compilation is not a substitute.

## 8. Open decisions (defaults proposed — confirm before Phase 1)

1. **PDF-open UX:** placeholder tab with "Open externally" (proposed) vs
   launching the OS viewer immediately on tree click.
2. **Profiler:** feature-gate (proposed) vs delete outright.
3. **HTML export:** plain `pulldown-cmark` output (proposed) vs drop.
4. **Languages:** freeze to en + zh-CN/zh-TW (proposed) vs keep all 12.
5. **Platforms/MAS:** keep all + MAS vs pick a subset (see Phase 4).
6. **Exotic Markdown extensions** (callouts/footnotes/sub/superscript/
   highlight/emoji): keep (proposed, Phase 1–2) vs trim in Phase 3.
7. **Wikilinks `[[…]]`:** keep (proposed — cheap, note-shaped) vs drop.

## 9. Alternatives considered

- **Feature-flag everything:** rejected. Hidden code still compiles, tests,
  and rots; `simple_mode` already demonstrates hiding ≠ simplifying.
- **Rewrite from scratch:** rejected. Buffer/IME/Markdown/fs layers are the
  expensive-to-rebuild parts and they are good; deletion is far cheaper.
- **Remove only the PDF viewer:** rejected as the end state (it is Phase 1,
  item 1). The same IDE-creep pattern (code editor, table editor, properties)
  would remain; the user asked for a simple notes app, not a smaller IDE.

## 10. Risks

- PDF/Mermaid/LaTeX/table-visual users lose in-app workflows — mitigated by
  external apps and source editing; to be called out in release notes.
- Phase 3 (panes/workspaces) is the only phase touching the tab/session
  model broadly; it is deliberately last and separately revertable.
- i18n/theme slimming (§8.4) is an audience decision, not a technical one —
  do not fold it silently into a code phase.

## 11. Acceptance criteria

- [ ] `grep -c hayro|tantivy|ondine|mathjax|ureq|lol_html|two-face|jxl-oxide Cargo.toml` → 0 for every dep whose phase has landed.
- [ ] `cargo machete` clean; lockfile package count and `src` lines reported per phase against the Phase 0 baseline.
- [ ] `assets/syntaxes/` gone; binary no longer embeds the 101-language set.
- [ ] Opening a `.pdf` attachment never creates an in-app PDF tab; it opens externally (or via the placeholder action).
- [ ] Old session/config fixtures (with `pdf` view state) still load.
- [ ] Full §7 gate green on the target platform, including a manual
      notes pass: create/edit/search/daily-note/restart-recovery.