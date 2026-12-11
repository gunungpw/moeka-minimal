# Plan: remove the SSH workspace feature

- Status: in progress (working tree; not committed)
- Scope: full removal — SSH transport, remote workspace UI, the two internal
  crates, helper bundling, CI/release jobs, scripts, persisted state, i18n and
  assets. Shared local-only abstractions are simplified rather than deleted.
- Compatibility: saved sessions and settings that mention SSH workspaces stay
  readable; SSH records are skipped, local tabs and layout are preserved.

## Delete outright

- `crates/moeka-ssh/`, `crates/moeka-remote-server/`
- `src/editor/remote.rs`, `src/platform/ssh.rs`
- `assets/icons/menu/ssh.svg`
- `scripts/test-loopback-ssh.sh`, `scripts/remote-artifact.rb`,
  `scripts/sign-remote-server.sh`, `scripts/test-remote-artifact.rb`
- `.github/workflows/remote-servers.yml`

## Simplify

- `Cargo.toml`: workspace members, build/normal dependencies.
- `build.rs`: drop remote-bundle embedding, validation and dev cross-builds.
- `moeka-fs::path`: drop `FilesystemId::Ssh`; `ResourcePath` becomes local-only.
- `file_tree`, `resource_transfer`, `workspace_strip`, `workspace`,
  `config_store`, `session_store`, `tabs`, `types`, `sidebar_*`, `menus`,
  `commands`, `shortcut`, `render*`, `search`, `export`, `pdf_view`,
  `quick_open`, `workspace_search`: remove remote branches and state.
- `i18n`: drop `remote_text()` and SSH runtime messages.
- `actions.rs`, `main.rs`, `platform/mod.rs`, `platform/capabilities.rs`.
- CI/release workflows, Makefile targets, packaging docs, README, AGENTS.md.

## Compatibility rules

- No session/settings schema bump.
- Legacy `workspace.order` entries that no longer parse are skipped, not fatal.
- Legacy remote tab records are skipped; their sibling editor tabs still restore.
- Old `ssh`/`ssh_more` YAML keys are ignored on load and dropped on save.
- `CHILD_PROCESSES` stays: updater and other native helpers still need it.

## Verification

`cargo fmt --all -- --check`, `cargo clippy --release --locked --all-targets`,
`cargo test --release --locked`, `cargo build --release --locked`,
`cargo test --release --locked --features gpui-test-support`,
`cargo check --release --locked --features mas`, `git diff --check`,
`node scripts/check-assets.mjs`, and a final `rg -i 'ssh|remote'` audit
(windows named pipes, git remotes, http image URLs and historical release notes
are unrelated). Native UI smoke test is still required before release.
