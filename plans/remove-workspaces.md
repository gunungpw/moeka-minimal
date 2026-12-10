# Plan: collapse multiple workspaces to one notes folder

- Status: implemented and verified (working tree; not committed)
- Scope: full removal of multi-workspace support — the workspace registry,
  strip, switching/closing, per-workspace parked state, and cross-workspace
  starred behavior. The app has one remembered notes folder (the current
  active root); the sidebar tree, file list, search, quick-open, daily notes
  and attachments all operate on it, as they already do today.
- Compatibility: old `sessions.yaml`/`settings.yaml` must still load (their
  loader falls back to defaults on ANY parse error, so the legacy serde shapes
  are kept as a load shim and migrated, then written back single-folder).

## Delete outright

- `src/editor/workspace_strip.rs` (strip + `WorkspaceKey` runtime use).
- `workspaces` registry, `workspace_states` parking, `switch_workspace`/
  `close_workspace` flows, strip order/drag reorder, root-list reorder,
  command-palette workspace mode, `SwitchWorkspace` action + per-root menus.
- Commands `switch_workspace` and `close_workspace`; `open_workspace`
  becomes "set notes folder" (replace, never accumulate).

## Simplify

- `sidebar_root` remains the internal name for the one notes folder. The
  sidebar keeps its notes-folder header (name + search/sort/create actions)
  with no root list above the tree.
- Starred files become one keyless list (serialized as `starred_files` +
  `starred_collapsed`): on load, legacy `workspace_stars` entries merge
  (dedup, order preserved, outside-folder absolute paths kept working);
  clicking a star opens the path without switching anything.
- Persistence shim: `WorkspaceConfig { roots, active_root, order, bookmarks }`
  and `WorkspaceKey` stay deserializable. Notes folder =
  `active_root` if registered else `roots.first()`. Only its session and
  bookmark are restored/kept; other roots' sessions/order/stars are dropped
  on next save. Pane swaps no longer swap roots; `focus_pane` never switches.
- Launch-path directories replace the notes folder (last one wins, as today).
- `fs_task::register_workspace_root` keeps its API with the single root.

## Keep

- Sidebar tree/file list, starred section (now keyless), workspace search +
  index (already single-root), quick-open, daily notes, attachments,
  file watching, macOS bookmark restore for the one folder.

## Compatibility rules

- No schema bump: legacy shapes load via the shim; new saves write the
  single-folder shape within the same fields.
- Removed keybinding names (`switch_workspace` etc.) resolve to `None`.
- User files are untouched; historical release notes keep their mentions.

## Verification

Full gate in `plans/simple-markdown-notetaking.md` §7, plus a legacy-fixture
test (multi-root sessions.yaml + per-workspace stars load, notes folder =
active root, stars merged) and a manual pass: open folder, star files,
restart, confirm folder/stars/tabs restore.
