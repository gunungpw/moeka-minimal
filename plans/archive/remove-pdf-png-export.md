# Plan: remove PDF/PNG export

- Status: in progress (working tree)
- Scope: full removal of native PDF/PNG export on every platform. Markdown and
  HTML export (file and clipboard) stay; PDF reading stays.
- Compatibility: no persisted-state format changes. Export formats are not
  stored; only UI command names disappear.

## Delete outright

- `src/platform/export.rs`, `src/platform/export/windows.rs`,
  `src/platform/export/linux.rs`
- `src/editor/export/macos.rs`
- `webview2-com` dependency
- `assets/icons/menu/pdf.svg`, `assets/icons/menu/png.svg`

## Simplify

- `ExportFormat`: `Markdown`, `Html` only.
- `src/editor/export.rs`: drop native-export branches, PDF layout helpers,
  the native smoke-test loops and PDF/PNG-only tests.
- `ExtraCommand`: drop `ExportPdf`, `ExportPng`, `CopyPdf`, `CopyPng`.
- Menus, shortcuts, info panel and export submenu: four entries, not eight.
- `src/main.rs`: drop the internal export helper entry point.
- i18n: drop WebView2/native-renderer runtime messages that no longer have a
  producer.
- README, AGENTS.md, packaging docs: describe only Markdown/HTML export.

## Compatibility rules

- `ExportFormat` is not persisted; no migration needed.
- User keybindings naming removed export commands stay harmless (unknown
  command names resolve to `None`).
- Historical release notes keep their PDF/PNG mentions.

## Verification

`cargo fmt --all -- --check`, `cargo clippy --release --locked --all-targets`,
`cargo test --release --locked`, `cargo build --release --locked`,
`cargo test --release --locked --features gpui-test-support`,
`cargo check --release --locked --features mas`, `git diff --check`,
`node scripts/check-assets.mjs`, and a final
`rg -i 'pdf|png'` audit limited to export paths (PDF viewing and image
previews remain).
