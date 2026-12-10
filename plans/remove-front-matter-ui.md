# Plan: remove the front-matter properties UI

- Status: in progress (working tree; not committed)
- Scope: full removal of the YAML properties UI (type editors, list pills,
  checkboxes, date formatting, column alignment, add/remove property). Front
  matter stays verbatim source text: leading ```---``` blocks are still
  detected, masked from Markdown parsing, foldable, and passed through
  untouched on format/save.
- Compatibility: no persisted-state changes (nothing FM-specific is stored).
  Documents are untouched; `date_time_format` setting stays (insert-date and
  file-list timestamps still use it).

## Delete outright

- `src/editor/front_matter.rs` (type system + conversions), `front_matter_groups.rs`
  (pills), `front_matter_enter.rs` (YAML Enter plans), `front_matter_backspace.rs`,
  `front_matter_layout.rs` (column alignment).
- The 8 `front_matter_*` pane-state fields and `input::FrontMatterTextHit`.
- Type menu (`ContextMenuKind::FrontMatterType`), boolean toggle, date display
  formatting, list-item deletion, FM row ops in the table menu/`table_ops`.
- i18n: `DeleteFrontMatter` and `front_matter_type_label` (all languages);
  assets `front-matter-text.svg`, `front-matter-number.svg`.

## Simplify

- `src/front_matter.rs`: shrink to the lexical core (`has_mapping_key` +
  scanner). Drop typed decoding (`FrontMatterValue`, `decode_scalar`,
  `valid_entry_rows`, `decoded_char_ranges`, `alias_bindings`). `LineDecoration`
  front-matter payload goes away; rows stay identified by
  `TableLineInfo.is_front_matter`.
- Rich mode renders FM lines as plain source lines (identity byte maps), like
  source mode already does. Enter/Backspace inside the block are plain source
  edits (no Markdown transforms), guarded by the FM range.
- Folding stays: collapse interior rows, keep summary line and delimiter
  visibility; entry count falls back to lexical `has_mapping_key` root lines;
  emptiness check becomes lexical (blank/comment/`{}` only).
- `front_matter_type/_hover/_delete` theme tokens and list-delete/type-opacity
  style metrics are deleted. `serde_yaml` stays: settings/sessions still use it.

## Keep

- `leading_front_matter_line_range`, `markdown_format::front_matter_len`,
  `detect_front_matter` masking in `markdown.rs`, fold range/navigation in
  `fold.rs`, `source_markdown_decoration`/`expand_source_syntax`, outline
  skipping, file-list `title:` extraction.

## Compatibility rules

- No session/settings schema bump; user files untouched byte-for-byte outside
  the user's own edits.
- Historical release notes keep their mentions.

## Verification

Full gate in `plans/simple-markdown-notetaking.md` §7, plus
`rg -i 'front_matter_type|FrontMatterValue|DeleteFrontMatter'` audit and a
manual pass: open a note with front matter, edit inside the block in both
modes, fold/unfold, save, reopen.
