# Plan: remove the WYSIWYG table-cell editor

- Status: in progress (working tree; not committed)
- Scope: full removal of visual table-cell editing (click-to-edit cells,
  cell/border selection, margin handles, drag-to-move rows/columns, boundary
  caret, cell keyboard/IME semantics, structure/clipboard/size-picker menus).
  Tables keep their painted preview, source-mode live alignment, the
  `TableSource` overlay (click a table to edit its source), TSV paste, and
  the insert-table command.
- Compatibility: no persisted-state changes (none of this was stored).

## Delete outright

- `src/editor/table_cell_edit.rs`, `table_handles.rs`, `input_table.rs`,
  `table_cell_interaction.rs`.
- Cell/border/boundary state fields (+ `pane_state!` mirrors), `TableDragState`,
  `TableCursorGeometry`, boundary-caret types in `types.rs`/`caret.rs`.
- Table structure/clipboard/size-picker menus and their i18n/icons; structural
  `table_ops` operations (insert/delete/move rows/columns, resize,
  alignment setter, selected-cell TSV/replace, front-matter row ops).
- Table-aware keyboard/IME/mouse branches in `handlers.rs`, `input.rs`,
  `input_entity.rs`, `input_wrap.rs`, `scaling.rs`, `search.rs`, `render*.rs`.

## Simplify

- `table_cell_list_edit.rs` becomes a generic source-edit module: keep
  `Edit`/`DeleteAction`/`apply*` (used by code commands, fold, handlers at
  15+ sites), delete the `cell_*` fragment ops.
- `table_cell_render.rs` slimmed to preview painting
  (`prepare_cell`, `paint_segments`, `content_with_range`,
  `intrinsic_line_end`, `task_prefix_columns`) without caret/selection params.
- `helpers.rs`: delete `TableCellSyntaxFocus`/`table_cell_active_ranges`;
  keep layout/display helpers minus caret mappings and handle metrics.
- `element.rs` paint block: keep borders/backgrounds/cell texts; delete
  boundary-caret quads, handle tracks/segments, selection outline, drag
  indicator. `self_drawn::TableHandleControl`/`table_border_track_path` deleted.
- Clicking a table in Edit mode activates the existing `TableSource` overlay
  (source editing with live alignment) instead of cell selection.
- Theme/style tokens for handles/selection/drag are deleted.

## Keep

- `markdown.rs` table detection/parsing/inline-in-cell parsing, painted
  preview layout (`compute_table_layout`, `table_column_widths::allocate`),
  `table_source.rs` alignment, `table_ops` parse/serialize/format,
  insert-table command and template, TSV-to-table paste.

## Compatibility rules

- No schema changes; removed command keys resolve to `None`.
- Historical release notes keep their mentions.

## Verification

Full gate in `plans/simple-markdown-notetaking.md` §7, plus
`rg -i 'table_handle|table_cell_selection|boundary_caret|TableDragState'`
audit and a manual pass: view a table, click into it (source overlay), edit,
insert a table, paste TSV, save/reopen.
